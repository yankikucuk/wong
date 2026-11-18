//! The certificate panel (project decision 57, ADR 0036 "Certificate
//! details"): the certificates a server presented, in a panel of the
//! shared kind (`design::panel`).
//!
//! It opens from the site information panel for any https page, and from
//! the "Can't connect securely" page for a connection that failed. For a
//! failure it first says, in plain words, what is wrong. Then it lists
//! the chain, the site's own certificate first; the chosen certificate's
//! name, organisation, issuer, validity and SHA-256 fingerprint are shown
//! under it.
//!
//! The panel only shows. Whether a connection is trusted was decided by
//! macOS and WebKit, and nothing here (or anywhere in wong) accepts a
//! certificate they refused.
//!
//! What the certificates say is read by `model::certificate_info`; the
//! bytes come from `services::certificates`.

use std::time::{SystemTime, UNIX_EPOCH};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::NSView;
use objc2_foundation::{MainThreadMarker, NSError};
use objc2_web_kit::WKWebView;

use super::floating_panel::PanelKind;
use super::{BrowserWindowController, page_key};
use crate::localization::{Text, text};
use crate::model::certificate_info::{self, MissingCertificate, Problem};
use crate::services::certificates::{self, ShownCertificate};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::panel::{self, Panel, RowContent};
use crate::ui::design::{palette, symbol_size};

/// `NSURLErrorServerCertificateUntrusted` and
/// `NSURLErrorServerCertificateHasUnknownRoot`: the system's word that it
/// does not trust the chain.
const UNTRUSTED_ERROR_CODES: [isize; 2] = [-1202, -1203];

/// What the certificate panel shows: one connection's chain.
#[derive(Clone, Debug)]
pub struct ShownConnection {
    /// The host the connection was made to.
    pub host: String,
    /// The certificates, the site's own first.
    pub chain: Vec<ShownCertificate>,
    /// What is wrong, for a connection that failed; empty for a page
    /// that loaded.
    pub problems: Vec<Problem>,
    /// Which certificate of the chain is shown in full.
    pub selected: usize,
}

impl ShownConnection {
    /// The connection whose secure set-up failed with `error`, or `None`
    /// when the error carries no certificate to show.
    pub(super) fn failed(host: &str, error: &NSError) -> Option<ShownConnection> {
        let chain = certificates::chain_in_error(error);
        if chain.is_empty() {
            return None;
        }
        let fields: Vec<_> = chain
            .iter()
            .map(|certificate| certificate.fields.clone())
            .collect();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| {
                i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
            });
        let untrusted = UNTRUSTED_ERROR_CODES.contains(&error.code());
        Some(ShownConnection {
            host: host.to_string(),
            problems: certificate_info::problems(&fields, host, now, untrusted),
            chain,
            selected: 0,
        })
    }

    /// What the "Can't connect securely" page says when the secure
    /// connection behind `error` failed before any certificate arrived,
    /// so there is no chain to read reasons from or to show (decision
    /// 67(b)). A network filter that answers port 443 itself is the
    /// common case: the page then names it rather than saying nothing.
    pub(super) fn reason_without_certificate(error: &NSError) -> String {
        let reason = certificate_info::missing_certificate(certificates::tls_status(error));
        text(missing_certificate_text(reason)).to_string()
    }

    /// The connection of the page `web_view` shows, when it came over
    /// https.
    fn of_shown_page(web_view: &WKWebView) -> Option<ShownConnection> {
        let host = unsafe { web_view.URL() }?.host()?.to_string();
        let trust = unsafe { web_view.serverTrust() }?;
        let chain = certificates::chain_of(&trust);
        (!chain.is_empty()).then_some(ShownConnection {
            host,
            chain,
            problems: Vec::new(),
            selected: 0,
        })
    }

    /// What is wrong, one sentence per problem, for the panel and the
    /// "Can't connect securely" page.
    pub(super) fn problem_sentences(&self) -> Vec<String> {
        let site = self.chain.first().map(|certificate| &certificate.fields);
        self.problems
            .iter()
            .map(|problem| {
                let date = |moment: Option<i64>| {
                    moment.map_or_else(
                        || text(Text::CertificateNotStated).to_string(),
                        certificate_info::date_text,
                    )
                };
                match problem {
                    Problem::Expired => text(Text::CertificateProblemExpired)
                        .replace("{date}", &date(site.and_then(|site| site.not_after))),
                    Problem::NotYetValid => text(Text::CertificateProblemNotYetValid)
                        .replace("{date}", &date(site.and_then(|site| site.not_before))),
                    Problem::WrongHost => {
                        text(Text::CertificateProblemWrongHost).replace("{site}", &self.host)
                    }
                    Problem::SelfSigned => text(Text::CertificateProblemSelfSigned).to_string(),
                    Problem::UntrustedIssuer => {
                        text(Text::CertificateProblemUntrustedIssuer).to_string()
                    }
                    Problem::Unverified => text(Text::CertificateProblemUnverified).to_string(),
                }
            })
            .collect()
    }
}

impl BrowserWindowController {
    /// The connection the certificate panel would show for `web_view`:
    /// the failed one while the tab shows its explanation, else the
    /// shown page's.
    pub(super) fn connection_to_show(&self, web_view: &WKWebView) -> Option<ShownConnection> {
        let tab = page_key(web_view);
        if self.ivars().error_pages.borrow().is_active(tab) {
            return self.ivars().failed_connections.borrow().get(&tab).cloned();
        }
        ShownConnection::of_shown_page(web_view)
    }

    /// Opens the certificate panel for the shown tab ("Show
    /// Certificate…" in the site panel and on the error page), in the
    /// place of any other panel.
    pub(super) fn show_certificate_panel(&self) {
        let Some(connection) = self
            .selected_web_view()
            .and_then(|web_view| self.connection_to_show(&web_view))
        else {
            return;
        };
        let panel = Panel::new(self.mtm());
        fill_certificate_panel(&panel, &connection, self, self.mtm());
        self.present_panel(PanelKind::Certificate, panel);
        *self.ivars().shown_connection.borrow_mut() = Some(connection);
    }

    /// A row of the panel's chain was clicked: shows that certificate.
    pub(super) fn select_certificate(&self, position: usize) {
        let connection = {
            let mut shown = self.ivars().shown_connection.borrow_mut();
            let Some(connection) = shown.as_mut() else {
                return;
            };
            if position >= connection.chain.len() {
                return;
            }
            connection.selected = position;
            connection.clone()
        };
        self.refill_panel(PanelKind::Certificate, |panel| {
            fill_certificate_panel(panel, &connection, self, self.mtm());
        });
    }
}

/// The sentence for a secure connection that failed without a
/// certificate.
fn missing_certificate_text(reason: MissingCertificate) -> Text {
    match reason {
        MissingCertificate::NotASecureAnswer => Text::CertificateMissingNotSecureAnswer,
        MissingCertificate::EndedEarly => Text::CertificateMissingEndedEarly,
    }
}

/// Puts the blocks for `connection` into `panel`.
fn fill_certificate_panel(
    panel: &Panel,
    connection: &ShownConnection,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let failed = !connection.problems.is_empty();
    let (symbol, state) = if failed {
        ("exclamationmark.triangle", Text::ErrorSecureTitle)
    } else {
        ("lock", Text::SiteSecure)
    };
    let icon = controls::tinted_symbol_image(
        symbol,
        symbol_size::EXTRA_LARGE,
        Weight::Regular,
        &palette::TEXT_SECONDARY.color(),
    );
    panel.add(&panel::header(
        Some(&icon),
        &connection.host,
        Some(text(state)),
        None,
        mtm,
    ));
    if failed {
        let sentences: Vec<Retained<NSView>> = connection
            .problem_sentences()
            .iter()
            .map(|sentence| panel::text_row(sentence, false, mtm))
            .collect();
        panel.add(&panel::group(&sentences, mtm));
    }

    panel.add(&panel::caption(text(Text::CertificateChain), mtm));
    let chain: Vec<Retained<NSView>> = connection
        .chain
        .iter()
        .enumerate()
        .map(|(position, certificate)| {
            let chosen = position == connection.selected;
            let mark = chosen.then(|| panel::check_mark(mtm));
            let (row, button) = panel::action_row(
                &RowContent {
                    title: certificate
                        .fields
                        .display_name()
                        .unwrap_or(text(Text::CertificateUnnamed)),
                    trailing: mark.as_deref(),
                    ..RowContent::default()
                },
                sel!(selectCertificate:),
                target,
                mtm,
            );
            button.setTag(position as isize);
            row
        })
        .collect();
    panel.add(&panel::group(&chain, mtm));

    let Some(certificate) = connection.chain.get(connection.selected) else {
        return;
    };
    let fields = &certificate.fields;
    let not_stated = text(Text::CertificateNotStated);
    let date = |moment: Option<i64>| {
        moment.map_or_else(|| not_stated.to_string(), certificate_info::date_text)
    };
    let mut details = vec![panel::value_row(
        text(Text::CertificateName),
        fields.common_name.as_deref().unwrap_or(not_stated),
        mtm,
    )];
    if let Some(organization) = &fields.organization {
        details.push(panel::value_row(
            text(Text::CertificateOrganization),
            organization,
            mtm,
        ));
    }
    details.extend([
        panel::value_row(
            text(Text::CertificateIssuer),
            fields.issuer_name().unwrap_or(not_stated),
            mtm,
        ),
        panel::value_row(
            text(Text::CertificateValidFrom),
            &date(fields.not_before),
            mtm,
        ),
        panel::value_row(
            text(Text::CertificateValidUntil),
            &date(fields.not_after),
            mtm,
        ),
    ]);
    panel.add(&panel::group(&details, mtm));

    panel.add(&panel::caption(text(Text::CertificateFingerprint), mtm));
    panel.add(&panel::group(
        &[panel::text_row(&certificate.fingerprint, true, mtm)],
        mtm,
    ));
    panel.add(&panel::hint(text(Text::CertificateHint), mtm));
}
