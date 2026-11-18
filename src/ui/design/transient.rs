//! The transient surface (decisions 65/3A and 66, ADR 0042): everything
//! that appears for a moment over the browser window (the ⌘L address
//! palette and its suggestions, the panels, the tab switcher, the tab
//! preview, the find bar, the Glance buttons and the library) is built
//! from the pieces here.
//!
//! They keep LookAway's character (its 24-point surfaces, 14-point inner
//! cards, capsules, keycap hints and rounded numerals) in the Settings
//! window's own colours (`palette`, ADR 0040), never a blue surface: the
//! accent is kept for what is chosen, the focus ring and primary actions.
//!
//! - [`TransientSurface`]: the surface itself, in the window step of the
//!   palette (`#1F1F28` dark, white light), [`SURFACE_RADIUS`] round, a
//!   one-point rim like the Settings sidebar's and a soft shadow.
//! - [`card`]: an inner card one step up, [`CARD_RADIUS`] round.
//! - [`list_row`] and [`set_row_highlighted`]: a row of a list whose
//!   highlighted row takes the Settings sidebar's selection.
//! - [`capsule_button`]: a capsule in the control step with a word and an
//!   optional keycap ("Cancel Esc" in LookAway).
//! - [`CapsuleSegments`]: a capsule segmented control ("Now | Stats").
//! - [`keycap`] and [`key_hints`]: keys named in outlined caps, and a
//!   footer of them ("↑↓ select  ↩ open").
//! - [`label`] and [`numeral`]: text in the primary or secondary colour,
//!   and big numbers in SF Pro Rounded.
//! - [`restyle_field`]: puts a `design::fields` surface into a card-step
//!   well.
//!
//! Every colour is a palette token, so each piece follows light and dark
//! appearance by itself.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSButton, NSLayoutAttribute, NSLayoutConstraint,
    NSLayoutConstraintOrientation, NSStackView, NSStackViewDistribution, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSRect, NSSize, NSString};

use super::colors::{self, Token};
use super::controls::{self, Weight};
use super::palette;
use super::shape::{Corners, Fill, ShapeView};
use super::tokens::{radius, space, type_size};

/// The corner radius of a transient surface: LookAway's panel.
pub const SURFACE_RADIUS: f64 = radius::POPOVER;
/// The corner radius of a card inside a transient surface.
pub const CARD_RADIUS: f64 = 14.0;
/// The corner radius of a list row inside a transient surface: a step
/// below a card's, since rows sit closer together.
pub const ROW_RADIUS: f64 = 12.0;
/// From a transient surface's edge to a list row.
pub const ROW_MARGIN: f64 = space::SMALL;
/// From a transient surface's edge to its content: LookAway's 16 points.
pub const PADDING: f64 = space::LARGE;
/// The height of a capsule button.
pub const CAPSULE_HEIGHT: f64 = 26.0;
/// The height of a capsule segmented control.
pub const SEGMENTS_HEIGHT: f64 = 28.0;

/// The surface's fill: the palette's window step.
const SURFACE_FILL: Token = palette::WINDOW;
/// The surface's rim, the Settings sidebar's.
const SURFACE_RIM: Token = palette::SIDEBAR_RIM;
/// How far the shadow under a surface spreads and drops, and how dark
/// it is. A layer's shadow does not follow the appearance, so one value
/// serves both: soft enough on white, still visible on dark.
const SHADOW_RADIUS: f64 = 28.0;
const SHADOW_DROP: f64 = 10.0;
const SHADOW_OPACITY: f32 = 0.24;
/// Between a segmented control's track and its segments.
const SEGMENT_INSET: f64 = space::HAIRLINE;

define_class!(
    /// A transient surface: the rounded fill and rim, with whatever is
    /// added to it on top. Its corners are clear.
    // SAFETY: NSView allows subclassing; there are no ivars.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongTransientSurface"]
    pub struct TransientSurface;

    impl TransientSurface {
        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            false
        }
    }
);

impl TransientSurface {
    /// A surface whose corners are `corner_radius` round
    /// ([`SURFACE_RADIUS`] for panels). With `casts_shadow` it draws a
    /// soft shadow itself; a surface that fills a borderless window of
    /// its own leaves the shadow to that window.
    pub fn new(corner_radius: f64, casts_shadow: bool, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        let surface: Retained<Self> =
            unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        surface.setTranslatesAutoresizingMaskIntoConstraints(false);

        let fill_view = ShapeView::new(
            Fill::Solid(SURFACE_FILL),
            Corners::Radius(corner_radius),
            mtm,
        );
        fill_view.set_rim(Some((SURFACE_RIM, colors::HAIRLINE_WIDTH)));
        surface.addSubview(&fill_view);
        activate(&fill(&fill_view, &surface));

        if casts_shadow {
            surface.setWantsLayer(true);
            if let Some(layer) = surface.layer() {
                layer.setShadowRadius(SHADOW_RADIUS);
                // A layer's y axis points up: a negative offset falls down.
                layer.setShadowOffset(NSSize::new(0.0, -SHADOW_DROP));
                layer.setShadowOpacity(SHADOW_OPACITY);
            }
        }
        // The surface is a backdrop; its content is what VoiceOver reads.
        surface.setAccessibilityElement(false);
        surface
    }
}

/// How a piece of text on a transient surface is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Titles and values.
    Primary,
    /// Subtitles, details, group names and hints.
    Secondary,
}

impl Tone {
    /// The tone's colour token.
    pub fn token(self) -> Token {
        match self {
            Tone::Primary => palette::TEXT_PRIMARY,
            Tone::Secondary => palette::TEXT_SECONDARY,
        }
    }
}

/// A one-line label in `tone`.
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

/// A big number ("16:24", "32 %"): bold SF Pro Rounded at `size`
/// (`type_size::NUMERAL` for the largest), in the primary colour.
pub fn numeral(content: &str, size: f64, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = controls::label(content, size, Weight::Bold, mtm);
    label.setFont(Some(&controls::rounded_font(size, Weight::Bold)));
    label.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    label
}

/// An inner card, one step above the surface (the palette's card step),
/// [`CARD_RADIUS`] round. Its content is added by the caller.
pub fn card(mtm: MainThreadMarker) -> Retained<ShapeView> {
    ShapeView::new(
        Fill::Solid(palette::CARD),
        Corners::Radius(CARD_RADIUS),
        mtm,
    )
}

/// A row of a list, `height` points high, clear until it is highlighted
/// ([`set_row_highlighted`]). Its content is added by the caller.
pub fn list_row(height: f64, mtm: MainThreadMarker) -> Retained<ShapeView> {
    let row = ShapeView::new(Fill::None, Corners::Radius(ROW_RADIUS), mtm);
    row.heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
    row
}

/// Shows `row` as the highlighted row of its list, or as a plain one:
/// the Settings sidebar's selected row, a neutral step with a faint
/// outline.
pub fn set_row_highlighted(row: &ShapeView, highlighted: bool) {
    if highlighted {
        row.set_fill(Fill::Solid(palette::SELECTION));
        row.set_rim(Some((palette::SELECTION_RIM, colors::HAIRLINE_WIDTH)));
    } else {
        row.set_fill(Fill::None);
        row.set_rim(None);
    }
}

/// A capsule button: `title` in 13-point medium on the palette's control
/// step, with `keys` in a keycap after it when given ("Done  esc"), like
/// LookAway's "+1m" and "Cancel Esc". Sends `action` to `target`.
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
    let capsule = ShapeView::new(Fill::Solid(palette::CONTROL), Corners::Capsule, mtm);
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
    button.setContentTintColor(Some(&palette::TEXT_PRIMARY.color()));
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

/// A keycap: `keys` ("esc", "⌘↩") in 11-point semibold, in the secondary
/// colour, inside an outlined rounded rectangle (`controls::keycap`, the
/// Settings window's). VoiceOver reads the keys.
pub fn keycap(keys: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let cap = controls::keycap(keys, mtm);
    hug(&cap);
    cap
}

/// A line of key hints, each a [`keycap`] followed by what the key does
/// in the secondary colour: `hints` is `(keys, meaning)` pairs. The line
/// is `height` high, its hints at the trailing end, `inset` from both
/// ends.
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

/// Puts a field surface made by `design::fields::surface` into a well in
/// the palette's card step, a capsule of `height`. The field keeps its
/// accent outline while it is edited.
pub fn restyle_field(surface: &NSView, height: f64) {
    if let Some(well) = surface.downcast_ref::<NSBox>() {
        well.setFillColor(&palette::CARD.color());
        well.setCornerRadius(radius::capsule(height));
    }
}

/// A capsule segmented control: one word per segment on a track in the
/// card step; the chosen segment is a capsule in the control step with
/// its word in the primary colour, the others in the secondary one
/// (LookAway's "Now | Stats").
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
        let track = ShapeView::new(Fill::Solid(palette::CARD), Corners::Capsule, mtm);
        track.set_rim(Some((palette::SEPARATOR, colors::HAIRLINE_WIDTH)));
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
                Fill::Solid(palette::CONTROL)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Decision 66: no blue surface. A colour leans blue when its blue
    /// channel is clearly above both others.
    fn leans_blue(shade: colors::Shade) -> bool {
        let blue = i32::from(shade.blue);
        blue - i32::from(shade.red) > 24 && blue - i32::from(shade.green) > 24
    }

    #[test]
    fn surfaces_cards_and_controls_are_never_blue() {
        for token in [
            // The rim is the Settings sidebar's, faintly bluish by design
            // (ADR 0040); it outlines, it does not fill.
            SURFACE_FILL,
            palette::CARD,
            palette::CONTROL,
            palette::SELECTION,
            palette::SEPARATOR,
        ] {
            assert!(!leans_blue(token.dark), "{token:?} dark");
            assert!(!leans_blue(token.light), "{token:?} light");
        }
    }

    #[test]
    fn inner_cards_and_controls_step_up_from_the_surface_in_dark_mode() {
        let lightness = |shade: colors::Shade| {
            u32::from(shade.red) + u32::from(shade.green) + u32::from(shade.blue)
        };
        assert!(lightness(SURFACE_FILL.dark) < lightness(palette::CARD.dark));
        assert!(lightness(palette::CARD.dark) < lightness(palette::CONTROL.dark));
    }
}
