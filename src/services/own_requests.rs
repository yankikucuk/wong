//! Requests wong makes by itself (project decisions 39, 42 and 87): live
//! folders, signing in to GitHub, and the user's "Update Lists" button
//! (ADR 0050). Pages' own requests never come here.
//!
//! All of them go through one ephemeral `NSURLSession` with no cookie
//! store, no cache and no credential store, so nothing from the user's
//! browsing is sent and nothing is written to disk. Only `https` addresses
//! are requested, and redirects are followed only to `https` on the same
//! host and port, so a header such as GitHub's `Authorization` never reaches another
//! server ([`redirect_allowed`]). Bodies are read as they arrive and the
//! request is cancelled once it passes its size limit
//! (`MAXIMUM_RESPONSE_BYTES` unless the caller sets another), so a huge
//! answer is never held in memory (decision 46 audit). Without a cache
//! nothing is revalidated, so no `If-None-Match` or `If-Modified-Since`
//! (which would carry an earlier answer's tag) is ever sent. The
//! User-Agent is just "wong". Callbacks arrive on the main queue.

use std::cell::RefCell;
use std::collections::HashMap;

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, Message, define_class, msg_send};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSOperationQueue, NSString, NSURL,
    NSURLAuthenticationChallenge, NSURLCredential, NSURLRequest, NSURLResponse, NSURLSession,
    NSURLSessionAuthChallengeDisposition, NSURLSessionConfiguration, NSURLSessionDataDelegate,
    NSURLSessionDataTask, NSURLSessionDelegate, NSURLSessionResponseDisposition, NSURLSessionTask,
    NSURLSessionTaskDelegate,
};

/// Largest response read (bytes) unless the caller sets another limit
/// ([`send_with_limit`]).
pub const MAXIMUM_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
/// How long a request may wait for data before it fails.
const REQUEST_TIMEOUT_SECONDS: f64 = 20.0;
/// How long one request may take as a whole, however steadily data
/// trickles in (security review L1). GitHub's sign-in polls and live
/// folders' answers take seconds; a filter list of a few megabytes well
/// under this.
const RESOURCE_TIMEOUT_SECONDS: f64 = 120.0;

thread_local! {
    /// The one session, made on first use ([`session`]).
    static SESSION: RefCell<Option<Retained<NSURLSession>>> = const { RefCell::new(None) };
    /// Requests in flight, by task identifier.
    static PENDING: RefCell<HashMap<usize, Pending>> = RefCell::new(HashMap::new());
}

/// A request in flight: what to call at the end and what arrived so far.
struct Pending {
    /// The caller's completion, called once by [`finish`].
    done: Box<dyn Fn(Result<Response, Failure>)>,
    /// The final response's head, once it arrived.
    response: Option<Retained<NSURLResponse>>,
    /// The body so far, never more than `limit`.
    body: Vec<u8>,
    /// The largest body accepted (bytes).
    limit: usize,
    /// The answer passed the size cap; the request is cancelled.
    too_large: bool,
    /// The caller cancelled the request ([`cancel`]).
    cancelled: bool,
    /// The task, so [`cancel`] can stop it.
    task: Retained<NSURLSessionDataTask>,
}

/// A request in flight, for [`cancel`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestHandle(usize);

/// One request.
pub struct Request {
    /// Must be `https`; anything else is refused without a request.
    pub address: String,
    /// `application/x-www-form-urlencoded` body; makes it a POST.
    pub form: Option<String>,
    /// Extra header fields (Accept, Authorization).
    pub headers: Vec<(String, String)>,
}

impl Request {
    /// A GET of `address` with no extra header fields.
    pub fn get(address: impl Into<String>) -> Request {
        Request {
            address: address.into(),
            form: None,
            headers: Vec::new(),
        }
    }

    /// Adds the header field `name: value`.
    pub fn header(mut self, name: &str, value: &str) -> Request {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }
}

/// A response that passed the rules: its status and body.
pub struct Response {
    /// The HTTP status code of the final (`https`) response.
    pub status: isize,
    /// The whole body, at most the request's limit
    /// ([`MAXIMUM_RESPONSE_BYTES`] unless [`send_with_limit`] set another).
    pub body: Vec<u8>,
}

impl Response {
    /// Whether the status is 2xx.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// Why a request has no response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The address is not `https`, or not an address.
    Refused,
    /// The body was larger than the limit; the request was cancelled.
    TooLarge,
    /// The caller cancelled the request.
    Cancelled,
    /// No answer, a broken connection, or a final answer not over
    /// `https` (a redirect wong did not follow ends here too).
    NoAnswer,
}

/// Sends `request`; `done` gets the response, or `None` when it failed or
/// broke a rule (not `https`, too large, no answer).
pub fn send(request: Request, done: impl Fn(Option<Response>) + 'static) {
    send_with_limit(request, MAXIMUM_RESPONSE_BYTES, move |result| {
        done(result.ok())
    });
}

/// Sends `request` reading at most `limit` bytes of body; `done` gets the
/// response or why there is none. The handle cancels it; `None` when it
/// was refused at once (and `done` already called).
pub fn send_with_limit(
    request: Request,
    limit: usize,
    done: impl Fn(Result<Response, Failure>) + 'static,
) -> Option<RequestHandle> {
    if !request.address.starts_with("https://") {
        done(Err(Failure::Refused));
        return None;
    }
    let Some(url) = NSURL::URLWithString(&NSString::from_str(&request.address)) else {
        done(Err(Failure::Refused));
        return None;
    };
    let native = NSMutableURLRequest::requestWithURL(&url);
    native.setTimeoutInterval(REQUEST_TIMEOUT_SECONDS);
    // Some APIs (GitHub's) refuse requests without a User-Agent; a plain
    // name says nothing about the system.
    native.setValue_forHTTPHeaderField(
        Some(&NSString::from_str("wong")),
        &NSString::from_str("User-Agent"),
    );
    for (name, value) in &request.headers {
        native.setValue_forHTTPHeaderField(
            Some(&NSString::from_str(value)),
            &NSString::from_str(name),
        );
    }
    if let Some(form) = &request.form {
        native.setHTTPMethod(&NSString::from_str("POST"));
        native.setValue_forHTTPHeaderField(
            Some(&NSString::from_str("application/x-www-form-urlencoded")),
            &NSString::from_str("Content-Type"),
        );
        native.setHTTPBody(Some(&NSData::with_bytes(form.as_bytes())));
    }
    let task = session().dataTaskWithRequest(&native);
    let identifier = task.taskIdentifier();
    PENDING.with_borrow_mut(|pending| {
        pending.insert(
            identifier,
            Pending {
                done: Box::new(done),
                response: None,
                body: Vec::new(),
                limit,
                too_large: false,
                cancelled: false,
                task: task.clone(),
            },
        )
    });
    task.resume();
    Some(RequestHandle(identifier))
}

/// Stops a request in flight; its caller gets [`Failure::Cancelled`].
/// Nothing happens for a request that already ended.
pub fn cancel(handle: RequestHandle) {
    let task = PENDING.with_borrow_mut(|pending| {
        pending.get_mut(&handle.0).map(|entry| {
            entry.cancelled = true;
            entry.task.clone()
        })
    });
    if let Some(task) = task {
        task.cancel();
    }
}

/// Ends a request: hands the result to its caller.
fn finish(task: &NSURLSessionTask, failed: bool) {
    let Some(pending) = PENDING.with_borrow_mut(|pending| pending.remove(&task.taskIdentifier()))
    else {
        return;
    };
    let result = if pending.cancelled {
        Err(Failure::Cancelled)
    } else if pending.too_large {
        Err(Failure::TooLarge)
    } else if failed {
        Err(Failure::NoAnswer)
    } else {
        read_response(pending.response.as_deref(), pending.body).ok_or(Failure::NoAnswer)
    };
    (pending.done)(result);
}

define_class!(
    /// Delegate of wong's own session: keeps bodies under the size cap and
    /// redirects on the same `https` host.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl. The
    // session protocols need a class usable from any thread; its methods
    // only run on the main queue (see `session`), where `PENDING` lives.
    #[unsafe(super(NSObject))]
    #[name = "WongOwnRequestsDelegate"]
    struct OwnRequestsDelegate;

    unsafe impl NSObjectProtocol for OwnRequestsDelegate {}
    unsafe impl NSURLSessionDelegate for OwnRequestsDelegate {}

    unsafe impl NSURLSessionTaskDelegate for OwnRequestsDelegate {
        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        fn will_redirect(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionTask,
            _response: &NSHTTPURLResponse,
            request: &NSURLRequest,
            completion_handler: &DynBlock<dyn Fn(*mut NSURLRequest)>,
        ) {
            let original = task
                .originalRequest()
                .and_then(|original| original.URL())
                .map(|url| Endpoint::of(&url));
            let target = request.URL().map(|url| Endpoint::of(&url));
            let allowed = match (original, target) {
                (Some(original), Some(target)) => redirect_allowed(&original, &target),
                _ => false,
            };
            if allowed {
                // The handler copies the request it is given; `request` is
                // alive for the whole call.
                let request: *const NSURLRequest = request;
                completion_handler.call((request.cast_mut(),));
            } else {
                // Stop here: the redirect response itself is the answer,
                // and it is not a success.
                completion_handler.call((std::ptr::null_mut(),));
            }
        }

        /// The system's own answer to every server certificate, except
        /// in a debug build started with a test certificate, which also
        /// accepts that one certificate from a local test server
        /// (`test_certificate`; the updater's tests, ADR 0050).
        #[unsafe(method(URLSession:task:didReceiveChallenge:completionHandler:))]
        fn did_receive_challenge(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            challenge: &NSURLAuthenticationChallenge,
            completion_handler: &DynBlock<
                dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
            >,
        ) {
            #[cfg(debug_assertions)]
            if let Some(credential) = crate::services::test_certificate::credential_for(challenge) {
                completion_handler.call((
                    NSURLSessionAuthChallengeDisposition::UseCredential,
                    Retained::as_ptr(&credential).cast_mut(),
                ));
                return;
            }
            let _ = challenge;
            completion_handler.call((
                NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                std::ptr::null_mut(),
            ));
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn did_complete(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionTask,
            error: Option<&NSError>,
        ) {
            finish(task, error.is_some());
        }
    }

    unsafe impl NSURLSessionDataDelegate for OwnRequestsDelegate {
        #[unsafe(method(URLSession:dataTask:didReceiveResponse:completionHandler:))]
        fn did_receive_response(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionDataTask,
            response: &NSURLResponse,
            completion_handler: &DynBlock<dyn Fn(NSURLSessionResponseDisposition)>,
        ) {
            let announced = response.expectedContentLength();
            let too_large = PENDING.with_borrow_mut(|pending| {
                let Some(entry) = pending.get_mut(&task.taskIdentifier()) else {
                    return false;
                };
                entry.response = Some(response.retain());
                entry.too_large = announced > entry.limit as i64;
                entry.too_large
            });
            completion_handler.call((if too_large {
                NSURLSessionResponseDisposition::Cancel
            } else {
                NSURLSessionResponseDisposition::Allow
            },));
        }

        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        fn did_receive_data(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionDataTask,
            data: &NSData,
        ) {
            let over = PENDING.with_borrow_mut(|pending| {
                let Some(entry) = pending.get_mut(&task.taskIdentifier()) else {
                    return false;
                };
                if entry.body.len() + data.len() > entry.limit {
                    entry.too_large = true;
                    entry.body = Vec::new();
                    return true;
                }
                entry.body.extend_from_slice(&data.to_vec());
                false
            });
            if over {
                task.cancel();
            }
        }
    }
);

impl OwnRequestsDelegate {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// The [`Response`] for a finished request: `None` without an HTTP
/// answer, or when the final answer did not come over `https`.
fn read_response(response: Option<&NSURLResponse>, body: Vec<u8>) -> Option<Response> {
    let response = response?;
    let final_scheme = response.URL().and_then(|url| url.scheme())?;
    if final_scheme.to_string() != "https" {
        return None;
    }
    let status = response
        .downcast_ref::<NSHTTPURLResponse>()
        .map(|http| http.statusCode())?;
    Some(Response { status, body })
}

/// The parts of an address a redirect is judged by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    /// Lowercase scheme.
    pub scheme: Option<String>,
    /// Lowercase host.
    pub host: Option<String>,
    /// The port written in the address, if any.
    pub port: Option<i64>,
}

impl Endpoint {
    /// The endpoint of `url`.
    fn of(url: &NSURL) -> Endpoint {
        Endpoint {
            scheme: url
                .scheme()
                .map(|scheme| scheme.to_string().to_ascii_lowercase()),
            host: url.host().map(|host| host.to_string().to_ascii_lowercase()),
            port: url.port().map(|port| port.integerValue() as i64),
        }
    }

    /// The port used: the written one, or the scheme's own.
    fn effective_port(&self) -> Option<i64> {
        self.port.or(match self.scheme.as_deref() {
            Some("https") => Some(443),
            Some("http") => Some(80),
            _ => None,
        })
    }
}

/// Whether a redirect may be followed: only to `https` on the host and
/// port the request was sent to (security review L2), so no answer ever
/// comes from a server the caller did not name (and no header the caller
/// set reaches another one).
pub fn redirect_allowed(original: &Endpoint, target: &Endpoint) -> bool {
    target.scheme.as_deref() == Some("https")
        && original.host.is_some()
        && target.host == original.host
        && target.effective_port() == original.effective_port()
}

/// Percent-encodes a form value (RFC 3986 unreserved characters stay).
pub fn form_value(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// The one session for wong's own requests.
fn session() -> Retained<NSURLSession> {
    SESSION.with_borrow_mut(|session| {
        session
            .get_or_insert_with(|| {
                let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
                configuration.setHTTPCookieStorage(None);
                configuration.setHTTPShouldSetCookies(false);
                configuration.setURLCache(None);
                configuration.setURLCredentialStorage(None);
                configuration.setTimeoutIntervalForRequest(REQUEST_TIMEOUT_SECONDS);
                configuration.setTimeoutIntervalForResource(RESOURCE_TIMEOUT_SECONDS);
                let delegate = OwnRequestsDelegate::new();
                // SAFETY: the session keeps its delegate until invalidated
                // (never: it lives as long as wong), and the delegate runs
                // on the main queue, which outlives it.
                unsafe {
                    NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                        &configuration,
                        Some(ProtocolObject::from_ref(&*delegate)),
                        Some(&NSOperationQueue::mainQueue()),
                    )
                }
            })
            .clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirects_stay_on_the_same_https_host_and_port() {
        let endpoint = |scheme: &str, host: &str, port: Option<i64>| Endpoint {
            scheme: Some(scheme.to_string()),
            host: Some(host.to_string()),
            port,
        };
        let original = endpoint("https", "easylist.to", None);
        assert!(redirect_allowed(
            &original,
            &endpoint("https", "easylist.to", None)
        ));
        assert!(redirect_allowed(
            &original,
            &endpoint("https", "easylist.to", Some(443))
        ));
        assert!(!redirect_allowed(
            &original,
            &endpoint("http", "easylist.to", None)
        ));
        assert!(!redirect_allowed(
            &original,
            &endpoint("https", "mirror.example", None)
        ));
        assert!(!redirect_allowed(
            &original,
            &endpoint("https", "cdn.easylist.to", None)
        ));
        // Another port on the same host is another server.
        assert!(!redirect_allowed(
            &original,
            &endpoint("https", "easylist.to", Some(8443))
        ));
        let local = endpoint("https", "127.0.0.1", Some(8443));
        assert!(redirect_allowed(
            &local,
            &endpoint("https", "127.0.0.1", Some(8443))
        ));
        assert!(!redirect_allowed(
            &local,
            &endpoint("https", "127.0.0.1", None)
        ));
        let no_host = Endpoint {
            scheme: Some("https".into()),
            host: None,
            port: None,
        };
        assert!(!redirect_allowed(&no_host, &no_host));
    }

    #[test]
    fn form_values_are_percent_encoded() {
        assert_eq!(form_value("abc-_.~"), "abc-_.~");
        assert_eq!(form_value("a b&c=d:"), "a%20b%26c%3Dd%3A");
    }
}
