//! Row helpers the panes share (ADR 0040): switch rows, pop-up rows,
//! filled buttons, help paragraphs and empty-list lines, all built
//! [`CONTENT_WIDTH`] wide for a card of `design::grouped`.

use super::*;
use crate::ui::design::buttons::{self, ButtonStyle};
use crate::ui::design::{fields, popup, switch};

/// Gives a button that repeats on every row a spoken label naming its row
/// ("Remove: uBlock Origin"), so VoiceOver users know which row it acts on.
pub(super) fn name_row_button(button: &NSButton, action: Text, row_subject: &str) {
    let label = format!("{}: {row_subject}", text(action));
    button.setAccessibilityLabel(Some(&NSString::from_str(&label)));
}

/// A help paragraph inside a card.
pub(super) fn note_row(content: Text, mtm: MainThreadMarker) -> Retained<NSView> {
    grouped::text_row(text(content), CONTENT_WIDTH, mtm)
}

/// The line a card shows for an empty list ("No sites").
pub(super) fn empty_row(content: Text, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = controls::secondary_label(text(content), type_size::BODY, mtm);
    grouped::content_row(&label, CONTENT_WIDTH, space::MEDIUM, mtm)
}

impl SettingsWindowController {
    /// A row's action ("Remove", "Forget", "Options…"): a filled button.
    /// Returns the fill to put into the row and the button inside it,
    /// which takes the identifier or tag saying what it acts on.
    pub(super) fn row_button(
        &self,
        title: &str,
        action: objc2::runtime::Sel,
        mtm: MainThreadMarker,
    ) -> (Retained<NSView>, Retained<NSButton>) {
        buttons::filled_button(title, ButtonStyle::Secondary, action, self, mtm)
    }

    /// A row's action that removes something for good ("Remove All
    /// Website Data…"): a filled button with red words.
    pub(super) fn destructive_button(
        &self,
        title: &str,
        action: objc2::runtime::Sel,
        mtm: MainThreadMarker,
    ) -> (Retained<NSView>, Retained<NSButton>) {
        buttons::filled_button(title, ButtonStyle::Destructive, action, self, mtm)
    }

    /// The redesign's switch for `title`; `identifier` says what it acts
    /// on where one action serves several rows.
    pub(super) fn switch(
        &self,
        title: &str,
        on: bool,
        action: objc2::runtime::Sel,
        identifier: Option<&str>,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let control = switch::switch(on, title, action, self, mtm);
        if let Some(identifier) = identifier {
            control.setIdentifier(Some(&NSString::from_str(identifier)));
        }
        into_view(control)
    }

    /// An on/off setting as a row: `title`, an optional `subtitle` under
    /// it, and the switch at the far end.
    pub(super) fn switch_row(
        &self,
        title: &str,
        subtitle: Option<Text>,
        on: bool,
        action: objc2::runtime::Sel,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let mut row = Row::new(title).with_trailing(self.switch(title, on, action, None, mtm));
        if let Some(subtitle) = subtitle {
            row = row.with_subtitle(text(subtitle));
        }
        row.build(CONTENT_WIDTH, mtm)
    }

    /// A choice as a row: `title` (a label's colon dropped), an optional
    /// `subtitle`, and `popup` (from [`Self::popup`]) at the far end, which
    /// VoiceOver reads with the title.
    pub(super) fn popup_row(
        &self,
        title: Text,
        subtitle: Option<Text>,
        popup: Retained<NSView>,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let mut row = Row::new(text(title).trim_end_matches(':')).with_trailing(popup);
        if let Some(subtitle) = subtitle {
            row = row.with_subtitle(text(subtitle));
        }
        row.build(CONTENT_WIDTH, mtm)
    }

    /// A borderless pop-up of `titles`, `selected` shown, that sends
    /// `action` with the pop-up as sender.
    pub(super) fn popup(
        &self,
        titles: &[&str],
        selected: usize,
        action: objc2::runtime::Sel,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        popup::borderless_popup(titles, selected, action, self, mtm).0
    }

    /// A pane's search field holding `query`, with `placeholder`, sending
    /// `action` at every keystroke: the round's field (no system bezel,
    /// an accent outline while typed in) in a well a step below the card,
    /// like the recorders. Returns the field, to keep typing in it after
    /// a rebuild ([`Self::keep_typing_in`]), and the well to lay out.
    pub(super) fn search_well(
        &self,
        placeholder: Text,
        query: &str,
        action: objc2::runtime::Sel,
        mtm: MainThreadMarker,
    ) -> (Retained<objc2_app_kit::NSSearchField>, Retained<NSView>) {
        let search = fields::search_field(&palette::ACCENT.color(), mtm);
        search.setPlaceholderString(Some(&NSString::from_str(text(placeholder))));
        search.setStringValue(&NSString::from_str(query));
        unsafe {
            search.setTarget(Some(self));
            search.setAction(Some(action));
        }
        search.setSendsSearchStringImmediately(true);
        let surface = fields::surface(&search, fields::HEIGHT, mtm);
        search.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
        if let Some(well) = surface.downcast_ref::<objc2_app_kit::NSBox>() {
            well.setFillColor(&palette::RECORDER.color());
        }
        (search, surface)
    }

    /// After the pane was rebuilt for a search, typing goes on at the end
    /// of the new search field kept in `field`.
    pub(super) fn keep_typing_in(
        &self,
        field: &RefCell<Option<Retained<objc2_app_kit::NSSearchField>>>,
    ) {
        let (Some(window), Some(search)) = (self.ivars().window.get(), field.borrow().clone())
        else {
            return;
        };
        window.makeFirstResponder(Some(&search));
        if let Some(editor) = search.currentEditor() {
            let end = search.stringValue().length();
            editor.setSelectedRange(objc2_foundation::NSRange::new(end, 0));
        }
    }

    /// A row that lists one item with its actions: `title`, an optional
    /// `subtitle`, and `actions` at the far end.
    ///
    /// Nothing is cut: [`Row::build`] lays the title out as a wrapping
    /// label (word wrapping, no line limit), so a long title takes as
    /// many lines as it needs in the room the actions leave, and the row
    /// grows with it. The whole title is also the row's tooltip.
    pub(super) fn item_row(
        &self,
        title: &str,
        subtitle: Option<&str>,
        actions: Vec<Retained<NSView>>,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let mut row = Row::new(title);
        if let Some(subtitle) = subtitle {
            row = row.with_subtitle(subtitle);
        }
        for action in actions {
            row = row.with_trailing(action);
        }
        let view = row.build(CONTENT_WIDTH, mtm);
        view.setToolTip(Some(&NSString::from_str(title)));
        view
    }
}

/// Upcasts any AppKit control to `NSView`.
pub(super) fn into_view<T>(view: Retained<T>) -> Retained<NSView>
where
    T: objc2::Message + AsRef<NSView>,
{
    view.as_ref().retain()
}
