//! The Containers pane: separate cookie jars, the proxy of each
//! (decision 60a, ADR 0037), and which of those proxies private windows
//! open with (decision 61a).

use super::form::note_row;
use super::*;
use crate::model::containers::ProxyScope;
use crate::model::proxies::{self, ProxyDraft};
use crate::services::proxy_configuration;
use crate::ui::dialogs::proxy_dialog::{self, DialogMessage};

/// What a "Proxy…" chip's identifier says for the shared store; every
/// other chip carries a container id, which is a UUID.
pub(super) const SHARED_STORE_IDENTIFIER: &str = "shared";

impl SettingsWindowController {
    /// The pane's sections: the cookie jars, then which proxy private
    /// windows open with.
    pub(super) fn containers_pane(&self, content: &mut PaneContent, mtm: MainThreadMarker) {
        content.section(text(Text::SettingsCookieJars));
        content.card(self.containers_rows(mtm));
        content.section(text(Text::SettingsPrivateWindowProxy));
        content.card(vec![self.private_window_proxy_row(mtm)]);
    }

    /// Containers (decision 38): one row per container with its mark
    /// (its icon in its colour, decision 60 b), its name, its proxy under
    /// the name if it has one (decision 60a), and "Edit…", "Proxy…" and
    /// "Delete" at the row's end; then the shared store's row, "Add
    /// Container…" and the notes.
    fn containers_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let containers = settings::containers();
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for container in &containers.list {
            let (edit_button, edit) =
                self.row_button(text(Text::SettingsEditContainer), sel!(editContainer:), mtm);
            edit.setIdentifier(Some(&NSString::from_str(&container.id)));
            name_row_button(&edit, Text::SettingsEditContainer, &container.name);
            let (delete_button, delete) =
                self.row_button(text(Text::WorkspaceDelete), sel!(deleteContainer:), mtm);
            delete.setIdentifier(Some(&NSString::from_str(&container.id)));
            name_row_button(&delete, Text::WorkspaceDelete, &container.name);
            let mark = crate::ui::dialogs::container_ui::mark(container);
            rows.push(store_row(
                Some(&mark),
                &container.name,
                container.proxy.as_ref(),
                vec![
                    edit_button,
                    self.proxy_button(&container.id, &container.name, mtm),
                    delete_button,
                ],
                mtm,
            ));
        }
        let shared = text(Text::SettingsSharedStore);
        rows.push(store_row(
            None,
            shared,
            containers.shared_proxy.as_ref(),
            vec![self.proxy_button(SHARED_STORE_IDENTIFIER, shared, mtm)],
            mtm,
        ));
        let (add, _) = self.row_button(text(Text::SettingsAddContainer), sel!(addContainer:), mtm);
        rows.push(grouped::content_row(&add, CONTENT_WIDTH, space::SMALL, mtm));
        rows.push(note_row(Text::SettingsContainersNote, mtm));
        rows.push(note_row(Text::SettingsProxiesNote, mtm));
        rows
    }

    /// "Proxy…" for the store `identifier` names (a container id or
    /// [`SHARED_STORE_IDENTIFIER`]); VoiceOver reads it with `name`.
    fn proxy_button(
        &self,
        identifier: &str,
        name: &str,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let (fill, button) =
            self.row_button(text(Text::SettingsProxyButton), sel!(editProxy:), mtm);
        button.setIdentifier(Some(&NSString::from_str(identifier)));
        name_row_button(&button, Text::SettingsProxyButton, name);
        fill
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

impl SettingsWindowController {
    /// "Open private windows with a proxy" (decision 61a): a pop-up of
    /// None and every proxy set in the list above it, each named by its
    /// container's mark and name (or the shared store's name) and a
    /// summary such as `SOCKS5 127.0.0.1:4447`. A choice whose proxy was
    /// removed has been cleared already (`settings::set_containers`), so
    /// None is shown then.
    pub(super) fn private_window_proxy_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let defined = settings::containers().defined_proxies();
        let source = settings::private_window_proxy_source();
        let selected = source
            .as_ref()
            .and_then(|source| defined.iter().position(|proxy| proxy.scope == *source))
            .map_or(0, |index| index + 1);
        let (popup_view, popup) = crate::ui::design::popup::borderless_popup(
            &[text(Text::SettingsPrivateWindowProxyNone)],
            0,
            sel!(privateWindowProxyChanged:),
            self,
            mtm,
        );
        if let Some(menu) = popup.menu() {
            for proxy in &defined {
                let item = objc2_app_kit::NSMenuItem::new(mtm);
                let owner = match &proxy.container {
                    Some(container) => {
                        item.setImage(Some(&crate::ui::dialogs::container_ui::mark(container)));
                        container.name.clone()
                    }
                    None => text(Text::SettingsSharedStore).to_string(),
                };
                item.setTitle(&NSString::from_str(&format!(
                    "{owner} — {}",
                    proxy.proxy.summary()
                )));
                menu.addItem(&item);
            }
        }
        popup.selectItemAtIndex(selected as isize);
        // No "source removed" warning: a choice whose source loses its
        // proxy is cleared when that happens (decision 63/2), so the
        // pop-up always shows what private windows use.
        self.popup_row(
            Text::SettingsPrivateWindowProxyTitle,
            Some(Text::SettingsPrivateWindowProxyNote),
            popup_view,
            mtm,
        )
    }

    /// The private-window proxy pop-up chose item `index` (0 is None,
    /// then `Containers::defined_proxies`). Open private windows follow
    /// at once; their connections made before may stay as they were.
    pub(super) fn choose_private_window_proxy(&self, index: isize) {
        let defined = settings::containers().defined_proxies();
        let source = usize::try_from(index)
            .ok()
            .and_then(|index| index.checked_sub(1))
            .and_then(|index| defined.get(index))
            .map(|proxy| proxy.scope.clone());
        settings::set_private_window_proxy_source(source.as_ref());
        crate::services::web_view_configuration::apply_proxy_settings(self.mtm());
        self.rebuild();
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
    crate::ui::design::dialog::add_dismiss_button(&alert, text(Text::ProxyRestartLater));
    if alert.runModal() == NSAlertFirstButtonReturn {
        crate::app::relaunch::relaunch(mtm);
    }
}

/// One store's row: `mark` (or the room for one, so names line up),
/// `name`, the proxy summary under it when there is a proxy (a long host
/// cut in the middle, whole in the tooltip), and `buttons` at the end.
fn store_row(
    mark: Option<&objc2_app_kit::NSImage>,
    name: &str,
    proxy: Option<&proxies::Proxy>,
    buttons: Vec<Retained<NSView>>,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let mark_view: Retained<NSView> = match mark {
        Some(image) => into_view(objc2_app_kit::NSImageView::imageViewWithImage(image, mtm)),
        None => NSView::new(mtm),
    };
    let side = crate::ui::dialogs::container_ui::MARK_SIZE;
    mark_view.setTranslatesAutoresizingMaskIntoConstraints(false);
    mark_view
        .widthAnchor()
        .constraintEqualToConstant(side)
        .setActive(true);
    mark_view
        .heightAnchor()
        .constraintEqualToConstant(side)
        .setActive(true);
    let mut row = Row::new(name).with_leading(mark_view);
    if let Some(proxy) = proxy {
        row = row.with_detail_view(proxy_summary(proxy, mtm));
    }
    for button in buttons {
        row = row.with_trailing(button);
    }
    let view = row.build(CONTENT_WIDTH, mtm);
    view.setToolTip(Some(&NSString::from_str(name)));
    view
}

/// The secondary line under a store with a proxy, such as
/// `SOCKS5 127.0.0.1:4447`.
fn proxy_summary(proxy: &proxies::Proxy, mtm: MainThreadMarker) -> Retained<NSView> {
    let summary = proxy.summary();
    let label = controls::label(&summary, type_size::BODY, Weight::Regular, mtm);
    label.setTextColor(Some(&palette::TEXT_SECONDARY.color()));
    // A long host name is cut in the middle, keeping the port in sight.
    label.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
    label.setToolTip(Some(&NSString::from_str(&summary)));
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    into_view(label)
}
