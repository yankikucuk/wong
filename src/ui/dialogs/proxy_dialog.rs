//! The dialog that sets a store's proxy (project decision 60a, ADR 0037
//! "Settings"): type, server, port, user name, password and excluded
//! domains. Settings > Containers opens it for a container or for the
//! shared store; the rules a proxy must pass are in `model::proxies`.
//!
//! Like the other dialogs, it is wong's own dialog window
//! (`design::dialog_window`) with wong's own fields in it
//! (`design::dialog`). While the type is "None", the other fields are
//! dimmed: they are not read.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSPopUpButton, NSTextField, NSView};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSString};

use crate::localization::{Text, text};
use crate::model::proxies::{ProxyDraft, ProxyKind, ProxyProblem};
use crate::ui::design::dialog_window::{Dialog, DialogIcon};
use crate::ui::design::{dialog, popup};
use crate::ui::dialogs::library_dialogs::{DIALOG_CONTROL_WIDTH as FIELD_WIDTH, form_with_widths};

/// Room for the longest label, Turkish "Kullanıcı adı:".
const LABEL_WIDTH: f64 = 100.0;

/// What the dialog should say above its fields.
pub enum DialogMessage {
    /// The first time: how the dialog works.
    Note,
    /// The last attempt was refused for this reason.
    Problem(ProxyProblem),
    /// The Keychain refused the password.
    KeychainFailed,
}

/// Holds the fields the type pop-up dims while "None" is chosen.
pub struct KindWatcherIvars {
    fields: Vec<Retained<NSTextField>>,
}

define_class!(
    /// Target of the type pop-up: dims the other fields while "None" is
    /// chosen, so it is plain that they do not count.
    // SAFETY: NSObject has no subclassing requirements; the ivars hold
    // retained fields and there is no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongProxyKindWatcher"]
    #[ivars = KindWatcherIvars]
    struct KindWatcher;

    unsafe impl NSObjectProtocol for KindWatcher {}

    impl KindWatcher {
        #[unsafe(method(kindChanged:))]
        fn kind_changed(&self, popup: &NSPopUpButton) {
            self.dim_unless(picked_kind(popup).is_some());
        }
    }
);

impl KindWatcher {
    /// A watcher that dims `fields`.
    fn new(fields: Vec<Retained<NSTextField>>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(KindWatcherIvars { fields });
        unsafe { msg_send![super(this), init] }
    }

    /// Enables the fields when `enabled`, dims them otherwise.
    fn dim_unless(&self, enabled: bool) {
        for field in &self.ivars().fields {
            field.setEnabled(enabled);
        }
    }
}

/// Asks for the proxy of the store called `store_name`, starting from
/// `typed` (the saved setting, or what was typed before when the dialog
/// comes back after a refused attempt). `None` when cancelled.
pub fn ask(
    store_name: &str,
    typed: &ProxyDraft,
    message: DialogMessage,
    mtm: MainThreadMarker,
) -> Option<ProxyDraft> {
    let kind = kind_picker(typed.kind, mtm);
    let host = dialog::text_field(
        &typed.host,
        Some(text(Text::ProxyServerExample)),
        FIELD_WIDTH,
        mtm,
    );
    let port = dialog::text_field(
        &typed.port,
        Some(text(Text::ProxyPortExample)),
        FIELD_WIDTH,
        mtm,
    );
    let username = dialog::text_field(
        &typed.username,
        Some(text(Text::ProxyOptional)),
        FIELD_WIDTH,
        mtm,
    );
    let password = dialog::secure_field(Some(text(Text::ProxyOptional)), FIELD_WIDTH, mtm);
    password
        .input
        .setStringValue(&NSString::from_str(&typed.password));
    let excluded = dialog::text_field(
        &typed.excluded_domains,
        Some(text(Text::ProxyExcludedExample)),
        FIELD_WIDTH,
        mtm,
    );

    let (overlay_row, overlay_switch) = dialog::switch_row(
        text(Text::ProxyOnlyOverlay),
        typed.only_overlay_networks,
        mtm,
    );

    let watcher = KindWatcher::new(
        vec![
            host.input.clone(),
            port.input.clone(),
            username.input.clone(),
            Retained::into_super(password.input.clone()),
            excluded.input.clone(),
        ],
        mtm,
    );
    watcher.dim_unless(typed.kind.is_some());
    unsafe {
        kind.setTarget(Some(&watcher));
        kind.setAction(Some(sel!(kindChanged:)));
    }

    let kind_view = dialog::popup(&kind, FIELD_WIDTH, mtm);
    let accessory = form_with_widths(
        &[
            (Text::ProxyType, kind_view),
            (Text::ProxyServer, host.surface),
            (Text::ProxyPort, port.surface),
            (Text::ProxyUsername, username.surface),
            (Text::ProxyPassword, password.surface),
            (Text::ProxyExcluded, excluded.surface),
            (Text::ProxyOnlyOverlayLabel, overlay_row),
        ],
        LABEL_WIDTH,
        FIELD_WIDTH,
        mtm,
    );
    let first: &NSView = if typed.kind.is_some() {
        &host.input
    } else {
        &kind
    };
    let confirmed = Dialog::new(&text(Text::ProxyDialogTitle).replace("{name}", store_name))
        .icon(DialogIcon::Symbol("network"))
        .message(&message_text(&message))
        .accessory(&accessory)
        .focus(first)
        .confirm(text(Text::DialogSave))
        .cancel()
        .run_modal(mtm)
        .is_confirmed();
    // The pop-up holds its target weakly; keep the watcher until here.
    drop(watcher);
    if !confirmed {
        return None;
    }
    Some(ProxyDraft {
        kind: picked_kind(&kind),
        host: host.input.stringValue().to_string(),
        port: port.input.stringValue().to_string(),
        username: username.input.stringValue().to_string(),
        password: password.input.stringValue().to_string(),
        excluded_domains: excluded.input.stringValue().to_string(),
        only_overlay_networks: overlay_switch.state() == objc2_app_kit::NSControlStateValueOn,
    })
}

/// A pop-up of "None" and the [`ProxyKind`]s, `selected` chosen.
fn kind_picker(selected: Option<ProxyKind>, mtm: MainThreadMarker) -> Retained<NSPopUpButton> {
    let popup = popup::fitting_popup(mtm);
    popup.addItemWithTitle(&NSString::from_str(text(Text::ProxyTypeNone)));
    for kind in ProxyKind::ALL {
        popup.addItemWithTitle(&NSString::from_str(text(kind_label(kind))));
    }
    let index = selected
        .and_then(|selected| ProxyKind::ALL.iter().position(|kind| *kind == selected))
        .map_or(0, |index| index + 1);
    popup.selectItemAtIndex(index as isize);
    popup
}

/// The kind a [`kind_picker`] shows; `None` for "None".
fn picked_kind(popup: &NSPopUpButton) -> Option<ProxyKind> {
    usize::try_from(popup.indexOfSelectedItem())
        .ok()
        .and_then(|index| index.checked_sub(1))
        .and_then(|index| ProxyKind::ALL.get(index).copied())
}

/// The name of `kind` in the type pop-up.
fn kind_label(kind: ProxyKind) -> Text {
    match kind {
        ProxyKind::HttpConnect => Text::ProxyTypeHttpConnect,
        ProxyKind::Socks5 => Text::ProxyTypeSocks5,
    }
}

/// The words above the fields.
fn message_text(message: &DialogMessage) -> String {
    match message {
        DialogMessage::Note => text(Text::ProxyDialogNote).to_string(),
        DialogMessage::KeychainFailed => text(Text::ProxyProblemKeychain).to_string(),
        DialogMessage::Problem(problem) => match problem {
            ProxyProblem::HostMissing => text(Text::ProxyProblemHostMissing).to_string(),
            ProxyProblem::HostMalformed => text(Text::ProxyProblemHostMalformed).to_string(),
            ProxyProblem::PortMalformed => text(Text::ProxyProblemPort).to_string(),
            ProxyProblem::UsernameMalformed => text(Text::ProxyProblemUsername).to_string(),
            ProxyProblem::PasswordMalformed => text(Text::ProxyProblemPassword).to_string(),
            ProxyProblem::PasswordWithoutUsername => {
                text(Text::ProxyProblemPasswordWithoutUsername).to_string()
            }
            ProxyProblem::ExcludedDomainMalformed(domain) => {
                text(Text::ProxyProblemExcludedDomain).replace("{domain}", domain)
            }
        },
    }
}
