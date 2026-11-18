//! The indigo glass of transient surfaces (decision 65/3A, ADR 0042),
//! after LookAway's menu bar panel: everything that appears for a moment
//! over the browser window (the ⌘L address palette and its suggestions,
//! the panels, the tab switcher, the tab preview, the find bar, the
//! Glance buttons and the library) is built from the pieces here.
//!
//! - [`GlassSurface`]: the surface itself. A deep indigo gradient over a
//!   blurring material, [`SURFACE_RADIUS`] round, a one-point bright rim
//!   and a soft shadow. It looks the same in light and dark appearance,
//!   and shows its content in the dark appearance, so every dynamic
//!   colour inside resolves to its light-on-dark shade.
//! - [`card`]: an inner card, translucent white, [`CARD_RADIUS`] round.
//! - [`list_row`] and [`set_row_highlighted`]: a row of a list whose
//!   highlighted row is a brighter card with a faint outline.
//! - [`capsule_button`]: an outlined capsule with a word and an optional
//!   keycap ("Cancel Esc" in LookAway).
//! - [`CapsuleSegments`]: a capsule segmented control ("Now | Stats").
//! - [`keycap`] and [`key_hints`]: keys named in outlined caps, and a
//!   footer of them ("↑↓ select  ↩ open").
//! - [`label`] and [`numeral`]: text in white, 66 % white or periwinkle,
//!   and big numbers in SF Pro Rounded.
//! - [`restyle_field`]: puts a `design::fields` surface into a glass well.
//!
//! Colours come from `palette::glass`, sizes from `tokens`.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, Sel};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua,
    NSBezierPath, NSBox, NSButton, NSColor, NSImage, NSImageResizingMode, NSLayoutAttribute,
    NSLayoutConstraint, NSLayoutConstraintOrientation, NSPopover, NSStackView,
    NSStackViewDistribution, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSRect, NSSize, NSString};

use super::colors::{self, Token};
use super::controls::{self, Weight};
use super::palette::glass;
use super::shape::{Corners, Fill, ShapeView};
use super::tokens::{radius, space, type_size};

/// The corner radius of a glass surface: LookAway's panel.
pub const SURFACE_RADIUS: f64 = radius::POPOVER;
/// The corner radius of a card inside a glass surface.
pub const CARD_RADIUS: f64 = 14.0;
/// The corner radius of a list row inside a glass surface: a step below
/// a card's, since rows sit closer together.
pub const ROW_RADIUS: f64 = 12.0;
/// From a glass surface's edge to a list row.
pub const ROW_MARGIN: f64 = space::SMALL;
/// From a glass surface's edge to its content: LookAway's 16 points.
pub const PADDING: f64 = space::LARGE;
/// The height of a capsule button.
pub const CAPSULE_HEIGHT: f64 = 26.0;
/// The height of a capsule segmented control.
pub const SEGMENTS_HEIGHT: f64 = 28.0;

/// How far the shadow under a glass surface spreads and drops.
const SHADOW_RADIUS: f64 = 28.0;
const SHADOW_DROP: f64 = 10.0;
/// Between a segmented control's track and its segments.
const SEGMENT_INSET: f64 = space::HAIRLINE;

/// What a [`GlassSurface`] keeps.
pub struct GlassSurfaceIvars {
    material: Retained<NSVisualEffectView>,
}

define_class!(
    /// A glass surface: material, indigo gradient and rim, with whatever
    /// is added to it on top. Its corners are clear.
    // SAFETY: NSView allows subclassing; the ivars hold one retained view
    // and there is no Drop impl.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongGlassSurface"]
    #[ivars = GlassSurfaceIvars]
    pub struct GlassSurface;

    impl GlassSurface {
        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            false
        }
    }
);

impl GlassSurface {
    /// A glass surface whose corners are `corner_radius` round
    /// ([`SURFACE_RADIUS`] for panels). With `casts_shadow` it draws a
    /// soft shadow itself; a surface that fills a borderless window of
    /// its own leaves the shadow to that window (see
    /// [`GlassSurface::fill_own_window`]).
    pub fn new(corner_radius: f64, casts_shadow: bool, mtm: MainThreadMarker) -> Retained<Self> {
        let material = NSVisualEffectView::new(mtm);
        material.setMaterial(NSVisualEffectMaterial::HUDWindow);
        material.setBlendingMode(NSVisualEffectBlendingMode::WithinWindow);
        material.setState(NSVisualEffectState::Active);
        material.setMaskImage(Some(&rounded_mask(corner_radius)));
        material.setTranslatesAutoresizingMaskIntoConstraints(false);

        let this = Self::alloc(mtm).set_ivars(GlassSurfaceIvars {
            material: material.clone(),
        });
        let surface: Retained<Self> =
            unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        surface.setTranslatesAutoresizingMaskIntoConstraints(false);
        // Light on dark in either appearance: the indigo does not change,
        // so neither may the colours of what stands on it.
        // SAFETY: the appearance name is a constant AppKit exports.
        let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
        surface.setAppearance(dark.as_deref());

        let tint = ShapeView::new(
            Fill::Gradient {
                top: glass::GRADIENT_TOP,
                bottom: glass::GRADIENT_BOTTOM,
            },
            Corners::Radius(corner_radius),
            mtm,
        );
        tint.set_rim(Some((glass::RIM, colors::HAIRLINE_WIDTH)));
        surface.addSubview(&material);
        surface.addSubview(&tint);
        let mut constraints = fill(&material, &surface);
        constraints.extend(fill(&tint, &surface));
        activate(&constraints);

        if casts_shadow {
            surface.setWantsLayer(true);
            if let Some(layer) = surface.layer() {
                layer.setShadowRadius(SHADOW_RADIUS);
                // A layer's y axis points up: a negative offset falls down.
                layer.setShadowOffset(NSSize::new(0.0, -SHADOW_DROP));
                layer.setShadowOpacity(glass::SHADOW_OPACITY);
            }
        }
        // The surface is a backdrop; its content is what VoiceOver reads.
        surface.setAccessibilityElement(false);
        surface
    }

    /// For a surface that is the whole content of a borderless window
    /// (the suggestions under a field edited in place): there is no
    /// window content behind it to blur, so the material blurs what is
    /// behind the window instead.
    pub fn fill_own_window(&self) {
        self.ivars()
            .material
            .setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    }
}

/// How a piece of text on glass is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// White: titles and values.
    Primary,
    /// White at 66 %: subtitles, details and hints.
    Secondary,
    /// Periwinkle: names of groups and labels that carry the brand.
    Accent,
}

impl Tone {
    /// The tone's colour token.
    pub fn token(self) -> Token {
        match self {
            Tone::Primary => glass::TEXT_PRIMARY,
            Tone::Secondary => glass::TEXT_SECONDARY,
            Tone::Accent => glass::ACCENT,
        }
    }
}

/// A one-line label on glass in `tone`.
pub fn label(
    content: &str,
    size: f64,
    weight: Weight,
    tone: Tone,
    mtm: MainThreadMarker,
) -> Retained<NSTextField> {
    let label = controls::label(content, size, weight, mtm);
    label.setTextColor(Some(&tone.token().color()));
    label
}

/// A big number on glass ("16:24", "3"): white, bold, SF Pro Rounded at
/// `size` (`type_size::NUMERAL` for the largest).
pub fn numeral(content: &str, size: f64, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = controls::label(content, size, Weight::Bold, mtm);
    label.setFont(Some(&controls::rounded_font(size, Weight::Bold)));
    label.setTextColor(Some(&glass::TEXT_PRIMARY.color()));
    label
}

/// An inner card: translucent white, [`CARD_RADIUS`] round. Its content
/// is added by the caller.
pub fn card(mtm: MainThreadMarker) -> Retained<ShapeView> {
    ShapeView::new(Fill::Solid(glass::ROW), Corners::Radius(CARD_RADIUS), mtm)
}

/// A row of a list on glass, `height` points high, clear until it is
/// highlighted ([`set_row_highlighted`]). Its content is added by the
/// caller.
pub fn list_row(height: f64, mtm: MainThreadMarker) -> Retained<ShapeView> {
    let row = ShapeView::new(Fill::None, Corners::Radius(ROW_RADIUS), mtm);
    row.heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
    row
}

/// Shows `row` as the highlighted row of its list, or as a plain one:
/// a brighter card with a faint outline, never the system's blue.
pub fn set_row_highlighted(row: &ShapeView, highlighted: bool) {
    if highlighted {
        row.set_fill(Fill::Solid(glass::SELECTION));
        row.set_rim(Some((glass::SELECTION_RIM, colors::HAIRLINE_WIDTH)));
    } else {
        row.set_fill(Fill::None);
        row.set_rim(None);
    }
}

/// A capsule button: `title` in white 13-point medium inside a one-point
/// bright outline, with `keys` in a keycap after it when given ("Done
/// esc"), like LookAway's "+1m" and "Cancel Esc". Sends `action` to
/// `target`.
/// Returns the capsule to place and the button inside it, whose title
/// may be changed later (a language switch) and which the caller may
/// give an identifier.
pub fn capsule_button(
    title: &str,
    keys: Option<&str>,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    let capsule = ShapeView::new(Fill::None, Corners::Capsule, mtm);
    capsule.set_rim(Some((glass::PILL_RIM, colors::HAIRLINE_WIDTH)));
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(title),
            Some(target),
            Some(action),
            mtm,
        )
    };
    button.setBordered(false);
    button.setFont(Some(&controls::font(type_size::BODY, Weight::Medium)));
    // A borderless button draws its title in its content tint.
    button.setContentTintColor(Some(&glass::TEXT_PRIMARY.color()));
    let content = NSStackView::new(mtm);
    content.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    content.setAlignment(NSLayoutAttribute::CenterY);
    content.setSpacing(space::TIGHT);
    content.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: space::MEDIUM,
        bottom: 0.0,
        right: if keys.is_some() {
            space::EXTRA_SMALL
        } else {
            space::MEDIUM
        },
    });
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    content.addArrangedSubview(&button);
    if let Some(keys) = keys {
        content.addArrangedSubview(&keycap(keys, mtm));
    }
    capsule.addSubview(&content);
    let mut constraints = fill(&content, &capsule);
    constraints.push(
        capsule
            .heightAnchor()
            .constraintEqualToConstant(CAPSULE_HEIGHT),
    );
    activate(&constraints);
    hug(&capsule);
    (Retained::into_super(capsule), button)
}

/// A keycap on glass: `keys` ("esc", "⌘↩") in 11-point semibold, 66 %
/// white, inside an outlined rounded rectangle. VoiceOver reads the keys.
pub fn keycap(keys: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let cap = ShapeView::new(Fill::None, Corners::Radius(radius::KEY), mtm);
    cap.set_rim(Some((glass::PILL_RIM, colors::HAIRLINE_WIDTH)));
    let glyphs = label(
        keys,
        type_size::CAPTION,
        Weight::Semibold,
        Tone::Secondary,
        mtm,
    );
    glyphs.setTranslatesAutoresizingMaskIntoConstraints(false);
    for orientation in [
        NSLayoutConstraintOrientation::Horizontal,
        NSLayoutConstraintOrientation::Vertical,
    ] {
        glyphs.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            orientation,
        );
    }
    cap.addSubview(&glyphs);
    activate(&[
        glyphs
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&cap.leadingAnchor(), space::TIGHT),
        glyphs
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&cap.trailingAnchor(), -space::TIGHT),
        glyphs
            .topAnchor()
            .constraintEqualToAnchor_constant(&cap.topAnchor(), space::HAIRLINE),
        glyphs
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&cap.bottomAnchor(), -space::HAIRLINE),
    ]);
    hug(&cap);
    cap.setAccessibilityElement(true);
    cap.setAccessibilityRole(Some(unsafe {
        objc2_app_kit::NSAccessibilityStaticTextRole
    }));
    cap.setAccessibilityLabel(Some(&NSString::from_str(keys)));
    Retained::into_super(cap)
}

/// A line of key hints, each a [`keycap`] followed by what the key does
/// in 66 % white: `hints` is `(keys, meaning)` pairs. The line is
/// `height` high, its hints at the trailing end, `inset` from both ends.
pub fn key_hints(
    hints: &[(&str, &str)],
    height: f64,
    inset: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let line = NSStackView::new(mtm);
    line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    line.setAlignment(NSLayoutAttribute::CenterY);
    line.setSpacing(space::TIGHT);
    line.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: inset,
        bottom: 0.0,
        right: inset,
    });
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    line.heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
    // Pushes the hints to the trailing end.
    line.addArrangedSubview(&NSView::new(mtm));
    for (position, (keys, meaning)) in hints.iter().enumerate() {
        let words = label(
            meaning,
            type_size::CAPTION,
            Weight::Regular,
            Tone::Secondary,
            mtm,
        );
        line.addArrangedSubview(&keycap(keys, mtm));
        line.addArrangedSubview(&words);
        if position + 1 < hints.len() {
            line.setCustomSpacing_afterView(space::MEDIUM, &words);
        }
    }
    Retained::into_super(line)
}

/// Puts a field surface made by `design::fields::surface` into a glass
/// well: translucent white, a capsule of `height`. The field keeps its
/// accent outline while it is edited.
pub fn restyle_field(surface: &NSView, height: f64) {
    if let Some(well) = surface.downcast_ref::<NSBox>() {
        well.setFillColor(&glass::FIELD.color());
        well.setCornerRadius(radius::capsule(height));
    }
}

/// A capsule segmented control on glass: one word per segment on a deep
/// indigo track; the chosen segment is a lighter capsule with its word
/// in white, the others in 66 % white (LookAway's "Now | Stats").
pub struct CapsuleSegments {
    track: Retained<ShapeView>,
    segments: Vec<(Retained<ShapeView>, Retained<NSButton>)>,
}

impl CapsuleSegments {
    /// A control with one segment per title, `chosen` being the one that
    /// starts selected. A click on a segment sends `action` to `target`;
    /// the sender is a button whose tag is the segment's position. The
    /// caller answers with [`CapsuleSegments::choose`].
    pub fn new(
        titles: &[&str],
        chosen: usize,
        action: Sel,
        target: &AnyObject,
        mtm: MainThreadMarker,
    ) -> CapsuleSegments {
        let track = ShapeView::new(Fill::Solid(glass::SEGMENT_TRACK), Corners::Capsule, mtm);
        track.set_rim(Some((glass::SEPARATOR, colors::HAIRLINE_WIDTH)));
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setDistribution(NSStackViewDistribution::FillEqually);
        row.setSpacing(0.0);
        row.setTranslatesAutoresizingMaskIntoConstraints(false);
        track.addSubview(&row);
        let mut constraints = vec![
            track
                .heightAnchor()
                .constraintEqualToConstant(SEGMENTS_HEIGHT),
            row.topAnchor()
                .constraintEqualToAnchor_constant(&track.topAnchor(), SEGMENT_INSET),
            row.bottomAnchor()
                .constraintEqualToAnchor_constant(&track.bottomAnchor(), -SEGMENT_INSET),
            row.leadingAnchor()
                .constraintEqualToAnchor_constant(&track.leadingAnchor(), SEGMENT_INSET),
            row.trailingAnchor()
                .constraintEqualToAnchor_constant(&track.trailingAnchor(), -SEGMENT_INSET),
        ];
        let mut segments = Vec::new();
        for (position, title) in titles.iter().enumerate() {
            let segment = ShapeView::new(Fill::None, Corners::Capsule, mtm);
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(title),
                    Some(target),
                    Some(action),
                    mtm,
                )
            };
            button.setBordered(false);
            button.setFont(Some(&controls::font(type_size::CALLOUT, Weight::Medium)));
            button.setTag(position as isize);
            button.setTranslatesAutoresizingMaskIntoConstraints(false);
            // A long word is cut rather than the track widened.
            button.setContentCompressionResistancePriority_forOrientation(
                objc2_app_kit::NSLayoutPriorityDefaultLow,
                NSLayoutConstraintOrientation::Horizontal,
            );
            segment.addSubview(&button);
            constraints.extend(fill(&button, &segment));
            constraints.push(
                segment
                    .heightAnchor()
                    .constraintEqualToAnchor(&row.heightAnchor()),
            );
            row.addArrangedSubview(&segment);
            segments.push((segment, button));
        }
        activate(&constraints);
        let control = CapsuleSegments { track, segments };
        control.choose(chosen);
        control
    }

    /// The control's view.
    pub fn view(&self) -> &NSView {
        &self.track
    }

    /// Shows the segment at `position` as the chosen one.
    pub fn choose(&self, position: usize) {
        for (index, (segment, button)) in self.segments.iter().enumerate() {
            let chosen = index == position;
            segment.set_fill(if chosen {
                Fill::Solid(glass::SEGMENT_CHOSEN)
            } else {
                Fill::None
            });
            let tone = if chosen {
                Tone::Primary
            } else {
                Tone::Secondary
            };
            button.setContentTintColor(Some(&tone.token().color()));
            button.setAccessibilitySelected(chosen);
        }
    }
}

/// Frames a system popover whose content wong does not draw (an
/// extension's popup) as close to the glass as public API allows: the
/// popover's edge and arrow take the dark appearance, the glass's
/// light-on-dark family, in light mode too. `NSPopover` offers no public
/// way to tint its material indigo or to round it further; ADR 0042
/// records the limit.
///
/// `content` is the view the popover shows, given back the appearance
/// of `window_appearance` so a web page inside keeps the colour scheme
/// the user chose rather than the frame's.
pub fn frame_popover(
    popover: &NSPopover,
    content: Option<&NSView>,
    window_appearance: &NSAppearance,
) {
    // SAFETY: the appearance name is a constant AppKit exports.
    let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
    popover.setAppearance(dark.as_deref());
    if let Some(content) = content {
        content.setAppearance(Some(window_appearance));
    }
}

/// A black rounded rectangle that stretches from its corners: the mask
/// that rounds a material's corners.
fn rounded_mask(corner_radius: f64) -> Retained<NSImage> {
    let side = 2.0 * corner_radius + 1.0;
    let draw = block2::RcBlock::new(move |bounds: NSRect| {
        NSColor::blackColor().setFill();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            bounds,
            corner_radius,
            corner_radius,
        )
        .fill();
        Bool::YES
    });
    let image =
        NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(side, side), false, &draw);
    image.setCapInsets(NSEdgeInsets {
        top: corner_radius,
        left: corner_radius,
        bottom: corner_radius,
        right: corner_radius,
    });
    image.setResizingMode(NSImageResizingMode::Stretch);
    image
}

/// Keeps `view` as small as its content along both axes.
fn hug(view: &NSView) {
    for orientation in [
        NSLayoutConstraintOrientation::Horizontal,
        NSLayoutConstraintOrientation::Vertical,
    ] {
        view.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            orientation,
        );
        view.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            orientation,
        );
    }
}

/// Pins `view`'s four edges to `container`'s.
pub fn fill(view: &NSView, container: &NSView) -> Vec<Retained<NSLayoutConstraint>> {
    vec![
        view.topAnchor()
            .constraintEqualToAnchor(&container.topAnchor()),
        view.bottomAnchor()
            .constraintEqualToAnchor(&container.bottomAnchor()),
        view.leadingAnchor()
            .constraintEqualToAnchor(&container.leadingAnchor()),
        view.trailingAnchor()
            .constraintEqualToAnchor(&container.trailingAnchor()),
    ]
}

fn activate(constraints: &[Retained<NSLayoutConstraint>]) {
    for constraint in constraints {
        constraint.setActive(true);
    }
}

// Radii step down from the surface to its cards and rows.
const _: () = assert!(ROW_RADIUS < CARD_RADIUS && CARD_RADIUS < SURFACE_RADIUS);
// The gradient is indigo throughout and brightens and blues towards the
// foot, as LookAway's panel does.
const _: () = assert!(
    glass::GRADIENT_BOTTOM.blue > glass::GRADIENT_TOP.blue
        && glass::GRADIENT_BOTTOM.green > glass::GRADIENT_TOP.green
        && glass::GRADIENT_TOP.blue > glass::GRADIENT_TOP.red
        && glass::GRADIENT_BOTTOM.blue > glass::GRADIENT_BOTTOM.red
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_text_is_the_same_in_both_appearances() {
        for tone in [Tone::Primary, Tone::Secondary, Tone::Accent] {
            let token = tone.token();
            assert_eq!(token.dark, token.light, "{tone:?}");
        }
        assert_eq!(glass::TEXT_SECONDARY.dark.opacity, 0.66);
    }
}
