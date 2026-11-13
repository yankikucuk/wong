//! The Shortcuts pane: every menu command with its shortcuts, and
//! recording new ones (decisions 39 and 50).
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
use objc2::runtime::Sel;

/// The shortcut list: command names, shortcut buttons, visible height.
pub(super) const SHORTCUT_TITLE_WIDTH: f64 = 220.0;

pub(super) const SHORTCUT_BUTTON_WIDTH: f64 = 96.0;

pub(super) const SHORTCUT_LIST_HEIGHT: f64 = 340.0;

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
        let mut views = vec![
            self.shortcut_tools(mtm),
            self.preset_tools(mtm),
            self.file_tools(mtm),
        ];
        if let Some(conflict) = self.ivars().shortcut_conflict.borrow().as_ref() {
            let message = text(Text::SettingsShortcutConflict)
                .replace("{shortcut}", &conflict.shortcut.display())
                .replace("{command}", &conflict.owner_title);
            let line = controls::label(&message, type_size::CALLOUT, Weight::Medium, mtm);
            line.setTextColor(Some(&NSColor::systemRedColor()));
            views.push(into_view(line));
        }
        views.push(self.shortcut_rows(mtm));
        views.push(note(Text::SettingsShortcutsNote, mtm));
        stacked(views, mtm)
    }

    /// Search field and filter.
    fn shortcut_tools(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let search = objc2_app_kit::NSSearchField::new(mtm);
        search.setPlaceholderString(Some(&NSString::from_str(text(
            Text::SettingsShortcutSearch,
        ))));
        search.setStringValue(&NSString::from_str(&self.ivars().shortcut_query.borrow()));
        unsafe {
            search.setTarget(Some(self));
            search.setAction(Some(sel!(shortcutSearchChanged:)));
        }
        search.setSendsSearchStringImmediately(true);
        // Leaves room for the filter pop-up beside it.
        search
            .widthAnchor()
            .constraintEqualToConstant(SHORTCUT_TITLE_WIDTH - 60.0)
            .setActive(true);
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
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        row.addArrangedSubview(&search);
        row.addArrangedSubview(&filter);
        Retained::into_super(row)
    }

    /// A preset and Apply.
    fn preset_tools(&self, mtm: MainThreadMarker) -> Retained<NSView> {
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
        let apply = self.small_button(
            text(Text::SettingsShortcutApplyPreset),
            sel!(applyShortcutPreset:),
            "",
            mtm,
        );
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        row.addArrangedSubview(&presets);
        row.addArrangedSubview(&apply);
        Retained::into_super(row)
    }

    /// Export…, Import…, Reset All.
    fn file_tools(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        for (title, action) in [
            (Text::SettingsShortcutExport, sel!(exportShortcuts:)),
            (Text::SettingsShortcutImport, sel!(importShortcuts:)),
            (Text::SettingsShortcutResetAll, sel!(resetAllShortcuts:)),
        ] {
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(title)),
                    Some(self),
                    Some(action),
                    mtm,
                )
            };
            button.setControlSize(objc2_app_kit::NSControlSize::Small);
            row.addArrangedSubview(&button);
        }
        Retained::into_super(row)
    }

    /// The scrolling list of commands, filtered.
    fn shortcut_rows(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        list.setSpacing(space::HAIRLINE);
        let recording = self
            .ivars()
            .recording
            .borrow()
            .as_ref()
            .map(|recording| (recording.command.clone(), recording.extra));
        let query = self.ivars().shortcut_query.borrow().trim().to_lowercase();
        let filter = ShortcutFilter::ALL
            .get(self.ivars().shortcut_filter.get())
            .copied()
            .unwrap_or(ShortcutFilter::All);
        let mut current_menu = String::new();
        for entry in crate::app::menu_shortcuts::entries(mtm) {
            if !filter.keeps(&entry) || !matches_query(&entry, &query) {
                continue;
            }
            if entry.menu != current_menu {
                // A heading per menu, like the menu bar.
                let heading = controls::secondary_label(&entry.menu, type_size::CAPTION, mtm);
                heading.setFont(Some(&controls::font(type_size::CAPTION, Weight::Semibold)));
                if let (false, Some(last)) = (
                    current_menu.is_empty(),
                    list.arrangedSubviews().lastObject(),
                ) {
                    list.setCustomSpacing_afterView(space::MEDIUM, &last);
                }
                list.addArrangedSubview(&heading);
                current_menu = entry.menu.clone();
            }
            list.addArrangedSubview(&self.shortcut_row(&entry, recording.as_ref(), mtm));
        }
        if list.arrangedSubviews().count() == 0 {
            list.addArrangedSubview(&controls::secondary_label(
                text(Text::SettingsShortcutNoMatch),
                type_size::BODY,
                mtm,
            ));
        }
        let scroll = objc2_app_kit::NSScrollView::new(mtm);
        scroll.setHasVerticalScroller(true);
        scroll.setDrawsBackground(false);
        scroll.setDocumentView(Some(&list));
        list.layoutSubtreeIfNeeded();
        let list_size = list.fittingSize();
        list.setFrameSize(list_size);
        scroll
            .widthAnchor()
            .constraintEqualToConstant(list_size.width.max(SHORTCUT_TITLE_WIDTH * 2.0) + 20.0)
            .setActive(true);
        scroll
            .heightAnchor()
            .constraintEqualToConstant(SHORTCUT_LIST_HEIGHT)
            .setActive(true);
        // A stack view is not flipped: start the list at its top.
        let top = (list_size.height - SHORTCUT_LIST_HEIGHT).max(0.0);
        scroll.contentView().scrollToPoint(NSPoint::new(0.0, top));
        scroll.reflectScrolledClipView(&scroll.contentView());
        Retained::into_super(scroll)
    }

    /// One command: title, main shortcut, extras, "+", ↺.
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
        title
            .widthAnchor()
            .constraintEqualToConstant(SHORTCUT_TITLE_WIDTH)
            .setActive(true);
        let recording_here = recording.filter(|(command, _)| *command == entry.command);
        let shown = if recording_here.is_some_and(|(_, extra)| !extra) {
            text(Text::SettingsShortcutRecording).to_string()
        } else {
            entry
                .current
                .as_ref()
                .map_or_else(|| "—".to_string(), Shortcut::display)
        };
        let main = self.small_button(&shown, sel!(recordShortcut:), &entry.command, mtm);
        main.widthAnchor()
            .constraintEqualToConstant(SHORTCUT_BUTTON_WIDTH)
            .setActive(true);
        name_row_button(&main, Text::SettingsShortcutChange, &entry.title);
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::TIGHT);
        row.addArrangedSubview(&title);
        row.addArrangedSubview(&main);
        for extra in &entry.extras {
            let identifier = serde_json::to_string(extra).unwrap_or_default();
            let chip = self.small_button(
                &format!("{} ✕", extra.display()),
                sel!(removeExtraShortcut:),
                &identifier,
                mtm,
            );
            chip.setBordered(false);
            chip.setToolTip(Some(&NSString::from_str(
                &text(Text::SettingsShortcutRemoveExtra).replace("{shortcut}", &extra.display()),
            )));
            row.addArrangedSubview(&chip);
        }
        let add_title = if recording_here.is_some_and(|(_, extra)| *extra) {
            text(Text::SettingsShortcutRecording)
        } else {
            "+"
        };
        let add = self.small_button(add_title, sel!(recordExtraShortcut:), &entry.command, mtm);
        add.setBordered(add_title != "+");
        add.setToolTip(Some(&NSString::from_str(text(
            Text::SettingsShortcutAddExtra,
        ))));
        name_row_button(&add, Text::SettingsShortcutAddExtra, &entry.title);
        row.addArrangedSubview(&add);
        if entry.changed {
            let reset = self.small_button("↺", sel!(resetShortcut:), &entry.command, mtm);
            reset.setBordered(false);
            reset.setToolTip(Some(&NSString::from_str(text(Text::SettingsShortcutReset))));
            name_row_button(&reset, Text::SettingsShortcutReset, &entry.title);
            row.addArrangedSubview(&reset);
        }
        Retained::into_super(row)
    }

    /// A small push button whose identifier says what it acts on.
    fn small_button(
        &self,
        title: &str,
        action: Sel,
        identifier: &str,
        mtm: MainThreadMarker,
    ) -> Retained<NSButton> {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(title),
                Some(self),
                Some(action),
                mtm,
            )
        };
        button.setIdentifier(Some(&NSString::from_str(identifier)));
        button.setControlSize(objc2_app_kit::NSControlSize::Small);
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
