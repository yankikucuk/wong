//! The page a tab shows when a page cannot be opened or stopped working:
//! no internet, unknown site, timeout, failed secure connection, an
//! address on the blocking lists, plain http that wong refused, a local
//! file WebKit cannot show, or a page whose process ended. Before this, a
//! failed load simply left the previous page or a blank tab, with no
//! explanation.
//!
//! The page is plain HTML loaded with the failing address as base URL, so
//! the address field keeps showing what the user asked for. It runs no
//! scripts (its Content-Security-Policy allows none); "Try Again" is an
//! ordinary link to the address, and the other buttons are `wong://action/`
//! links the window answers only for a click in the tab's own error page
//! (`navigation::is_click_in_own_error_page`).

use crate::localization::{Text, text};

/// `NSURLErrorDomain` and `WebKitErrorDomain` as WebKit reports them.
const URL_ERROR_DOMAIN: &str = "NSURLErrorDomain";
const WEBKIT_ERROR_DOMAIN: &str = "WebKitErrorDomain";

/// Why a page failed, grouped by what the user can do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    /// The Mac is not connected to a network.
    Offline,
    /// The site's name could not be found.
    UnknownHost,
    /// The site did not answer in time.
    TimedOut,
    /// A secure connection could not be set up (a certificate problem,
    /// or no certificate at all); explained with the certificate's
    /// faults when there was one (decision 57).
    InsecureConnection,
    /// The address is plain http on a host wong does not open that way
    /// without being told to (decision 57, `model::https_only`). The page
    /// offers "Open Anyway". Also what macOS's own refusal (App Transport
    /// Security) is shown as, should it ever answer first.
    NoSecureConnectionOffered,
    /// The address is on the blocking lists; trying again cannot help.
    BlockedByProtection,
    /// A local file in a format WebKit cannot show or play (decision 48).
    UnsupportedFile,
    /// The page was shown, and then its web content process ended (it
    /// crashed, or the system stopped it for using too much memory).
    PageStopped,
    /// Anything else; the system's own description is shown.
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
    /// Explain the failure in the tab.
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

/// What the window knows beyond the failure itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct PageContext<'a> {
    /// Shown for a failed secure connection only.
    pub certificate: CertificateNotes<'a>,
    /// The keys of View > Reload Page as its menu item shows them ("⌘R"),
    /// shown as a keycap on the button that tries again: ⌘R on an error
    /// page loads the failed address again (`reload_tab`). Read from the
    /// menu, so a shortcut the user changed is the one shown; `None` when
    /// the command has no shortcut.
    pub reload_keys: Option<&'a str>,
}

/// A complete HTML document explaining `kind` for `address` (shown as
/// `host`). `detail` is the system's own description, shown for `Other`.
pub fn render(kind: FailureKind, address: &str, host: &str, detail: &str) -> String {
    render_with(kind, address, host, detail, &PageContext::default())
}

/// [`render`], with what the window knows: the server's certificate and
/// the reload shortcut. The certificate notes are shown for a failed
/// secure connection only. The page offers no way past that failure:
/// "Show Certificate" opens a panel that shows.
///
/// The page follows the shared page design (decision 65, ADR 0041): the
/// page's icon tile, a short title, one sentence, a card with the address
/// and what to check, then one primary button and the secondary actions.
pub fn render_with(
    kind: FailureKind,
    address: &str,
    host: &str,
    detail: &str,
    context: &PageContext,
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

    format!(
        r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>{style}</style>
</head>
<body class="wong-page message-page">
<main class="message">
<div class="icon-tile large" aria-hidden="true">{glyph}</div>
<h1 class="message-title">{title}</h1>
<p class="message-lead">{explanation}</p>
{details}
{actions}
</main>
</body>
</html>"#,
        title = escape_html(text(title)),
        style = crate::services::internal_pages::page_style_sheet(),
        glyph = glyph(kind),
        explanation = escape_html(&explanation),
        details = details_card(kind, address, detail, &context.certificate),
        actions = actions(kind, address, host, context),
    )
}

/// The card under the sentence: the address that failed, the system's own
/// message for an unexpected failure, a few things to check (decision 50)
/// and, for a failed secure connection, what is wrong with the
/// certificate. Empty when there is nothing to list.
fn details_card(
    kind: FailureKind,
    address: &str,
    detail: &str,
    certificate: &CertificateNotes,
) -> String {
    let mut rows = Vec::new();
    // A local file names itself in the sentence already.
    if kind != FailureKind::UnsupportedFile {
        rows.push(format!(
            r#"<div class="row"><span class="row-mono address">{}</span></div>"#,
            escape_html(address)
        ));
    }
    if kind == FailureKind::Other && !detail.is_empty() {
        rows.push(format!(
            r#"<div class="row"><span class="row-mono detail">{}</span></div>"#,
            escape_html(detail)
        ));
    }
    let tips: &[Text] = match kind {
        FailureKind::Offline => &[Text::ErrorTipConnection, Text::ErrorTipVpn],
        // The sentence already says to check the address.
        FailureKind::UnknownHost => &[Text::ErrorTipLater, Text::ErrorTipVpn],
        // The sentence already says to try again in a moment.
        FailureKind::TimedOut => &[Text::ErrorTipOtherSites, Text::ErrorTipVpn],
        FailureKind::BlockedByProtection => &[Text::ErrorBlockedTip],
        _ => &[],
    };
    let mut notes: Vec<&str> = tips.iter().map(|tip| text(*tip)).collect();
    if kind == FailureKind::InsecureConnection {
        notes.extend(certificate.reasons.iter().map(String::as_str));
    }
    rows.extend(notes.iter().map(|note| {
        format!(
            r#"<div class="row tip"><span class="dot"></span><span class="row-note">{}</span></div>"#,
            escape_html(note)
        )
    }));
    if rows.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="card">{}</div>"#, rows.concat())
    }
}

/// The buttons: one primary (try again, reload, open in the file's app)
/// and the secondary actions. Links rather than buttons, since the page
/// runs no script: the window answers the `wong://action/` links and the
/// retry link is the failed address itself.
fn actions(kind: FailureKind, address: &str, host: &str, context: &PageContext) -> String {
    let keycap = |keys: Option<&str>| {
        keys.map(|keys| format!(r#" <span class="keycap">{}</span>"#, escape_html(keys)))
            .unwrap_or_default()
    };
    let link = |class: &str, href: &str, label: Text, keys: Option<&str>| {
        format!(
            r#"<a class="{class}" href="{}">{}{}</a>"#,
            escape_html(href),
            escape_html(text(label)),
            keycap(keys)
        )
    };
    match kind {
        // Trying again would be refused the same way.
        FailureKind::BlockedByProtection => String::new(),
        // Trying again would be refused the same way too; the user can
        // let this one site through for the session. Open Anyway lowers
        // the page's protection, so it is a plain button, never the
        // primary one. The window answers the link, the page never loads
        // it.
        FailureKind::NoSecureConnectionOffered => format!(
            r#"<div class="actions">{}</div><p class="footnote">{}</p>"#,
            link(
                "button",
                crate::services::internal_pages::OPEN_ANYWAY_URL,
                Text::ErrorOpenAnyway,
                None
            ),
            escape_html(&text(Text::ErrorOpenAnywayNote).replace("{site}", host))
        ),
        // Trying again would fail the same way; the file's own app can.
        FailureKind::UnsupportedFile => format!(
            r#"<div class="actions">{}</div>"#,
            link(
                "button primary",
                crate::services::internal_pages::OPEN_IN_DEFAULT_APP_URL,
                Text::ErrorOpenInDefaultApp,
                None
            )
        ),
        _ => {
            // The page did open before it stopped: loading it again is a
            // reload, not another try.
            let label = if kind == FailureKind::PageStopped {
                Text::ErrorReload
            } else {
                Text::ErrorRetry
            };
            let retry = link("button primary", address, label, context.reload_keys);
            let show_certificate = if kind == FailureKind::InsecureConnection
                && context.certificate.offers_certificate
            {
                link(
                    "button",
                    crate::services::internal_pages::SHOW_CERTIFICATE_URL,
                    Text::ErrorShowCertificate,
                    None,
                )
            } else {
                String::new()
            };
            format!(r#"<div class="actions">{retry}{show_certificate}</div>"#)
        }
    }
}

/// The line drawing on the page's icon tile, one per kind of failure.
fn glyph(kind: FailureKind) -> String {
    let path = match kind {
        // A Wi-Fi fan, struck through.
        FailureKind::Offline => {
            "M2.5 9a14 14 0 0 1 19 0M5.5 12.5a9.5 9.5 0 0 1 13 0M9 16a4.5 4.5 0 0 1 6 0M12 19.5h.01M4 4l16 16"
        }
        // A magnifier: the site was looked for and not found.
        FailureKind::UnknownHost => "M10.5 4.5a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM15 15l5 5",
        // An hourglass.
        FailureKind::TimedOut => {
            "M7 3.5h10M7 20.5h10M8 3.5c0 5 8 4.5 8 8.5s-8 3.5-8 8.5M16 3.5c0 5-8 4.5-8 8.5s8 3.5 8 8.5"
        }
        // A closed lock with a cross: the identity was not verified.
        FailureKind::InsecureConnection => {
            "M6 11h12a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1zM8 11V8a4 4 0 0 1 8 0v3M10 14l4 4M14 14l-4 4"
        }
        // An open lock: no encryption on offer.
        FailureKind::NoSecureConnectionOffered => {
            "M6 11h12a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1zM8 11V8a4 4 0 0 1 7.6-1.7M12 15v2"
        }
        // A shield.
        FailureKind::BlockedByProtection => {
            "M12 3l7 3v5.5c0 4.3-2.9 7.8-7 9.5-4.1-1.7-7-5.2-7-9.5V6zM9 12h6"
        }
        // A document with a folded corner.
        FailureKind::UnsupportedFile => {
            "M7 3h7l5 5v12a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM14 3v5h5"
        }
        // A warning triangle.
        FailureKind::PageStopped => "M12 4l9 16H3zM12 10v4M12 17h.01",
        // An exclamation mark in a circle.
        FailureKind::Other => "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 1 0 0-17zM12 8v5M12 16h.01",
    };
    format!(r#"<svg class="glyph" viewBox="0 0 24 24"><path d="{path}"/></svg>"#)
}

/// `text` made safe inside HTML text and attribute values: the failed
/// address and the system's message come from outside wong.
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
            &PageContext {
                certificate: CertificateNotes {
                    reasons: &reasons,
                    offers_certificate: true,
                },
                reload_keys: None,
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
            &PageContext {
                certificate: CertificateNotes {
                    reasons: &reasons,
                    offers_certificate: true,
                },
                reload_keys: None,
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
        // Open Anyway lowers the protection, so it is never the primary
        // button.
        assert!(html.contains(r#"<a class="button" href="wong://action/open-anyway">"#));
        assert!(!html.contains("button primary"));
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
        assert!(html.contains(r#"<a class="button primary" href="https://heavy.example/app">"#));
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
            .contains(r#"class="button"#)
        );
        assert!(
            render(FailureKind::Offline, "https://a.test/", "a.test", "")
                .contains(r#"class="button primary""#)
        );
    }

    #[test]
    fn the_page_uses_the_shared_design_with_one_primary_button() {
        let reasons = ["The certificate expired.".to_string()];
        let html = render_with(
            FailureKind::InsecureConnection,
            "https://bad.example/",
            "bad.example",
            "",
            &PageContext {
                certificate: CertificateNotes {
                    reasons: &reasons,
                    offers_certificate: true,
                },
                reload_keys: Some("⌘R"),
            },
        );
        // The shared style sheet, inline: the page runs with the site's
        // origin and cannot load a wong:// file.
        assert!(html.contains(crate::services::internal_pages::page_style_sheet()));
        assert!(html.contains(r#"<body class="wong-page message-page">"#));
        assert_eq!(html.matches("button primary").count(), 1);
        assert!(html.contains(r#"<a class="button" href="wong://action/show-certificate">"#));
        // The live reload shortcut, as a keycap on the retry button.
        assert!(html.contains(r#"<span class="keycap">⌘R</span></a>"#));
        // Without a shortcut there is no keycap.
        let plain = render(FailureKind::Offline, "https://a.test/", "a.test", "");
        assert!(!plain.contains(r#"class="keycap""#));
    }

    /// Decision 67(b): a secure connection that failed before any
    /// certificate arrived (a network filter answering in the site's
    /// place) still says why, and offers no certificate it does not have.
    #[test]
    fn a_failure_without_a_certificate_gives_its_reason_and_offers_nothing_to_show() {
        let reasons = [text(Text::CertificateMissingNotSecureAnswer).to_string()];
        let html = render_with(
            FailureKind::InsecureConnection,
            "https://expired.badssl.com/",
            "expired.badssl.com",
            "",
            &PageContext {
                certificate: CertificateNotes {
                    reasons: &reasons,
                    offers_certificate: false,
                },
                reload_keys: None,
            },
        );
        assert!(html.contains(&escape_html(&reasons[0])));
        assert!(!html.contains("show-certificate"));
        assert_eq!(html.matches("button primary").count(), 1);
    }

    /// Error pages say what happened in one sentence (decision 65): no
    /// explanation has a second one.
    #[test]
    fn every_explanation_is_one_sentence() {
        use crate::localization::{Language, text_in};
        let explanations = [
            Text::ErrorOfflineDetail,
            Text::ErrorHostDetail,
            Text::ErrorTimeoutDetail,
            Text::ErrorSecureDetail,
            Text::ErrorHttpOnlyDetail,
            Text::ErrorBlockedDetail,
            Text::ErrorGenericDetail,
            Text::ErrorFileDetail,
            Text::ErrorStoppedDetail,
        ];
        for language in Language::ALL {
            for explanation in explanations {
                let sentence = text_in(language, explanation);
                let full_stops = sentence.trim_end_matches('.').matches(". ").count();
                assert_eq!(full_stops, 0, "{language:?}: {sentence}");
            }
            assert!(!text_in(language, Text::ErrorBlockedTip).is_empty());
        }
    }
}
