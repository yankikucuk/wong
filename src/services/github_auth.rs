//! Signing in to GitHub so live folders can show private repositories
//! (project decision 42).
//!
//! wong uses a GitHub App with the device flow: GitHub shows a short code,
//! the user enters it at github.com/login/device and approves, and wong
//! receives a user token. The App only asks to read issues, pull requests
//! and repository metadata, and it sees only the repositories the user
//! installed it on. The token is kept in the macOS Keychain and sent only
//! to api.github.com, with live folders' GitHub requests. Token expiry is
//! turned off in the App's settings: refreshing would need the App's
//! client secret, which a desktop app cannot keep secret.
//!
//! Requests go through `own_requests` (no cookies, https only).

use crate::services::change_notices::{self, Change};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::services::own_requests::{self, Request, form_value};

/// The GitHub App's client id (public by design; the device flow needs no
/// secret). Empty until the App is registered; sign-in is offered only
/// once it is set.
pub const CLIENT_ID: &str = "";
/// The App's address name, for "Choose Repositories…".
pub const APP_SLUG: &str = "wong-browser";

const DEVICE_CODE_ADDRESS: &str = "https://github.com/login/device/code";
const TOKEN_ADDRESS: &str = "https://github.com/login/oauth/access_token";
const USER_ADDRESS: &str = "https://api.github.com/user";
const KEYCHAIN_SERVICE: &str = "com.playerberry.wong.github";
const KEYCHAIN_ACCOUNT: &str = "github-user-token";

/// Where signing in stands.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum SignIn {
    /// Not signed in.
    #[default]
    SignedOut,
    /// Waiting for the user to enter `user_code` at `verification_address`.
    Waiting {
        user_code: String,
        verification_address: String,
    },
    /// Signed in as `login`.
    SignedIn { login: String },
    /// The last attempt failed (denied, expired, network).
    Failed,
}

/// GitHub's answer to a device code request.
#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct DeviceCode {
    /// The secret wong polls with; never shown.
    pub device_code: String,
    /// The short code the user types at GitHub.
    pub user_code: String,
    /// Where the user types it.
    pub verification_uri: String,
    /// Seconds until the codes expire.
    pub expires_in: u64,
    /// Seconds to wait between polls (at least 5 are waited).
    pub interval: u64,
}

/// One answer while polling for the token.
#[derive(Debug, PartialEq, Eq)]
pub enum Poll {
    /// Approved: the user token.
    Token(String),
    /// Not approved yet: ask again.
    Pending,
    /// Asked too often: wait longer.
    SlowDown,
    /// Denied, expired or not understood.
    Stop,
}

/// GitHub's token endpoint answer: a token, or an error code.
#[derive(Deserialize)]
struct TokenAnswer {
    access_token: Option<String>,
    error: Option<String>,
}

/// The part of `GET /user` wong reads.
#[derive(Deserialize)]
struct User {
    login: String,
}

/// Reads GitHub's device code answer.
pub fn parse_device_code(body: &[u8]) -> Option<DeviceCode> {
    serde_json::from_slice(body).ok()
}

/// Reads one polling answer.
pub fn parse_poll(body: &[u8]) -> Poll {
    let Ok(answer) = serde_json::from_slice::<TokenAnswer>(body) else {
        return Poll::Stop;
    };
    match (answer.access_token, answer.error.as_deref()) {
        (Some(token), _) if !token.is_empty() => Poll::Token(token),
        (_, Some("authorization_pending")) => Poll::Pending,
        (_, Some("slow_down")) => Poll::SlowDown,
        _ => Poll::Stop,
    }
}

thread_local! {
    static STATE: RefCell<SignIn> = RefCell::new(initial_state());
    /// Counts sign-in attempts. A poll carries the attempt it belongs
    /// to, so one left over from a cancelled attempt neither polls with
    /// its old code nor signs in after the cancel.
    static ATTEMPT: Cell<u64> = const { Cell::new(0) };
}

/// Ends the current attempt, if any, and numbers the next one.
fn next_attempt() -> u64 {
    let attempt = ATTEMPT.get() + 1;
    ATTEMPT.set(attempt);
    attempt
}

/// Whether polls of `attempt` should go on: it is the latest attempt and
/// is still waiting for the user.
fn is_waiting(attempt: u64) -> bool {
    ATTEMPT.get() == attempt && matches!(state(), SignIn::Waiting { .. })
}

/// Whether this build can sign in (the App is registered).
pub fn is_available() -> bool {
    !CLIENT_ID.is_empty()
}

/// Where signing in stands now, for Settings.
pub fn state() -> SignIn {
    STATE.with_borrow(Clone::clone)
}

/// Changes the state and tells Settings.
fn set_state(state: SignIn) {
    STATE.with_borrow_mut(|current| *current = state);
    change_notices::post(Change::Account);
}

/// The state at launch: signed in when a token is stored.
fn initial_state() -> SignIn {
    match (token(), crate::services::settings::github_login()) {
        (Some(_), Some(login)) => SignIn::SignedIn { login },
        _ => SignIn::SignedOut,
    }
}

/// The stored user token, if signed in.
pub fn token() -> Option<String> {
    let bytes =
        security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .ok()?;
    String::from_utf8(bytes)
        .ok()
        .filter(|token| !token.is_empty())
}

/// Settings > Sign In to GitHub: asks GitHub for a code and starts waiting
/// for the user to approve it.
pub fn start_sign_in() {
    if !is_available() {
        return;
    }
    let attempt = next_attempt();
    let request = Request {
        address: DEVICE_CODE_ADDRESS.to_string(),
        form: Some(format!("client_id={}", form_value(CLIENT_ID))),
        headers: vec![("Accept".to_string(), "application/json".to_string())],
    };
    own_requests::send(request, move |response| {
        if ATTEMPT.get() != attempt {
            return;
        }
        let code = response
            .filter(|response| response.is_success())
            .and_then(|response| parse_device_code(&response.body));
        let Some(code) = code else {
            set_state(SignIn::Failed);
            return;
        };
        set_state(SignIn::Waiting {
            user_code: code.user_code.clone(),
            verification_address: code.verification_uri.clone(),
        });
        let deadline = Instant::now() + Duration::from_secs(code.expires_in);
        schedule_poll(
            attempt,
            code.device_code,
            Duration::from_secs(code.interval.max(5)),
            deadline,
        );
    });
}

/// Settings > Cancel while waiting.
pub fn cancel_sign_in() {
    if matches!(state(), SignIn::Waiting { .. } | SignIn::Failed) {
        next_attempt();
        set_state(SignIn::SignedOut);
    }
}

/// Settings > Sign Out: forgets the token. (Revoking it on GitHub needs
/// the App's secret; Settings links to GitHub's page for that.)
pub fn sign_out() {
    let _ =
        security_framework::passwords::delete_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT);
    crate::services::settings::set_github_login(None);
    set_state(SignIn::SignedOut);
    crate::services::live_folder_fetch::refetch_github();
}

/// Polls for the token after `interval`, until `deadline` or a cancel.
fn schedule_poll(attempt: u64, device_code: String, interval: Duration, deadline: Instant) {
    let tick = block2::RcBlock::new(
        move |_timer: std::ptr::NonNull<objc2_foundation::NSTimer>| {
            poll(attempt, device_code.clone(), interval, deadline);
        },
    );
    let timer = unsafe {
        objc2_foundation::NSTimer::timerWithTimeInterval_repeats_block(
            interval.as_secs_f64(),
            false,
            &tick,
        )
    };
    // Common modes: it also fires while a menu or a modal sheet is open.
    unsafe {
        objc2_foundation::NSRunLoop::mainRunLoop()
            .addTimer_forMode(&timer, objc2_foundation::NSRunLoopCommonModes);
    }
}

/// Asks GitHub once whether the user approved `device_code`, and goes on
/// as the answer says.
fn poll(attempt: u64, device_code: String, interval: Duration, deadline: Instant) {
    if !is_waiting(attempt) {
        // Cancelled, or replaced by a newer attempt.
        return;
    }
    if Instant::now() > deadline {
        set_state(SignIn::Failed);
        return;
    }
    let request = Request {
        address: TOKEN_ADDRESS.to_string(),
        form: Some(format!(
            "client_id={}&device_code={}&grant_type={}",
            form_value(CLIENT_ID),
            form_value(&device_code),
            form_value("urn:ietf:params:oauth:grant-type:device_code"),
        )),
        headers: vec![("Accept".to_string(), "application/json".to_string())],
    };
    own_requests::send(request, move |response| {
        if !is_waiting(attempt) {
            // Cancelled while the request was on its way.
            return;
        }
        let answer = response
            .filter(|response| response.is_success())
            .map_or(Poll::Stop, |response| parse_poll(&response.body));
        match answer {
            Poll::Token(token) => finish_sign_in(attempt, token),
            Poll::Pending => schedule_poll(attempt, device_code.clone(), interval, deadline),
            Poll::SlowDown => schedule_poll(
                attempt,
                device_code.clone(),
                interval + Duration::from_secs(5),
                deadline,
            ),
            Poll::Stop => set_state(SignIn::Failed),
        }
    });
}

/// Learns the user's name for Settings, then keeps the token. The token
/// is written to the Keychain only once that answer is in and `attempt`
/// is still the one waiting: a Cancel (or a newer attempt) while the
/// request was on its way must leave no token behind for live folders to
/// send, and must not show the user as signed in.
fn finish_sign_in(attempt: u64, token: String) {
    let request = Request::get(USER_ADDRESS)
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", &format!("Bearer {token}"));
    own_requests::send(request, move |response| {
        if !is_waiting(attempt) {
            // Cancelled while the request was on its way.
            return;
        }
        if security_framework::passwords::set_generic_password(
            KEYCHAIN_SERVICE,
            KEYCHAIN_ACCOUNT,
            token.as_bytes(),
        )
        .is_err()
        {
            set_state(SignIn::Failed);
            return;
        }
        let login = response
            .filter(|response| response.is_success())
            .and_then(|response| serde_json::from_slice::<User>(&response.body).ok())
            .map(|user| user.login)
            .unwrap_or_default();
        crate::services::settings::set_github_login(Some(&login));
        set_state(SignIn::SignedIn { login });
        crate::services::live_folder_fetch::refetch_github();
    });
}

/// GitHub's page where the user picks which repositories the App sees.
pub fn install_address() -> String {
    format!("https://github.com/apps/{APP_SLUG}/installations/new")
}

/// GitHub's page listing authorized apps, for revoking the token.
pub const AUTHORIZATIONS_ADDRESS: &str = "https://github.com/settings/apps/authorizations";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_codes_are_read() {
        let body = br#"{"device_code":"d","user_code":"ABCD-1234","verification_uri":"https://github.com/login/device","expires_in":899,"interval":5}"#;
        let code = parse_device_code(body).unwrap();
        assert_eq!(code.user_code, "ABCD-1234");
        assert_eq!(code.interval, 5);
        assert!(parse_device_code(b"{}").is_none());
    }

    #[test]
    fn polling_answers_are_told_apart() {
        assert_eq!(
            parse_poll(br#"{"access_token":"ghu_x","token_type":"bearer"}"#),
            Poll::Token("ghu_x".into())
        );
        assert_eq!(
            parse_poll(br#"{"error":"authorization_pending"}"#),
            Poll::Pending
        );
        assert_eq!(
            parse_poll(br#"{"error":"slow_down","interval":10}"#),
            Poll::SlowDown
        );
        assert_eq!(parse_poll(br#"{"error":"access_denied"}"#), Poll::Stop);
        assert_eq!(parse_poll(b"nonsense"), Poll::Stop);
    }
}
