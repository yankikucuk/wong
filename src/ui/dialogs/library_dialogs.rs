//! Dialogs for the library (`design::dialog_window`): "Add Bookmark…" (a
//! sheet on the window) and "Clear History…" (an app-modal dialog that also
//! clears cookies, cache and the downloads list when asked; see
//! `browsing_data`).

use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSButton, NSPopUpButton, NSStackView, NSUserInterfaceLayoutOrientation,
    NSView, NSWindow,
};
use objc2_foundation::{MainThreadMarker, NSCalendar, NSDate, NSSize, NSString};

use crate::localization::{Text, text};
use crate::services::browsing_data::{self, ClearChoices};
use crate::services::library::{ClearRange, Library, NodeId, bookmarks_html, now, with_library};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::dialog_window::{Dialog, DialogIcon};
use crate::ui::design::{dialog, palette, popup, space, type_size};

/// How wide every control of a [`form`] is, unless the dialog asks for
/// another width ([`form_with_widths`]).
pub(crate) const DIALOG_CONTROL_WIDTH: f64 = 260.0;
/// The narrowest a form's label column is; it grows for longer labels.
const DIALOG_LABEL_WIDTH: f64 = 70.0;

/// Shows the "Add Bookmark" sheet on `window`, prefilled with the page title,
/// and saves the bookmark when the user confirms.
pub fn show_add_bookmark_sheet(
    window: &NSWindow,
    page_title: &str,
    url: &str,
    mtm: MainThreadMarker,
) {
    let name = dialog::text_field(page_title, None, DIALOG_CONTROL_WIDTH, mtm);
    let name_field = name.input;
    let folder_popup = folder_picker(mtm);
    let form = form(
        &[
            (Text::AddBookmarkName, name.surface),
            (
                Text::AddBookmarkFolder,
                dialog::popup(&folder_popup, DIALOG_CONTROL_WIDTH, mtm),
            ),
        ],
        mtm,
    );
    let dialog = Dialog::titled(Text::AddBookmarkTitle)
        .icon(DialogIcon::Symbol("bookmark.fill"))
        .message(url)
        .accessory(&form)
        .focus(&name_field)
        .confirm(text(Text::DialogAdd))
        .cancel();

    let url = url.to_string();
    let fallback_title = page_title.to_string();
    let completion = move |answer: crate::ui::design::dialog_window::Answer| {
        if !answer.is_confirmed() {
            return;
        }
        let typed = name_field.stringValue().to_string();
        let title = if typed.trim().is_empty() {
            fallback_title.clone()
        } else {
            typed
        };
        let tag = folder_popup
            .selectedItem()
            .map(|item| item.tag())
            .unwrap_or(0);
        let parent: Option<NodeId> = (tag > 0).then_some(tag as NodeId);
        with_library(|library| library.add_bookmark(parent, &title, &url));
        crate::ui::browser_window::BrowserWindowController::library_did_change();
    };
    dialog.begin_sheet(window, completion, mtm);
}

/// History > Clear History…: asks for a period and what to remove
/// (history, cookies and site data, cache, the downloads list), then
/// removes it (project decision 35, 10d).
pub fn run_clear_history_alert(mtm: MainThreadMarker) {
    let ranges = [
        (Text::ClearHistoryLastHour, ClearRange::LastHour),
        (Text::ClearHistoryToday, ClearRange::Today),
        (
            Text::ClearHistoryTodayAndYesterday,
            ClearRange::TodayAndYesterday,
        ),
        (Text::ClearHistoryLastWeek, ClearRange::LastWeek),
        (Text::ClearHistoryAll, ClearRange::All),
    ];
    let popup = popup::fitting_popup(mtm);
    for (label, _) in ranges {
        popup.addItemWithTitle(&NSString::from_str(text(label)));
    }
    popup.setAccessibilityLabel(Some(&NSString::from_str(text(Text::ClearHistoryTitle))));

    // What to remove: the round's switches, not the system's checkboxes
    // (which fill with the system accent).
    let defaults = ClearChoices::DEFAULT;
    let choice = |title: Text, on: bool| dialog::switch_row(text(title), on, mtm);
    let (history_row, history) = choice(Text::ClearDataHistory, defaults.history);
    let (cookies_row, cookies) = choice(Text::ClearDataCookies, defaults.cookies_and_site_data);
    let (cache_row, cache) = choice(Text::ClearDataCache, defaults.cache);
    let (downloads_row, downloads) = choice(Text::ClearDataDownloads, defaults.downloads);

    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    stack.setSpacing(space::SMALL);
    // The period stands alone above the switches, its value where their
    // switches start rather than where a form field's text would.
    let period = popup::leading_popup(&popup, DIALOG_CONTROL_WIDTH, dialog::FIELD_HEIGHT, 0.0, mtm);
    stack.addArrangedSubview(&period);
    stack.setCustomSpacing_afterView(space::MEDIUM, &period);
    for row in [&history_row, &cookies_row, &cache_row, &downloads_row] {
        stack.addArrangedSubview(row);
    }
    stack.setFrameSize(stack.fittingSize());

    let answer = Dialog::titled(Text::ClearHistoryTitle)
        .icon(DialogIcon::Warning("clock.arrow.circlepath"))
        .message(text(Text::ClearHistoryMessage))
        .accessory(&stack)
        .destructive(text(Text::DialogClear))
        .cancel()
        .run_modal(mtm);
    if !answer.is_confirmed() {
        return;
    }
    let is_on = |button: &NSButton| button.state() == objc2_app_kit::NSControlStateValueOn;
    let choices = ClearChoices {
        history: is_on(&history),
        cookies_and_site_data: is_on(&cookies),
        cache: is_on(&cache),
        downloads: is_on(&downloads),
    };
    if choices.is_empty() {
        return;
    }
    let selected = usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0);
    let range = ranges
        .get(selected)
        .map_or(ClearRange::LastHour, |(_, range)| *range);
    let cutoff = range.cutoff(now(), start_of_today());
    browsing_data::clear(choices, cutoff, mtm);
}

/// Local midnight today, in seconds since 1970.
fn start_of_today() -> i64 {
    let calendar = NSCalendar::currentCalendar();
    calendar
        .startOfDayForDate(&NSDate::now())
        .timeIntervalSince1970() as i64
}

/// A pop-up of "Bookmarks" (top level) followed by every folder, indented
/// by depth. Each item's tag is the folder id (0 for the top level).
fn folder_picker(mtm: MainThreadMarker) -> Retained<NSPopUpButton> {
    let popup = popup::fitting_popup(mtm);
    popup.addItemWithTitle(&NSString::from_str(text(Text::AddBookmarkTopLevel)));
    for (id, depth, title) in with_library(Library::folders).unwrap_or_default() {
        popup.addItemWithTitle(&NSString::from_str(&format!(
            "{}{title}",
            "    ".repeat(depth + 1)
        )));
        if let Some(item) = popup.lastItem() {
            item.setTag(id as isize);
        }
    }
    popup
}

/// Label/control rows stacked vertically, sized for an alert accessory.
/// An alert lays its accessory view out by its frame, so the form's frame
/// is set from what its rows need: forms of two rows and of three, with
/// fields or with a pop-up, all get the room they ask for.
pub(crate) fn form(rows: &[(Text, Retained<NSView>)], mtm: MainThreadMarker) -> Retained<NSView> {
    form_with_widths(rows, DIALOG_LABEL_WIDTH, DIALOG_CONTROL_WIDTH, mtm)
}

/// [`form`] with labels at least `label_width` wide, for a dialog whose
/// labels need more room than a name and a colour (the proxy dialog's
/// "User name:", "Kullanıcı adı:").
pub(crate) fn form_with_label_width(
    rows: &[(Text, Retained<NSView>)],
    label_width: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    form_with_widths(rows, label_width, DIALOG_CONTROL_WIDTH, mtm)
}

/// [`form`] with labels at least `label_width` wide and every control
/// `control_width` wide (a dialog with an icon grid is as wide as the
/// grid, and its fields and pop-ups line up with it).
///
/// The label column is as wide as its widest label when that is more
/// than `label_width`, so a longer translation ("Kapsayıcı:") is never
/// cut and the labels stay right-aligned in one column. A control taller
/// than a field (the icon grid) has its label beside its first line, not
/// beside its middle.
pub(crate) fn form_with_widths(
    rows: &[(Text, Retained<NSView>)],
    label_width: f64,
    control_width: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let labels: Vec<_> = rows
        .iter()
        .map(|(label, _)| {
            let label = controls::label(text(*label), type_size::BODY, Weight::Regular, mtm);
            label.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
            label
        })
        .collect();
    let label_width = labels
        .iter()
        .map(|label| label.fittingSize().width.ceil())
        .fold(label_width, f64::max);
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setSpacing(space::SMALL);
    for ((name, control), label) in rows.iter().zip(labels) {
        label.setAlignment(objc2_app_kit::NSTextAlignment::Right);
        // A borderless pop-up shows only its value; VoiceOver says the
        // row's name with it, as a field's placeholder and label do.
        if let Some(choice) = popup::find_popup(control) {
            popup::set_spoken_label(&choice, text(*name).trim_end_matches(':'));
        }
        control
            .widthAnchor()
            .constraintEqualToConstant(control_width)
            .setActive(true);
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        if control.fittingSize().height > dialog::FIELD_HEIGHT {
            row.setAlignment(objc2_app_kit::NSLayoutAttribute::Top);
            row.addArrangedSubview(&first_line_label(&label, label_width, mtm));
        } else {
            label
                .widthAnchor()
                .constraintEqualToConstant(label_width)
                .setActive(true);
            row.addArrangedSubview(&label);
        }
        row.addArrangedSubview(control);
        stack.addArrangedSubview(&row);
    }
    stack.setFrameSize(NSSize::new(
        label_width + space::SMALL + control_width,
        stack.fittingSize().height,
    ));
    Retained::into_super(stack)
}

/// `label` centred in a box `width` wide and as high as a field, for the
/// row of a control taller than a field: the label then stands beside the
/// control's first line.
fn first_line_label(
    label: &objc2_app_kit::NSTextField,
    width: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let holder = NSView::new(mtm);
    holder.setTranslatesAutoresizingMaskIntoConstraints(false);
    label.setTranslatesAutoresizingMaskIntoConstraints(false);
    holder.addSubview(label);
    for constraint in [
        holder.widthAnchor().constraintEqualToConstant(width),
        holder
            .heightAnchor()
            .constraintEqualToConstant(dialog::FIELD_HEIGHT),
        label
            .leadingAnchor()
            .constraintEqualToAnchor(&holder.leadingAnchor()),
        label
            .trailingAnchor()
            .constraintEqualToAnchor(&holder.trailingAnchor()),
        label
            .centerYAnchor()
            .constraintEqualToAnchor(&holder.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    holder
}

/// Bookmarks > Import Bookmarks…: reads a bookmark file exported by another
/// browser into a new "Imported Bookmarks" folder and says how many came in.
pub fn run_import_bookmarks(mtm: MainThreadMarker) {
    let panel = objc2_app_kit::NSOpenPanel::openPanel(mtm);
    panel.setCanChooseFiles(true);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    if panel.runModal() != objc2_app_kit::NSModalResponseOK {
        return;
    }
    let Some(path) = panel.URL().and_then(|url| url.path()) else {
        return;
    };
    let contents = std::fs::read(path.to_string()).unwrap_or_default();
    let nodes = bookmarks_html::parse(&String::from_utf8_lossy(&contents));
    let folder = text(Text::ImportedFolderName);
    let added = if nodes
        .iter()
        .map(bookmarks_html::ImportedNode::bookmark_count)
        .sum::<usize>()
        > 0
    {
        with_library(|library| library.import_into_new_folder(folder, &nodes)).unwrap_or(0)
    } else {
        0
    };

    let dialog = if added > 0 {
        crate::ui::browser_window::BrowserWindowController::library_did_change();
        Dialog::new(&text(Text::ImportDoneTitle).replace("{count}", &added.to_string()))
            .icon(DialogIcon::Symbol("square.and.arrow.down"))
            .message(&text(Text::ImportDoneDetail).replace("{folder}", folder))
    } else {
        Dialog::titled(Text::ImportNothingTitle)
            .icon(DialogIcon::Warning("exclamationmark.triangle"))
            .message(text(Text::ImportNothingDetail))
    };
    dialog.run_modal(mtm);
}

/// Bookmarks > Export Bookmarks…: saves every bookmark as an HTML file that
/// other browsers can import.
pub fn run_export_bookmarks(mtm: MainThreadMarker) {
    let tree = with_library(Library::bookmark_tree).unwrap_or_default();
    let panel = objc2_app_kit::NSSavePanel::savePanel(mtm);
    panel.setNameFieldStringValue(&NSString::from_str(text(Text::ExportFileName)));
    panel.setCanCreateDirectories(true);
    if panel.runModal() != objc2_app_kit::NSModalResponseOK {
        return;
    }
    let Some(path) = panel.URL().and_then(|url| url.path()) else {
        return;
    };
    if let Err(error) = std::fs::write(path.to_string(), bookmarks_html::render(&tree)) {
        eprintln!("wong: could not export bookmarks: {error}");
    }
}
