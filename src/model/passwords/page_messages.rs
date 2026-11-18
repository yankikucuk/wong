//! The messages wong's form script posts from a page (ADR 0048, "Trust
//! boundaries").
//!
//! The script is wong's code, but it runs in the web content process, so
//! what it posts is read as untrusted input: one JSON object of a known
//! shape, every string bounded, nothing else accepted. A message never
//! says which site it comes from; that is taken from WebKit's frame info
//! (`frames`). A password read here goes straight into a [`Secret`], and
//! the text it came in is wiped once read.

use serde::Deserialize;

use super::secret::{Secret, wipe_string};

/// The largest message read; a login form's report is far smaller.
pub const MESSAGE_LIMIT: usize = 16 * 1024;
/// The longest user name, password and form action accepted.
pub const USERNAME_LIMIT: usize = 512;
pub const PASSWORD_LIMIT: usize = 4096;
pub const ACTION_LIMIT: usize = 2048;
/// The largest coordinate a field's rectangle may have, in points.
const COORDINATE_LIMIT: f64 = 100_000.0;

/// Where a field is, in the top-level page's viewport, in CSS points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A message from the form script.
#[derive(Debug)]
pub enum PageMessage {
    /// A login form was submitted.
    Capture {
        username: String,
        password: Secret,
        action: Option<String>,
    },
    /// A username or password field got the focus; `rect` is `None` when
    /// the script could not place it (a frame it cannot see out of).
    /// `open_menu` is set only for the user's own click or arrow key on
    /// the field (trusted events, security review M1); a plain focus
    /// only records the field for ⌘\.
    Focus {
        rect: Option<FieldRect>,
        open_menu: bool,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMessage {
    kind: String,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    field: Option<String>,
    #[serde(default)]
    rect: Option<RawRect>,
    #[serde(default)]
    open_menu: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Reads a message body; `None` for anything that is not exactly a
/// message wong's script sends. `body` is wiped afterwards.
pub fn parse(mut body: String) -> Option<PageMessage> {
    let parsed = if body.len() <= MESSAGE_LIMIT {
        serde_json::from_str::<RawMessage>(&body).ok()
    } else {
        None
    };
    wipe_string(&mut body);
    let mut raw = parsed?;
    let message = match raw.kind.as_str() {
        "capture" => capture(&mut raw),
        "focus" => focus(&raw),
        _ => None,
    };
    if let Some(password) = raw.password.as_mut() {
        wipe_string(password);
    }
    message
}

fn capture(raw: &mut RawMessage) -> Option<PageMessage> {
    let username = raw.username.take().unwrap_or_default();
    let password = raw.password.take()?;
    let action = raw.action.take().filter(|action| !action.is_empty());
    let within_limits = username.len() <= USERNAME_LIMIT
        && password.len() <= PASSWORD_LIMIT
        && action
            .as_ref()
            .is_none_or(|action| action.len() <= ACTION_LIMIT)
        && !username.chars().any(char::is_control);
    if !within_limits {
        let mut password = password;
        wipe_string(&mut password);
        return None;
    }
    Some(PageMessage::Capture {
        username: username.trim().to_string(),
        password: Secret::new(password),
        action,
    })
}

fn focus(raw: &RawMessage) -> Option<PageMessage> {
    // The script says which kind of field it was; anything else is not
    // a message of wong's script.
    if !matches!(raw.field.as_deref(), Some("username" | "password")) {
        return None;
    }
    if raw.password.is_some() || raw.username.is_some() {
        return None;
    }
    let rect = raw.rect.as_ref().and_then(|rect| {
        let values = [rect.x, rect.y, rect.width, rect.height];
        let sane = values
            .iter()
            .all(|value| value.is_finite() && value.abs() <= COORDINATE_LIMIT)
            && rect.width >= 0.0
            && rect.height >= 0.0;
        sane.then_some(FieldRect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        })
    });
    Some(PageMessage::Focus {
        rect,
        open_menu: raw.open_menu,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capture_is_read_into_a_secret() {
        let message = parse(
            r#"{"kind":"capture","username":" alice ","password":"fake-pass","action":"/login"}"#
                .to_string(),
        );
        let Some(PageMessage::Capture {
            username,
            password,
            action,
        }) = message
        else {
            panic!("a capture");
        };
        assert_eq!(username, "alice");
        assert_eq!(password.expose(), "fake-pass");
        assert_eq!(action.as_deref(), Some("/login"));
    }

    #[test]
    fn a_focus_report_is_read_with_its_rectangle() {
        let message = parse(
            r#"{"kind":"focus","field":"password","rect":{"x":10,"y":20.5,"width":200,"height":30}}"#
                .to_string(),
        );
        let Some(PageMessage::Focus { rect, open_menu }) = message else {
            panic!("a focus report");
        };
        assert!(!open_menu, "a focus alone opens no menu");
        assert_eq!(
            rect,
            Some(FieldRect {
                x: 10.0,
                y: 20.5,
                width: 200.0,
                height: 30.0
            })
        );
    }

    #[test]
    fn only_a_gesture_report_asks_for_the_menu() {
        let message = parse(r#"{"kind":"focus","field":"username","open_menu":true}"#.to_string());
        assert!(matches!(
            message,
            Some(PageMessage::Focus {
                open_menu: true,
                ..
            })
        ));
    }

    #[test]
    fn a_message_cannot_name_its_own_origin() {
        assert!(
            parse(
                r#"{"kind":"capture","origin":"https://bank.example","password":"fake"}"#
                    .to_string()
            )
            .is_none()
        );
    }

    #[test]
    fn anything_else_is_refused() {
        for body in [
            "",
            "null",
            "[]",
            "{}",
            r#"{"kind":"fill"}"#,
            r#"{"kind":"capture"}"#,
            r#"{"kind":"capture","username":"a\u0000b","password":"fake"}"#,
            r#"{"kind":"focus","field":"credit-card"}"#,
            r#"{"kind":"focus","field":"password","password":"fake"}"#,
            r#"{"kind":"capture","password":42}"#,
        ] {
            assert!(parse(body.to_string()).is_none(), "{body}");
        }
        let long = format!(
            r#"{{"kind":"capture","password":"{}"}}"#,
            "x".repeat(PASSWORD_LIMIT + 1)
        );
        assert!(parse(long).is_none());
        let huge = format!(
            r#"{{"kind":"focus","field":"password","pad":"{}"}}"#,
            "x".repeat(MESSAGE_LIMIT)
        );
        assert!(parse(huge).is_none());
    }

    #[test]
    fn a_wild_rectangle_is_dropped_but_the_focus_kept() {
        let message = parse(
            r#"{"kind":"focus","field":"username","rect":{"x":1e300,"y":0,"width":-5,"height":1}}"#
                .to_string(),
        );
        assert!(matches!(
            message,
            Some(PageMessage::Focus {
                rect: None,
                open_menu: false
            })
        ));
    }
}
