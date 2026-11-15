//! Dialogs for workspaces (project decisions 37 and 38): naming a new one,
//! editing one (name, icon and container), and confirming a delete.
//!
//! They are app-modal alerts: workspaces belong to every window, not to the
//! window that asked.

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSImage, NSMenuItem, NSPopUpButton,
};
use objc2_foundation::{MainThreadMarker, NSRect, NSString};

use crate::localization::{Text, text};
use crate::model::workspaces::{SYMBOLS, Workspace};
use crate::ui::dialogs::library_dialogs::form;

/// How wide the name field is (`library_dialogs::form` gives every
/// control of a form this width).
const NAME_FIELD_WIDTH: f64 = 260.0;

/// What the user entered: a name and one of [`SYMBOLS`].
pub struct WorkspaceDetails {
    pub name: String,
    pub symbol: String,
    /// A container id, or empty for the shared cookies (decision 38).
    pub container: String,
    /// Window tint, one of `containers::COLORS` or empty (decision 39).
    pub color: String,
}

/// Asks for the name and icon of a new workspace (`existing` is `None`) or
/// of `existing`. `None` when cancelled or left without a name.
pub fn ask_details(
    existing: Option<&Workspace>,
    mtm: MainThreadMarker,
) -> Option<WorkspaceDetails> {
    let (title, confirm) = match existing {
        Some(_) => (Text::WorkspaceEditTitle, Text::WorkspaceSave),
        None => (Text::WorkspaceNewTitle, Text::WorkspaceCreate),
    };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(text(title)));
    alert.addButtonWithTitle(&NSString::from_str(text(confirm)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));

    let name = existing
        .map(|workspace| workspace.name.as_str())
        .unwrap_or("");
    let name_surface = crate::ui::design::dialog::text_field(name, None, NAME_FIELD_WIDTH, mtm);
    let name_field = name_surface.input;
    let symbol = existing
        .map(|workspace| workspace.symbol.as_str())
        .unwrap_or(SYMBOLS[0]);
    let symbol_popup = symbol_picker(symbol, mtm);
    let containers = crate::services::settings::containers().list;
    let container = existing
        .map(|workspace| workspace.container.as_str())
        .unwrap_or("");
    let container_popup =
        crate::ui::dialogs::container_ui::container_picker(&containers, container, mtm);
    let color = existing
        .map(|workspace| workspace.color.as_str())
        .unwrap_or("");
    let color_popup = crate::ui::dialogs::container_ui::color_picker(color, true, mtm);
    let accessory = form(
        &[
            (Text::WorkspaceName, name_surface.surface),
            (
                Text::WorkspaceIcon,
                Retained::into_super(Retained::into_super(Retained::into_super(
                    symbol_popup.clone(),
                ))),
            ),
            (
                Text::WorkspaceContainer,
                Retained::into_super(Retained::into_super(Retained::into_super(
                    container_popup.clone(),
                ))),
            ),
            (
                Text::ContainerColor,
                Retained::into_super(Retained::into_super(Retained::into_super(
                    color_popup.clone(),
                ))),
            ),
        ],
        mtm,
    );
    alert.setAccessoryView(Some(&accessory));
    alert.window().setInitialFirstResponder(Some(&name_field));

    if alert.runModal() != NSAlertFirstButtonReturn {
        return None;
    }
    let name = name_field.stringValue().to_string();
    if name.trim().is_empty() {
        return None;
    }
    let index = usize::try_from(symbol_popup.indexOfSelectedItem()).unwrap_or(0);
    Some(WorkspaceDetails {
        name,
        symbol: SYMBOLS.get(index).unwrap_or(&SYMBOLS[0]).to_string(),
        container: crate::ui::dialogs::container_ui::picked_container(
            &container_popup,
            &containers,
        ),
        color: crate::ui::dialogs::container_ui::picked_color(&color_popup, true),
    })
}

/// Asks before deleting `workspace`, whose tabs close in every window.
pub fn confirm_delete(workspace: &Workspace, mtm: MainThreadMarker) -> bool {
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(
        &text(Text::WorkspaceDeleteTitle).replace("{name}", &workspace.name),
    ));
    alert.setInformativeText(&NSString::from_str(text(Text::WorkspaceDeleteMessage)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::WorkspaceDelete)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
    alert.runModal() == NSAlertFirstButtonReturn
}

/// A pop-up of the icons, showing each symbol, with `selected` chosen.
fn symbol_picker(selected: &str, mtm: MainThreadMarker) -> Retained<NSPopUpButton> {
    let popup =
        NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
    if let Some(menu) = popup.menu() {
        for symbol in SYMBOLS {
            let item = NSMenuItem::new(mtm);
            // Symbols have no localized names; the symbol is the label.
            item.setTitle(&NSString::from_str(" "));
            item.setImage(
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str(symbol),
                    Some(&NSString::from_str(symbol)),
                )
                .as_deref(),
            );
            menu.addItem(&item);
        }
    }
    let index = SYMBOLS
        .iter()
        .position(|symbol| *symbol == selected)
        .unwrap_or(0);
    popup.selectItemAtIndex(index as isize);
    popup
}
