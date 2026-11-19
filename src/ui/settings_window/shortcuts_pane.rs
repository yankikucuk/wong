//! The Shortcuts pane: every menu command with its shortcuts, and
//! recording new ones (decisions 39 and 50).
//!
//! Look (ADR 0040, after LookAway's Keyboard Shortcuts pane): a card with
//! the search field, the filter and the presets; then the commands, one
//! card per menu under the menu's name, each command's main shortcut in
//! a recorder capsule with ⓧ to clear it. The list is a table that
//! builds a row only when it scrolls into view (commit e7c3758), so each
//! row draws its own piece of its menu's card.
//!
//! - A search field (command names, menus and key symbols such as "⌘L")
//!   and a filter: all commands, the ones changed, the ones without a
//!   shortcut.
//! - Presets (wong, Chrome, Arc), Export… and Import… of the whole set,
//!   Reset All.
//! - Per command: the main shortcut (click to record), extra shortcuts
//!   (click to remove), "+" to record another one, ↺ back to built-in.
//! - A shortcut another command uses is not taken silently: the pane says
//!   which command has it, and pressing the same keys again moves it.

use super::*;
use crate::model::shortcuts::{Preset, Shortcut};
use crate::ui::design::buttons::{self, RecorderState};
use crate::ui::design::fields;
use crate::ui::design::shape::{Corners, Fill, ShapeView};
use objc2::runtime::Sel;

/// Width of a main shortcut's recorder, so the recorders form a column.
pub(super) const RECORDER_WIDTH: f64 = 136.0;
/// Width of the "+" and ↺ columns after it.
const SHORTCUT_SYMBOL_WIDTH: f64 = 22.0;
/// Visible height of the command list: tall enough to browse, short
/// enough that the window never has to scroll as well.
pub(super) const SHORTCUT_LIST_HEIGHT: f64 = 440.0;
/// A command row's height (LookAway's shortcut rows are 40 apart).
const COMMAND_ROW_HEIGHT: f64 = 40.0;
/// A menu's name over its card: the words and the gap under them.
const HEADING_HEIGHT: f64 = 26.0;

/// Key codes the recorder treats specially (physical keys, the same on
/// every layout): Escape cancels recording; Delete and Forward Delete
/// remove the main shortcut.
pub(super) const ESCAPE_KEY_CODE: u16 = 53;
pub(super) const DELETE_KEY_CODE: u16 = 51;
pub(super) const FORWARD_DELETE_KEY_CODE: u16 = 117;

/// The filter pop-up's choices, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShortcutFilter {
    /// Every command.
    All,
    /// Commands whose shortcuts differ from the built-in ones.
    Changed,
    /// Commands with no shortcut at all.
    Unassigned,
}

impl ShortcutFilter {
    /// The choices in pop-up order; the pop-up's index is a place here.
    pub(super) const ALL: [ShortcutFilter; 3] = [
        ShortcutFilter::All,
        ShortcutFilter::Changed,
        ShortcutFilter::Unassigned,
    ];

    /// The choice's name in the pop-up.
    fn title(self) -> Text {
        match self {
            ShortcutFilter::All => Text::SettingsShortcutFilterAll,
            ShortcutFilter::Changed => Text::SettingsShortcutFilterChanged,
            ShortcutFilter::Unassigned => Text::SettingsShortcutFilterUnassigned,
        }
    }

    /// Whether the list shows `entry` under this filter.
    fn keeps(self, entry: &crate::app::menu_shortcuts::Entry) -> bool {
        match self {
            ShortcutFilter::All => true,
            ShortcutFilter::Changed => entry.changed,
            ShortcutFilter::Unassigned => entry.current.is_none() && entry.extras.is_empty(),
        }
    }
}

/// What the recorder is waiting for.
pub(super) struct Recording {
    pub(super) command: String,
    /// Recording an extra shortcut ("+") rather than the main one.
    pub(super) extra: bool,
}

/// A shortcut pressed while recording that another command has: shown in
/// the pane until the same keys are pressed again (move it) or Esc.
pub(super) struct Conflict {
    pub(super) shortcut: Shortcut,
    pub(super) owner_command: String,
    pub(super) owner_title: String,
}

thread_local! {
    static RECORDER_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Installs, once, the key watcher that feeds a shortcut being recorded:
/// while a command waits for its new shortcut, the next key press goes to
/// it instead of the menu bar (so ⌘W can be recorded without closing the
/// window). Esc cancels; Delete removes the shortcut.
pub(super) fn install_shortcut_recorder() {
    if RECORDER_INSTALLED.get() {
        return;
    }
    RECORDER_INSTALLED.set(true);
    let handler = RcBlock::new(|event: std::ptr::NonNull<objc2_app_kit::NSEvent>| {
        // SAFETY: AppKit passes a valid event for the duration of the call.
        let event_ref = unsafe { event.as_ref() };
        let controller = CONTROLLER.with(|cell| cell.get().cloned());
        match controller {
            Some(controller) if controller.record_key(event_ref) => std::ptr::null_mut(),
            _ => event.as_ptr(),
        }
    });
    let _token = unsafe {
        objc2_app_kit::NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            objc2_app_kit::NSEventMask::KeyDown,
            &handler,
        )
    };
}

impl SettingsWindowController {
    /// The whole pane: the tools card, an optional conflict line, the
    /// commands and the note.
    pub(super) fn shortcuts_pane(&self, content: &mut PaneContent, mtm: MainThreadMarker) {
        content.card(vec![self.shortcut_tools(mtm), self.preset_row(mtm)]);
        content.section_with(text(Text::SettingsShortcutCommands), self.set_tools(mtm));
        if let Some(conflict) = self.ivars().shortcut_conflict.borrow().as_ref() {
            let message = text(Text::SettingsShortcutConflict)
                .replace("{shortcut}", &conflict.shortcut.display())
                .replace("{command}", &conflict.owner_title);
            let line = grouped::wrapping_label(
                &message,
                type_size::BODY,
                Weight::Medium,
                palette::DANGER,
                CONTENT_WIDTH - 2.0 * space::CARD_INSET,
                mtm,
            );
            content.view(&grouped::content_row(&line, CONTENT_WIDTH, 0.0, mtm));
        }
        content.view(&self.shortcut_rows(mtm));
        let note = grouped::wrapping_label(
            text(Text::SettingsShortcutsNote),
            type_size::FOOTNOTE,
            Weight::Regular,
            palette::TEXT_SECONDARY,
            CONTENT_WIDTH - 2.0 * space::CARD_INSET,
            mtm,
        );
        content.view(&grouped::content_row(&note, CONTENT_WIDTH, 0.0, mtm));
    }

    /// Search field and filter: the field takes the room the filter
    /// leaves, so its placeholder is never cut.
    fn shortcut_tools(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        // The round's search field: no system bezel and no focus ring in
        // the system accent; an accent outline while it is typed in.
        let search = fields::search_field(&palette::ACCENT.color(), mtm);
        search.setPlaceholderString(Some(&NSString::from_str(text(
            Text::SettingsShortcutSearch,
        ))));
        search.setStringValue(&NSString::from_str(&self.ivars().shortcut_query.borrow()));
        unsafe {
            search.setTarget(Some(self));
            search.setAction(Some(sel!(shortcutSearchChanged:)));
        }
        search.setSendsSearchStringImmediately(true);
        let search_surface = fields::surface(&search, fields::HEIGHT, mtm);
        search.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
        if let Some(surface) = search_surface.downcast_ref::<objc2_app_kit::NSBox>() {
            // A well in the card, like the recorders below.
            surface.setFillColor(&palette::RECORDER.color());
        }
        search_surface.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        *self.ivars().shortcut_search.borrow_mut() = Some(search.clone());
        let titles: Vec<&str> = ShortcutFilter::ALL
            .iter()
            .map(|filter| text(filter.title()))
            .collect();
        let filter = self.popup(
            &titles,
            self.ivars().shortcut_filter.get(),
            sel!(shortcutFilterChanged:),
            mtm,
        );
        if let Some(popup) = crate::ui::design::popup::find_popup(&filter) {
            crate::ui::design::popup::set_spoken_label(&popup, text(Text::SettingsShortcutFilter));
        }
        let line = NSStackView::new(mtm);
        line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        line.setSpacing(space::MEDIUM);
        line.addArrangedSubview(&search_surface);
        line.addArrangedSubview(&filter);
        line.widthAnchor()
            .constraintEqualToConstant(CONTENT_WIDTH - 2.0 * space::CARD_INSET)
            .setActive(true);
        grouped::content_row(&line, CONTENT_WIDTH, space::SMALL + 1.0, mtm)
    }

    /// The presets (wong, Chrome, Arc) with Apply.
    fn preset_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let names: Vec<&str> = Preset::ALL
            .iter()
            .map(|preset| preset_name(*preset))
            .collect();
        let presets = self.popup(
            &names,
            self.ivars().shortcut_preset.get(),
            sel!(shortcutPresetChosen:),
            mtm,
        );
        let (apply, _) = self.row_button(
            text(Text::SettingsShortcutApplyPreset),
            sel!(applyShortcutPreset:),
            mtm,
        );
        Row::new(text(Text::SettingsShortcutPreset))
            .with_trailing(presets)
            .with_trailing(apply)
            .build(CONTENT_WIDTH, mtm)
    }

    /// Export…, Import… and Reset All, for the commands' header.
    fn set_tools(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        [
            (Text::SettingsShortcutExport, sel!(exportShortcuts:)),
            (Text::SettingsShortcutImport, sel!(importShortcuts:)),
            (Text::SettingsShortcutResetAll, sel!(resetAllShortcuts:)),
        ]
        .into_iter()
        .map(|(title, action)| self.row_button(text(title), action, mtm).0)
        .collect()
    }

    /// The scrolling list of commands, filtered: a table that builds a
    /// row only when it scrolls into view. Laying out every row at once
    /// (an earlier stack of about 120 rows, each with its controls and
    /// constraints) kept the pane from appearing for about 1.5 seconds,
    /// even in release builds.
    fn shortcut_rows(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let query = self.ivars().shortcut_query.borrow().trim().to_lowercase();
        let filter = ShortcutFilter::ALL
            .get(self.ivars().shortcut_filter.get())
            .copied()
            .unwrap_or(ShortcutFilter::All);
        let entries: Vec<_> = crate::app::menu_shortcuts::entries(mtm)
            .into_iter()
            .filter(|entry| filter.keeps(entry) && matches_query(entry, &query))
            .collect();
        if entries.is_empty() {
            self.ivars().shortcut_list.borrow_mut().clear();
            let empty = grouped::card(
                vec![super::form::empty_row(Text::SettingsShortcutNoMatch, mtm)],
                CONTENT_WIDTH,
                mtm,
            );
            return list_sized(&empty, mtm);
        }
        *self.ivars().shortcut_list.borrow_mut() = list_items(entries);

        let table = objc2_app_kit::NSTableView::new(mtm);
        let column = objc2_app_kit::NSTableColumn::initWithIdentifier(
            objc2_app_kit::NSTableColumn::alloc(mtm),
            &NSString::from_str("command"),
        );
        // As wide as the pane's other cards; the overlay scroller shows
        // over their edge only while scrolling.
        column.setWidth(CONTENT_WIDTH);
        table.addTableColumn(&column);
        table.setHeaderView(None);
        table.setStyle(objc2_app_kit::NSTableViewStyle::Plain);
        table.setBackgroundColor(&NSColor::clearColor());
        table.setGridStyleMask(objc2_app_kit::NSTableViewGridLineStyle::empty());
        table.setIntercellSpacing(NSSize::new(0.0, 0.0));
        table.setSelectionHighlightStyle(objc2_app_kit::NSTableViewSelectionHighlightStyle::None);
        table.setFocusRingType(objc2_app_kit::NSFocusRingType::None);
        unsafe {
            table.setDataSource(Some(objc2::runtime::ProtocolObject::from_ref(self)));
            table.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(self)));
        }

        let scroll = objc2_app_kit::NSScrollView::new(mtm);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setDrawsBackground(false);
        scroll.setDocumentView(Some(&table));
        scroll
            .widthAnchor()
            .constraintEqualToConstant(CONTENT_WIDTH)
            .setActive(true);
        scroll
            .heightAnchor()
            .constraintEqualToConstant(SHORTCUT_LIST_HEIGHT)
            .setActive(true);
        Retained::into_super(scroll)
    }

    /// The table's height for row `index` (`tableView:heightOfRow:`): a
    /// command row, or a menu's name with the section gap above it
    /// unless it is the list's first.
    pub(super) fn shortcut_list_row_height(&self, index: usize) -> f64 {
        match self.ivars().shortcut_list.borrow().get(index) {
            Some(ShortcutListItem::Heading { first: true, .. }) => HEADING_HEIGHT,
            Some(ShortcutListItem::Heading { first: false, .. }) => {
                HEADING_HEIGHT + space::SECTION_GAP
            }
            _ => COMMAND_ROW_HEIGHT,
        }
    }

    /// The view for row `index` (`tableView:viewForTableColumn:row:`),
    /// built when the row scrolls into view.
    pub(super) fn shortcut_list_row_view(&self, index: usize) -> Option<Retained<NSView>> {
        let mtm = self.mtm();
        let recording = self
            .ivars()
            .recording
            .borrow()
            .as_ref()
            .map(|recording| (recording.command.clone(), recording.extra));
        let list = self.ivars().shortcut_list.borrow();
        Some(match list.get(index)? {
            ShortcutListItem::Heading { menu, .. } => list_heading(menu, mtm),
            ShortcutListItem::Command { entry, first, last } => {
                let segment = card_segment(*first, *last, mtm);
                let row = self.shortcut_row(entry, recording.as_ref(), mtm);
                row.setTranslatesAutoresizingMaskIntoConstraints(false);
                segment.addSubview(&row);
                for constraint in [
                    row.leadingAnchor().constraintEqualToAnchor_constant(
                        &segment.leadingAnchor(),
                        space::CARD_INSET,
                    ),
                    row.trailingAnchor().constraintEqualToAnchor_constant(
                        &segment.trailingAnchor(),
                        -space::CARD_INSET,
                    ),
                    row.centerYAnchor()
                        .constraintEqualToAnchor(&segment.centerYAnchor()),
                ] {
                    constraint.setActive(true);
                }
                segment
            }
        })
    }

    /// How many rows the table has (`numberOfRowsInTableView:`).
    pub(super) fn shortcut_list_row_count(&self) -> usize {
        self.ivars().shortcut_list.borrow().len()
    }

    /// One command: its title at the leading end, then at the far end
    /// any extra shortcuts, the main shortcut's recorder, "+" and ↺. The
    /// last three have fixed widths and are always there (↺ unseen for
    /// an unchanged command), so they line up down the list.
    fn shortcut_row(
        &self,
        entry: &crate::app::menu_shortcuts::Entry,
        recording: Option<&(String, bool)>,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let title = controls::label(
            &entry.title,
            type_size::BODY,
            if entry.changed {
                Weight::Semibold
            } else {
                Weight::Regular
            },
            mtm,
        );
        title.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
        title.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingHead);
        // The title takes the room the shortcuts leave and is the one
        // that shortens when a command has many of them.
        title.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        title.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        let recording_here = recording.filter(|(command, _)| *command == entry.command);
        let recording_main = recording_here.is_some_and(|(_, extra)| !extra);
        let (shown, state) = if recording_main {
            (
                text(Text::SettingsShortcutRecording).to_string(),
                RecorderState::Recording,
            )
        } else {
            match entry.current.as_ref() {
                Some(shortcut) => (shortcut.display(), RecorderState::Keys),
                None => (
                    text(Text::SettingsShortcutRecord).to_string(),
                    RecorderState::Empty,
                ),
            }
        };
        let clear = (entry.current.is_some() && !recording_main).then_some(sel!(clearShortcut:));
        let (recorder, main, clear_button) = buttons::recorder_capsule(
            &shown,
            state,
            sel!(recordShortcut:),
            clear,
            self,
            RECORDER_WIDTH,
            mtm,
        );
        main.setIdentifier(Some(&NSString::from_str(&entry.command)));
        name_row_button(&main, Text::SettingsShortcutChange, &entry.title);
        if let Some(clear_button) = clear_button {
            clear_button.setIdentifier(Some(&NSString::from_str(&entry.command)));
            clear_button.setToolTip(Some(&NSString::from_str(text(Text::SettingsShortcutClear))));
            name_row_button(&clear_button, Text::SettingsShortcutClear, &entry.title);
        }
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::TIGHT);
        // Fill, not gravity areas: the title stretches and pushes the
        // shortcuts to the far end.
        row.setDistribution(objc2_app_kit::NSStackViewDistribution::Fill);
        row.addArrangedSubview(&title);
        for extra in &entry.extras {
            let (fill, button) = self.row_button(
                &format!("{} ✕", extra.display()),
                sel!(removeExtraShortcut:),
                mtm,
            );
            button.setIdentifier(Some(&NSString::from_str(
                &serde_json::to_string(extra).unwrap_or_default(),
            )));
            let removal =
                text(Text::SettingsShortcutRemoveExtra).replace("{shortcut}", &extra.display());
            button.setToolTip(Some(&NSString::from_str(&removal)));
            button.setAccessibilityLabel(Some(&NSString::from_str(&removal)));
            row.addArrangedSubview(&fill);
        }
        row.addArrangedSubview(&recorder);
        if recording_here.is_some_and(|(_, extra)| *extra) {
            let (fill, add) = self.row_button(
                text(Text::SettingsShortcutRecording),
                sel!(recordExtraShortcut:),
                mtm,
            );
            add.setIdentifier(Some(&NSString::from_str(&entry.command)));
            row.addArrangedSubview(&fill);
        } else {
            let add =
                self.symbol_column_button("+", sel!(recordExtraShortcut:), &entry.command, mtm);
            add.setToolTip(Some(&NSString::from_str(text(
                Text::SettingsShortcutAddExtra,
            ))));
            name_row_button(&add, Text::SettingsShortcutAddExtra, &entry.title);
            row.addArrangedSubview(&add);
        }
        let reset = self.symbol_column_button("↺", sel!(resetShortcut:), &entry.command, mtm);
        if entry.changed {
            reset.setToolTip(Some(&NSString::from_str(text(Text::SettingsShortcutReset))));
            name_row_button(&reset, Text::SettingsShortcutReset, &entry.title);
        } else {
            // Keeps its column, so the shortcuts before it line up, but
            // there is nothing to reset: unseen, unclickable, unspoken.
            reset.setAlphaValue(0.0);
            reset.setEnabled(false);
            reset.setAccessibilityElement(false);
        }
        row.addArrangedSubview(&reset);
        Retained::into_super(row)
    }

    /// A borderless one-glyph button ("+", "↺") of the symbol columns'
    /// width, in the secondary colour; its identifier is the command.
    fn symbol_column_button(
        &self,
        glyph: &str,
        action: Sel,
        command: &str,
        mtm: MainThreadMarker,
    ) -> Retained<NSButton> {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(glyph),
                Some(self),
                Some(action),
                mtm,
            )
        };
        button.setIdentifier(Some(&NSString::from_str(command)));
        button.setBordered(false);
        button.setFont(Some(&controls::font(type_size::BODY, Weight::Regular)));
        button.setContentTintColor(Some(&palette::TEXT_SECONDARY.color()));
        button
            .widthAnchor()
            .constraintEqualToConstant(SHORTCUT_SYMBOL_WIDTH)
            .setActive(true);
        button
    }

    /// A key press while a shortcut is being recorded. Returns whether it
    /// was used (and must not reach the window). Only keys typed in the
    /// Settings window count: the monitor sees every window's keys, and
    /// ⌘W in a browser window must close its tab, not become a shortcut.
    pub(super) fn record_key(&self, event: &objc2_app_kit::NSEvent) -> bool {
        let in_settings = self
            .ivars()
            .window
            .get()
            .is_some_and(|window| window.isKeyWindow());
        if !in_settings {
            return false;
        }
        let Some((command, extra)) = self
            .ivars()
            .recording
            .borrow()
            .as_ref()
            .map(|recording| (recording.command.clone(), recording.extra))
        else {
            return false;
        };
        let mtm = self.mtm();
        let no_modifiers = (event.modifierFlags()
            & (objc2_app_kit::NSEventModifierFlags::Command
                | objc2_app_kit::NSEventModifierFlags::Option
                | objc2_app_kit::NSEventModifierFlags::Control
                | objc2_app_kit::NSEventModifierFlags::Shift))
            .is_empty();
        match event.keyCode() {
            ESCAPE_KEY_CODE => {}
            DELETE_KEY_CODE | FORWARD_DELETE_KEY_CODE if no_modifiers && !extra => {
                crate::app::menu_shortcuts::set(&command, None, mtm);
            }
            DELETE_KEY_CODE | FORWARD_DELETE_KEY_CODE if no_modifiers => {}
            _ => {
                let Some(shortcut) = crate::app::menu_shortcuts::shortcut_from_event(event)
                    .filter(Shortcut::is_usable)
                else {
                    // Needs ⌘ or ⌃ (or an F-key): keep listening.
                    objc2_app_kit::NSBeep();
                    return true;
                };
                if !self.free_shortcut(&shortcut, &command) {
                    // Shown in the pane; recording goes on.
                    self.rebuild();
                    return true;
                }
                if extra {
                    crate::app::menu_shortcuts::add_extra(&command, shortcut, mtm);
                } else {
                    crate::app::menu_shortcuts::set(&command, Some(shortcut), mtm);
                }
            }
        }
        *self.ivars().recording.borrow_mut() = None;
        self.ivars().shortcut_conflict.borrow_mut().take();
        self.rebuild();
        true
    }

    /// Makes `shortcut` free for `command`. The first time another command
    /// has it, the conflict is shown and `false` returned; pressing the
    /// same keys again takes it from that command.
    fn free_shortcut(&self, shortcut: &Shortcut, command: &str) -> bool {
        let mtm = self.mtm();
        let Some(owner) = crate::app::menu_shortcuts::owner(shortcut, command, mtm) else {
            self.ivars().shortcut_conflict.borrow_mut().take();
            return true;
        };
        let confirmed = self
            .ivars()
            .shortcut_conflict
            .borrow()
            .as_ref()
            .is_some_and(|conflict| {
                conflict.shortcut == *shortcut && conflict.owner_command == owner.command
            });
        if !confirmed {
            *self.ivars().shortcut_conflict.borrow_mut() = Some(Conflict {
                shortcut: shortcut.clone(),
                owner_command: owner.command.clone(),
                owner_title: owner.title.clone(),
            });
            return false;
        }
        if owner.extras.contains(shortcut) {
            crate::app::menu_shortcuts::remove_extra(shortcut, mtm);
        } else {
            crate::app::menu_shortcuts::set(&owner.command, None, mtm);
        }
        true
    }

    /// After the list was rebuilt for a search, typing goes on in the new
    /// search field.
    pub(super) fn keep_typing_in_shortcut_search(&self) {
        let (Some(window), Some(search)) = (
            self.ivars().window.get(),
            self.ivars().shortcut_search.borrow().clone(),
        ) else {
            return;
        };
        window.makeFirstResponder(Some(&search));
        if let Some(editor) = search.currentEditor() {
            let end = search.stringValue().length();
            editor.setSelectedRange(objc2_foundation::NSRange::new(end, 0));
        }
    }

    /// Settings > Shortcuts > Export…: saves the set to a file.
    pub(super) fn export_shortcuts(&self) {
        let panel = objc2_app_kit::NSSavePanel::savePanel(self.mtm());
        panel.setNameFieldStringValue(&NSString::from_str("wong-shortcuts.json"));
        if panel.runModal() != objc2_app_kit::NSModalResponseOK {
            return;
        }
        if let Some(path) = panel.URL().and_then(|url| url.path()) {
            let _ = std::fs::write(path.to_string(), crate::app::menu_shortcuts::export_text());
        }
    }

    /// Settings > Shortcuts > Import…: replaces the set with a file's.
    pub(super) fn import_shortcuts(&self) {
        let mtm = self.mtm();
        let panel = objc2_app_kit::NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        if panel.runModal() != objc2_app_kit::NSModalResponseOK {
            return;
        }
        let Some(path) = panel.URL().and_then(|url| url.path()) else {
            return;
        };
        let content = std::fs::read_to_string(path.to_string()).unwrap_or_default();
        if !crate::app::menu_shortcuts::import_text(&content, mtm) {
            crate::ui::design::dialog_window::Dialog::titled(Text::SettingsShortcutImportFailed)
                .icon(crate::ui::design::dialog_window::DialogIcon::Warning(
                    "exclamationmark.triangle",
                ))
                .run_modal(mtm);
        }
        self.rebuild();
    }

    /// Apply: replaces the set with the chosen preset's, after asking.
    pub(super) fn apply_shortcut_preset(&self) {
        let mtm = self.mtm();
        let preset = Preset::ALL
            .get(self.ivars().shortcut_preset.get())
            .copied()
            .unwrap_or(Preset::Wong);
        let answer = crate::ui::design::dialog_window::Dialog::new(
            &text(Text::SettingsShortcutPresetConfirm).replace("{preset}", preset_name(preset)),
        )
        .icon(crate::ui::design::dialog_window::DialogIcon::Symbol(
            "command",
        ))
        .confirm(text(Text::SettingsShortcutApplyPreset))
        .cancel()
        .run_modal(mtm);
        if answer.is_confirmed() {
            crate::app::menu_shortcuts::apply_preset(preset, mtm);
            self.rebuild();
        }
    }
}

/// Whether `entry` matches the search text (lower case): its title, menu
/// or one of its shortcuts.
fn matches_query(entry: &crate::app::menu_shortcuts::Entry, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let shortcuts = entry
        .current
        .iter()
        .chain(entry.extras.iter())
        .map(Shortcut::display)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    entry.title.to_lowercase().contains(query)
        || entry.menu.to_lowercase().contains(query)
        || shortcuts.contains(query)
}

/// A preset's name in the pop-up.
fn preset_name(preset: Preset) -> &'static str {
    match preset {
        Preset::Wong => text(Text::SettingsShortcutPresetWong),
        Preset::Chrome => "Chrome",
        Preset::Arc => "Arc",
    }
}

/// One row of the Shortcuts list: a menu's heading or one of its commands.
pub(super) enum ShortcutListItem {
    /// `first` is the list's top heading, which needs no gap above it.
    Heading { menu: String, first: bool },
    /// `first` and `last` say where the command is in its menu's card,
    /// which decides the rounded corners and the separator above it.
    Command {
        entry: crate::app::menu_shortcuts::Entry,
        first: bool,
        last: bool,
    },
}

/// The entries in menu order, with a heading before each menu's first
/// command, like the menu bar.
fn list_items(entries: Vec<crate::app::menu_shortcuts::Entry>) -> Vec<ShortcutListItem> {
    let mut items = Vec::new();
    let mut current_menu: Option<String> = None;
    let mut entries = entries.into_iter().peekable();
    while let Some(entry) = entries.next() {
        let first = current_menu.as_deref() != Some(entry.menu.as_str());
        if first {
            items.push(ShortcutListItem::Heading {
                menu: entry.menu.clone(),
                first: current_menu.is_none(),
            });
            current_menu = Some(entry.menu.clone());
        }
        let last = entries.peek().is_none_or(|next| next.menu != entry.menu);
        items.push(ShortcutListItem::Command { entry, first, last });
    }
    items
}

/// A menu's name over its card, in the section headers' bold, at the
/// cell's bottom so the gap above it stays empty.
fn list_heading(menu: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let heading = controls::label(menu, type_size::BODY, Weight::Bold, mtm);
    heading.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    heading.setTranslatesAutoresizingMaskIntoConstraints(false);
    let cell = NSView::new(mtm);
    cell.addSubview(&heading);
    for constraint in [
        heading
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&cell.leadingAnchor(), space::CARD_INSET),
        heading
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&cell.bottomAnchor(), -space::CARD_INSET),
    ] {
        constraint.setActive(true);
    }
    cell
}

/// One command's piece of its menu's card: the card fill, rounded at the
/// top for the menu's first command and at the bottom for its last, with
/// the separator above every command but the first.
fn card_segment(first: bool, last: bool, mtm: MainThreadMarker) -> Retained<NSView> {
    let segment = ShapeView::new(
        Fill::Solid(palette::CARD),
        Corners::Partial {
            radius: crate::ui::design::radius::GROUPED_CARD,
            top: first,
            bottom: last,
        },
        mtm,
    );
    segment.setTranslatesAutoresizingMaskIntoConstraints(true);
    if !first {
        let line = grouped::separator(CONTENT_WIDTH - 2.0 * space::CARD_INSET, mtm);
        segment.addSubview(&line);
        for constraint in [
            line.topAnchor()
                .constraintEqualToAnchor(&segment.topAnchor()),
            line.leadingAnchor()
                .constraintEqualToAnchor_constant(&segment.leadingAnchor(), space::CARD_INSET),
        ] {
            constraint.setActive(true);
        }
    }
    Retained::into_super(segment)
}

/// `view` at the top of a box as large as the list, so the window keeps
/// its size while a search finds nothing.
fn list_sized(view: &NSView, mtm: MainThreadMarker) -> Retained<NSView> {
    let area = NSView::new(mtm);
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    area.addSubview(view);
    view.leadingAnchor()
        .constraintEqualToAnchor(&area.leadingAnchor())
        .setActive(true);
    view.topAnchor()
        .constraintEqualToAnchor(&area.topAnchor())
        .setActive(true);
    area.widthAnchor()
        .constraintEqualToConstant(CONTENT_WIDTH)
        .setActive(true);
    area.heightAnchor()
        .constraintEqualToConstant(SHORTCUT_LIST_HEIGHT)
        .setActive(true);
    area
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::menu_shortcuts::Entry;

    fn entry(menu: &str, title: &str) -> Entry {
        Entry {
            command: format!("{menu}/{title}"),
            menu: menu.to_string(),
            title: title.to_string(),
            current: None,
            extras: Vec::new(),
            changed: false,
            enabled: true,
        }
    }

    /// What `list_items` made, as "# Menu" (with "first" on the top
    /// heading) and command titles.
    fn outline(items: &[ShortcutListItem]) -> Vec<String> {
        items
            .iter()
            .map(|item| match item {
                ShortcutListItem::Heading { menu, first: true } => format!("# {menu} first"),
                ShortcutListItem::Heading { menu, first: false } => format!("# {menu}"),
                ShortcutListItem::Command { entry, first, last } => format!(
                    "{}{}{}",
                    entry.title,
                    if *first { " ^" } else { "" },
                    if *last { " $" } else { "" }
                ),
            })
            .collect()
    }

    #[test]
    fn a_heading_comes_before_each_menu_and_only_the_top_one_is_first() {
        let items = list_items(vec![
            entry("File", "New Tab"),
            entry("File", "Close Tab"),
            entry("View", "Reload"),
            entry("Window", "Next Tab"),
        ]);
        assert_eq!(
            outline(&items),
            [
                "# File first",
                "New Tab ^",
                "Close Tab $",
                "# View",
                "Reload ^ $",
                "# Window",
                "Next Tab ^ $"
            ]
        );
    }

    #[test]
    fn no_entries_make_no_rows() {
        assert!(list_items(Vec::new()).is_empty());
    }
}
