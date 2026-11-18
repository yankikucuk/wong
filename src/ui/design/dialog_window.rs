//! wong's own dialog window (decision 65/4A, ADR 0043): the card that
//! replaces `NSAlert` everywhere.
//!
//! A dialog is a borderless window drawn as one card in the redesign's
//! tokens (ADR 0040): an optional icon tile, a bold title, a message in
//! the secondary colour, an optional accessory view (a form, the icon
//! grid, a switch) and a row of filled buttons. Each button shows the key
//! that presses it as a keycap inside it ("↩" for the one the dialog
//! leads with, "esc" for the one that changes nothing), the way LookAway's
//! dialogs do.
//!
//! Why not `NSAlert`: an alert's window, title and buttons are drawn by
//! AppKit in the system's look and accent, and AppKit gives the Escape
//! key only to a button titled exactly "Cancel", so in Turkish
//! ("Vazgeç") Escape did nothing until every alert added a workaround.
//! Here the window reads Return and Escape by key code, before any
//! control sees them, so both keys work in every language and keyboard
//! layout without any per-button fix.
//!
//! [`Dialog`] is a builder shaped like the alerts it replaces: a title,
//! a message, buttons in `NSAlert` order (the first is the default), an
//! accessory and the view to focus. It runs either app-modal
//! ([`Dialog::run_modal`], what `NSAlert::runModal` did) or as a sheet
//! on a window ([`Dialog::begin_sheet`], what
//! `beginSheetModalForWindow:completionHandler:` did). Both answer with
//! the [`Answer`] the user gave.

use std::cell::{Cell, RefCell};

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSBackingStoreType, NSButton, NSColor, NSEvent,
    NSEventModifierFlags, NSEventType, NSImage, NSImageView, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSModalResponse, NSResponder, NSStackView,
    NSStackViewDistribution, NSTextAlignment, NSTextField, NSUserInterfaceLayoutOrientation,
    NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use super::colors::{self, Token};
use super::controls::{self, Weight};
use super::palette;
use super::shape::{Corners, Fill, ShapeView};
use super::theme::{dark, light};
use super::tokens::{radius, space, type_size};
use crate::localization::{Text, text};

/// The card's corner radius: as round as LookAway's dialog card, a step
/// rounder than the window's own corner, since the card floats free.
const CARD_RADIUS: f64 = 18.0;
/// Between the card's edge and its content.
const CARD_PADDING: f64 = space::EXTRA_LARGE;
/// The narrowest the content may be: room for two buttons with their
/// keycaps side by side.
const MINIMUM_CONTENT_WIDTH: f64 = 260.0;
/// The icon tile's side and corner, and its symbol's point size.
const ICON_SIZE: f64 = 40.0;
const ICON_RADIUS: f64 = 10.0;
const ICON_SYMBOL_SIZE: f64 = 19.0;
/// A dialog button's height: taller than Settings' 24-point buttons, as
/// LookAway's dialog buttons are, so the keycap fits inside.
pub const BUTTON_HEIGHT: f64 = 32.0;
/// Between two buttons of the row.
const BUTTON_GAP: f64 = space::SMALL;
/// Inside a button, from its edge to the title and to the keycap.
const BUTTON_PADDING: f64 = space::MEDIUM;

/// Key codes of the keys a dialog answers (`kVK_Return`, `kVK_ANSI_KeypadEnter`,
/// `kVK_Escape`). Key codes name physical keys, so they are the same on a
/// Turkish, a US or any other layout.
const RETURN_KEY_CODE: u16 = 36;
const KEYPAD_ENTER_KEY_CODE: u16 = 76;
const ESCAPE_KEY_CODE: u16 = 53;

/// The modal response of the button at index 0; the others follow. Kept
/// clear of AppKit's own responses (`NSModalResponseAbort` and friends),
/// so an aborted session never reads as a button.
const FIRST_BUTTON_RESPONSE: NSModalResponse = 2000;

/// The warning tile's gradient (a caution amber) and the danger tile's
/// (the palette's red, deepening downwards). Only dialogs use them.
const WARNING_TOP: Token = Token {
    dark: dark::WARNING_TILE_TOP,
    light: light::WARNING_TILE_TOP,
};
const WARNING_BOTTOM: Token = Token {
    dark: dark::WARNING_TILE_BOTTOM,
    light: light::WARNING_TILE_BOTTOM,
};
const DANGER_TOP: Token = Token {
    dark: dark::DANGER_TILE_TOP,
    light: light::DANGER_TILE_TOP,
};
const DANGER_BOTTOM: Token = Token {
    dark: dark::DANGER_TILE_BOTTOM,
    light: light::DANGER_TILE_BOTTOM,
};

/// A keycap's outline and glyphs on a coloured (accent or danger) button.
const KEYCAP_ON_FILL_RIM: Token = Token {
    dark: dark::KEYCAP_ON_FILL_RIM,
    light: light::KEYCAP_ON_FILL_RIM,
};
const KEYCAP_ON_FILL_TEXT: Token = Token {
    dark: dark::KEYCAP_ON_FILL_TEXT,
    light: light::KEYCAP_ON_FILL_TEXT,
};

/// What a button does in the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonRole {
    /// The command the dialog leads with: the accent fill, Return.
    Confirm,
    /// A leading command that removes something ("Delete", "Remove"):
    /// the danger fill, Return.
    Destructive,
    /// The answer that changes nothing ("Cancel", "Later", "Don't
    /// Allow"): the quiet control fill, Escape.
    Cancel,
}

impl ButtonRole {
    /// Whether Return presses a button of this role.
    fn is_default(self) -> bool {
        matches!(self, ButtonRole::Confirm | ButtonRole::Destructive)
    }

    /// What pressing a button of this role answers.
    pub fn answer(self) -> Answer {
        if self.is_default() {
            Answer::Confirmed
        } else {
            Answer::Cancelled
        }
    }
}

/// What the user answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The default button (or Return).
    Confirmed,
    /// The cancel button, Escape, or the dialog went away unanswered.
    Cancelled,
}

impl Answer {
    /// Whether the user went ahead: what `== NSAlertFirstButtonReturn`
    /// meant at the call sites this replaces.
    pub fn is_confirmed(self) -> bool {
        self == Answer::Confirmed
    }
}

/// A key the dialog answers by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKey {
    /// Return or the keypad's Enter: the default button.
    Return,
    /// Escape or ⌘.: the cancel button.
    Escape,
}

/// The dialog key a key press is, if any: Return or Enter without ⌘, ⌥
/// or ⌃; Escape without them; and ⌘. (the Mac's other "cancel"), read by
/// the character it types so it works on layouts where "." sits on
/// another key. Pure, so it is unit tested.
pub fn dialog_key(
    key_code: u16,
    characters: &str,
    command: bool,
    other: bool,
) -> Option<DialogKey> {
    if command && !other && characters == "." {
        return Some(DialogKey::Escape);
    }
    if command || other {
        return None;
    }
    match key_code {
        RETURN_KEY_CODE | KEYPAD_ENTER_KEY_CODE => Some(DialogKey::Return),
        ESCAPE_KEY_CODE => Some(DialogKey::Escape),
        _ => None,
    }
}

/// Which button `key` presses among buttons of `roles` (in the order they
/// were added): Return the first default one, Escape the first cancel
/// one. A dialog with a single button (an "OK" that only acknowledges)
/// gives it both keys, since there is nothing else to choose.
pub fn button_for_key(key: DialogKey, roles: &[ButtonRole]) -> Option<usize> {
    if roles.len() == 1 {
        return Some(0);
    }
    let wanted = |role: &ButtonRole| match key {
        DialogKey::Return => role.is_default(),
        DialogKey::Escape => *role == ButtonRole::Cancel,
    };
    roles.iter().position(wanted)
}

/// The keycap a button shows: "↩" on the button Return presses, "esc" on
/// the one Escape presses (a lone button shows "↩").
pub fn keycap_for(index: usize, roles: &[ButtonRole]) -> Option<&'static str> {
    if button_for_key(DialogKey::Return, roles) == Some(index) {
        Some("↩")
    } else if button_for_key(DialogKey::Escape, roles) == Some(index) {
        Some("esc")
    } else {
        None
    }
}

/// The modal response that stands for the button at `index`.
fn response_for(index: usize) -> NSModalResponse {
    FIRST_BUTTON_RESPONSE + index as NSModalResponse
}

/// The answer a modal response stands for: the role of the button it
/// names, or [`Answer::Cancelled`] for anything else (an aborted modal
/// session, a sheet ended by its window closing).
pub fn answer_for_response(response: NSModalResponse, roles: &[ButtonRole]) -> Answer {
    response
        .checked_sub(FIRST_BUTTON_RESPONSE)
        .and_then(|index| usize::try_from(index).ok())
        .and_then(|index| roles.get(index))
        .map_or(Answer::Cancelled, |role| role.answer())
}

/// The order buttons stand in the row, left to right, for buttons added
/// in `NSAlert` order: the first (default) button ends the row on the
/// right, as on every Mac dialog.
fn visual_order(count: usize) -> impl Iterator<Item = usize> {
    (0..count).rev()
}

/// The picture at the top of a dialog.
pub enum DialogIcon {
    /// A white SF Symbol on a tile in the ramp's warm gradient: what the
    /// dialog is about (a workspace, a proxy, a bookmark).
    Symbol(&'static str),
    /// A white symbol on an amber tile: read this before going on.
    Warning(&'static str),
    /// A white symbol on a red tile: this removes something for good.
    Danger(&'static str),
    /// A picture of its own (an extension's icon).
    Image(Retained<NSImage>),
}

/// How the crash journal names a dialog: its title key, or the symbol
/// of its icon when it was made from formatted text (never the text,
/// which can name a site or a workspace).
fn journal_label(title_key: Option<Text>, icon: Option<&DialogIcon>) -> String {
    match (title_key, icon) {
        (Some(key), _) => format!("{key:?}"),
        (
            None,
            Some(
                DialogIcon::Symbol(symbol)
                | DialogIcon::Warning(symbol)
                | DialogIcon::Danger(symbol),
            ),
        ) => {
            format!("untitled key, icon {symbol}")
        }
        (None, Some(DialogIcon::Image(_))) => "untitled key, picture icon".to_string(),
        (None, None) => "untitled key".to_string(),
    }
}

/// A dialog to build and run. See the module documentation.
pub struct Dialog {
    title: String,
    /// The name of the title's `Text` key when the dialog was made with
    /// [`Dialog::titled`]: what the crash journal records, since a
    /// title's text can name a site or a workspace.
    title_key: Option<Text>,
    message: Option<String>,
    icon: Option<DialogIcon>,
    accessory: Option<Retained<NSView>>,
    focus: Option<Retained<NSView>>,
    buttons: Vec<(String, ButtonRole)>,
}

impl Dialog {
    /// A dialog titled `title`, with nothing else yet.
    pub fn new(title: &str) -> Dialog {
        Dialog {
            title: title.to_string(),
            title_key: None,
            message: None,
            icon: None,
            accessory: None,
            focus: None,
            buttons: Vec::new(),
        }
    }

    /// A dialog titled with the interface string `key`.
    pub fn titled(key: Text) -> Dialog {
        Dialog {
            title_key: Some(key),
            ..Dialog::new(text(key))
        }
    }

    /// The text under the title (`NSAlert`'s informative text). Empty
    /// text shows nothing.
    pub fn message(mut self, message: &str) -> Dialog {
        self.message = (!message.is_empty()).then(|| message.to_string());
        self
    }

    /// The picture above the title.
    pub fn icon(mut self, icon: DialogIcon) -> Dialog {
        self.icon = Some(icon);
        self
    }

    /// A view between the message and the buttons (a form, the icon
    /// grid, a switch). It keeps the size its constraints or its frame
    /// give it.
    pub fn accessory(mut self, view: &NSView) -> Dialog {
        self.accessory = Some(view.into());
        self
    }

    /// The view that has the keyboard when the dialog opens. Without
    /// one, the accessory's first editable field has it.
    pub fn focus(mut self, view: &NSView) -> Dialog {
        self.focus = Some(view.into());
        self
    }

    /// Adds a button; the first added is the one the dialog leads with,
    /// as with `NSAlert::addButtonWithTitle`.
    pub fn button(mut self, title: &str, role: ButtonRole) -> Dialog {
        self.buttons.push((title.to_string(), role));
        self
    }

    /// Adds the default button: the accent fill, Return.
    pub fn confirm(self, title: &str) -> Dialog {
        self.button(title, ButtonRole::Confirm)
    }

    /// Adds a default button that removes something: the danger fill,
    /// Return.
    pub fn destructive(self, title: &str) -> Dialog {
        self.button(title, ButtonRole::Destructive)
    }

    /// Adds "Cancel" (in the interface language), pressed by Escape.
    pub fn cancel(self) -> Dialog {
        self.button(text(Text::DialogCancel), ButtonRole::Cancel)
    }

    /// Adds a button titled `title` that answers as Cancel does ("Later",
    /// "Don't Allow"), pressed by Escape.
    pub fn dismiss(self, title: &str) -> Dialog {
        self.button(title, ButtonRole::Cancel)
    }

    /// Shows the dialog app-modal, centred on the screen, and waits for
    /// the answer, as `NSAlert::runModal` did.
    pub fn run_modal(self, mtm: MainThreadMarker) -> Answer {
        let window = self.build(None, mtm);
        let roles = window.ivars().roles.borrow().clone();
        window.center();
        window.setMovableByWindowBackground(true);
        let response = NSApplication::sharedApplication(mtm).runModalForWindow(&window);
        window.orderOut(None);
        answer_for_response(response, &roles)
    }

    /// Shows the dialog as a sheet on `parent` and calls `done` with the
    /// answer once it is closed, as
    /// `beginSheetModalForWindow:completionHandler:` did.
    pub fn begin_sheet(
        self,
        parent: &NSWindow,
        done: impl FnOnce(Answer) + 'static,
        mtm: MainThreadMarker,
    ) {
        let window = self.build(Some(parent), mtm);
        let roles = window.ivars().roles.borrow().clone();
        let done = Cell::new(Some(done));
        // The block keeps the window until the sheet has ended; AppKit
        // lets go of the block after calling it.
        let shown = window.clone();
        let completion = RcBlock::new(move |response: NSModalResponse| {
            shown.orderOut(None);
            if let Some(done) = done.take() {
                done(answer_for_response(response, &roles));
            }
        });
        parent.beginSheet_completionHandler(&window, Some(&completion));
    }

    /// Shows the dialog centred on the screen without any modal session:
    /// the other windows and the menu bar keep working while it is up.
    /// `done` is called with the answer once a button (or Return or
    /// Escape) closes it.
    pub fn show_floating(self, done: impl FnOnce(Answer) + 'static, mtm: MainThreadMarker) {
        let window = self.build(None, mtm);
        let roles = window.ivars().roles.borrow().clone();
        window.setAccessibilityModal(false);
        // The callback keeps the window alive while it is on screen; it is
        // dropped, and the window with it, once the dialog is answered.
        let shown = window.clone();
        *window.ivars().on_answer.borrow_mut() = Some(Box::new(move |response| {
            shown.orderOut(None);
            done(answer_for_response(response, &roles));
        }));
        window.center();
        window.setMovableByWindowBackground(true);
        window.makeKeyAndOrderFront(None);
    }

    /// Builds the window: the card, its content, and the first responder.
    fn build(mut self, parent: Option<&NSWindow>, mtm: MainThreadMarker) -> Retained<DialogWindow> {
        crate::services::crash_journal::note(format!(
            "dialog shown: {}",
            journal_label(self.title_key, self.icon.as_ref())
        ));
        if self.buttons.is_empty() {
            // An alert without buttons has "OK"; so does a dialog.
            self = self.confirm(text(Text::DialogOK));
        }
        let roles: Vec<ButtonRole> = self.buttons.iter().map(|(_, role)| *role).collect();
        let window = DialogWindow::new(roles.clone(), parent, mtm);

        let accessory_width = self.accessory.as_ref().map_or(0.0, |view| {
            view.fittingSize().width.max(view.frame().size.width)
        });
        let buttons: Vec<_> = self
            .buttons
            .iter()
            .enumerate()
            .map(|(index, (title, role))| {
                dialog_button(title, *role, keycap_for(index, &roles), index, &window, mtm)
            })
            .collect();
        let widest_button = buttons
            .iter()
            .map(|(view, _)| view.fittingSize().width.ceil())
            .fold(0.0, f64::max);
        let count = buttons.len() as f64;
        let buttons_width = count * widest_button + (count - 1.0) * BUTTON_GAP;
        let width = content_width(accessory_width, buttons_width);

        let column = NSStackView::new(mtm);
        column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        column.setAlignment(NSLayoutAttribute::CenterX);
        column.setSpacing(space::EXTRA_SMALL);
        column.setEdgeInsets(NSEdgeInsets {
            top: CARD_PADDING,
            left: CARD_PADDING,
            bottom: CARD_PADDING - space::EXTRA_SMALL,
            right: CARD_PADDING,
        });
        column.setTranslatesAutoresizingMaskIntoConstraints(false);
        if let Some(icon) = &self.icon {
            let tile = icon_view(icon, mtm);
            column.addArrangedSubview(&tile);
            column.setCustomSpacing_afterView(space::MEDIUM, &tile);
        }
        let title = wrapping_text(
            &self.title,
            Weight::Bold,
            type_size::TITLE,
            palette::TEXT_PRIMARY,
            width,
            mtm,
        );
        column.addArrangedSubview(&title);
        let mut last: Retained<NSView> = Retained::into_super(Retained::into_super(title));
        if let Some(message) = &self.message {
            let message = wrapping_text(
                message,
                Weight::Regular,
                type_size::BODY,
                palette::TEXT_SECONDARY,
                width,
                mtm,
            );
            column.addArrangedSubview(&message);
            last = Retained::into_super(Retained::into_super(message));
        }
        if let Some(accessory) = &self.accessory {
            column.setCustomSpacing_afterView(space::LARGE, &last);
            column.addArrangedSubview(accessory);
            last = accessory.clone();
        }
        column.setCustomSpacing_afterView(space::EXTRA_LARGE - space::EXTRA_SMALL, &last);

        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setDistribution(NSStackViewDistribution::FillEqually);
        row.setSpacing(BUTTON_GAP);
        for index in visual_order(buttons.len()) {
            row.addArrangedSubview(&buttons[index].0);
        }
        row.widthAnchor()
            .constraintEqualToConstant(width)
            .setActive(true);
        column.addArrangedSubview(&row);
        column.setCustomSpacing_afterView(0.0, &row);

        let card = ShapeView::new(
            Fill::Solid(palette::CARD),
            Corners::Radius(CARD_RADIUS),
            mtm,
        );
        card.set_rim(Some((palette::SIDEBAR_RIM, colors::HAIRLINE_WIDTH)));
        card.addSubview(&column);
        for constraint in [
            column
                .topAnchor()
                .constraintEqualToAnchor(&card.topAnchor()),
            column
                .bottomAnchor()
                .constraintEqualToAnchor(&card.bottomAnchor()),
            column
                .leadingAnchor()
                .constraintEqualToAnchor(&card.leadingAnchor()),
            column
                .trailingAnchor()
                .constraintEqualToAnchor(&card.trailingAnchor()),
        ] {
            constraint.setActive(true);
        }
        window.setContentView(Some(&card));
        let size = column.fittingSize();
        window.setContentSize(NSSize::new(
            (width + 2.0 * CARD_PADDING).max(size.width),
            size.height,
        ));
        // A borderless window's shadow follows what is drawn in it: draw
        // the card once so the shadow takes its rounded shape.
        window.displayIfNeeded();
        window.invalidateShadow();

        window.setAccessibilityLabel(Some(&NSString::from_str(&self.title)));
        let focus = self
            .focus
            .clone()
            .or_else(|| self.accessory.as_deref().and_then(first_editable_field));
        if let Some(focus) = focus {
            window.setInitialFirstResponder(Some(&focus));
            window.makeFirstResponder(Some(&focus));
        }
        window
    }
}

/// How wide a dialog's content is: room for the accessory and the
/// buttons side by side, and at least [`MINIMUM_CONTENT_WIDTH`], so a
/// long message wraps into a card about as wide as a system alert.
fn content_width(accessory_width: f64, buttons_width: f64) -> f64 {
    accessory_width
        .max(buttons_width)
        .max(MINIMUM_CONTENT_WIDTH)
        .ceil()
}

/// What a dialog shown with [`Dialog::show_floating`] does with the
/// modal response of the button that closed it.
type AnswerHandler = Box<dyn FnOnce(NSModalResponse)>;

/// What the dialog window keeps: the role of each button (in the order
/// they were added), the window it is a sheet on, if any, and whether it
/// has been answered (a second click while it closes does nothing).
pub struct DialogIvars {
    roles: RefCell<Vec<ButtonRole>>,
    parent: Weak<NSWindow>,
    is_sheet: bool,
    answered: Cell<bool>,
    /// Set by [`Dialog::show_floating`]: what to do with the answer of a
    /// dialog shown without a modal session or a sheet.
    on_answer: RefCell<Option<AnswerHandler>>,
}

define_class!(
    /// The borderless window a dialog is drawn in. It becomes key (a
    /// borderless window does not by default), answers Return and Escape
    /// itself, and receives its buttons' clicks.
    // SAFETY: NSWindow allows subclassing; the ivars hold plain values
    // and a weak reference, and there is no Drop impl.
    #[unsafe(super(NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongDialogWindow"]
    #[ivars = DialogIvars]
    pub struct DialogWindow;

    impl DialogWindow {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }

        /// Return and Escape are read here, before the field editor or a
        /// control sees them: a text field would otherwise take Return as
        /// "end editing" and Escape as "complete", and AppKit's own
        /// Escape handling looks for a button titled "Cancel".
        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            if event.r#type() == NSEventType::KeyDown && !self.is_composing() {
                let flags = event.modifierFlags();
                let command = flags.contains(NSEventModifierFlags::Command);
                let other = flags.intersects(
                    NSEventModifierFlags::Option | NSEventModifierFlags::Control,
                );
                let characters = event
                    .charactersIgnoringModifiers()
                    .map(|characters| characters.to_string())
                    .unwrap_or_default();
                let key = dialog_key(event.keyCode(), &characters, command, other);
                let button = key.and_then(|key| {
                    button_for_key(key, &self.ivars().roles.borrow())
                });
                if let Some(index) = button {
                    self.answer(index);
                    return;
                }
            }
            let _: () = unsafe { msg_send![super(self), sendEvent: event] };
        }

        /// A click on one of the buttons; its tag is its index.
        #[unsafe(method(wongDialogButton:))]
        fn button_pressed(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.answer(index);
            }
        }
    }
);

impl DialogWindow {
    fn new(
        roles: Vec<ButtonRole>,
        parent: Option<&NSWindow>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DialogIvars {
            roles: RefCell::new(roles),
            parent: parent.map_or_else(Weak::default, Weak::from),
            is_sheet: parent.is_some(),
            answered: Cell::new(false),
            on_answer: RefCell::new(None),
        });
        let window: Retained<Self> = unsafe {
            msg_send![
                super(this),
                initWithContentRect: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(MINIMUM_CONTENT_WIDTH, 120.0)),
                styleMask: NSWindowStyleMask::Borderless,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        // Rust owns the window; AppKit must not release it on close.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(true);
        window.setAutorecalculatesKeyViewLoop(true);
        window.setAccessibilityRole(Some(unsafe { objc2_app_kit::NSAccessibilityWindowRole }));
        window
            .setAccessibilitySubrole(Some(unsafe { objc2_app_kit::NSAccessibilityDialogSubrole }));
        window.setAccessibilityModal(true);
        window
    }

    /// Ends the dialog with the button at `index`.
    fn answer(&self, index: usize) {
        if self.ivars().answered.replace(true) {
            return;
        }
        let response = response_for(index);
        let on_answer = self.ivars().on_answer.borrow_mut().take();
        if let Some(on_answer) = on_answer {
            on_answer(response);
        } else if self.ivars().is_sheet {
            match self.ivars().parent.load() {
                Some(parent) => parent.endSheet_returnCode(self, response),
                None => self.orderOut(None),
            }
        } else {
            NSApplication::sharedApplication(self.mtm()).stopModalWithCode(response);
        }
    }

    /// Whether an input method is composing text in the focused field
    /// (Japanese, Chinese, Korean): Return and Escape then belong to it,
    /// to confirm or cancel the composition, not to the dialog.
    fn is_composing(&self) -> bool {
        let Some(responder) = self.firstResponder() else {
            return false;
        };
        let Some(editor) = responder.downcast_ref::<objc2_app_kit::NSTextView>() else {
            return false;
        };
        objc2_app_kit::NSTextInputClient::hasMarkedText(editor)
    }
}

/// The first editable text field in `view` and its subviews, depth
/// first: what has the keyboard when the dialog names nothing else.
fn first_editable_field(view: &NSView) -> Option<Retained<NSView>> {
    if let Some(field) = view.downcast_ref::<NSTextField>()
        && field.isEditable()
        && field.isEnabled()
    {
        return Some(objc2::Message::retain(view));
    }
    view.subviews()
        .iter()
        .find_map(|child| first_editable_field(&child))
}

/// A label that wraps at `width`, centred, as the dialog's title and
/// message are.
fn wrapping_text(
    content: &str,
    weight: Weight,
    size: f64,
    colour: Token,
    width: f64,
    mtm: MainThreadMarker,
) -> Retained<NSTextField> {
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(content), mtm);
    label.setFont(Some(&controls::font(size, weight)));
    label.setTextColor(Some(&colour.color()));
    label.setAlignment(NSTextAlignment::Center);
    label.setSelectable(false);
    label.setPreferredMaxLayoutWidth(width);
    label
        .widthAnchor()
        .constraintLessThanOrEqualToConstant(width)
        .setActive(true);
    label
}

/// The icon at the top: a tile for a symbol, or the picture itself.
/// Decoration only: the title says what the dialog is about.
fn icon_view(icon: &DialogIcon, mtm: MainThreadMarker) -> Retained<NSView> {
    let (top, bottom, symbol) = match icon {
        DialogIcon::Image(image) => {
            let view = NSImageView::imageViewWithImage(image, mtm);
            view.setTranslatesAutoresizingMaskIntoConstraints(false);
            view.setAccessibilityElement(false);
            for constraint in [
                view.widthAnchor().constraintEqualToConstant(ICON_SIZE),
                view.heightAnchor().constraintEqualToConstant(ICON_SIZE),
            ] {
                constraint.setActive(true);
            }
            return Retained::into_super(Retained::into_super(view));
        }
        // LookAway's dialog tile: the ramp's coral at the top, its pink
        // at the bottom.
        DialogIcon::Symbol(symbol) => (palette::RAMP[6].top, palette::RAMP[1].bottom, *symbol),
        DialogIcon::Warning(symbol) => (WARNING_TOP, WARNING_BOTTOM, *symbol),
        DialogIcon::Danger(symbol) => (DANGER_TOP, DANGER_BOTTOM, *symbol),
    };
    let tile = ShapeView::new(
        Fill::Gradient { top, bottom },
        Corners::Radius(ICON_RADIUS),
        mtm,
    );
    let image = controls::tinted_symbol_image(
        symbol,
        ICON_SYMBOL_SIZE,
        Weight::Semibold,
        &palette::ON_TILE.color(),
    );
    let glyph = NSImageView::imageViewWithImage(&image, mtm);
    glyph.setTranslatesAutoresizingMaskIntoConstraints(false);
    glyph.setAccessibilityElement(false);
    tile.addSubview(&glyph);
    tile.setAccessibilityElement(false);
    for constraint in [
        tile.widthAnchor().constraintEqualToConstant(ICON_SIZE),
        tile.heightAnchor().constraintEqualToConstant(ICON_SIZE),
        glyph
            .centerXAnchor()
            .constraintEqualToAnchor(&tile.centerXAnchor()),
        glyph
            .centerYAnchor()
            .constraintEqualToAnchor(&tile.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(tile)
}

/// One button of the row: the fill of its role, its title on the left
/// and its keycap, if any, on the right; a see-through button over all
/// of it takes the click, the keyboard focus and VoiceOver. Returns the
/// view to lay out and the button.
fn dialog_button(
    title: &str,
    role: ButtonRole,
    keycap: Option<&str>,
    index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    let (fill, words, on_colour) = match role {
        ButtonRole::Confirm => (palette::ACCENT, palette::ON_ACCENT, true),
        ButtonRole::Destructive => (palette::DANGER, palette::ON_ACCENT, true),
        ButtonRole::Cancel => (palette::CONTROL, palette::TEXT_PRIMARY, false),
    };
    let surface = ShapeView::new(Fill::Solid(fill), Corners::Radius(radius::CONTROL), mtm);
    let weight = if role.is_default() {
        Weight::Semibold
    } else {
        Weight::Regular
    };
    let label = controls::label(title, type_size::BODY, weight, mtm);
    label.setTextColor(Some(&words.color()));
    label.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
    label.setAccessibilityElement(false);
    let line = NSStackView::new(mtm);
    line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    line.setSpacing(space::SMALL);
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    line.addArrangedSubview(&label);
    let spacer = NSView::new(mtm);
    spacer.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    line.addArrangedSubview(&spacer);
    if let Some(keys) = keycap {
        line.addArrangedSubview(&button_keycap(keys, on_colour, mtm));
    }
    surface.addSubview(&line);

    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(""),
            Some(target),
            Some(sel!(wongDialogButton:)),
            mtm,
        )
    };
    button.setTransparent(true);
    button.setTag(index as isize);
    button.setAccessibilityLabel(Some(&NSString::from_str(title)));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    surface.addSubview(&button);
    for constraint in [
        surface
            .heightAnchor()
            .constraintEqualToConstant(BUTTON_HEIGHT),
        line.leadingAnchor()
            .constraintEqualToAnchor_constant(&surface.leadingAnchor(), BUTTON_PADDING),
        line.trailingAnchor()
            .constraintEqualToAnchor_constant(&surface.trailingAnchor(), -space::TIGHT),
        line.centerYAnchor()
            .constraintEqualToAnchor(&surface.centerYAnchor()),
        button
            .topAnchor()
            .constraintEqualToAnchor(&surface.topAnchor()),
        button
            .bottomAnchor()
            .constraintEqualToAnchor(&surface.bottomAnchor()),
        button
            .leadingAnchor()
            .constraintEqualToAnchor(&surface.leadingAnchor()),
        button
            .trailingAnchor()
            .constraintEqualToAnchor(&surface.trailingAnchor()),
    ] {
        constraint.setActive(true);
    }
    (Retained::into_super(surface), button)
}

/// A keycap inside a button: the palette's keycap on a quiet fill, a
/// white one on the accent or danger fill. VoiceOver skips it; the
/// button's title is what it reads.
fn button_keycap(keys: &str, on_colour: bool, mtm: MainThreadMarker) -> Retained<NSView> {
    let cap = controls::keycap(keys, mtm);
    cap.setAccessibilityElement(false);
    if on_colour {
        if let Some(shape) = cap.downcast_ref::<ShapeView>() {
            shape.set_rim(Some((KEYCAP_ON_FILL_RIM, colors::HAIRLINE_WIDTH)));
        }
        for child in cap.subviews().iter() {
            if let Some(glyphs) = child.downcast_ref::<NSTextField>() {
                glyphs.setTextColor(Some(&KEYCAP_ON_FILL_TEXT.color()));
            }
        }
    }
    cap
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIRM_AND_CANCEL: [ButtonRole; 2] = [ButtonRole::Confirm, ButtonRole::Cancel];

    #[test]
    fn return_and_escape_are_read_by_key_code_whatever_the_layout() {
        assert_eq!(dialog_key(36, "\r", false, false), Some(DialogKey::Return));
        assert_eq!(
            dialog_key(76, "\u{3}", false, false),
            Some(DialogKey::Return)
        );
        // Escape types U+001B on every layout, but the key code decides.
        assert_eq!(
            dialog_key(53, "\u{1b}", false, false),
            Some(DialogKey::Escape)
        );
        assert_eq!(dialog_key(53, "", false, false), Some(DialogKey::Escape));
        // Other keys belong to the fields.
        assert_eq!(dialog_key(0, "a", false, false), None);
        assert_eq!(dialog_key(48, "\t", false, false), None);
    }

    #[test]
    fn command_period_cancels_on_any_layout() {
        // US layout: "." is key 47; Turkish Q: "." is key 44.
        assert_eq!(dialog_key(47, ".", true, false), Some(DialogKey::Escape));
        assert_eq!(dialog_key(44, ".", true, false), Some(DialogKey::Escape));
        // ⌘↩ and ⌥⎋ are not the dialog's.
        assert_eq!(dialog_key(36, "\r", true, false), None);
        assert_eq!(dialog_key(53, "\u{1b}", false, true), None);
    }

    #[test]
    fn return_presses_the_default_and_escape_the_cancel_button() {
        assert_eq!(
            button_for_key(DialogKey::Return, &CONFIRM_AND_CANCEL),
            Some(0)
        );
        assert_eq!(
            button_for_key(DialogKey::Escape, &CONFIRM_AND_CANCEL),
            Some(1)
        );
        let delete = [ButtonRole::Destructive, ButtonRole::Cancel];
        assert_eq!(button_for_key(DialogKey::Return, &delete), Some(0));
        assert_eq!(button_for_key(DialogKey::Escape, &delete), Some(1));
    }

    #[test]
    fn a_lone_button_answers_both_keys() {
        let ok = [ButtonRole::Confirm];
        assert_eq!(button_for_key(DialogKey::Return, &ok), Some(0));
        assert_eq!(button_for_key(DialogKey::Escape, &ok), Some(0));
        assert_eq!(keycap_for(0, &ok), Some("↩"));
    }

    #[test]
    fn keycaps_name_the_key_of_each_button() {
        assert_eq!(keycap_for(0, &CONFIRM_AND_CANCEL), Some("↩"));
        assert_eq!(keycap_for(1, &CONFIRM_AND_CANCEL), Some("esc"));
    }

    #[test]
    fn roles_answer_as_the_alerts_they_replace() {
        assert_eq!(ButtonRole::Confirm.answer(), Answer::Confirmed);
        assert_eq!(ButtonRole::Destructive.answer(), Answer::Confirmed);
        assert_eq!(ButtonRole::Cancel.answer(), Answer::Cancelled);
        assert!(Answer::Confirmed.is_confirmed());
        assert!(!Answer::Cancelled.is_confirmed());
    }

    #[test]
    fn responses_map_back_to_their_buttons() {
        assert_eq!(
            answer_for_response(response_for(0), &CONFIRM_AND_CANCEL),
            Answer::Confirmed
        );
        assert_eq!(
            answer_for_response(response_for(1), &CONFIRM_AND_CANCEL),
            Answer::Cancelled
        );
        // AppKit's own responses (abort, stop, continue) and unknown
        // buttons are never a confirmation.
        for response in [-1001, -1000, -1002, 0, 1, response_for(2)] {
            assert_eq!(
                answer_for_response(response, &CONFIRM_AND_CANCEL),
                Answer::Cancelled
            );
        }
    }

    #[test]
    fn the_default_button_ends_the_row_on_the_right() {
        assert_eq!(visual_order(2).collect::<Vec<_>>(), vec![1, 0]);
        assert_eq!(visual_order(1).collect::<Vec<_>>(), vec![0]);
    }

    #[test]
    fn content_is_as_wide_as_its_widest_part() {
        assert_eq!(content_width(0.0, 120.0), MINIMUM_CONTENT_WIDTH);
        assert_eq!(content_width(316.0, 200.0), 316.0);
        assert_eq!(content_width(520.0, 200.0), 520.0);
        assert_eq!(content_width(0.0, 400.0), 400.0);
    }
}
