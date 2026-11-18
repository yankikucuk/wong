//! The Containers pane: separate cookie jars, the proxy of each
//! (decision 60a, ADR 0037), and which of those proxies private windows
//! open with (decision 61a).

use super::*;
use crate::model::containers::ProxyScope;
use crate::model::proxies::{self, ProxyDraft};
use crate::services::proxy_configuration;
use crate::ui::dialogs::proxy_dialog::{self, DialogMessage};

/// What a "Proxy…" chip's identifier says for the shared store; every
/// other chip carries a container id, which is a UUID.
pub(super) const SHARED_STORE_IDENTIFIER: &str = "shared";

/// How wide a container row is: as wide as the notes under the list, so
/// the chips of every row end on one line with the notes' right edge.
const ROW_WIDTH: f64 = CONTROL_WIDTH + 60.0;

impl SettingsWindowController {
    /// Containers (decision 38): one row per container with its mark
    /// (its icon in its colour, decision 60 b), its name, its proxy if it
    /// has one (decision 60a), and "Edit…", "Proxy…" and "Delete" chips
    /// at the row's end; then the shared store's row, "Add Container…"
    /// and the notes. Names start on one line and chips end on one line,
    /// whatever the names' lengths.
    pub(super) fn containers_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let containers = settings::containers();
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for container in &containers.list {
            let name = controls::label(&container.name, type_size::BODY, Weight::Regular, mtm);
            let (edit_chip, edit) =
                self.row_button(text(Text::SettingsEditContainer), sel!(editContainer:), mtm);
            edit.setIdentifier(Some(&NSString::from_str(&container.id)));
            name_row_button(&edit, Text::SettingsEditContainer, &container.name);
            let (delete_chip, delete) =
                self.row_button(text(Text::WorkspaceDelete), sel!(deleteContainer:), mtm);
            delete.setIdentifier(Some(&NSString::from_str(&container.id)));
            name_row_button(&delete, Text::WorkspaceDelete, &container.name);
            let mark = crate::ui::dialogs::container_ui::mark(container);
            rows.push(store_row(
                Some(&mark),
                name,
                container.proxy.as_ref(),
                vec![
                    edit_chip,
                    self.proxy_chip(&container.id, &container.name, mtm),
                    delete_chip,
                ],
                mtm,
            ));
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
    /// use: its name in the secondary colour where a container's name
    /// is, its proxy if it has one, and "Proxy…".
    fn shared_store_row(
        &self,
        proxy: Option<&proxies::Proxy>,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let title = text(Text::SettingsSharedStore);
        let name = controls::label(title, type_size::BODY, Weight::Regular, mtm);
        name.setTextColor(Some(&colors::TEXT_SECONDARY.color()));
        store_row(
            None,
            name,
            proxy,
            vec![self.proxy_chip(SHARED_STORE_IDENTIFIER, title, mtm)],
            mtm,
        )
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

impl SettingsWindowController {
    /// "Open private windows with a proxy" (decision 61a): a pop-up of
    /// None and every proxy set in the list above it, each named by its
    /// container's mark and name (or the shared store's name) and a
    /// summary such as `SOCKS5 127.0.0.1:4447`. When the chosen proxy was
    /// removed since, None is shown and a note says private windows now
    /// open without one.
    pub(super) fn private_window_proxy_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let defined = settings::containers().defined_proxies();
        let source = settings::private_window_proxy_source();
        let selected = source
            .as_ref()
            .and_then(|source| defined.iter().position(|proxy| proxy.scope == *source))
            .map_or(0, |index| index + 1);
        // As wide as the store rows above it: an item names a store and
        // its proxy.
        let popup = self.popup_of_width(
            &[text(Text::SettingsPrivateWindowProxyNone)],
            0,
            sel!(privateWindowProxyChanged:),
            ROW_WIDTH,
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
        let mut rows = vec![into_view(popup)];
        if source.is_some() && selected == 0 {
            let lost = NSTextField::wrappingLabelWithString(
                &NSString::from_str(text(Text::SettingsPrivateWindowProxyLost)),
                mtm,
            );
            lost.setFont(Some(&controls::font(type_size::CAPTION, Weight::Medium)));
            lost.setTextColor(Some(&NSColor::systemOrangeColor()));
            lost.setPreferredMaxLayoutWidth(ROW_WIDTH);
            rows.push(into_view(lost));
        }
        rows.push(note(Text::SettingsPrivateWindowProxyNote, mtm));
        stacked(rows, mtm)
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

/// One store's row, [`ROW_WIDTH`] wide: `mark` (or the room for one, so
/// names line up), `name` and `chips` at the end, and the proxy summary
/// on a line under the name when there is a proxy. A long name is cut with an ellipsis
/// rather than pushing the chips out.
fn store_row(
    mark: Option<&objc2_app_kit::NSImage>,
    name: Retained<NSTextField>,
    proxy: Option<&proxies::Proxy>,
    chips: Vec<Retained<NSView>>,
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

    name.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
    // A cut name is shown whole under the pointer.
    name.setToolTip(Some(&name.stringValue()));
    name.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    // The name, in a stack of its own, takes whatever room the chips
    // leave; a label given a low hugging priority alone did not stretch.
    let words = NSStackView::new(mtm);
    words.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    words.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    words.addArrangedSubview(&name);
    words.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );

    let actions = NSStackView::new(mtm);
    actions.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    actions.setSpacing(space::TIGHT);
    for chip in &chips {
        actions.addArrangedSubview(chip);
    }
    actions.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );

    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    // Fill, not the default gravity areas, so the words stretch and the
    // chips end at the row's edge.
    row.setDistribution(objc2_app_kit::NSStackViewDistribution::Fill);
    row.setSpacing(space::SMALL);
    row.addArrangedSubview(&mark_view);
    row.addArrangedSubview(&words);
    row.addArrangedSubview(&actions);
    row.widthAnchor()
        .constraintEqualToConstant(ROW_WIDTH)
        .setActive(true);
    let Some(proxy) = proxy else {
        return Retained::into_super(row);
    };
    // The proxy gets a line of its own under the name, the whole row
    // wide but for the mark's room: beside the name it was cut where the
    // chips are wide (Turkish "Düzenle…").
    let summary_line = NSStackView::new(mtm);
    summary_line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    summary_line.setEdgeInsets(objc2_foundation::NSEdgeInsets {
        top: 0.0,
        left: side + space::SMALL,
        bottom: 0.0,
        right: 0.0,
    });
    summary_line.addArrangedSubview(&proxy_summary(proxy, mtm));
    summary_line
        .widthAnchor()
        .constraintLessThanOrEqualToConstant(ROW_WIDTH)
        .setActive(true);
    let lines = NSStackView::new(mtm);
    lines.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    lines.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    lines.setSpacing(space::HAIRLINE);
    lines.addArrangedSubview(&row);
    lines.addArrangedSubview(&summary_line);
    Retained::into_super(lines)
}

/// The short secondary line under a store with a proxy, such as
/// `SOCKS5 127.0.0.1:4447`.
fn proxy_summary(proxy: &proxies::Proxy, mtm: MainThreadMarker) -> Retained<NSView> {
    let summary = proxy.summary();
    let label = controls::label(&summary, type_size::CAPTION, Weight::Regular, mtm);
    label.setTextColor(Some(&colors::TEXT_SECONDARY.color()));
    // A long host name is cut in the middle, keeping the port in sight.
    label.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
    label.setToolTip(Some(&NSString::from_str(&summary)));
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    into_view(label)
}
