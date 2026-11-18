//! Option cards (decision 55, ADR 0034 step S7): a choice between a few
//! things that are easier shown than named, as cards side by side, each
//! with a small drawn preview and its name under it. Settings uses them
//! for the tab layout and the density.
//!
//! The chosen card looks like a selected row: the selected-row fill with
//! a hairline and its name in the primary colour. The others are the
//! field colour with their name in the secondary colour. The accent is
//! not used: it marks the caret, the keyboard focus and the active pinned
//! tile only.
//!
//! What a preview shows is decided in `model::option_preview`; this file
//! draws those shapes with the colour tokens, so a preview follows light
//! and dark like the window it miniaturises.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSBezierPath, NSBox, NSBoxType, NSButton, NSStackView, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

use super::colors::{self, Token};
use super::controls::{self, Weight};
use super::tokens::{radius, space, type_size};
use crate::model::option_preview::{self, Part, Preview};

/// What one card offers: its preview and its name.
pub struct CardOption<'a> {
    pub preview: Preview,
    pub name: &'a str,
}

/// A row of option cards. The cards are rebuilt with the window around
/// them, so there is nothing to keep but the view.
pub struct OptionCards;

impl OptionCards {
    /// Cards for `options` side by side, the one at `chosen` shown as
    /// chosen. `label` names the choice for VoiceOver ("Layout"). A click
    /// on a card sends `action` to `target`; the sender is a button whose
    /// tag is the card's position.
    pub fn row(
        options: &[CardOption],
        chosen: usize,
        label: &str,
        action: Sel,
        target: &AnyObject,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        for (position, option) in options.iter().enumerate() {
            let is_chosen = position == chosen;
            row.addArrangedSubview(&card(option, position, is_chosen, action, target, mtm));
        }
        row.setAccessibilityRole(Some(unsafe {
            objc2_app_kit::NSAccessibilityRadioGroupRole
        }));
        row.setAccessibilityLabel(Some(&NSString::from_str(label)));
        Retained::into_super(row)
    }
}

/// One card: the preview, the name under it, and a see-through button
/// over both that takes the click.
fn card(
    option: &CardOption,
    position: usize,
    is_chosen: bool,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let surface = NSBox::new(mtm);
    surface.setBoxType(NSBoxType::Custom);
    surface.setTitlePosition(NSTitlePosition::NoTitle);
    surface.setContentViewMargins(NSSize::new(0.0, 0.0));
    surface.setCornerRadius(radius::ROW);
    if is_chosen {
        surface.setFillColor(&colors::SELECTED_ROW.color());
        surface.setBorderWidth(colors::HAIRLINE_WIDTH);
        surface.setBorderColor(&colors::HAIRLINE.color());
    } else {
        surface.setFillColor(&colors::FIELD.color());
        surface.setBorderWidth(0.0);
    }
    surface.setTranslatesAutoresizingMaskIntoConstraints(false);

    let preview = PreviewView::new(option.preview, mtm);
    let name = controls::label(
        option.name,
        type_size::CALLOUT,
        if is_chosen {
            Weight::Medium
        } else {
            Weight::Regular
        },
        mtm,
    );
    name.setTextColor(Some(
        &if is_chosen {
            colors::TEXT_PRIMARY
        } else {
            colors::TEXT_SECONDARY
        }
        .color(),
    ));
    // The button speaks for the card; the name under the preview would
    // only be read a second time.
    name.setAccessibilityElement(false);

    let button = CardButton::new(is_chosen, action, target, mtm);
    button.setTag(position as isize);
    button.setAccessibilityRole(Some(unsafe {
        objc2_app_kit::NSAccessibilityRadioButtonRole
    }));
    button.setAccessibilityLabel(Some(&NSString::from_str(option.name)));
    button.setAccessibilitySelected(is_chosen);

    for view in [&*preview as &NSView, &*name, &*button] {
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        surface.addSubview(view);
    }
    for constraint in [
        preview
            .topAnchor()
            .constraintEqualToAnchor_constant(&surface.topAnchor(), space::SMALL),
        preview
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&surface.leadingAnchor(), space::SMALL),
        preview
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&surface.trailingAnchor(), -space::SMALL),
        preview
            .widthAnchor()
            .constraintEqualToConstant(option_preview::WIDTH),
        preview
            .heightAnchor()
            .constraintEqualToConstant(option_preview::HEIGHT),
        name.topAnchor()
            .constraintEqualToAnchor_constant(&preview.bottomAnchor(), space::TIGHT),
        name.centerXAnchor()
            .constraintEqualToAnchor(&surface.centerXAnchor()),
        name.bottomAnchor()
            .constraintEqualToAnchor_constant(&surface.bottomAnchor(), -space::SMALL),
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
    Retained::into_super(surface)
}

/// Whether the card the button covers is the chosen one, which decides
/// what its outline goes back to when the keyboard leaves it.
struct CardButtonIvars {
    is_chosen: bool,
}

define_class!(
    /// The see-through button over a card. A see-through button draws no
    /// focus ring, so with full keyboard access a card could be reached
    /// and pressed but not seen as focused. This one outlines its card in
    /// the accent while it has the keyboard (decision 55: the accent
    /// marks the keyboard focus), and puts the card's own outline back
    /// when the keyboard moves on.
    // SAFETY: NSButton allows subclassing; the ivars hold a plain flag.
    #[unsafe(super(NSButton, objc2_app_kit::NSControl, NSView, objc2_app_kit::NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongOptionCardButton"]
    #[ivars = CardButtonIvars]
    struct CardButton;

    impl CardButton {
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            let became: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if became {
                self.outline_card(true);
            }
            became
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            let resigned: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if resigned {
                self.outline_card(false);
            }
            resigned
        }
    }
);

impl CardButton {
    fn new(
        is_chosen: bool,
        action: Sel,
        target: &AnyObject,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(CardButtonIvars { is_chosen });
        let button: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        button.setTitle(&NSString::from_str(""));
        button.setTransparent(true);
        // The card's outline is the focus mark; the system's ring (in the
        // system accent) is not drawn.
        button.setFocusRingType(objc2_app_kit::NSFocusRingType::None);
        unsafe {
            button.setTarget(Some(target));
            button.setAction(Some(action));
        }
        button
    }

    /// Outlines the card in the accent, or gives it back the outline of
    /// its state: a hairline for the chosen card, none for the other.
    fn outline_card(&self, focused: bool) {
        // The card is the box around the button: its parent, or its
        // grandparent, since a box puts its subviews into a content view.
        // SAFETY: plain view hierarchy reads on the main thread.
        let parent = unsafe { self.superview() };
        let grandparent = parent.as_ref().and_then(|view| unsafe { view.superview() });
        let Some(card) = [parent, grandparent]
            .into_iter()
            .flatten()
            .find_map(|view| view.downcast::<NSBox>().ok())
        else {
            return;
        };
        if focused {
            card.setBorderColor(&colors::ACCENT.color());
            card.setBorderWidth(colors::FOCUS_OUTLINE_WIDTH);
        } else if self.ivars().is_chosen {
            card.setBorderColor(&colors::HAIRLINE.color());
            card.setBorderWidth(colors::HAIRLINE_WIDTH);
        } else {
            card.setBorderWidth(0.0);
        }
    }
}

/// The fill and, where the real thing has one, the hairline of a part.
fn tokens_of(part: Part) -> (Token, Option<Token>) {
    match part {
        Part::Window => (colors::WINDOW, Some(colors::HAIRLINE)),
        Part::Card => (colors::CARD, Some(colors::HAIRLINE)),
        Part::Row => (colors::FIELD, None),
        Part::SelectedRow => (colors::SELECTED_ROW, Some(colors::HAIRLINE)),
    }
}

/// What a [`PreviewView`] draws.
pub struct PreviewViewIvars {
    preview: Preview,
}

define_class!(
    /// Draws one preview: the shapes of `model::option_preview`, each in
    /// its part's colour tokens. It draws in `drawRect:`, where a dynamic
    /// colour resolves for the appearance being drawn, so nothing needs
    /// redoing when the appearance changes.
    // SAFETY: NSView allows subclassing; the ivars hold a plain enum.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongOptionPreviewView"]
    #[ivars = PreviewViewIvars]
    struct PreviewView;

    impl PreviewView {
        /// The shapes are measured from the top-left corner.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            // The shapes are measured for a preview of the model's size;
            // a larger view (a choice tile's thumbnail) scales them up.
            let bounds = self.bounds();
            if bounds.size.width > 0.0 && bounds.size.height > 0.0 {
                use objc2_app_kit::NSAffineTransformNSAppKitAdditions;
                let transform = objc2_foundation::NSAffineTransform::transform();
                transform.scaleXBy_yBy(
                    bounds.size.width / option_preview::WIDTH,
                    bounds.size.height / option_preview::HEIGHT,
                );
                transform.concat();
            }
            for shape in option_preview::shapes(self.ivars().preview) {
                let (fill, hairline) = tokens_of(shape.part);
                // Half a point in, so a one-point hairline falls on
                // whole pixels instead of being smeared over two.
                let half = colors::HAIRLINE_WIDTH / 2.0;
                let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    NSRect::new(
                        NSPoint::new(shape.x + half, shape.y + half),
                        NSSize::new(
                            shape.width - colors::HAIRLINE_WIDTH,
                            shape.height - colors::HAIRLINE_WIDTH,
                        ),
                    ),
                    shape.radius,
                    shape.radius,
                );
                fill.color().setFill();
                path.fill();
                if let Some(hairline) = hairline {
                    hairline.color().setStroke();
                    path.setLineWidth(colors::HAIRLINE_WIDTH);
                    path.stroke();
                }
            }
        }
    }
);

/// A drawn preview of `preview` that fills whatever size it is given,
/// for the redesign's choice tiles (`design::choice_tiles`).
pub fn preview_view(preview: Preview, mtm: MainThreadMarker) -> Retained<NSView> {
    Retained::into_super(PreviewView::new(preview, mtm))
}

impl PreviewView {
    fn new(preview: Preview, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(PreviewViewIvars { preview });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        // Decoration: the card's button says what the card is.
        view.setAccessibilityElement(false);
        view
    }
}
