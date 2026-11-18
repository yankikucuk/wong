//! The icon grid as the workspace and container dialogs show it
//! (decision 60 b, ADR 0038): every icon of `model::icons`, named in the
//! interface language, ten to a row, and the widths the dialogs line
//! their other controls up with.

use objc2::rc::Retained;
use objc2_foundation::MainThreadMarker;

use crate::localization::{Text, icon_name, text};
use crate::model::icons::SYMBOLS;
use crate::ui::design::icon_grid::{DEFAULT_COLUMNS, IconChoice, IconGrid, width_for};

/// How wide every control of a dialog with an icon grid is: the grid's
/// width, so the name field and the pop-ups end where the grid ends.
pub const CONTROL_WIDTH: f64 = width_for(DEFAULT_COLUMNS);

/// The narrowest the label column of those dialogs is; it grows when a
/// translation needs more (`library_dialogs::form_with_widths`).
pub const LABEL_WIDTH: f64 = 70.0;

/// A grid of every icon with `selected` chosen (the first icon when it is
/// not one of them).
pub fn icon_grid(selected: &str, mtm: MainThreadMarker) -> Retained<IconGrid> {
    let choices: Vec<IconChoice> = SYMBOLS
        .iter()
        .map(|symbol| IconChoice {
            symbol,
            label: icon_name(symbol),
        })
        .collect();
    let label = text(Text::WorkspaceIcon).trim_end_matches(':');
    IconGrid::new(&choices, selected, DEFAULT_COLUMNS, label, mtm)
}
