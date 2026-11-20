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

use super::generator::SiteRules;
use super::password_rules::{self, RULES_LIMIT};
use super::secret::{Secret, wipe_string};

/// The largest message read; a login form's report is far smaller.
pub const MESSAGE_LIMIT: usize = 16 * 1024;
/// The longest user name accepted, in bytes. Imports, the Keychain items
/// wong reads back and the edit dialog in Settings hold user names to the
/// same limit.
pub const USERNAME_LIMIT: usize = 512;
/// The longest password accepted, in bytes.
pub const PASSWORD_LIMIT: usize = 4096;
/// The longest form action accepted, in bytes.
pub const ACTION_LIMIT: usize = 2048;
/// The largest coordinate a field's rectangle may have, in points.
const COORDINATE_LIMIT: f64 = 100_000.0;

/// Where a field is, in the top-level page's viewport, in CSS points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldRect {
    /// The left edge.
    pub x: f64,
    /// The top edge (CSS coordinates grow downwards).
    pub y: f64,
    /// Never negative.
    pub width: f64,
    /// Never negative.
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
    /// only records the field for ⌘\. `new_password` is set for a
    /// password field of a sign-up or change form, with the field's
    /// limits: the menu then offers a generated password. `code_field` is
    /// set for a one-time-code field (phase 3: the menu offers codes), and
    /// `passkey` when the field's `autocomplete` asks for a passkey
    /// (`webauthn`), which wong cannot answer yet (decision 82, 1C).
    Focus {
        rect: Option<FieldRect>,
        open_menu: bool,
        new_password: Option<FieldRules>,
        code_field: bool,
        passkey: bool,
    },
    /// The main frame's page has a login form, once after it loaded: a
    /// chance for auto-fill (`auto_fill::decide` says whether). `action`
    /// is where the form posts, as the page states it.
    LoginForm { action: Option<String> },
}

/// What a new-password field says about the password it takes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldRules {
    /// `maxlength`, when set and from 1 to [`PASSWORD_LIMIT`].
    pub max_length: Option<usize>,
    /// `minlength`, under the same rule.
    pub min_length: Option<usize>,
    /// The `pattern` attribute, when it has one (cut at [`RULES_LIMIT`]
    /// characters; a longer one is kept as "unreadable").
    pub pattern: Option<String>,
    /// The `passwordrules` attribute, when it has one.
    pub password_rules: Option<String>,
}

impl FieldRules {
    /// The rules for the generator: the length limits, the parsed
    /// `passwordrules`, and the pattern when it is a simple one (else
    /// marked unreadable, so the script checks it before filling).
    pub fn site_rules(&self) -> SiteRules {
        let pattern = self
            .pattern
            .as_deref()
            .and_then(password_rules::parse_pattern);
        SiteRules {
            min_length: self.min_length,
            max_length: self.max_length,
            password_rules: self
                .password_rules
                .as_deref()
                .map(password_rules::parse)
                .filter(|rules| !rules.is_empty()),
            pattern_unreadable: self.pattern.is_some() && pattern.is_none(),
            pattern,
        }
    }
}

/// A message as the script posts it, before any check: every field a
/// message of any kind may have, and nothing else.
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
    #[serde(default)]
    new_password: bool,
    #[serde(default)]
    rules: Option<RawRules>,
    #[serde(default)]
    passkey: bool,
}

/// A new-password field's attributes, as posted.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRules {
    #[serde(default)]
    maxlength: Option<i64>,
    #[serde(default)]
    minlength: Option<i64>,
    #[serde(default)]
    pattern: Option<String>,
    #[serde(default)]
    passwordrules: Option<String>,
}

/// A field's rectangle, as posted.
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
        "login_form" => login_form(&raw),
        _ => None,
    };
    if let Some(password) = raw.password.as_mut() {
        wipe_string(password);
    }
    message
}

/// A submitted login form. The password is required; a message over any
/// limit, or with control characters in the user name, is refused and
/// the password it carried is wiped.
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

/// A focused field. It never carries a user name or a password, and only
/// a password field may come with new-password rules.
fn focus(raw: &RawMessage) -> Option<PageMessage> {
    // The script says which kind of field it was; anything else is not
    // a message of wong's script.
    if !matches!(raw.field.as_deref(), Some("username" | "password" | "code")) {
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
    // Only a password field can take a new password, and its limits come
    // only with it.
    let is_password = raw.field.as_deref() == Some("password");
    if raw.rules.is_some() && !(raw.new_password && is_password) {
        return None;
    }
    let new_password = (raw.new_password && is_password)
        .then(|| raw.rules.as_ref().map(field_rules).unwrap_or_default());
    Some(PageMessage::Focus {
        rect,
        open_menu: raw.open_menu,
        new_password,
        code_field: raw.field.as_deref() == Some("code"),
        passkey: raw.passkey,
    })
}

/// The limits a field states, each kept only when it makes sense.
fn field_rules(raw: &RawRules) -> FieldRules {
    let length = |value: Option<i64>| {
        value
            .and_then(|value| usize::try_from(value).ok())
            .filter(|value| (1..=PASSWORD_LIMIT).contains(value))
    };
    let text = |value: &Option<String>| {
        value
            .as_ref()
            .filter(|text| !text.is_empty())
            .map(|text| text.chars().take(RULES_LIMIT + 1).collect::<String>())
    };
    FieldRules {
        max_length: length(raw.maxlength),
        min_length: length(raw.minlength),
        pattern: text(&raw.pattern),
        password_rules: text(&raw.passwordrules),
    }
}

/// The notice that the page has a login form: it may carry the form
/// action and nothing else.
fn login_form(raw: &RawMessage) -> Option<PageMessage> {
    let carries_more = raw.username.is_some()
        || raw.password.is_some()
        || raw.field.is_some()
        || raw.rect.is_some()
        || raw.rules.is_some()
        || raw.open_menu
        || raw.new_password
        || raw.passkey;
    if carries_more {
        return None;
    }
    let action = raw.action.clone().filter(|action| !action.is_empty());
    if action
        .as_ref()
        .is_some_and(|action| action.len() > ACTION_LIMIT)
    {
        return None;
    }
    Some(PageMessage::LoginForm { action })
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
        let Some(PageMessage::Focus {
            rect,
            open_menu,
            new_password,
            code_field,
            passkey,
        }) = message
        else {
            panic!("a focus report");
        };
        assert!(!open_menu, "a focus alone opens no menu");
        assert_eq!(new_password, None);
        assert!(!code_field && !passkey);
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
    fn a_code_field_and_a_passkey_hint_are_read() {
        let code = parse(r#"{"kind":"focus","field":"code","open_menu":true}"#.to_string());
        assert!(matches!(
            code,
            Some(PageMessage::Focus {
                code_field: true,
                passkey: false,
                new_password: None,
                ..
            })
        ));
        let passkey = parse(r#"{"kind":"focus","field":"username","passkey":true}"#.to_string());
        assert!(matches!(
            passkey,
            Some(PageMessage::Focus {
                code_field: false,
                passkey: true,
                ..
            })
        ));
        // A code field takes no new password and no rules.
        assert!(
            parse(r#"{"kind":"focus","field":"code","new_password":true,"rules":{}}"#.to_string())
                .is_none()
        );
        assert!(parse(r#"{"kind":"login_form","passkey":true}"#.to_string()).is_none());
        assert!(parse(r#"{"kind":"focus","field":"code","code":"123456"}"#.to_string()).is_none());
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
                open_menu: false,
                ..
            })
        ));
    }

    #[test]
    fn a_new_password_field_brings_its_limits() {
        let message = parse(
            r#"{"kind":"focus","field":"password","open_menu":true,"new_password":true,
                "rules":{"maxlength":20,"minlength":-1,"pattern":"[a-z]{8,20}","passwordrules":"required: digit;"}}"#
                .to_string(),
        );
        let Some(PageMessage::Focus {
            new_password: Some(rules),
            ..
        }) = message
        else {
            panic!("a new-password focus");
        };
        assert_eq!(rules.max_length, Some(20));
        assert_eq!(rules.min_length, None);
        let site = rules.site_rules();
        assert_eq!(site.max_length, Some(20));
        assert!(site.pattern.is_some() && !site.pattern_unreadable);
        assert_eq!(site.password_rules.unwrap().required.len(), 1);
    }

    #[test]
    fn an_unreadable_pattern_is_marked_for_the_script() {
        let rules = FieldRules {
            pattern: Some("(?=.*\\d).{8,}".to_string()),
            ..FieldRules::default()
        };
        let site = rules.site_rules();
        assert!(site.pattern.is_none() && site.pattern_unreadable);
    }

    #[test]
    fn only_password_fields_take_new_passwords() {
        for body in [
            r#"{"kind":"focus","field":"username","new_password":true,"rules":{}}"#,
            r#"{"kind":"focus","field":"password","rules":{"maxlength":9}}"#,
            r#"{"kind":"focus","field":"password","new_password":true,"rules":{"colour":"red"}}"#,
        ] {
            assert!(parse(body.to_string()).is_none(), "{body}");
        }
        let username =
            parse(r#"{"kind":"focus","field":"username","new_password":true}"#.to_string());
        assert!(matches!(
            username,
            Some(PageMessage::Focus {
                new_password: None,
                ..
            })
        ));
    }

    #[test]
    fn a_login_form_report_carries_only_its_action() {
        assert!(matches!(
            parse(r#"{"kind":"login_form","action":"https://a.example/s"}"#.to_string()),
            Some(PageMessage::LoginForm { action: Some(_) })
        ));
        assert!(matches!(
            parse(r#"{"kind":"login_form","action":""}"#.to_string()),
            Some(PageMessage::LoginForm { action: None })
        ));
        for body in [
            r#"{"kind":"login_form","password":"fake"}"#,
            r#"{"kind":"login_form","field":"password"}"#,
            r#"{"kind":"login_form","open_menu":true}"#,
        ] {
            assert!(parse(body.to_string()).is_none(), "{body}");
        }
    }
}
