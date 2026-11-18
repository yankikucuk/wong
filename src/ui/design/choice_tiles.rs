//! Thumbnail choice tiles (ADR 0040): LookAway shows a visual choice as
//! pictures side by side, each over its caption. The chosen picture
//! wears a 3-point ring in the accent, 2 points away from its edge, and
//! its caption is semibold in the primary colour; the others' captions
//! are regular and secondary.
//!
//! A thumbnail is a small "wallpaper" in a warm gradient with a drawn
//! miniature of wong on it (`model::option_preview`), so a choice of
//! layout or density reads as a picture of the result.
//!
//! Each tile is one see-through button: a click sends the action with the
//! tile's position as the sender's tag. With full keyboard access the
//! focused tile shows its ring at half strength, since a see-through
//! button draws no focus ring of its own.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSStackView, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSRect, NSString};

use super::colors::{Shade, Token};
use super::controls::{self, Weight};
use super::option_cards;
use super::palette;
use super::shape::{Corners, Fill, ShapeView};
use super::tokens::{radius, space, type_size};
use crate::model::option_preview::Preview;

/// The ring's width around the chosen thumbnail.
pub const RING_WIDTH: f64 = 3.0;
/// The gap between the thumbnail's edge and the ring.
pub const RING_GAP: f64 = 2.0;
/// Between two tiles.
pub const TILE_GAP: f64 = space::LARGE;
/// How tall a thumbnail is for its width: LookAway's tiles are about
/// 183 by 88 points; two tiles side by side are wider, so a little
/// flatter, to keep the height near LookAway's.
const THUMBNAIL_ASPECT: f64 = 0.36;
/// How much of the thumbnail the miniature window covers.
const MINIATURE_SHARE: f64 = 0.72;

/// What one tile offers.
pub struct TileOption<'a> {
    pub preview: Preview,
    /// The caption's first line.
    pub name: &'a str,
}

/// Tiles for `options` side by side across `width` points, the one at
/// `chosen` ringed. `label` names the choice for VoiceOver ("Layout").
pub fn tile_row(
    options: &[TileOption],
    chosen: usize,
    label: &str,
    action: Sel,
    target: &AnyObject,
    width: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let count = options.len().max(1) as f64;
    let tile_width = ((width - TILE_GAP * (count - 1.0)) / count).floor();
    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setAlignment(objc2_app_kit::NSLayoutAttribute::Top);
    row.setSpacing(TILE_GAP);
    for (position, option) in options.iter().enumerate() {
        row.addArrangedSubview(&tile(
            option,
            position,
            position == chosen,
            action,
            target,
            tile_width,
            mtm,
        ));
    }
    row.setAccessibilityRole(Some(unsafe {
        objc2_app_kit::NSAccessibilityRadioGroupRole
    }));
    row.setAccessibilityLabel(Some(&NSString::from_str(label)));
    Retained::into_super(row)
}

/// The wallpaper behind a miniature: from orchid at the top to deep
/// indigo, the redesign's two families meeting.
fn wallpaper() -> Fill {
    Fill::Gradient {
        top: palette::RAMP[1].top,
        bottom: palette::glass::INDIGO_600,
    }
}

/// One tile: the ring, the thumbnail inside it, the caption under it and
/// the see-through button over all.
fn tile(
    option: &TileOption,
    position: usize,
    is_chosen: bool,
    action: Sel,
    target: &AnyObject,
    width: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let ring_inset = RING_WIDTH + RING_GAP;
    let thumbnail_width = width - 2.0 * ring_inset;
    let thumbnail_height = (thumbnail_width * THUMBNAIL_ASPECT).round();

    let ring = ShapeView::new(
        Fill::None,
        Corners::Radius(radius::THUMBNAIL + ring_inset),
        mtm,
    );
    show_ring(&ring, is_chosen, false);
    let thumbnail = ShapeView::new(wallpaper(), Corners::Radius(radius::THUMBNAIL), mtm);
    let miniature = option_cards::preview_view(option.preview, mtm);
    miniature.setTranslatesAutoresizingMaskIntoConstraints(false);
    thumbnail.addSubview(&miniature);
    ring.addSubview(&thumbnail);

    let caption = controls::label(
        option.name,
        type_size::BODY,
        if is_chosen {
            Weight::Semibold
        } else {
            Weight::Regular
        },
        mtm,
    );
    caption.setTextColor(Some(
        &if is_chosen {
            palette::TEXT_PRIMARY
        } else {
            palette::TEXT_SECONDARY
        }
        .color(),
    ));
    caption.setAccessibilityElement(false);
    caption.setTranslatesAutoresizingMaskIntoConstraints(false);

    let button = TileButton::new(ring.clone(), is_chosen, action, target, mtm);
    button.setTag(position as isize);
    button.setAccessibilityRole(Some(unsafe {
        objc2_app_kit::NSAccessibilityRadioButtonRole
    }));
    button.setAccessibilityLabel(Some(&NSString::from_str(option.name)));
    button.setAccessibilitySelected(is_chosen);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);

    let container = NSView::new(mtm);
    container.setTranslatesAutoresizingMaskIntoConstraints(false);
    container.addSubview(&ring);
    container.addSubview(&caption);
    container.addSubview(&button);

    // The miniature window: a share of the thumbnail, in the model's
    // proportions, standing a little low like a window on a desktop.
    let miniature_height = thumbnail_height * MINIATURE_SHARE;
    let miniature_width = miniature_height * crate::model::option_preview::WIDTH
        / crate::model::option_preview::HEIGHT;
    for constraint in [
        container.widthAnchor().constraintEqualToConstant(width),
        ring.topAnchor()
            .constraintEqualToAnchor(&container.topAnchor()),
        ring.leadingAnchor()
            .constraintEqualToAnchor(&container.leadingAnchor()),
        ring.widthAnchor().constraintEqualToConstant(width),
        ring.heightAnchor()
            .constraintEqualToConstant(thumbnail_height + 2.0 * ring_inset),
        thumbnail
            .centerXAnchor()
            .constraintEqualToAnchor(&ring.centerXAnchor()),
        thumbnail
            .centerYAnchor()
            .constraintEqualToAnchor(&ring.centerYAnchor()),
        thumbnail
            .widthAnchor()
            .constraintEqualToConstant(thumbnail_width),
        thumbnail
            .heightAnchor()
            .constraintEqualToConstant(thumbnail_height),
        miniature
            .centerXAnchor()
            .constraintEqualToAnchor(&thumbnail.centerXAnchor()),
        miniature
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&thumbnail.bottomAnchor(), -thumbnail_height * 0.08),
        miniature
            .widthAnchor()
            .constraintEqualToConstant(miniature_width),
        miniature
            .heightAnchor()
            .constraintEqualToConstant(miniature_height),
        caption
            .topAnchor()
            .constraintEqualToAnchor_constant(&ring.bottomAnchor(), space::TIGHT),
        caption
            .centerXAnchor()
            .constraintEqualToAnchor(&container.centerXAnchor()),
        caption
            .bottomAnchor()
            .constraintEqualToAnchor(&container.bottomAnchor()),
        button
            .topAnchor()
            .constraintEqualToAnchor(&container.topAnchor()),
        button
            .bottomAnchor()
            .constraintEqualToAnchor(&container.bottomAnchor()),
        button
            .leadingAnchor()
            .constraintEqualToAnchor(&container.leadingAnchor()),
        button
            .trailingAnchor()
            .constraintEqualToAnchor(&container.trailingAnchor()),
    ] {
        constraint.setActive(true);
    }
    container
}

/// The accent at half strength: the ring of a focused tile that is not
/// the chosen one.
const FOCUS_RING: Token = Token {
    dark: Shade {
        opacity: 0.5,
        ..palette::ACCENT.dark
    },
    light: Shade {
        opacity: 0.5,
        ..palette::ACCENT.light
    },
};

/// Shows the ring for a chosen tile, the half-strength ring for a
/// focused one, and none otherwise.
fn show_ring(ring: &ShapeView, is_chosen: bool, is_focused: bool) {
    let rim = if is_chosen {
        Some((palette::ACCENT, RING_WIDTH))
    } else if is_focused {
        Some((FOCUS_RING, RING_WIDTH))
    } else {
        None
    };
    ring.set_rim(rim);
}

/// The ring a [`TileButton`] marks, and whether its tile is the chosen
/// one.
pub struct TileButtonIvars {
    ring: Retained<ShapeView>,
    is_chosen: bool,
}

define_class!(
    /// The see-through button over a tile; it shows the keyboard focus on
    /// the tile's ring.
    // SAFETY: NSButton allows subclassing; the ivars hold a view and a flag.
    #[unsafe(super(NSButton, objc2_app_kit::NSControl, NSView, objc2_app_kit::NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongChoiceTileButton"]
    #[ivars = TileButtonIvars]
    struct TileButton;

    impl TileButton {
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            let became: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if became {
                show_ring(&self.ivars().ring, self.ivars().is_chosen, true);
            }
            became
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            let resigned: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if resigned {
                show_ring(&self.ivars().ring, self.ivars().is_chosen, false);
            }
            resigned
        }
    }
);

impl TileButton {
    fn new(
        ring: Retained<ShapeView>,
        is_chosen: bool,
        action: Sel,
        target: &AnyObject,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TileButtonIvars { ring, is_chosen });
        let button: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        button.setTitle(&NSString::from_str(""));
        button.setTransparent(true);
        button.setFocusRingType(objc2_app_kit::NSFocusRingType::None);
        unsafe {
            button.setTarget(Some(target));
            button.setAction(Some(action));
        }
        button
    }
}
