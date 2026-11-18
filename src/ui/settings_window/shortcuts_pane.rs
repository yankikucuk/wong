//! The Shortcuts pane: every menu command with its shortcuts, and
//! recording new ones (decisions 39 and 50).
//!
//! The pane is not a label/control form: it fills a wider window
//! (decision 55, step S7), so the search field is as wide as the room
//! beside the filter and every row runs from edge to edge, the command's
//! name at the leading end and its shortcuts in columns at the far end.
//! Shortcuts and the small commands are chip buttons, as in the panels.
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
use crate::ui::design::fields;
use objc2::runtime::Sel;

/// Width of a main shortcut's chip, so the chips form a column.
pub(super) const SHORTCUT_BUTTON_WIDTH: f64 = 96.0;
/// Width of the "+" and ↺ columns after it.
const SHORTCUT_SYMBOL_WIDTH: f64 = 22.0;
/// Visible height of the command list.
pub(super) const SHORTCUT_LIST_HEIGHT: f64 = 360.0;
/// Room the list leaves for its scroller.
const SCROLLER_ROOM: f64 = 20.0;

/// How wide the pane's content is: the window less its insets.
fn pane_width() -> f64 {
    Pane::Shortcuts.window_width() - 2.0 * CONTENT_INSET
}

/// A horizontal row as wide as the pane.
fn tool_row(mtm: MainThreadMarker) -> Retained<NSStackView> {
    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(space::SMALL);
    row.widthAnchor()
        .constraintEqualToConstant(pane_width())
        .setActive(true);
    row
}

/// Key codes the recorder treats specially.
pub(super) const ESCAPE_KEY_CODE: u16 = 53;

pub(super) const DELETE_KEY_CODE: u16 = 51;

pub(super) const FORWARD_DELETE_KEY_CODE: u16 = 117;

/// The filter pop-up's choices, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShortcutFilter {
    All,
    Changed,
    Unassigned,
}

impl ShortcutFilter {
    pub(super) const ALL: [ShortcutFilter; 3] = [
        ShortcutFilter::All,
        ShortcutFilter::Changed,
        ShortcutFilter::Unassigned,
    ];

    fn title(self) -> Text {
        match self {
            ShortcutFilter::All => Text::SettingsShortcutFilterAll,
            ShortcutFilter::Changed => Text::SettingsShortcutFilterChanged,
            ShortcutFilter::Unassigned => Text::SettingsShortcutFilterUnassigned,
        }
    }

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
    /// The whole pane: tools, an optional conflict line, the list.
    pub(super) fn shortcuts_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut views = vec![self.shortcut_tools(mtm), self.set_tools(mtm)];
        if let Some(conflict) = self.ivars().shortcut_conflict.borrow().as_ref() {
            let message = text(Text::SettingsShortcutConflict)
                .replace("{shortcut}", &conflict.shortcut.display())
                .replace("{command}", &conflict.owner_title);
            let line = controls::label(&message, type_size::CALLOUT, Weight::Medium, mtm);
            line.setTextColor(Some(&NSColor::systemRedColor()));
            views.push(into_view(line));
        }
        views.push(self.shortcut_rows(mtm));
        views.push(wide_note(Text::SettingsShortcutsNote, mtm));
        stacked(views, mtm)
    }

    /// Search field and filter: the field takes the room the filter
    /// leaves, so its placeholder is never cut.
    fn shortcut_tools(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        // The round's search field: no system bezel and no focus ring in
        // the system accent; an accent outline while it is typed in.
        let search = fields::search_field(&colors::ACCENT.color(), mtm);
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
        let row = tool_row(mtm);
        row.addArrangedSubview(&search_surface);
        row.addArrangedSubview(&filter);
        Retained::into_super(row)
    }

    /// The whole set: a preset and Apply at the leading end; Export…,
    /// Import… and Reset All at the far end.
    fn set_tools(&self, mtm: MainThreadMarker) -> Retained<NSView> {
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
        let row = tool_row(mtm);
        row.addView_inGravity(&presets, objc2_app_kit::NSStackViewGravity::Leading);
        let (apply, _) = self.row_button(
            text(Text::SettingsShortcutApplyPreset),
            sel!(applyShortcutPreset:),
            mtm,
        );
        row.addView_inGravity(&apply, objc2_app_kit::NSStackViewGravity::Leading);
        for (title, action) in [
            (Text::SettingsShortcutExport, sel!(exportShortcuts:)),
            (Text::SettingsShortcutImport, sel!(importShortcuts:)),
            (Text::SettingsShortcutResetAll, sel!(resetAllShortcuts:)),
        ] {
            let (chip, _) = self.row_button(text(title), action, mtm);
            row.addView_inGravity(&chip, objc2_app_kit::NSStackViewGravity::Trailing);
        }
        Retained::into_super(row)
    }

    /// The scrolling list of commands, filtered: a table that builds a
    /// row only when it scrolls into view. Laying out every row at once
    /// (an earlier stack of about 120 rows, each with its chips and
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
            return list_sized(
                &into_view(controls::secondary_label(
                    text(Text::SettingsShortcutNoMatch),
                    type_size::BODY,
                    mtm,
                )),
                mtm,
            );
        }
        let items = list_items(entries);
        let heights = self.measure_list_rows(&items, mtm);
        *self.ivars().shortcut_list.borrow_mut() = items;
        self.ivars().shortcut_row_heights.set(heights);

        let table = objc2_app_kit::NSTableView::new(mtm);
        let column = objc2_app_kit::NSTableColumn::initWithIdentifier(
            objc2_app_kit::NSTableColumn::alloc(mtm),
            &NSString::from_str("command"),
        );
        column.setWidth(pane_width() - SCROLLER_ROOM);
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
        scroll.setDrawsBackground(false);
        scroll.setDocumentView(Some(&table));
        scroll
            .widthAnchor()
            .constraintEqualToConstant(pane_width())
            .setActive(true);
        scroll
            .heightAnchor()
            .constraintEqualToConstant(SHORTCUT_LIST_HEIGHT)
            .setActive(true);
        Retained::into_super(scroll)
    }

    /// The heights of a heading and of a command row, measured once per
    /// list from one sample of each (the table asks for heights without
    /// building rows).
    fn measure_list_rows(&self, items: &[ShortcutListItem], mtm: MainThreadMarker) -> RowHeights {
        let heading = list_heading("—", mtm).fittingSize().height;
        let command = items
            .iter()
            .find_map(|item| match item {
                ShortcutListItem::Command(entry) => Some(entry),
                ShortcutListItem::Heading { .. } => None,
            })
            .map(|entry| self.shortcut_row(entry, None, mtm).fittingSize().height)
            .unwrap_or(heading);
        RowHeights { heading, command }
    }

    /// The table's height for row `index` (`tableView:heightOfRow:`): a
    /// command row plus the stack's old hairline gap, and a heading with
    /// the larger gap that set a menu apart from the one above it.
    pub(super) fn shortcut_list_row_height(&self, index: usize) -> f64 {
        let heights = self.ivars().shortcut_row_heights.get();
        match self.ivars().shortcut_list.borrow().get(index) {
            Some(ShortcutListItem::Heading { first: true, .. }) => {
                heights.heading + space::HAIRLINE
            }
            Some(ShortcutListItem::Heading { first: false, .. }) => {
                heights.heading + space::MEDIUM + space::HAIRLINE
            }
            _ => heights.command + space::HAIRLINE,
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
        let view = match list.get(index)? {
            ShortcutListItem::Heading { menu, .. } => list_heading(menu, mtm),
            ShortcutListItem::Command(entry) => self.shortcut_row(entry, recording.as_ref(), mtm),
        };
        Some(bottom_aligned(&view, mtm))
    }

    /// How many rows the table has (`numberOfRowsInTableView:`).
    pub(super) fn shortcut_list_row_count(&self) -> usize {
        self.ivars().shortcut_list.borrow().len()
    }

    /// One command, as wide as the list: its title at the leading end,
    /// then at the far end any extra shortcuts, the main shortcut, "+"
    /// and ↺. The last three have fixed widths and are always there (↺
    /// unseen for an unchanged command), so they line up down the list.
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
        let shown = if recording_here.is_some_and(|(_, extra)| !extra) {
            text(Text::SettingsShortcutRecording).to_string()
        } else {
            entry
                .current
                .as_ref()
                .map_or_else(|| "—".to_string(), Shortcut::display)
        };
        let (main_chip, main) = self.row_button(&shown, sel!(recordShortcut:), mtm);
        main.setIdentifier(Some(&NSString::from_str(&entry.command)));
        main_chip
            .widthAnchor()
            .constraintEqualToConstant(SHORTCUT_BUTTON_WIDTH)
            .setActive(true);
        name_row_button(&main, Text::SettingsShortcutChange, &entry.title);
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::TIGHT);
        // Fill, not gravity areas: the title stretches and pushes the
        // shortcuts to the far end.
        row.setDistribution(objc2_app_kit::NSStackViewDistribution::Fill);
        row.widthAnchor()
            .constraintEqualToConstant(pane_width() - SCROLLER_ROOM)
            .setActive(true);
        row.addArrangedSubview(&title);
        for extra in &entry.extras {
            let (chip, button) = self.row_button(
                &format!("{} ✕", extra.display()),
                sel!(removeExtraShortcut:),
                mtm,
            );
            button.setIdentifier(Some(&NSString::from_str(
                &serde_json::to_string(extra).unwrap_or_default(),
            )));
            button.setToolTip(Some(&NSString::from_str(
                &text(Text::SettingsShortcutRemoveExtra).replace("{shortcut}", &extra.display()),
            )));
            row.addArrangedSubview(&chip);
        }
        row.addArrangedSubview(&main_chip);
        if recording_here.is_some_and(|(_, extra)| *extra) {
            let (chip, add) = self.row_button(
                text(Text::SettingsShortcutRecording),
                sel!(recordExtraShortcut:),
                mtm,
            );
            add.setIdentifier(Some(&NSString::from_str(&entry.command)));
            row.addArrangedSubview(&chip);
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
        button.setContentTintColor(Some(&colors::TEXT_SECONDARY.color()));
        button
            .widthAnchor()
            .constraintEqualToConstant(SHORTCUT_SYMBOL_WIDTH)
            .setActive(true);
        button
    }

    /// A key press while a shortcut is being recorded. Returns whether it
    /// was used (and must not reach the window).
    pub(super) fn record_key(&self, event: &objc2_app_kit::NSEvent) -> bool {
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
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str(text(
                Text::SettingsShortcutImportFailed,
            )));
            alert.runModal();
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
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(
            &text(Text::SettingsShortcutPresetConfirm).replace("{preset}", preset_name(preset)),
        ));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::SettingsShortcutApplyPreset)));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
        if alert.runModal() == NSAlertFirstButtonReturn {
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
    Heading {
        menu: String,
        first: bool,
    },
    Command(crate::app::menu_shortcuts::Entry),
}

/// Measured heights of the list's two kinds of row; see
/// `measure_list_rows`.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RowHeights {
    heading: f64,
    command: f64,
}

/// The entries in menu order, with a heading before each menu's first
/// command, like the menu bar.
fn list_items(entries: Vec<crate::app::menu_shortcuts::Entry>) -> Vec<ShortcutListItem> {
    let mut items = Vec::new();
    let mut current_menu: Option<String> = None;
    for entry in entries {
        if current_menu.as_deref() != Some(entry.menu.as_str()) {
            items.push(ShortcutListItem::Heading {
                menu: entry.menu.clone(),
                first: current_menu.is_none(),
            });
            current_menu = Some(entry.menu.clone());
        }
        items.push(ShortcutListItem::Command(entry));
    }
    items
}

/// A menu's heading in the list.
fn list_heading(menu: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let heading = controls::secondary_label(menu, type_size::CAPTION, mtm);
    heading.setFont(Some(&controls::font(type_size::CAPTION, Weight::Semibold)));
    into_view(heading)
}

/// Wraps a row in a cell that the table sizes: the row keeps its own
/// height at the cell's bottom, so the extra height of a row (the gap a
/// heading keeps above it) stays empty at the top.
fn bottom_aligned(row: &NSView, mtm: MainThreadMarker) -> Retained<NSView> {
    let cell = NSView::new(mtm);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    cell.addSubview(row);
    row.leadingAnchor()
        .constraintEqualToAnchor(&cell.leadingAnchor())
        .setActive(true);
    row.bottomAnchor()
        .constraintEqualToAnchor_constant(&cell.bottomAnchor(), -space::HAIRLINE)
        .setActive(true);
    cell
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
        .constraintEqualToConstant(pane_width())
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
                ShortcutListItem::Command(entry) => entry.title.clone(),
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
                "New Tab",
                "Close Tab",
                "# View",
                "Reload",
                "# Window",
                "Next Tab"
            ]
        );
    }

    #[test]
    fn no_entries_make_no_rows() {
        assert!(list_items(Vec::new()).is_empty());
    }
}
