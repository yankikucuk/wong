//! Dialogs for workspaces (project decisions 37, 38 and 60 b): naming a
//! new one, editing one (name, container, colour and icon), and confirming
//! a delete. The icon is picked from a grid of every icon
//! (`icon_choices`), below the fields.
//!
//! They are app-modal dialogs (`design::dialog_window`): workspaces belong
//! to every window, not to the window that asked.

use objc2::rc::Retained;
use objc2_foundation::MainThreadMarker;

use crate::localization::{Text, text};
use crate::model::workspaces::{SYMBOLS, Workspace};
use crate::ui::design::dialog_window::{Dialog, DialogIcon};
use crate::ui::dialogs::icon_choices;
use crate::ui::dialogs::library_dialogs::form_with_widths;

/// What the user entered: a name and one of [`SYMBOLS`].
pub struct WorkspaceDetails {
    pub name: String,
    pub symbol: String,
    /// A container id, or empty for the shared cookies (decision 38).
    pub container: String,
    /// Window tint, one of `containers::COLORS` or empty (decision 39).
    pub color: String,
}

/// Asks for the name, container, colour and icon of a new workspace (`existing` is `None`) or
/// of `existing`. `None` when cancelled or left without a name.
pub fn ask_details(
    existing: Option<&Workspace>,
    mtm: MainThreadMarker,
) -> Option<WorkspaceDetails> {
    let (title, confirm) = match existing {
        Some(_) => (Text::WorkspaceEditTitle, Text::WorkspaceSave),
        None => (Text::WorkspaceNewTitle, Text::WorkspaceCreate),
    };
    let name = existing
        .map(|workspace| workspace.name.as_str())
        .unwrap_or("");
    let width = icon_choices::CONTROL_WIDTH;
    let name_surface = crate::ui::design::dialog::text_field(name, None, width, mtm);
    let name_field = name_surface.input;
    let symbol = existing
        .map(|workspace| workspace.symbol.as_str())
        .unwrap_or(SYMBOLS[0]);
    let grid = icon_choices::icon_grid(symbol, mtm);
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
    let accessory = form_with_widths(
        &[
            (Text::WorkspaceName, name_surface.surface),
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
            (Text::WorkspaceIcon, Retained::into_super(grid.clone())),
        ],
        icon_choices::LABEL_WIDTH,
        width,
        mtm,
    );
    let answer = Dialog::new(text(title))
        .icon(DialogIcon::Symbol("square.stack.3d.up"))
        .accessory(&accessory)
        .focus(&name_field)
        .confirm(text(confirm))
        .cancel()
        .run_modal(mtm);
    if !answer.is_confirmed() {
        return None;
    }
    let name = name_field.stringValue().to_string();
    if name.trim().is_empty() {
        return None;
    }
    Some(WorkspaceDetails {
        name,
        symbol: grid.selected_symbol(),
        container: crate::ui::dialogs::container_ui::picked_container(
            &container_popup,
            &containers,
        ),
        color: crate::ui::dialogs::container_ui::picked_color(&color_popup, true),
    })
}

/// Asks before deleting `workspace`, whose tabs close in every window.
pub fn confirm_delete(workspace: &Workspace, mtm: MainThreadMarker) -> bool {
    Dialog::new(&text(Text::WorkspaceDeleteTitle).replace("{name}", &workspace.name))
        .icon(DialogIcon::Danger("trash"))
        .message(text(Text::WorkspaceDeleteMessage))
        .destructive(text(Text::WorkspaceDelete))
        .cancel()
        .run_modal(mtm)
        .is_confirmed()
}
