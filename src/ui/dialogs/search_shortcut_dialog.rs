//! The dialog that adds or edits a search shortcut (project decision 60d,
//! ADR 0039): name, trigger, address and where it applies. Settings >
//! Search opens it; the rules a shortcut must pass are in
//! `model::search_shortcuts`.
//!
//! Like the other dialogs (`design::dialog`), it is a system alert with
//! wong's own fields in it. "Use in" is a pop-up: every container, or
//! only the ones switched on below it. Each container is listed with its
//! mark (its icon in its colour, `container_ui::mark`), and "No container
//! (shared)" is a choice of its own. While "every container" is chosen,
//! the switches are dimmed: they are not read.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSButton, NSControlStateValueOn,
    NSImageView, NSPopUpButton, NSStackView, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSRect, NSString};

use crate::localization::{Text, text};
use crate::model::containers::Container;
use crate::model::search_shortcuts::{SHARED_SCOPE, ShortcutDraft, ShortcutProblem};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{colors, dialog, panel, space, type_size};
use crate::ui::dialogs::container_ui;
use crate::ui::dialogs::library_dialogs::form_with_label_width;
use crate::ui::dialogs::search_engine_dialog;

/// How wide the fields are (`library_dialogs::form` gives every control
/// of a form this width).
const FIELD_WIDTH: f64 = 300.0;

/// Room for the longest label, Turkish "Kullanıldığı yer:".
const LABEL_WIDTH: f64 = 90.0;

/// How visible a container's row is while "every container" is chosen.
const DIMMED_OPACITY: f64 = 0.4;

/// The pop-up's choices, in order.
const EVERY_CONTAINER: isize = 0;
const CHOSEN_CONTAINERS: isize = 1;

/// Holds the scope switches the "Use in" pop-up dims while "every
/// container" is chosen.
pub struct ScopeWatcherIvars {
    switches: Vec<Retained<NSButton>>,
    /// The rows the switches stand in, faded with them: a dimmed switch
    /// alone looked like one that is merely off.
    rows: Vec<Retained<NSView>>,
}

define_class!(
    /// Target of the "Use in" pop-up: dims the container switches while
    /// "every container" is chosen, so it is plain that they do not count.
    // SAFETY: NSObject has no subclassing requirements; the ivars hold
    // retained switches and there is no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongShortcutScopeWatcher"]
    #[ivars = ScopeWatcherIvars]
    struct ScopeWatcher;

    unsafe impl NSObjectProtocol for ScopeWatcher {}

    impl ScopeWatcher {
        #[unsafe(method(scopeChanged:))]
        fn scope_changed(&self, popup: &NSPopUpButton) {
            self.dim_unless(popup.indexOfSelectedItem() == CHOSEN_CONTAINERS);
        }
    }
);

impl ScopeWatcher {
    fn new(
        switches: Vec<Retained<NSButton>>,
        rows: Vec<Retained<NSView>>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ScopeWatcherIvars { switches, rows });
        unsafe { msg_send![super(this), init] }
    }

    fn dim_unless(&self, enabled: bool) {
        for switch in &self.ivars().switches {
            switch.setEnabled(enabled);
        }
        for row in &self.ivars().rows {
            row.setAlphaValue(if enabled { 1.0 } else { DIMMED_OPACITY });
        }
    }
}

/// Whether the dialog adds a shortcut or edits one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Add,
    Edit,
}

/// Asks for a shortcut, starting from `typed` (an existing shortcut, or
/// what was typed before when the dialog comes back after a refused
/// attempt) and saying what was wrong with it (`problem`). `containers`
/// are the containers the scope can name. `None` when cancelled.
pub fn ask(
    purpose: Purpose,
    typed: &ShortcutDraft,
    problem: Option<&ShortcutProblem>,
    containers: &[Container],
    mtm: MainThreadMarker,
) -> Option<ShortcutDraft> {
    let alert = NSAlert::new(mtm);
    let (title, confirm) = match purpose {
        Purpose::Add => (Text::SearchShortcutNewTitle, Text::DialogAdd),
        Purpose::Edit => (Text::SearchShortcutEditTitle, Text::DialogSave),
    };
    alert.setMessageText(&NSString::from_str(text(title)));
    alert.setInformativeText(&NSString::from_str(&match problem {
        Some(problem) => problem_text(problem, typed),
        None => text(Text::SearchShortcutDialogNote).to_string(),
    }));
    alert.addButtonWithTitle(&NSString::from_str(text(confirm)));
    dialog::add_cancel_button(&alert);

    let name = dialog::text_field(&typed.name, None, FIELD_WIDTH, mtm);
    let trigger = dialog::text_field(
        &typed.trigger,
        Some(text(Text::SearchShortcutTriggerExample)),
        FIELD_WIDTH,
        mtm,
    );
    let address = dialog::text_field(
        &typed.url,
        Some(text(Text::SearchEngineAddressExample)),
        FIELD_WIDTH,
        mtm,
    );
    let scope_popup = scope_picker(typed.containers.is_some(), mtm);
    let chosen = typed.containers.clone().unwrap_or_default();
    let (choices_view, choices) = scope_choices(containers, &chosen, mtm);
    let watcher = ScopeWatcher::new(
        choices.iter().map(|(_, switch)| switch.clone()).collect(),
        choices_view.subviews().to_vec(),
        mtm,
    );
    watcher.dim_unless(typed.containers.is_some());
    unsafe {
        scope_popup.setTarget(Some(&watcher));
        scope_popup.setAction(Some(sel!(scopeChanged:)));
    }
    let scope_view: Retained<NSView> = Retained::into_super(Retained::into_super(
        Retained::into_super(scope_popup.clone()),
    ));
    let accessory = form_with_label_width(
        &[
            (Text::SearchEngineName, name.surface),
            (Text::SearchShortcutTrigger, trigger.surface),
            (Text::SearchEngineAddress, address.surface),
            (Text::SearchShortcutScope, scope_view),
            (Text::SearchShortcutScopeList, choices_view),
        ],
        LABEL_WIDTH,
        mtm,
    );
    alert.setAccessoryView(Some(&accessory));
    alert.window().setInitialFirstResponder(Some(&name.input));
    let confirmed = alert.runModal() == NSAlertFirstButtonReturn;
    // The pop-up holds its target weakly; keep the watcher until here.
    drop(watcher);
    if !confirmed {
        return None;
    }
    let containers = (scope_popup.indexOfSelectedItem() == CHOSEN_CONTAINERS).then(|| {
        choices
            .iter()
            .filter(|(_, switch)| switch.state() == NSControlStateValueOn)
            .map(|(id, _)| id.clone())
            .collect()
    });
    Some(ShortcutDraft {
        name: name.input.stringValue().to_string(),
        trigger: trigger.input.stringValue().to_string(),
        url: address.input.stringValue().to_string(),
        containers,
    })
}

/// "Every container" or "Only these", the second chosen when `limited`.
fn scope_picker(limited: bool, mtm: MainThreadMarker) -> Retained<NSPopUpButton> {
    let popup =
        NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
    popup.addItemWithTitle(&NSString::from_str(text(Text::SearchShortcutScopeAll)));
    popup.addItemWithTitle(&NSString::from_str(text(Text::SearchShortcutScopeChosen)));
    popup.selectItemAtIndex(if limited {
        CHOSEN_CONTAINERS
    } else {
        EVERY_CONTAINER
    });
    popup
}

/// One switch per container, each with its mark and name, then "No
/// container (shared)"; the ones in `chosen` are on. Returns the column
/// for the form and each switch with the scope id it stands for.
fn scope_choices(
    containers: &[Container],
    chosen: &[String],
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Vec<(String, Retained<NSButton>)>) {
    let column = NSStackView::new(mtm);
    column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    column.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    column.setSpacing(space::EXTRA_SMALL);
    let mut switches = Vec::new();
    let entries = containers
        .iter()
        .map(|container| {
            (
                container.id.clone(),
                container.name.clone(),
                Some(container),
            )
        })
        .chain(std::iter::once((
            SHARED_SCOPE.to_string(),
            text(Text::SettingsSharedStore).to_string(),
            None,
        )));
    for (id, name, container) in entries {
        let on = chosen.iter().any(|chosen| chosen.eq_ignore_ascii_case(&id));
        let switch = panel::quiet_switch(on, &colors::ACCENT.color(), &name, mtm);
        switch.setToolTip(None);
        let mark: Retained<NSView> = match container {
            Some(container) => Retained::into_super(Retained::into_super(
                NSImageView::imageViewWithImage(&container_ui::mark(container), mtm),
            )),
            // The shared store has no mark; the room keeps names aligned.
            None => NSView::new(mtm),
        };
        mark.setTranslatesAutoresizingMaskIntoConstraints(false);
        mark.widthAnchor()
            .constraintEqualToConstant(container_ui::MARK_SIZE)
            .setActive(true);
        mark.heightAnchor()
            .constraintEqualToConstant(container_ui::MARK_SIZE)
            .setActive(true);
        let label = controls::label(&name, type_size::BODY, Weight::Regular, mtm);
        // VoiceOver reads the switch, which carries the same words.
        label.setAccessibilityElement(false);
        label.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        row.addArrangedSubview(&switch);
        row.addArrangedSubview(&mark);
        row.addArrangedSubview(&label);
        column.addArrangedSubview(&row);
        switches.push((id, switch));
    }
    (Retained::into_super(column), switches)
}

/// What to tell the user about `problem` with what they typed.
pub fn problem_text(problem: &ShortcutProblem, typed: &ShortcutDraft) -> String {
    match problem {
        ShortcutProblem::NameMissing => text(Text::SearchShortcutProblemName).to_string(),
        ShortcutProblem::TriggerMalformed => text(Text::SearchShortcutProblemTrigger).to_string(),
        ShortcutProblem::TriggerTaken(owner) => {
            let trigger = typed.trigger.trim().trim_start_matches('!');
            text(Text::SearchShortcutProblemTriggerTaken)
                .replace("{trigger}", &format!("!{trigger}"))
                .replace("{name}", owner)
        }
        ShortcutProblem::Address(address) => {
            text(search_engine_dialog::problem_text(*address)).to_string()
        }
        ShortcutProblem::NoContainerChosen => {
            text(Text::SearchShortcutProblemNoContainer).to_string()
        }
    }
}
