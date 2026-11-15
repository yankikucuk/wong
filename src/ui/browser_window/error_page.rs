//! The page a tab shows when a page cannot be opened: no internet, unknown
//! site, timeout, failed secure connection, or an address on the blocking
//! lists. Before this, a failed load simply left the previous page or a
//! blank tab, with no explanation.
//!
//! The page is plain HTML loaded with the failing address as base URL, so
//! the address field keeps showing what the user asked for. It runs no
//! scripts; "Try Again" is an ordinary link to the address.

use crate::localization::{Text, text};
use crate::ui::design::{colors, radius, space, type_size};

/// `NSURLErrorDomain` and `WebKitErrorDomain` as WebKit reports them.
const URL_ERROR_DOMAIN: &str = "NSURLErrorDomain";
const WEBKIT_ERROR_DOMAIN: &str = "WebKitErrorDomain";

/// Why a page failed, grouped by what the user can do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    Offline,
    UnknownHost,
    TimedOut,
    InsecureConnection,
    /// The address is plain http on a host wong does not open that way
    /// without being told to (decision 57, `model::https_only`). The page
    /// offers "Open Anyway". Also what macOS's own refusal (App Transport
    /// Security) is shown as, should it ever answer first.
    NoSecureConnectionOffered,
    BlockedByProtection,
    /// A local file in a format WebKit cannot show or play (decision 48).
    UnsupportedFile,
    /// The page was shown, and then its web content process ended (it
    /// crashed, or the system stopped it for using too much memory).
    PageStopped,
    Other,
}

/// What to do when the web content process of a tab's page has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessEndHandling {
    /// Explain it in the tab, with a Reload button.
    ShowPage,
    /// Leave the tab as it is.
    LeaveAsIs,
}

/// Decides what a tab shows after its page's process ended. The page is
/// never loaded again by wong itself: a page that brings its process
/// down every time would do so in a loop. For the same reason nothing is
/// shown when the tab is already showing (or about to show) one of wong's
/// own error pages: if even that page's process ends, another attempt
/// would end the same way. A tab without a page has nothing to explain.
pub fn after_process_ended(has_page: bool, shows_error_page: bool) -> ProcessEndHandling {
    if has_page && !shows_error_page {
        ProcessEndHandling::ShowPage
    } else {
        ProcessEndHandling::LeaveAsIs
    }
}

/// What to do with a failed navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureHandling {
    /// Not a real failure: the user stopped the load, a newer navigation
    /// replaced it, it became a download, or wong held it back.
    Ignore,
    ShowPage(FailureKind),
}

/// Sorts an error by domain and code.
pub fn classify(domain: &str, code: isize) -> FailureHandling {
    match (domain, code) {
        // Cancelled: Stop, a newer navigation, or a load wong held back.
        (URL_ERROR_DOMAIN, -999) => FailureHandling::Ignore,
        // Frame load interrupted by a policy change: downloads, background
        // tabs (⌘-click) and blocked internal pages.
        (WEBKIT_ERROR_DOMAIN, 102) => FailureHandling::Ignore,
        // Plug-in handled the load / content shown elsewhere.
        (WEBKIT_ERROR_DOMAIN, 204) => FailureHandling::Ignore,
        (WEBKIT_ERROR_DOMAIN, 104) => FailureHandling::ShowPage(FailureKind::BlockedByProtection),
        (URL_ERROR_DOMAIN, -1009 | -1020 | -1018) => {
            FailureHandling::ShowPage(FailureKind::Offline)
        }
        (URL_ERROR_DOMAIN, -1003 | -1006) => FailureHandling::ShowPage(FailureKind::UnknownHost),
        (URL_ERROR_DOMAIN, -1001) => FailureHandling::ShowPage(FailureKind::TimedOut),
        // App Transport Security requires a secure connection.
        (URL_ERROR_DOMAIN, -1022) => {
            FailureHandling::ShowPage(FailureKind::NoSecureConnectionOffered)
        }
        (URL_ERROR_DOMAIN, -1206..=-1200 | -2000) => {
            FailureHandling::ShowPage(FailureKind::InsecureConnection)
        }
        _ => FailureHandling::ShowPage(FailureKind::Other),
    }
}

/// What the page for a failed secure connection adds (decision 57).
#[derive(Clone, Copy, Debug, Default)]
pub struct CertificateNotes<'a> {
    /// What is wrong with the server's certificate, one sentence each.
    pub reasons: &'a [String],
    /// Whether the window has the certificates to show; the page then
    /// offers "Show Certificate".
    pub offers_certificate: bool,
}

/// A complete HTML document explaining `kind` for `address` (shown as
/// `host`). `detail` is the system's own description, shown for `Other`.
pub fn render(kind: FailureKind, address: &str, host: &str, detail: &str) -> String {
    render_with(kind, address, host, detail, &CertificateNotes::default())
}

/// [`render`], with what is known about the server's certificate. The
/// notes are shown for a failed secure connection only. The page offers
/// no way past the failure: "Show Certificate" opens a panel that shows.
pub fn render_with(
    kind: FailureKind,
    address: &str,
    host: &str,
    detail: &str,
    certificate: &CertificateNotes,
) -> String {
    let (title, explanation) = match kind {
        FailureKind::Offline => (Text::ErrorOfflineTitle, Text::ErrorOfflineDetail),
        FailureKind::UnknownHost => (Text::ErrorHostTitle, Text::ErrorHostDetail),
        FailureKind::TimedOut => (Text::ErrorTimeoutTitle, Text::ErrorTimeoutDetail),
        FailureKind::InsecureConnection => (Text::ErrorSecureTitle, Text::ErrorSecureDetail),
        FailureKind::NoSecureConnectionOffered => {
            (Text::ErrorHttpOnlyTitle, Text::ErrorHttpOnlyDetail)
        }
        FailureKind::BlockedByProtection => (Text::ErrorBlockedTitle, Text::ErrorBlockedDetail),
        FailureKind::UnsupportedFile => (Text::ErrorFileTitle, Text::ErrorFileDetail),
        FailureKind::PageStopped => (Text::ErrorStoppedTitle, Text::ErrorStoppedDetail),
        FailureKind::Other => (Text::ErrorGenericTitle, Text::ErrorGenericDetail),
    };
    let explanation = text(explanation).replace("{site}", host);
    let system_detail = if kind == FailureKind::Other && !detail.is_empty() {
        format!(r#"<p class="detail">{}</p>"#, escape_html(detail))
    } else {
        String::new()
    };
    // A few things to check, for failures the user can do something about
    // (decision 50).
    let tips: &[Text] = match kind {
        FailureKind::Offline => &[Text::ErrorTipConnection, Text::ErrorTipVpn],
        // The explanation already says to check the address.
        FailureKind::UnknownHost => &[Text::ErrorTipLater, Text::ErrorTipVpn],
        FailureKind::TimedOut => &[Text::ErrorTipLater, Text::ErrorTipOtherSites],
        _ => &[],
    };
    let mut tips: Vec<&str> = tips.iter().map(|tip| text(*tip)).collect();
    let about_certificate = kind == FailureKind::InsecureConnection;
    if about_certificate {
        tips.extend(certificate.reasons.iter().map(String::as_str));
    }
    let tips = if tips.is_empty() {
        String::new()
    } else {
        let items: String = tips
            .iter()
            .map(|tip| format!("<li>{}</li>", escape_html(tip)))
            .collect();
        format!(r#"<ul class="tips">{items}</ul>"#)
    };
    let show_certificate = if about_certificate && certificate.offers_certificate {
        format!(
            r#" <a class="retry" href="{}">{}</a>"#,
            crate::services::internal_pages::SHOW_CERTIFICATE_URL,
            escape_html(text(Text::ErrorShowCertificate))
        )
    } else {
        String::new()
    };
    let shown_address = if kind == FailureKind::UnsupportedFile {
        String::new()
    } else {
        format!(r#"<p class="address">{}</p>"#, escape_html(address))
    };
    let retry = if kind == FailureKind::BlockedByProtection {
        // Trying again would be refused the same way.
        String::new()
    } else if kind == FailureKind::NoSecureConnectionOffered {
        // Trying again would be refused the same way too; the user can
        // let this one site through for the session. The window answers
        // the link, the page never loads it.
        format!(
            r#"<a class="retry" href="{}">{}</a><p class="note">{}</p>"#,
            crate::services::internal_pages::OPEN_ANYWAY_URL,
            escape_html(text(Text::ErrorOpenAnyway)),
            escape_html(&text(Text::ErrorOpenAnywayNote).replace("{site}", host))
        )
    } else if kind == FailureKind::UnsupportedFile {
        // Trying again would fail the same way; the file's own app can.
        format!(
            r#"<a class="retry" href="{}">{}</a>"#,
            crate::services::internal_pages::OPEN_IN_DEFAULT_APP_URL,
            escape_html(text(Text::ErrorOpenInDefaultApp))
        )
    } else {
        // The page did open before it stopped: loading it again is a
        // reload, not another try.
        let label = if kind == FailureKind::PageStopped {
            Text::ErrorReload
        } else {
            Text::ErrorRetry
        };
        format!(
            r#"<a class="retry" href="{}">{}</a>"#,
            escape_html(address),
            escape_html(text(label))
        )
    };

    format!(
        r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>{title}</title>
<style>{style}</style>
</head>
<body>
<main>
<h1>{title}</h1>
<p>{explanation}</p>
{shown_address}
{system_detail}
{tips}
{retry}{show_certificate}
</main>
</body>
</html>"#,
        title = escape_html(text(title)),
        style = style(),
        explanation = escape_html(&explanation),
    )
}

/// The page's style sheet, built from the design tokens so the error page
/// matches the internal pages (ADR 0030): a card with the token colours
/// in both appearances (ADR 0034). The button that tries again is a
/// neutral field with a hairline; the accent only outlines it while it
/// has the keyboard (decision 55: the accent is not a button's fill).
fn style() -> String {
    format!(
        r#"
:root {{
  color-scheme: light dark;
  --card: {card_light}; --text: {text_light}; --quiet: {quiet_light};
  --field: {field_light}; --hairline: {hairline_light}; --accent: {accent_light};
}}
@media (prefers-color-scheme: dark) {{
  :root {{
    --card: {card_dark}; --text: {text_dark}; --quiet: {quiet_dark};
    --field: {field_dark}; --hairline: {hairline_dark}; --accent: {accent_dark};
  }}
}}
body {{
  margin: 0; min-height: 100vh; display: grid; place-items: center;
  background: var(--card); color: var(--text);
  font: {body}px/1.5 -apple-system, BlinkMacSystemFont, sans-serif;
}}
main {{ max-width: 440px; padding: {extra_large}px; text-align: center; }}
h1 {{ margin: 0 0 {small}px; font-size: {title}px; font-weight: 600; letter-spacing: -0.01em; }}
p {{ margin: 0 0 {small}px; color: var(--quiet); }}
.detail {{ font-size: {callout}px; }}
.note {{ margin-top: {medium}px; font-size: {caption}px; }}
.address {{ font: {callout}px ui-monospace, SFMono-Regular, Menlo, monospace; word-break: break-all; }}
.tips {{ text-align: left; display: table; margin: {small}px auto {medium}px; padding-left: {large}px; color: var(--quiet); }}
.retry {{
  display: inline-block; margin-top: {medium}px; padding: {small}px {large}px;
  border-radius: {control}px; border: 1px solid var(--hairline);
  background: var(--field); color: var(--text); text-decoration: none; font-weight: 500;
}}
.retry:focus-visible {{ outline: 1.5px solid var(--accent); outline-offset: 0; }}
"#,
        card_light = colors::CARD.light.css(),
        card_dark = colors::CARD.dark.css(),
        text_light = colors::TEXT_PRIMARY.light.css(),
        text_dark = colors::TEXT_PRIMARY.dark.css(),
        quiet_light = colors::TEXT_SECONDARY.light.css(),
        quiet_dark = colors::TEXT_SECONDARY.dark.css(),
        field_light = colors::FIELD.light.css(),
        field_dark = colors::FIELD.dark.css(),
        hairline_light = colors::HAIRLINE.light.css(),
        hairline_dark = colors::HAIRLINE.dark.css(),
        accent_light = colors::ACCENT.light.css(),
        accent_dark = colors::ACCENT.dark.css(),
        control = radius::CONTROL,
        body = type_size::BODY,
        title = type_size::LARGE_TITLE,
        callout = type_size::CALLOUT,
        caption = type_size::CAPTION,
        small = space::SMALL,
        medium = space::MEDIUM,
        large = space::LARGE,
        extra_large = space::EXTRA_LARGE,
    )
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellations_and_policy_changes_are_not_errors() {
        assert_eq!(classify("NSURLErrorDomain", -999), FailureHandling::Ignore);
        assert_eq!(classify("WebKitErrorDomain", 102), FailureHandling::Ignore);
    }

    #[test]
    fn common_failures_are_recognised() {
        assert_eq!(
            classify("NSURLErrorDomain", -1009),
            FailureHandling::ShowPage(FailureKind::Offline)
        );
        assert_eq!(
            classify("NSURLErrorDomain", -1003),
            FailureHandling::ShowPage(FailureKind::UnknownHost)
        );
        assert_eq!(
            classify("NSURLErrorDomain", -1001),
            FailureHandling::ShowPage(FailureKind::TimedOut)
        );
        assert_eq!(
            classify("NSURLErrorDomain", -1202),
            FailureHandling::ShowPage(FailureKind::InsecureConnection)
        );
        assert_eq!(
            classify("WebKitErrorDomain", 104),
            FailureHandling::ShowPage(FailureKind::BlockedByProtection)
        );
        assert_eq!(
            classify("NSURLErrorDomain", -1100),
            FailureHandling::ShowPage(FailureKind::Other)
        );
    }

    #[test]
    fn the_page_runs_no_scripts_and_escapes_the_address() {
        let html = render(
            FailureKind::UnknownHost,
            "https://x.test/\"><script>",
            "x.test",
            "",
        );
        assert!(html.contains("default-src 'none'"));
        assert!(!html.contains("<script>"));
        assert!(html.contains("&quot;&gt;&lt;script&gt;"));
    }

    #[test]
    fn a_failed_secure_connection_says_why_and_offers_the_certificate_only() {
        let reasons = ["The certificate <expired> on 2026-01-01.".to_string()];
        let html = render_with(
            FailureKind::InsecureConnection,
            "https://bad.example/",
            "bad.example",
            "",
            &CertificateNotes {
                reasons: &reasons,
                offers_certificate: true,
            },
        );
        assert!(html.contains("The certificate &lt;expired&gt; on 2026-01-01."));
        assert!(html.contains(r#"href="wong://action/show-certificate""#));
        // Nothing on the page leads past the failure.
        assert!(!html.contains("open-anyway"));

        // Without certificates there is nothing to offer, and other
        // failures never show the notes.
        let plain = render(
            FailureKind::InsecureConnection,
            "https://bad.example/",
            "bad.example",
            "",
        );
        assert!(!plain.contains("show-certificate"));
        let offline = render_with(
            FailureKind::Offline,
            "https://bad.example/",
            "bad.example",
            "",
            &CertificateNotes {
                reasons: &reasons,
                offers_certificate: true,
            },
        );
        assert!(!offline.contains("show-certificate"));
        assert!(!offline.contains("expired"));
    }

    #[test]
    fn unsupported_files_offer_their_default_app() {
        let html = render(
            FailureKind::UnsupportedFile,
            "file:///Users/a/film.mkv",
            "film.mkv",
            "",
        );
        assert!(html.contains("wong://action/open-in-default-app"));
        assert!(html.contains("film.mkv"));
    }

    #[test]
    fn refused_plain_http_is_explained_with_open_anyway_and_no_retry() {
        assert_eq!(
            classify(URL_ERROR_DOMAIN, -1022),
            FailureHandling::ShowPage(FailureKind::NoSecureConnectionOffered)
        );
        let html = render(
            FailureKind::NoSecureConnectionOffered,
            "http://old.example/",
            "old.example",
            "",
        );
        assert!(html.contains("old.example"));
        // The only link is the action the window answers; nothing on the
        // page leads to the http address itself.
        assert!(html.contains(r#"<a class="retry" href="wong://action/open-anyway">"#));
        assert!(!html.contains(r#"href="http://old.example/""#));
        assert!(html.contains(text(Text::ErrorOpenAnyway)));
        assert!(html.contains("default-src 'none'"));
    }

    #[test]
    fn a_page_that_stopped_working_is_explained_with_a_reload_button() {
        use crate::localization::{Language, text_in};
        let html = render(
            FailureKind::PageStopped,
            "https://heavy.example/app",
            "heavy.example",
            "",
        );
        assert!(html.contains(text(Text::ErrorStoppedTitle)));
        assert!(html.contains("heavy.example"));
        assert!(html.contains(r#"<a class="retry" href="https://heavy.example/app">"#));
        assert!(html.contains(text(Text::ErrorReload)));
        // Nothing in the page loads the address by itself.
        assert!(html.contains("default-src 'none'"));
        assert!(!html.contains("http-equiv=\"refresh\"") && !html.contains("<script"));
        // Both languages have the words.
        assert_eq!(
            text_in(Language::English, Text::ErrorStoppedTitle),
            "This page stopped working"
        );
        assert_eq!(
            text_in(Language::Turkish, Text::ErrorStoppedTitle),
            "Bu sayfa çalışmayı durdurdu"
        );
        assert!(text_in(Language::Turkish, Text::ErrorStoppedDetail).contains("{site}"));
        assert!(text_in(Language::English, Text::ErrorStoppedDetail).contains("{site}"));
    }

    #[test]
    fn a_stopped_page_is_explained_once_and_never_reloaded_in_a_loop() {
        assert_eq!(
            after_process_ended(true, false),
            ProcessEndHandling::ShowPage
        );
        // The explanation's own process ended too: no further attempt.
        assert_eq!(
            after_process_ended(true, true),
            ProcessEndHandling::LeaveAsIs
        );
        // A tab without a page (asleep, or still empty).
        assert_eq!(
            after_process_ended(false, false),
            ProcessEndHandling::LeaveAsIs
        );
    }

    #[test]
    fn blocked_pages_offer_no_retry() {
        assert!(
            !render(
                FailureKind::BlockedByProtection,
                "https://ads.test/",
                "ads.test",
                ""
            )
            .contains(r#"class="retry""#)
        );
        assert!(
            render(FailureKind::Offline, "https://a.test/", "a.test", "")
                .contains(r#"class="retry""#)
        );
    }
}
