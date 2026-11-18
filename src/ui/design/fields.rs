//! Text fields in the round's own look (decision 55, ADR 0034, the sweep):
//! the text sits on a surface in the field colour, and while it is edited
//! the surface is outlined in the accent and the caret takes the accent,
//! as the address field does. The system's bezel and its focus ring (in
//! the system accent) are switched off.
//!
//! AppKit tells a field that it gained the keyboard (`becomeFirstResponder`)
//! and that editing ended (`textDidEndEditing:`) only through methods a
//! subclass overrides, so each kind of field is a small subclass: plain
//! text, a password, a search. They share everything else.
//!
//! [`surface`] puts a field on its surface; [`set_accent`] changes the
//! accent of a field that lives longer than one window state (the find
//! bar, when another workspace is shown).

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSFocusRingType, NSResponder, NSSearchField, NSSearchFieldCell,
    NSSecureTextField, NSTextField, NSTextView, NSTitlePosition, NSView,
};
use objc2_foundation::{MainThreadMarker, NSNotification, NSSize, NSString};

use super::colors;
use super::controls::{self, Weight};
use super::tokens::{radius, space, type_size};

/// How high a field's surface is where nothing else decides it (dialogs,
/// the find bar, Settings): the compact height of the address field.
pub const HEIGHT: f64 = 28.0;

/// The accent a field marks its focus with.
pub struct AccentFieldIvars {
    accent: RefCell<Retained<NSColor>>,
}

/// Declares one field class. Every class has the same three overrides:
/// gaining the keyboard outlines the surface and tints the caret; the end
/// of editing takes the outline away, decided on the next pass of the run
/// loop, because `selectText:` ends editing and starts it again at once.
macro_rules! accent_field_class {
    ($(#[$documentation:meta])* $name:ident, $objc_name:literal, [$($ancestor:path),+]) => {
        define_class!(
            $(#[$documentation])*
            // SAFETY: the text field classes allow subclassing; the
            // ivars hold one retained colour and there is no Drop impl.
            #[unsafe(super($($ancestor),+))]
            #[thread_kind = MainThreadOnly]
            #[name = $objc_name]
            #[ivars = AccentFieldIvars]
            pub struct $name;

            impl $name {
                #[unsafe(method(becomeFirstResponder))]
                fn become_first_responder(&self) -> bool {
                    let became: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
                    if became {
                        show_focus(self, Some(&self.ivars().accent.borrow()));
                    }
                    became
                }

                #[unsafe(method(textDidEndEditing:))]
                fn text_did_end_editing(&self, notification: &NSNotification) {
                    let _: () =
                        unsafe { msg_send![super(self), textDidEndEditing: notification] };
                    let none: Option<&AnyObject> = None;
                    // In the common modes, so the outline also goes while
                    // a modal dialog runs (Tab from a dialog's field to
                    // its icon grid); the default mode alone waits for
                    // the dialog to close.
                    let modes = objc2_foundation::NSArray::from_slice(&[unsafe {
                        objc2_foundation::NSRunLoopCommonModes
                    }]);
                    let _: () = unsafe {
                        msg_send![
                            self,
                            performSelector: sel!(wongFieldIdle),
                            withObject: none,
                            afterDelay: 0.0f64,
                            inModes: &*modes
                        ]
                    };
                }

                #[unsafe(method(wongFieldIdle))]
                fn field_idle(&self) {
                    if self.currentEditor().is_none() {
                        show_focus(self, None);
                    }
                }
            }
        );
    };
}

accent_field_class!(
    /// A one-line text field.
    TextField,
    "WongTextField",
    [NSTextField, objc2_app_kit::NSControl, NSView, NSResponder]
);

accent_field_class!(
    /// A password field: what is typed shows as dots.
    SecureField,
    "WongSecureField",
    [
        NSSecureTextField,
        NSTextField,
        objc2_app_kit::NSControl,
        NSView,
        NSResponder
    ]
);

accent_field_class!(
    /// A search field: the system's, with its clear button, without its
    /// bezel, magnifier and focus ring.
    SearchField,
    "WongSearchField",
    [
        NSSearchField,
        NSTextField,
        objc2_app_kit::NSControl,
        NSView,
        NSResponder
    ]
);

fn ivars(accent: &NSColor) -> AccentFieldIvars {
    AccentFieldIvars {
        accent: RefCell::new(accent.into()),
    }
}

/// A text field holding `value`, marking its focus with `accent`. Put it
/// on its surface with [`surface`].
pub fn text_field(value: &str, accent: &NSColor, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let this = TextField::alloc(mtm).set_ivars(ivars(accent));
    let field: Retained<TextField> = unsafe { msg_send![super(this), init] };
    field.setStringValue(&NSString::from_str(value));
    keep_on_one_line(&field);
    Retained::into_super(field)
}

/// A field made with plain `init` wraps long text onto a second line
/// inside its one-line surface (a long search address in a dialog);
/// this one scrolls sideways instead, as the system's fields do.
fn keep_on_one_line(field: &NSTextField) {
    field.setUsesSingleLineMode(true);
    if let Some(cell) = field.cell() {
        cell.setWraps(false);
        cell.setScrollable(true);
    }
}

/// An empty password field, marking its focus with `accent`.
pub fn secure_field(accent: &NSColor, mtm: MainThreadMarker) -> Retained<NSSecureTextField> {
    let this = SecureField::alloc(mtm).set_ivars(ivars(accent));
    let field: Retained<SecureField> = unsafe { msg_send![super(this), init] };
    keep_on_one_line(&field);
    Retained::into_super(field)
}

/// An empty search field, marking its focus with `accent`.
pub fn search_field(accent: &NSColor, mtm: MainThreadMarker) -> Retained<NSSearchField> {
    let this = SearchField::alloc(mtm).set_ivars(ivars(accent));
    let field: Retained<SearchField> = unsafe { msg_send![super(this), init] };
    // Without its bezel the system's field draws its magnifier over the
    // start of the text. The magnifier goes; the placeholder says what
    // the field searches, and the clear button stays.
    let cell = field
        .cell()
        .and_then(|cell| cell.downcast::<NSSearchFieldCell>().ok());
    if let Some(cell) = cell {
        cell.setSearchButtonCell(None);
    }
    Retained::into_super(field)
}

/// Changes the accent of a field made here; any other field is left
/// alone. The outline of a field being edited follows at once.
pub fn set_accent(field: &NSTextField, accent: &NSColor) {
    let slot = if let Some(field) = field.downcast_ref::<TextField>() {
        &field.ivars().accent
    } else if let Some(field) = field.downcast_ref::<SecureField>() {
        &field.ivars().accent
    } else if let Some(field) = field.downcast_ref::<SearchField>() {
        &field.ivars().accent
    } else {
        return;
    };
    *slot.borrow_mut() = accent.into();
    if field.currentEditor().is_some() {
        show_focus(field, Some(accent));
    }
}

/// The rounded surface `field` sits on: a box `height` high in the field
/// colour, the field inside it without bezel, background or focus ring.
/// While the field is edited the box is outlined in the field's accent.
pub fn surface(field: &NSTextField, height: f64, mtm: MainThreadMarker) -> Retained<NSView> {
    field.setBezeled(false);
    field.setBordered(false);
    field.setDrawsBackground(false);
    field.setFocusRingType(NSFocusRingType::None);
    field.setFont(Some(&controls::font(type_size::BODY, Weight::Regular)));
    field.setTextColor(Some(&colors::TEXT_PRIMARY.color()));
    field.setTranslatesAutoresizingMaskIntoConstraints(false);
    let surface = NSBox::new(mtm);
    surface.setBoxType(NSBoxType::Custom);
    surface.setTitlePosition(NSTitlePosition::NoTitle);
    surface.setContentViewMargins(NSSize::new(0.0, 0.0));
    // Never rounder than a capsule of its own height.
    surface.setCornerRadius(radius::CONTROL.min(radius::capsule(height)));
    surface.setBorderWidth(0.0);
    surface.setFillColor(&colors::FIELD.color());
    surface.setTranslatesAutoresizingMaskIntoConstraints(false);
    surface.addSubview(field);
    for constraint in [
        surface.heightAnchor().constraintEqualToConstant(height),
        field
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&surface.leadingAnchor(), space::SMALL),
        field
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&surface.trailingAnchor(), -space::SMALL),
        field
            .centerYAnchor()
            .constraintEqualToAnchor(&surface.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(surface)
}

/// Outlines the surface of `field` in `accent` and gives the caret that
/// colour; `None` takes the outline away.
fn show_focus(field: &NSTextField, accent: Option<&NSColor>) {
    if let Some(accent) = accent {
        let editor = field
            .currentEditor()
            .and_then(|editor| editor.downcast::<NSTextView>().ok());
        if let Some(editor) = editor {
            editor.setInsertionPointColor(Some(accent));
        }
    }
    // The surface is the box around the field: its parent, or its
    // grandparent when the box put the field into a content view.
    // SAFETY: plain view hierarchy reads on the main thread.
    let mut ancestor = unsafe { field.superview() };
    for _ in 0..2 {
        let Some(view) = ancestor else { return };
        if let Some(surface) = view.downcast_ref::<NSBox>() {
            match accent {
                Some(accent) => {
                    surface.setBorderColor(accent);
                    surface.setBorderWidth(colors::FOCUS_OUTLINE_WIDTH);
                }
                None => surface.setBorderWidth(0.0),
            }
            return;
        }
        ancestor = unsafe { view.superview() };
    }
}
