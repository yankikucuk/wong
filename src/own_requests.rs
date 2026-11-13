//! Requests wong makes by itself (project decisions 39 and 42): live
//! folders and signing in to GitHub. Pages' own requests never come here.
//!
//! All of them go through one ephemeral `NSURLSession` with no cookie
//! store, no cache and no credential store, so nothing from the user's
//! browsing is sent and nothing is written to disk. Only `https` addresses
//! are requested, a response counts only if it is still `https` after
//! redirects, and bodies over `MAXIMUM_RESPONSE_BYTES` are dropped. The
//! User-Agent is just "wong". Callbacks arrive on the main queue.

use std::cell::RefCell;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSOperationQueue, NSString, NSURL,
    NSURLResponse, NSURLSession, NSURLSessionConfiguration,
};

/// Largest response read (bytes).
pub const MAXIMUM_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
/// How long one request may take.
const REQUEST_TIMEOUT_SECONDS: f64 = 20.0;

thread_local! {
    static SESSION: RefCell<Option<Retained<NSURLSession>>> = const { RefCell::new(None) };
}

/// One request.
pub struct Request {
    pub address: String,
    /// `application/x-www-form-urlencoded` body; makes it a POST.
    pub form: Option<String>,
    /// Extra header fields (Accept, Authorization).
    pub headers: Vec<(String, String)>,
}

impl Request {
    pub fn get(address: impl Into<String>) -> Request {
        Request {
            address: address.into(),
            form: None,
            headers: Vec::new(),
        }
    }

    pub fn header(mut self, name: &str, value: &str) -> Request {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }
}

/// A response that passed the rules: its status and body.
pub struct Response {
    pub status: isize,
    pub body: Vec<u8>,
}

impl Response {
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
    let handler = RcBlock::new(
        move |data: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
            // SAFETY: the session passes valid objects or null, on the main
            // queue (the session's delegate queue).
            let data = unsafe { data.as_ref() };
            let response = unsafe { response.as_ref() };
            let result = if error.is_null() {
                read_response(data, response)
            } else {
                None
            };
            done(result);
        },
    );
    // SAFETY: the handler matches the completion signature and is copied by
    // the session; it runs on the main queue (see `session`).
    let task = unsafe { session().dataTaskWithRequest_completionHandler(&native, &handler) };
    task.resume();
}

fn read_response(data: Option<&NSData>, response: Option<&NSURLResponse>) -> Option<Response> {
    let response = response?;
    let final_scheme = response.URL().and_then(|url| url.scheme())?;
    if final_scheme.to_string() != "https" {
        return None;
    }
    let status = response
        .downcast_ref::<NSHTTPURLResponse>()
        .map(|http| http.statusCode())?;
    let body = data.map(|data| data.to_vec()).unwrap_or_default();
    if body.len() > MAXIMUM_RESPONSE_BYTES {
        return None;
    }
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
                // SAFETY: no delegate; the main queue outlives the session.
                unsafe {
                    NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                        &configuration,
                        None,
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
