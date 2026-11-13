//! The Shortcuts pane: every menu command with its shortcut, and
//! recording a new one.

use super::*;

/// The shortcut list: command names, shortcut buttons, visible height.
pub(super) const SHORTCUT_TITLE_WIDTH: f64 = 230.0;

pub(super) const SHORTCUT_BUTTON_WIDTH: f64 = 96.0;

pub(super) const SHORTCUT_LIST_HEIGHT: f64 = 380.0;

/// Key codes the recorder treats specially.
pub(super) const ESCAPE_KEY_CODE: u16 = 53;

pub(super) const DELETE_KEY_CODE: u16 = 51;

pub(super) const FORWARD_DELETE_KEY_CODE: u16 = 117;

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
    /// Keyboard shortcuts (decision 39): every menu command with its
    /// shortcut. Clicking a shortcut records a new one; ↺ goes back to the
    /// built-in one.
    pub(super) fn shortcuts_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        list.setSpacing(space::HAIRLINE);
        let recording = self
            .ivars()
            .recording
            .borrow()
            .as_ref()
            .map(|(command, _)| command.clone());
        let mut current_menu = String::new();
        for entry in crate::app::menu_shortcuts::entries(mtm) {
            if entry.menu != current_menu {
                // A heading per menu, like the menu bar.
                let heading = NSTextField::labelWithString(&NSString::from_str(&entry.menu), mtm);
                heading.setFont(Some(&NSFont::boldSystemFontOfSize(11.0)));
                heading.setTextColor(Some(&NSColor::secondaryLabelColor()));
                if !current_menu.is_empty() {
                    list.setCustomSpacing_afterView(
                        10.0,
                        &list.arrangedSubviews().lastObject().unwrap(),
                    );
                }
                list.addArrangedSubview(&heading);
                current_menu = entry.menu.clone();
            }
            let title = NSTextField::labelWithString(&NSString::from_str(&entry.title), mtm);
            title.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingHead);
            title
                .widthAnchor()
                .constraintEqualToConstant(SHORTCUT_TITLE_WIDTH)
                .setActive(true);
            if entry.changed {
                title.setFont(Some(&NSFont::boldSystemFontOfSize(13.0)));
            }
            let shown = if recording.as_deref() == Some(entry.command.as_str()) {
                text(Text::SettingsShortcutRecording).to_string()
            } else {
                entry
                    .current
                    .as_ref()
                    .map_or_else(|| "—".to_string(), |shortcut| shortcut.display())
            };
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(&shown),
                    Some(self),
                    Some(sel!(recordShortcut:)),
                    mtm,
                )
            };
            button.setIdentifier(Some(&NSString::from_str(&entry.command)));
            button.setControlSize(objc2_app_kit::NSControlSize::Small);
            button
                .widthAnchor()
                .constraintEqualToConstant(SHORTCUT_BUTTON_WIDTH)
                .setActive(true);
            name_row_button(&button, Text::SettingsShortcutChange, &entry.title);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&title);
            row.addArrangedSubview(&button);
            if entry.changed {
                let reset = unsafe {
                    NSButton::buttonWithTitle_target_action(
                        &NSString::from_str("↺"),
                        Some(self),
                        Some(sel!(resetShortcut:)),
                        mtm,
                    )
                };
                reset.setIdentifier(Some(&NSString::from_str(&entry.command)));
                reset.setBordered(false);
                reset.setToolTip(Some(&NSString::from_str(text(Text::SettingsShortcutReset))));
                name_row_button(&reset, Text::SettingsShortcutReset, &entry.title);
                row.addArrangedSubview(&reset);
            }
            list.addArrangedSubview(&row);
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
            .constraintEqualToConstant(list_size.width + 20.0)
            .setActive(true);
        scroll
            .heightAnchor()
            .constraintEqualToConstant(SHORTCUT_LIST_HEIGHT)
            .setActive(true);
        // A stack view is not flipped: start the list at its top.
        let top = (list_size.height - SHORTCUT_LIST_HEIGHT).max(0.0);
        scroll.contentView().scrollToPoint(NSPoint::new(0.0, top));
        scroll.reflectScrolledClipView(&scroll.contentView());

        let reset_all = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsShortcutResetAll)),
                Some(self),
                Some(sel!(resetAllShortcuts:)),
                mtm,
            )
        };
        stacked(
            vec![
                Retained::into_super(scroll),
                into_view(reset_all),
                note(Text::SettingsShortcutsNote, mtm),
            ],
            mtm,
        )
    }

    /// A key press while a shortcut is being recorded. Returns whether it
    /// was used (and must not reach the window).
    pub(super) fn record_key(&self, event: &objc2_app_kit::NSEvent) -> bool {
        let Some(command) = self
            .ivars()
            .recording
            .borrow()
            .as_ref()
            .map(|(command, _)| command.clone())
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
            DELETE_KEY_CODE | FORWARD_DELETE_KEY_CODE if no_modifiers => {
                crate::app::menu_shortcuts::set(&command, None, mtm);
            }
            _ => {
                let Some(shortcut) = crate::app::menu_shortcuts::shortcut_from_event(event)
                    .filter(crate::model::shortcuts::Shortcut::is_usable)
                else {
                    // Needs ⌘ or ⌃ (or an F-key): keep listening.
                    objc2_app_kit::NSBeep();
                    return true;
                };
                if !self.take_shortcut_from_owner(&shortcut, &command) {
                    return true;
                }
                crate::app::menu_shortcuts::set(&command, Some(shortcut), mtm);
            }
        }
        *self.ivars().recording.borrow_mut() = None;
        self.rebuild();
        true
    }

    /// When another command has `shortcut`, asks whether to move it here;
    /// on yes the other command loses it. Returns whether to go on.
    pub(super) fn take_shortcut_from_owner(
        &self,
        shortcut: &crate::model::shortcuts::Shortcut,
        command: &str,
    ) -> bool {
        let mtm = self.mtm();
        let Some(owner) = crate::app::menu_shortcuts::owner(shortcut, command, mtm) else {
            return true;
        };
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(
            &text(Text::SettingsShortcutTaken)
                .replace("{shortcut}", &shortcut.display())
                .replace("{command}", &owner.title),
        ));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::SettingsShortcutUseHere)));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return false;
        }
        crate::app::menu_shortcuts::set(&owner.command, None, mtm);
        true
    }
}
