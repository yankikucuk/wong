//! Requests wong makes by itself (project decisions 39 and 42): live
//! folders and signing in to GitHub. Pages' own requests never come here.
//!
//! All of them go through one ephemeral `NSURLSession` with no cookie
//! store, no cache and no credential store, so nothing from the user's
//! browsing is sent and nothing is written to disk. Only `https` addresses
//! are requested, and redirects are followed only to `https` on the same
//! host, so a header such as GitHub's `Authorization` never reaches another
//! server. Bodies are read as they arrive and the request is cancelled once
//! it passes `MAXIMUM_RESPONSE_BYTES`, so a huge answer is never held in
//! memory (decision 46 audit). The User-Agent is just "wong". Callbacks
//! arrive on the main queue.

use std::cell::RefCell;
use std::collections::HashMap;

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, Message, define_class, msg_send};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSOperationQueue, NSString, NSURL,
    NSURLRequest, NSURLResponse, NSURLSession, NSURLSessionConfiguration, NSURLSessionDataDelegate,
    NSURLSessionDataTask, NSURLSessionDelegate, NSURLSessionResponseDisposition, NSURLSessionTask,
    NSURLSessionTaskDelegate,
};

/// Largest response read (bytes).
pub const MAXIMUM_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
/// How long one request may take.
const REQUEST_TIMEOUT_SECONDS: f64 = 20.0;

thread_local! {
    /// The one session, made on first use ([`session`]).
    static SESSION: RefCell<Option<Retained<NSURLSession>>> = const { RefCell::new(None) };
    /// Requests in flight, by task identifier.
    static PENDING: RefCell<HashMap<usize, Pending>> = RefCell::new(HashMap::new());
}

/// A request in flight: what to call at the end and what arrived so far.
struct Pending {
    /// The caller's completion, called once by [`finish`].
    done: Box<dyn Fn(Option<Response>)>,
    /// The final response's head, once it arrived.
    response: Option<Retained<NSURLResponse>>,
    /// The body so far, never more than [`MAXIMUM_RESPONSE_BYTES`].
    body: Vec<u8>,
    /// The answer passed the size cap; the request is cancelled.
    too_large: bool,
}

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
    /// The whole body, at most [`MAXIMUM_RESPONSE_BYTES`].
    pub body: Vec<u8>,
}

impl Response {
    /// Whether the status is 2xx.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// Sends `request`; `done` gets the response, or `None` when it failed or
/// broke a rule (not `https`, too large, no answer).
pub fn send(request: Request, done: impl Fn(Option<Response>) + 'static) {
    if !request.address.starts_with("https://") {
        done(None);
        return;
    }
    let Some(url) = NSURL::URLWithString(&NSString::from_str(&request.address)) else {
        done(None);
        return;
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
    PENDING.with_borrow_mut(|pending| {
        pending.insert(
            task.taskIdentifier(),
            Pending {
                done: Box::new(done),
                response: None,
                body: Vec::new(),
                too_large: false,
            },
        )
    });
    task.resume();
}

/// Ends a request: hands the result to its caller.
fn finish(task: &NSURLSessionTask, failed: bool) {
    let Some(pending) = PENDING.with_borrow_mut(|pending| pending.remove(&task.taskIdentifier()))
    else {
        return;
    };
    let result = if failed || pending.too_large {
        None
    } else {
        read_response(pending.response.as_deref(), pending.body)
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
            let original_host = task
                .originalRequest()
                .and_then(|original| original.URL())
                .and_then(|url| url.host());
            let target = request.URL();
            let allowed = target.as_ref().is_some_and(|target| {
                target
                    .scheme()
                    .is_some_and(|scheme| scheme.to_string() == "https")
                    && target.host() == original_host
            });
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
            let too_large = announced > MAXIMUM_RESPONSE_BYTES as i64;
            PENDING.with_borrow_mut(|pending| {
                if let Some(entry) = pending.get_mut(&task.taskIdentifier()) {
                    entry.response = Some(response.retain());
                    entry.too_large = too_large;
                }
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
                if entry.body.len() + data.len() > MAXIMUM_RESPONSE_BYTES {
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
    fn form_values_are_percent_encoded() {
        assert_eq!(form_value("abc-_.~"), "abc-_.~");
        assert_eq!(form_value("a b&c=d:"), "a%20b%26c%3Dd%3A");
    }
}
