//! The dialog that adds a search engine (project decision 57, ADR 0036
//! "Custom search engines"): name and address. Settings > General opens
//! it; the rules an engine must pass are in `model::search_engine`.
//! Engines had a keyword here once; search shortcuts replaced it
//! (decision 60d, `search_shortcut_dialog`).

use objc2_foundation::MainThreadMarker;

use crate::localization::{Text, text};
use crate::model::search_engine::EngineProblem;
use crate::ui::design::dialog;
use crate::ui::design::dialog_window::{Dialog, DialogIcon};
use crate::ui::dialogs::library_dialogs::form;

/// How wide the fields are (`library_dialogs::form` gives every control
/// of a form this width).
const FIELD_WIDTH: f64 = 260.0;

/// What the user typed into the dialog.
#[derive(Clone, Debug, Default)]
pub struct TypedEngine {
    pub name: String,
    pub address: String,
}

/// Asks for a new search engine, starting from `typed` (what was typed
/// before, when the dialog comes back after a refused attempt) and saying
/// what was wrong with it (`problem`). `None` when cancelled.
pub fn ask(
    typed: &TypedEngine,
    problem: Option<EngineProblem>,
    mtm: MainThreadMarker,
) -> Option<TypedEngine> {
    let name = dialog::text_field(&typed.name, None, FIELD_WIDTH, mtm);
    let address = dialog::text_field(
        &typed.address,
        Some(text(Text::SearchEngineAddressExample)),
        FIELD_WIDTH,
        mtm,
    );
    let accessory = form(
        &[
            (Text::SearchEngineName, name.surface),
            (Text::SearchEngineAddress, address.surface),
        ],
        mtm,
    );
    let answer = Dialog::new(text(Text::SearchEngineNewTitle))
        .icon(DialogIcon::Symbol("magnifyingglass"))
        .message(text(match problem {
            Some(problem) => problem_text(problem),
            None => Text::SearchEngineNewNote,
        }))
        .accessory(&accessory)
        .focus(&name.input)
        .confirm(text(Text::DialogAdd))
        .cancel()
        .run_modal(mtm);
    if !answer.is_confirmed() {
        return None;
    }
    Some(TypedEngine {
        name: name.input.stringValue().to_string(),
        address: address.input.stringValue().to_string(),
    })
}

/// What to tell the user about `problem`; the search shortcut dialog
/// says the same about an address.
pub fn problem_text(problem: EngineProblem) -> Text {
    match problem {
        EngineProblem::NameMissing => Text::SearchEngineProblemName,
        EngineProblem::NameTaken => Text::SearchEngineProblemNameTaken,
        EngineProblem::AddressNotHttps => Text::SearchEngineProblemHttps,
        EngineProblem::AddressMalformed => Text::SearchEngineProblemAddress,
        EngineProblem::PlaceholderMissing => Text::SearchEngineProblemNoPlaceholder,
        EngineProblem::PlaceholderRepeated => Text::SearchEngineProblemManyPlaceholders,
        EngineProblem::PlaceholderInHost => Text::SearchEngineProblemPlaceholderInHost,
    }
}
