//! The address field (decision 43, item 1): while it is not being edited it
//! shows only the page's site ("example.com", centred), the way Arc and
//! Safari do; clicking it or ⌘L shows the full address, left-aligned and
//! selected, ready to copy or replace. Leaving the field goes back to the
//! site.
//!
//! The field keeps both forms; `refresh_address_field` in the window
//! controller hands it the page's address.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSColor, NSEvent, NSEventModifierFlags, NSEventType,
    NSFocusRingType, NSLayoutConstraint, NSResponder, NSTextAlignment, NSTextField, NSTextView,
    NSTitlePosition, NSView,
};
use objc2_foundation::{MainThreadMarker, NSNotification, NSSize, NSString};

use crate::localization::{Text, text};
use crate::model::address_input::display_form;
use crate::model::connection_warning::ConnectionWarning;
use crate::ui::design::{self, colors, control_size, radius, space, symbol_size};

/// The insecure-page warning at the field's leading edge (decision 56d)
/// and the two ways the field's text can start: at the surface's edge, or
/// after the warning. Exactly one of the two constraints is active.
struct WarningParts {
    button: Retained<NSButton>,
    text_starts_at_edge: Retained<NSLayoutConstraint>,
    text_starts_after_warning: Retained<NSLayoutConstraint>,
}

/// The page's address and its short form.
#[derive(Default)]
pub struct AddressFieldIvars {
    full: RefCell<String>,
    /// Set from focusing until editing ends. The floating address bar moves
    /// the field into another window before its editor attaches, so "has
    /// an editor" alone would let a page update shorten the text under the
    /// user.
    editing: Cell<bool>,
    /// The shield badge at the field's trailing edge (hidden while
    /// editing, so long addresses have room).
    badge: RefCell<Option<Retained<NSView>>>,
    /// Whether the badge applies to the page (pages without a site, such as
    /// the new tab page, have no shield).
    badge_wanted: Cell<bool>,
    /// The insecure-page warning; set once by [`surface`].
    warning: RefCell<Option<WarningParts>>,
    /// The shown workspace's colour, for the focus outline and the caret;
    /// `None` uses the default accent.
    accent: RefCell<Option<Retained<NSColor>>>,
}

define_class!(
    /// The address field.
    // SAFETY: NSTextField allows subclassing; no Drop impl.
    #[unsafe(super(NSTextField, objc2_app_kit::NSControl, NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongAddressField"]
    #[ivars = AddressFieldIvars]
    pub struct AddressField;

    impl AddressField {
        /// Focus shows the full address, left-aligned, to edit or copy.
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            self.show_full_form();
            set_surface_focused(self, Some(&self.accent()));
            let became: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            self.tint_caret();
            became
        }

        /// Leaving the field shows the site again (unless the user typed
        /// something else, which the controller handles on Enter). Decided
        /// on the next pass of the run loop: `selectText:` ends editing and
        /// starts it again at once, and the new editing must keep the full
        /// address.
        #[unsafe(method(textDidEndEditing:))]
        fn text_did_end_editing(&self, notification: &NSNotification) {
            let _: () = unsafe { msg_send![super(self), textDidEndEditing: notification] };
            let none: Option<&objc2::runtime::AnyObject> = None;
            let _: () = unsafe {
                msg_send![
                    self,
                    performSelector: objc2::sel!(shortenIfIdle),
                    withObject: none,
                    afterDelay: 0.0f64
                ]
            };
        }

        /// ⌘↩ while typing: AppKit offers ⌘-keys to views as key
        /// equivalents and never turns ⌘↩ into the editor's
        /// `insertNewline:`, so the window controller's "open in a new
        /// tab" branch (`handle_address_field_command`) was never reached.
        /// Sent here as `insertNewline:` through the editor, it takes the
        /// same path as ↩ and the controller sees ⌘ held in the event.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            // No early `return`: the macro wraps the body and expects one
            // final value.
            match self.currentEditor().filter(|_| is_command_return(event)) {
                Some(editor) => {
                    let _: () = unsafe {
                        msg_send![&*editor, doCommandBySelector: objc2::sel!(insertNewline:)]
                    };
                    true
                }
                None => unsafe { msg_send![super(self), performKeyEquivalent: event] },
            }
        }

        /// Sent one run loop pass after editing ended: shows the site
        /// again unless editing started anew meanwhile.
        #[unsafe(method(shortenIfIdle))]
        fn shorten_if_idle(&self) {
            if self.currentEditor().is_none() {
                self.ivars().editing.set(false);
                set_surface_focused(self, None);
                self.show_short_form();
            }
        }
    }
);

/// Key codes of Return and the keypad's Enter.
const RETURN_KEY_CODES: [u16; 2] = [36, 76];

/// Whether `event` is ⌘↩ (or ⌘ with keypad Enter) and no other modifier.
fn is_command_return(event: &NSEvent) -> bool {
    let held = event.modifierFlags() & NSEventModifierFlags::DeviceIndependentFlagsMask;
    // Keypad Enter carries the NumericPad flag; it is not a modifier.
    let held = held & !NSEventModifierFlags::NumericPad;
    event.r#type() == NSEventType::KeyDown
        && RETURN_KEY_CODES.contains(&event.keyCode())
        && held == NSEventModifierFlags::Command
}

impl AddressField {
    /// An empty address field; `surface` gives it its look.
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(AddressFieldIvars::default());
        unsafe { msg_send![super(this), init] }
    }

    /// The page's full address; shown short unless being edited.
    pub fn set_address(&self, full: &str) {
        *self.ivars().full.borrow_mut() = full.to_string();
        if !self.ivars().editing.get() && self.currentEditor().is_none() {
            self.show_short_form();
        }
    }

    /// The full address, left-aligned, for editing (⌘L calls this before
    /// focusing the field, which may float in another window first).
    pub fn show_full_form(&self) {
        self.ivars().editing.set(true);
        let full = self.ivars().full.borrow().clone();
        if full.is_empty() {
            return;
        }
        match self.currentEditor() {
            None => self.setStringValue(&NSString::from_str(&full)),
            // Already focused (a new window focuses the field): swap the
            // short form for the full address unless the user typed.
            Some(editor) if editor.string().to_string() == display_form(&full) => {
                editor.setString(&NSString::from_str(&full));
            }
            Some(_) => {}
        }
        self.setAlignment(NSTextAlignment::Left);
        if let Some(badge) = self.ivars().badge.borrow().as_ref() {
            badge.setHidden(true);
        }
    }

    /// The site alone, centred, with the shield where it applies.
    fn show_short_form(&self) {
        let full = self.ivars().full.borrow().clone();
        self.setStringValue(&NSString::from_str(&display_form(&full)));
        self.setAlignment(NSTextAlignment::Center);
        if let Some(badge) = self.ivars().badge.borrow().as_ref() {
            badge.setHidden(!self.ivars().badge_wanted.get());
        }
    }

    /// Shows the badge for pages it applies to (outside editing).
    pub fn set_badge_wanted(&self, wanted: bool) {
        self.ivars().badge_wanted.set(wanted);
        if let Some(badge) = self.ivars().badge.borrow().as_ref() {
            badge.setHidden(!wanted || self.ivars().editing.get());
        }
    }

    /// The accent the field marks its focus with (decision 55): the
    /// window's, which is the shown workspace's colour, a private
    /// window's accent or the default one. `None` falls back to the
    /// default accent.
    pub fn set_accent(&self, accent: Option<Retained<NSColor>>) {
        *self.ivars().accent.borrow_mut() = accent;
    }

    /// The colour of the focus outline and the caret.
    fn accent(&self) -> Retained<NSColor> {
        self.ivars()
            .accent
            .borrow()
            .clone()
            .unwrap_or_else(|| colors::ACCENT.color())
    }

    /// Gives the text caret the accent colour while the field is edited.
    fn tint_caret(&self) {
        let editor = self
            .currentEditor()
            .and_then(|editor| editor.downcast::<NSTextView>().ok());
        if let Some(editor) = editor {
            editor.setInsertionPointColor(Some(&self.accent()));
        }
    }

    /// Shows the insecure-page warning at the field's leading edge, or
    /// takes it away (`None`: the page is not on plain http). The warning
    /// is a symbol only: an outlined triangle in the secondary colour,
    /// and a filled red one when the page has a password field, so the
    /// stronger state does not rest on colour alone. The words "Not
    /// Secure" are its tooltip and spoken label. Unlike the shield it
    /// stays while the address is edited, also in the address palette:
    /// that is when an address is about to be trusted with typing.
    pub fn show_warning(&self, warning: Option<ConnectionWarning>) {
        let parts = self.ivars().warning.borrow();
        let Some(parts) = parts.as_ref() else {
            return;
        };
        // Never both at once: the one that goes is switched off first.
        let (leaving, entering) = match warning {
            Some(_) => (&parts.text_starts_at_edge, &parts.text_starts_after_warning),
            None => (&parts.text_starts_after_warning, &parts.text_starts_at_edge),
        };
        leaving.setActive(false);
        entering.setActive(true);
        parts.button.setHidden(warning.is_none());
        let (symbol, colour) = match warning {
            Some(ConnectionWarning::InsecureWithPassword) => {
                (WARNING_SYMBOL_STRONG, NSColor::systemRedColor())
            }
            Some(ConnectionWarning::Insecure) | None => {
                (WARNING_SYMBOL, colors::TEXT_SECONDARY.color())
            }
        };
        design::controls::set_symbol(
            &parts.button,
            symbol,
            symbol_size::LARGE,
            text(Text::SecurityNotSecure),
        );
        parts.button.setContentTintColor(Some(&colour));
    }

    /// Remembers the shield shown at the field's trailing end (placed by
    /// [`surface`]) so editing can hide it.
    pub fn set_badge(&self, badge: &NSView) {
        *self.ivars().badge.borrow_mut() = Some(badge.retain());
    }
}

/// The field as the plain text field the rest of the window uses.
pub fn as_text_field(field: Retained<AddressField>) -> Retained<NSTextField> {
    Retained::into_super(field)
}

/// The symbol of the insecure-page warning.
pub const WARNING_SYMBOL: &str = "exclamationmark.triangle";
/// The same on a page with a password field (drawn in red).
const WARNING_SYMBOL_STRONG: &str = "exclamationmark.triangle.fill";

/// The rounded surface the address field sits on (decision 50): a box of
/// `control_size::field()` height and `radius::FIELD` corners, with the field
/// (frameless, so its text centres vertically) and the shield inside. The
/// box is filled with the field colour token, which follows light and dark
/// appearance, and has no border; while the field is edited it is outlined
/// in the accent colour (`set_surface_focused`).
///
/// `warning` is the insecure-page warning (decision 56d): an icon button
/// at the leading edge, as far from it as the shield (`badge`) is from the
/// trailing edge, so the site's name stays centred between the two. It
/// starts hidden and the text starts at the surface's edge;
/// [`AddressField::show_warning`] switches between the two.
pub fn surface(
    field: &NSTextField,
    warning: &NSButton,
    badge: &NSView,
    mtm: MainThreadMarker,
) -> Retained<NSBox> {
    field.setBezeled(false);
    field.setDrawsBackground(false);
    field.setFocusRingType(NSFocusRingType::None);
    let surface = NSBox::new(mtm);
    surface.setBoxType(NSBoxType::Custom);
    surface.setTitlePosition(NSTitlePosition::NoTitle);
    surface.setContentViewMargins(NSSize::new(0.0, 0.0));
    surface.setCornerRadius(radius::FIELD);
    surface.setBorderWidth(0.0);
    surface.setFillColor(&colors::FIELD.color());
    field.setTextColor(Some(&colors::TEXT_PRIMARY.color()));
    surface.setTranslatesAutoresizingMaskIntoConstraints(false);
    let Some(content) = surface.contentView() else {
        return surface;
    };
    for view in [field as &NSView, warning, badge] {
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        content.addSubview(view);
    }
    warning.setHidden(true);
    let text_starts_at_edge = field
        .leadingAnchor()
        .constraintEqualToAnchor_constant(&content.leadingAnchor(), space::SMALL);
    let text_starts_after_warning = field
        .leadingAnchor()
        .constraintEqualToAnchor_constant(&warning.trailingAnchor(), space::HAIRLINE);
    text_starts_at_edge.setActive(true);
    if let Some(address_field) = field.downcast_ref::<AddressField>() {
        *address_field.ivars().warning.borrow_mut() = Some(WarningParts {
            button: warning.retain(),
            text_starts_at_edge,
            text_starts_after_warning,
        });
    }
    for constraint in [
        surface
            .heightAnchor()
            .constraintEqualToConstant(control_size::field()),
        warning
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&content.leadingAnchor(), space::HAIRLINE),
        warning
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor()),
        field
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&badge.leadingAnchor(), -space::HAIRLINE),
        field
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor()),
        badge
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&content.trailingAnchor(), -space::HAIRLINE),
        badge
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    surface
}

/// How wide the accent outline of the edited field is.
const FOCUS_OUTLINE_WIDTH: f64 = 1.5;

/// Outlines the field's surface in `accent` while the field is being
/// edited; `None` takes the outline away.
fn set_surface_focused(field: &NSView, accent: Option<&NSColor>) {
    // SAFETY: plain view hierarchy reads on the main thread.
    let surface = unsafe { field.superview().and_then(|content| content.superview()) }
        .and_then(|view| view.downcast::<NSBox>().ok());
    if let Some(surface) = surface {
        match accent {
            Some(accent) => {
                surface.setBorderColor(accent);
                surface.setBorderWidth(FOCUS_OUTLINE_WIDTH);
            }
            None => surface.setBorderWidth(0.0),
        }
    }
}

/// Inside the address palette the panel is the field's surface, so the
/// surface in `address` (the field's container) turns transparent, focus
/// outline included; back home it draws again.
pub fn set_surface_floating(address: &NSView, floating: bool) {
    for view in address.subviews().iter() {
        if let Ok(surface) = view.downcast::<NSBox>() {
            surface.setTransparent(floating);
        }
    }
}
