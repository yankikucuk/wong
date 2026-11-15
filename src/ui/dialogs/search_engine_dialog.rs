//! The dialog that adds a search engine (project decision 57, ADR 0036
//! "Custom search engines"): name, address and keyword. Settings >
//! General opens it; the rules an engine must pass are in
//! `model::search_engine`.

use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn};
use objc2_foundation::{MainThreadMarker, NSSize, NSString};

use crate::localization::{Text, text};
use crate::model::search_engine::EngineProblem;
use crate::ui::design::{dialog, space};
use crate::ui::dialogs::library_dialogs::form;

/// How wide the fields are (`library_dialogs::form` gives every control
/// of a form this width).
const FIELD_WIDTH: f64 = 260.0;

/// What the user typed into the dialog.
#[derive(Clone, Debug, Default)]
pub struct TypedEngine {
    pub name: String,
    pub address: String,
    pub keyword: String,
}

/// Asks for a new search engine, starting from `typed` (what was typed
/// before, when the dialog comes back after a refused attempt) and saying
/// what was wrong with it (`problem`). `None` when cancelled.
pub fn ask(
    typed: &TypedEngine,
    problem: Option<EngineProblem>,
    mtm: MainThreadMarker,
) -> Option<TypedEngine> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(text(Text::SearchEngineNewTitle)));
    alert.setInformativeText(&NSString::from_str(text(match problem {
        Some(problem) => problem_text(problem),
        None => Text::SearchEngineNewNote,
    })));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogAdd)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
    let name = dialog::text_field(&typed.name, None, FIELD_WIDTH, mtm);
    let address = dialog::text_field(
        &typed.address,
        Some(text(Text::SearchEngineAddressExample)),
        FIELD_WIDTH,
        mtm,
    );
    let keyword = dialog::text_field(
        &typed.keyword,
        Some(text(Text::SearchEngineKeywordExample)),
        FIELD_WIDTH,
        mtm,
    );
    let accessory = form(
        &[
            (Text::SearchEngineName, name.surface),
            (Text::SearchEngineAddress, address.surface),
            (Text::SearchEngineKeyword, keyword.surface),
        ],
        mtm,
    );
    // The shared form reckons 30 points a row, which three fields with
    // the gaps between them do not fit in.
    let rows = 3.0;
    let height = rows * dialog::FIELD_HEIGHT + (rows - 1.0) * space::SMALL;
    accessory.setFrameSize(NSSize::new(accessory.frame().size.width, height));
    alert.setAccessoryView(Some(&accessory));
    alert.window().setInitialFirstResponder(Some(&name.input));
    if alert.runModal() != NSAlertFirstButtonReturn {
        return None;
    }
    Some(TypedEngine {
        name: name.input.stringValue().to_string(),
        address: address.input.stringValue().to_string(),
        keyword: keyword.input.stringValue().to_string(),
    })
}

/// What to tell the user about `problem`.
fn problem_text(problem: EngineProblem) -> Text {
    match problem {
        EngineProblem::NameMissing => Text::SearchEngineProblemName,
        EngineProblem::NameTaken => Text::SearchEngineProblemNameTaken,
        EngineProblem::AddressNotHttps => Text::SearchEngineProblemHttps,
        EngineProblem::AddressMalformed => Text::SearchEngineProblemAddress,
        EngineProblem::PlaceholderMissing => Text::SearchEngineProblemNoPlaceholder,
        EngineProblem::PlaceholderRepeated => Text::SearchEngineProblemManyPlaceholders,
        EngineProblem::PlaceholderInHost => Text::SearchEngineProblemPlaceholderInHost,
        EngineProblem::KeywordMalformed => Text::SearchEngineProblemKeyword,
        EngineProblem::KeywordTaken => Text::SearchEngineProblemKeywordTaken,
    }
}
