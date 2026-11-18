//! The Containers pane: separate cookie jars, and the proxy of each
//! (decision 60a, ADR 0037).

use super::*;
use crate::model::containers::ProxyScope;
use crate::model::proxies::{self, ProxyDraft};
use crate::services::proxy_configuration;
use crate::ui::dialogs::proxy_dialog::{self, DialogMessage};

/// What a "Proxy…" chip's identifier says for the shared store; every
/// other chip carries a container id, which is a UUID.
pub(super) const SHARED_STORE_IDENTIFIER: &str = "shared";

impl SettingsWindowController {
    /// Containers (decision 38): a coloured dot, the name, the proxy if
    /// it has one (decision 60a), a "Proxy…" and a Delete button per
    /// container; then the shared store's row, "Add Container…" and the
    /// notes.
    pub(super) fn containers_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let containers = settings::containers();
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for container in &containers.list {
            let name = controls::label(&container.name, type_size::BODY, Weight::Regular, mtm);
            let dot = objc2_app_kit::NSImageView::imageViewWithImage(
                &crate::ui::dialogs::container_ui::dot(&container.color),
                mtm,
            );
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&dot);
            row.addArrangedSubview(&name);
            if let Some(proxy) = &container.proxy {
                row.addArrangedSubview(&proxy_summary(proxy, mtm));
            }
            row.addArrangedSubview(&self.proxy_chip(&container.id, &container.name, mtm));
            let (delete_chip, delete) =
                self.row_button(text(Text::WorkspaceDelete), sel!(deleteContainer:), mtm);
            delete.setIdentifier(Some(&NSString::from_str(&container.id)));
            name_row_button(&delete, Text::WorkspaceDelete, &container.name);
            row.addArrangedSubview(&delete_chip);
            rows.push(Retained::into_super(row));
        }
        rows.push(self.shared_store_row(containers.shared_proxy.as_ref(), mtm));
        let add = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsAddContainer)),
                Some(self),
                Some(sel!(addContainer:)),
                mtm,
            )
        };
        rows.push(into_view(add));
        rows.push(note(Text::SettingsContainersNote, mtm));
        rows.push(note(Text::SettingsProxiesNote, mtm));
        stacked(rows, mtm)
    }

    /// The row of the shared store, which workspaces without a container
    /// use: its name, its proxy if it has one, and "Proxy…".
    fn shared_store_row(
        &self,
        proxy: Option<&proxies::Proxy>,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let title = text(Text::SettingsSharedStore);
        let name = controls::label(title, type_size::BODY, Weight::Regular, mtm);
        name.setTextColor(Some(&colors::TEXT_SECONDARY.color()));
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        row.addArrangedSubview(&name);
        if let Some(proxy) = proxy {
            row.addArrangedSubview(&proxy_summary(proxy, mtm));
        }
        row.addArrangedSubview(&self.proxy_chip(SHARED_STORE_IDENTIFIER, title, mtm));
        Retained::into_super(row)
    }

    /// "Proxy…" for the store `identifier` names (a container id or
    /// [`SHARED_STORE_IDENTIFIER`]); VoiceOver reads it with `name`.
    fn proxy_chip(&self, identifier: &str, name: &str, mtm: MainThreadMarker) -> Retained<NSView> {
        let (chip, button) =
            self.row_button(text(Text::SettingsProxyButton), sel!(editProxy:), mtm);
        button.setIdentifier(Some(&NSString::from_str(identifier)));
        name_row_button(&button, Text::SettingsProxyButton, name);
        chip
    }

    /// The proxy dialog for the store `identifier` names, again and again
    /// until what was typed passes `proxies::validate` or the dialog is
    /// cancelled. Then the password goes to the Keychain, the rest to the
    /// settings, and every open store of that scope takes the new proxy.
    pub(super) fn edit_proxy(&self, identifier: &str) {
        let mtm = self.mtm();
        let scope = if identifier == SHARED_STORE_IDENTIFIER {
            ProxyScope::Shared
        } else {
            ProxyScope::Container(identifier.to_string())
        };
        let containers = settings::containers();
        let store_name = match &scope {
            ProxyScope::Shared => text(Text::SettingsSharedStore).to_string(),
            ProxyScope::Container(id) => match containers.get(id) {
                Some(container) => container.name.clone(),
                None => return,
            },
        };
        let saved = containers.proxy(&scope);
        let saved_password = if saved.is_some_and(|proxy| proxy.has_password) {
            proxy_configuration::saved_password(&scope)
        } else {
            String::new()
        };
        let mut typed = ProxyDraft::from_proxy(saved, &saved_password);
        let mut message = DialogMessage::Note;
        loop {
            let Some(answer) = proxy_dialog::ask(&store_name, &typed, message, mtm) else {
                return;
            };
            let valid = match proxies::validate(&answer) {
                Ok(valid) => valid,
                Err(problem) => {
                    message = DialogMessage::Problem(problem);
                    typed = answer;
                    continue;
                }
            };
            if !proxy_configuration::save_password(&scope, valid.password.as_deref()) {
                message = DialogMessage::KeychainFailed;
                typed = answer;
                continue;
            }
            let mut containers = settings::containers();
            let changed = containers.proxy(&scope) != valid.proxy.as_ref();
            containers.set_proxy(&scope, valid.proxy);
            settings::set_containers(&containers);
            crate::services::web_view_configuration::apply_proxy_settings(mtm);
            self.rebuild();
            if changed && crate::services::web_view_configuration::store_in_use(&scope) {
                offer_restart(&store_name, mtm);
            }
            return;
        }
    }
}

/// WebKit gives new connections of a store the new proxy at once, but
/// goes on reusing connections it already holds, measured with a page
/// loaded before the change (ADR 0037). Public API cannot close them, so
/// when the changed store is in use, wong says so and offers to restart.
fn offer_restart(store_name: &str, mtm: MainThreadMarker) {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(text(Text::ProxyRestartTitle)));
    alert.setInformativeText(&NSString::from_str(
        &text(Text::ProxyRestartMessage).replace("{name}", store_name),
    ));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::ProxyRestartNow)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::ProxyRestartLater)));
    if alert.runModal() == NSAlertFirstButtonReturn {
        crate::app::relaunch::relaunch(mtm);
    }
}

/// The short secondary label beside a store with a proxy, such as
/// `SOCKS5 127.0.0.1:4447`.
fn proxy_summary(proxy: &proxies::Proxy, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = controls::label(&proxy.summary(), type_size::CAPTION, Weight::Regular, mtm);
    label.setTextColor(Some(&colors::TEXT_SECONDARY.color()));
    into_view(label)
}
