//! The panel: the one component every small floating panel is built from
//! (decision 55, ADR 0034 step S6): the site information panel, the Boost
//! editor, the workspace theme panel, the downloads list and the
//! certificate panel. Since the redesign's second round (decision 65/3A,
//! 66, ADR 0042) a panel is a transient surface (`design::transient`):
//! LookAway's menu bar panel in the Settings window's colours.
//!
//! A panel is a [`TransientSurface`] of a fixed width holding a column of
//! blocks:
//!
//! - a [`header`]: an optional picture, a title, an optional quiet
//!   second line and an optional control at the far end
//!   (the site panel's switch);
//! - [`group`]s: rows in an inner card (`transient::card`, one palette
//!   step up, 14 points round), a line between two rows. A row ([`row`],
//!   [`action_row`]) has an optional picture, a title, an optional quiet
//!   detail and an optional control at its far end. A [`value_row`]
//!   names a value that may be long, and a [`text_row`] holds a few
//!   lines of text;
//! - anything else a panel needs as a block of its own (a grid of
//!   swatches, a text field), under a [`caption`] when it
//!   wants a name;
//! - an optional [`hint`] as the last block.
//!
//! The controls the rows carry come from here too, so they look the same
//! in every panel: [`switch`], [`chip_button`] (an outlined capsule),
//! [`slider`], [`check_mark`]. [`quiet_switch`] also serves wong's
//! dialogs, which keep their own look; it is left as it was.
//!
//! Every colour is a palette token (ADR 0040), so a panel follows light
//! and dark appearance with the window it is shown in.

use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, Sel};
use objc2_app_kit::{
    NSAccessibility, NSBezierPath, NSBox, NSBoxType, NSButton, NSButtonType, NSCellImagePosition,
    NSColor, NSControlSize, NSControlStateValueOff, NSControlStateValueOn, NSImage, NSImageView,
    NSLayoutAttribute, NSLayoutConstraint, NSLayoutConstraintOrientation, NSLineBreakMode,
    NSSlider, NSStackView, NSStackViewDistribution, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use super::colors;
use super::controls::{self, Weight};
use super::palette;
use super::tokens::{radius, space, symbol_size, type_size};
use super::transient::{self, Tone, TransientSurface};

/// Width of every panel.
pub const WIDTH: f64 = 300.0;
/// Height of a row in a group.
pub const ROW_HEIGHT: f64 = 38.0;
/// From the panel's edge to its blocks: LookAway's 16 points.
const PADDING: f64 = transient::PADDING;
/// Between two blocks.
const BLOCK_GAP: f64 = space::MEDIUM;
/// From a group's edge to a row's content.
const ROW_INSET: f64 = space::MEDIUM;
/// Above and below the text of a [`text_row`]: with one line of text the
/// row comes out about as high as the others.
const TEXT_ROW_PADDING: f64 = space::SMALL + space::HAIRLINE;
/// How far a header, a caption and a hint sit in from the blocks' edge,
/// so their text starts nearer the rows' text than the groups' edge.
const TEXT_INSET: f64 = space::EXTRA_SMALL;
/// Side of the picture in a header.
const HEADER_ICON_SIZE: f64 = 24.0;
/// Side of the picture that leads a row.
pub const ROW_ICON_SIZE: f64 = 16.0;
/// The switch: a capsule with a round knob.
pub const SWITCH_WIDTH: f64 = 34.0;
pub const SWITCH_HEIGHT: f64 = 20.0;
/// Between the switch's edge and its knob.
const SWITCH_KNOB_INSET: f64 = space::HAIRLINE;
/// How strongly the secondary colour fills a switch that is off.
const SWITCH_OFF_OPACITY: f64 = 0.35;
/// Width of a slider in a row.
const SLIDER_WIDTH: f64 = 140.0;

/// The width left for a block inside a panel.
pub const CONTENT_WIDTH: f64 = WIDTH - 2.0 * PADDING;

/// A panel: the surface and the column its blocks go into.
pub struct Panel {
    surface: Retained<TransientSurface>,
    column: Retained<NSStackView>,
}

impl Panel {
    /// An empty panel on a transient surface, the same for standard and
    /// private windows.
    pub fn new(mtm: MainThreadMarker) -> Panel {
        let surface = TransientSurface::new(transient::SURFACE_RADIUS, true, mtm);
        let column = NSStackView::new(mtm);
        column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        column.setAlignment(NSLayoutAttribute::CenterX);
        column.setDistribution(NSStackViewDistribution::Fill);
        column.setSpacing(BLOCK_GAP);
        column.setEdgeInsets(NSEdgeInsets {
            top: PADDING,
            left: PADDING,
            bottom: PADDING,
            right: PADDING,
        });
        column.setTranslatesAutoresizingMaskIntoConstraints(false);
        surface.addSubview(&column);
        activate(&[
            surface.widthAnchor().constraintEqualToConstant(WIDTH),
            column
                .topAnchor()
                .constraintEqualToAnchor(&surface.topAnchor()),
            column
                .leadingAnchor()
                .constraintEqualToAnchor(&surface.leadingAnchor()),
            column
                .trailingAnchor()
                .constraintEqualToAnchor(&surface.trailingAnchor()),
            column
                .bottomAnchor()
                .constraintEqualToAnchor(&surface.bottomAnchor()),
        ]);
        Panel { surface, column }
    }

    /// The panel's view, for whoever places it in a window.
    pub fn view(&self) -> &TransientSurface {
        &self.surface
    }

    /// Adds `block` under the blocks already there, as wide as the panel
    /// allows.
    pub fn add(&self, block: &NSView) {
        block.setTranslatesAutoresizingMaskIntoConstraints(false);
        self.column.addArrangedSubview(block);
        block
            .widthAnchor()
            .constraintEqualToConstant(CONTENT_WIDTH)
            .setActive(true);
    }

    /// Takes every block out, so the panel can be filled again in place
    /// (after an answer was forgotten, while downloads progress).
    pub fn clear(&self) {
        for block in self.column.arrangedSubviews().iter() {
            self.column.removeArrangedSubview(&block);
            block.removeFromSuperview();
        }
    }
}

/// What a row shows.
#[derive(Default)]
pub struct RowContent<'a> {
    /// A picture before the title, drawn [`ROW_ICON_SIZE`] square.
    pub icon: Option<&'a NSImage>,
    pub title: &'a str,
    /// A quiet word after the title, at the row's far end.
    pub detail: Option<&'a str>,
    /// A control after the detail (a switch, a chip button, a slider).
    pub trailing: Option<&'a NSView>,
}

/// A panel's first block: `icon` (a site's icon), `title`, a quiet
/// `subtitle` under it and `accessory` at the far end.
pub fn header(
    icon: Option<&NSImage>,
    title: &str,
    subtitle: Option<&str>,
    accessory: Option<&NSView>,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let header = NSStackView::new(mtm);
    header.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    header.setAlignment(NSLayoutAttribute::CenterY);
    header.setDistribution(NSStackViewDistribution::Fill);
    header.setSpacing(space::SMALL);
    header.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: TEXT_INSET,
        bottom: 0.0,
        right: TEXT_INSET,
    });
    if let Some(icon) = icon {
        header.addArrangedSubview(&picture(icon, HEADER_ICON_SIZE, mtm));
    }
    let lines = NSStackView::new(mtm);
    lines.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    lines.setAlignment(NSLayoutAttribute::Leading);
    lines.setSpacing(0.0);
    let title_label =
        transient::label(title, type_size::BODY, Weight::Semibold, Tone::Primary, mtm);
    shortens(&title_label);
    lines.addArrangedSubview(&title_label);
    if let Some(subtitle) = subtitle {
        let subtitle_label = transient::label(
            subtitle,
            type_size::CAPTION,
            Weight::Regular,
            Tone::Secondary,
            mtm,
        );
        shortens(&subtitle_label);
        lines.addArrangedSubview(&subtitle_label);
    }
    // The lines take the room the picture and the accessory leave.
    lines.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow - 1.0,
        NSLayoutConstraintOrientation::Horizontal,
    );
    header.addArrangedSubview(&lines);
    if let Some(accessory) = accessory {
        header.addArrangedSubview(accessory);
    }
    Retained::into_super(header)
}

/// A small name above a block that is not a group: 11 point semibold in
/// the secondary colour, as the address palette names its groups.
pub fn caption(content: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = transient::label(
        content,
        type_size::CAPTION,
        Weight::Semibold,
        Tone::Secondary,
        mtm,
    );
    inset_text(&label, mtm)
}

/// A panel's last block: a quiet note that may wrap.
pub fn hint(content: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(content), mtm);
    label.setFont(Some(&controls::font(type_size::CAPTION, Weight::Regular)));
    label.setTextColor(Some(&Tone::Secondary.token().color()));
    label.setSelectable(false);
    label.setPreferredMaxLayoutWidth(CONTENT_WIDTH - 2.0 * TEXT_INSET);
    inset_text(&label, mtm)
}

/// `label` in a view of its own, [`TEXT_INSET`] in from both sides.
fn inset_text(label: &NSTextField, mtm: MainThreadMarker) -> Retained<NSView> {
    let holder = NSView::new(mtm);
    label.setTranslatesAutoresizingMaskIntoConstraints(false);
    holder.addSubview(label);
    activate(&[
        label
            .topAnchor()
            .constraintEqualToAnchor(&holder.topAnchor()),
        label
            .bottomAnchor()
            .constraintEqualToAnchor(&holder.bottomAnchor()),
        label
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&holder.leadingAnchor(), TEXT_INSET),
        label
            .trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&holder.trailingAnchor(), -TEXT_INSET),
    ]);
    holder
}

/// A group: `rows` in an inner card, a line between two rows.
pub fn group(rows: &[Retained<NSView>], mtm: MainThreadMarker) -> Retained<NSView> {
    let surface = transient::card(mtm);
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(0.0);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            add_full_width(&stack, &separator(mtm));
        }
        add_full_width(&stack, row);
    }
    surface.addSubview(&stack);
    activate(&transient::fill(&stack, &surface));
    Retained::into_super(surface)
}

/// The one-point line between two rows of a group, in the palette's
/// separator colour.
fn separator(mtm: MainThreadMarker) -> Retained<NSView> {
    let line = NSBox::new(mtm);
    line.setBoxType(NSBoxType::Custom);
    line.setTitlePosition(NSTitlePosition::NoTitle);
    line.setBorderWidth(0.0);
    line.setFillColor(&palette::SEPARATOR.color());
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    line.heightAnchor()
        .constraintEqualToConstant(colors::HAIRLINE_WIDTH)
        .setActive(true);
    Retained::into_super(line)
}

fn add_full_width(stack: &NSStackView, view: &NSView) {
    stack.addArrangedSubview(view);
    view.widthAnchor()
        .constraintEqualToAnchor(&stack.widthAnchor())
        .setActive(true);
}

/// A row that only shows something: a status line, or a name with a
/// control.
pub fn row(content: &RowContent, mtm: MainThreadMarker) -> Retained<NSView> {
    build_row(content, None, mtm).0
}

/// A row that does something when clicked anywhere on it: `action` is
/// sent to `target` by the returned button, which the caller may give a
/// tag or an identifier. A control in `content.trailing` stays clickable
/// by itself.
pub fn action_row(
    content: &RowContent,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    let (row, button) = build_row(content, Some((action, target)), mtm);
    (row, button.expect("a row with an action has a button"))
}

/// A row that names a value which may be long (a certificate's issuer):
/// `name` stays whole at the leading end, and `value` after it, in the
/// quiet colour, ends in an ellipsis when the row is too narrow. The
/// whole value is the row's tooltip.
pub fn value_row(name: &str, value: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let row = NSView::new(mtm);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    let name_label = transient::label(name, type_size::BODY, Weight::Regular, Tone::Primary, mtm);
    never_squeezed(&name_label);
    let value_label = transient::label(
        value,
        type_size::CALLOUT,
        Weight::Regular,
        Tone::Secondary,
        mtm,
    );
    shortens(&value_label);
    value_label.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
    value_label.setToolTip(Some(&NSString::from_str(value)));
    for label in [&name_label, &value_label] {
        label.setTranslatesAutoresizingMaskIntoConstraints(false);
        row.addSubview(label);
    }
    activate(&[
        row.heightAnchor().constraintEqualToConstant(ROW_HEIGHT),
        name_label
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&row.leadingAnchor(), ROW_INSET),
        name_label
            .centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
        value_label
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&row.trailingAnchor(), -ROW_INSET),
        value_label
            .centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
        value_label
            .leadingAnchor()
            .constraintGreaterThanOrEqualToAnchor_constant(
                &name_label.trailingAnchor(),
                space::MEDIUM,
            ),
    ]);
    row
}

/// A row of a group that holds text over as many lines as it needs: a
/// sentence in the body size, or, with `monospaced`, a value read digit
/// by digit (a fingerprint) in the system's monospaced font. The text
/// can be selected and copied.
pub fn text_row(content: &str, monospaced: bool, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(content), mtm);
    let font = if monospaced {
        controls::monospaced_font(type_size::CALLOUT, Weight::Regular)
    } else {
        controls::font(type_size::CALLOUT, Weight::Regular)
    };
    label.setFont(Some(&font));
    label.setTextColor(Some(&Tone::Primary.token().color()));
    label.setSelectable(true);
    label.setPreferredMaxLayoutWidth(CONTENT_WIDTH - 2.0 * ROW_INSET);
    label.setTranslatesAutoresizingMaskIntoConstraints(false);
    let row = NSView::new(mtm);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.addSubview(&label);
    activate(&[
        label
            .topAnchor()
            .constraintEqualToAnchor_constant(&row.topAnchor(), TEXT_ROW_PADDING),
        label
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&row.bottomAnchor(), -TEXT_ROW_PADDING),
        label
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&row.leadingAnchor(), ROW_INSET),
        label
            .trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&row.trailingAnchor(), -ROW_INSET),
    ]);
    row
}

fn build_row(
    content: &RowContent,
    action: Option<(Sel, &AnyObject)>,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Option<Retained<NSButton>>) {
    let row = NSView::new(mtm);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    let mut constraints = vec![row.heightAnchor().constraintEqualToConstant(ROW_HEIGHT)];

    let title = transient::label(
        content.title,
        type_size::BODY,
        Weight::Regular,
        Tone::Primary,
        mtm,
    );
    shortens(&title);
    title.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.addSubview(&title);
    constraints.push(
        title
            .centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
    );
    match content.icon {
        Some(icon) => {
            let icon = picture(icon, ROW_ICON_SIZE, mtm);
            row.addSubview(&icon);
            constraints.extend([
                icon.leadingAnchor()
                    .constraintEqualToAnchor_constant(&row.leadingAnchor(), ROW_INSET),
                icon.centerYAnchor()
                    .constraintEqualToAnchor(&row.centerYAnchor()),
                title
                    .leadingAnchor()
                    .constraintEqualToAnchor_constant(&icon.trailingAnchor(), space::SMALL),
            ]);
        }
        None => constraints.push(
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&row.leadingAnchor(), ROW_INSET),
        ),
    }

    // Over the title, so a click anywhere on the row counts. The detail
    // and the control are added after it: the control keeps its own
    // clicks, and a detail is too small to matter.
    let button = action.map(|(action, target)| {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(content.title),
                Some(target),
                Some(action),
                mtm,
            )
        };
        button.setTransparent(true);
        button.setTranslatesAutoresizingMaskIntoConstraints(false);
        button.setAccessibilityLabel(Some(&NSString::from_str(content.title)));
        row.addSubview(&button);
        constraints.extend([
            button.topAnchor().constraintEqualToAnchor(&row.topAnchor()),
            button
                .bottomAnchor()
                .constraintEqualToAnchor(&row.bottomAnchor()),
            button
                .leadingAnchor()
                .constraintEqualToAnchor(&row.leadingAnchor()),
            button
                .trailingAnchor()
                .constraintEqualToAnchor(&row.trailingAnchor()),
        ]);
        button
    });

    // The far end, from the edge inwards: the control, then the detail.
    let mut far_end = row.trailingAnchor();
    let mut gap_to_far_end = ROW_INSET;
    if let Some(trailing) = content.trailing {
        trailing.setTranslatesAutoresizingMaskIntoConstraints(false);
        row.addSubview(trailing);
        constraints.extend([
            trailing
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&far_end, -gap_to_far_end),
            trailing
                .centerYAnchor()
                .constraintEqualToAnchor(&row.centerYAnchor()),
        ]);
        far_end = trailing.leadingAnchor();
        gap_to_far_end = space::SMALL;
    }
    if let Some(detail) = content.detail {
        let detail = transient::label(
            detail,
            type_size::CALLOUT,
            Weight::Regular,
            Tone::Secondary,
            mtm,
        );
        never_squeezed(&detail);
        detail.setTranslatesAutoresizingMaskIntoConstraints(false);
        // Under the row's button, so the words do not swallow a click.
        row.addSubview_positioned_relativeTo(
            &detail,
            objc2_app_kit::NSWindowOrderingMode::Above,
            Some(&title),
        );
        constraints.extend([
            detail
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&far_end, -gap_to_far_end),
            detail
                .centerYAnchor()
                .constraintEqualToAnchor(&row.centerYAnchor()),
        ]);
        far_end = detail.leadingAnchor();
        gap_to_far_end = space::SMALL;
    }
    constraints.push(
        title
            .trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&far_end, -gap_to_far_end),
    );
    activate(&constraints);
    (row, button)
}

/// `image` in an image view of `side` by `side` points.
fn picture(image: &NSImage, side: f64, mtm: MainThreadMarker) -> Retained<NSImageView> {
    let view = NSImageView::imageViewWithImage(image, mtm);
    view.setImageScaling(objc2_app_kit::NSImageScaling::ScaleProportionallyUpOrDown);
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    activate(&[
        view.widthAnchor().constraintEqualToConstant(side),
        view.heightAnchor().constraintEqualToConstant(side),
    ]);
    view
}

/// Lets `label` end in an ellipsis instead of widening its panel.
fn shortens(label: &NSTextField) {
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
}

/// Keeps `label` whole: the title beside it shortens instead.
fn never_squeezed(label: &NSTextField) {
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    label.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
}

fn activate(constraints: &[Retained<NSLayoutConstraint>]) {
    for constraint in constraints {
        constraint.setActive(true);
    }
}

/// A switch: on or off, filled with `accent` while on. `label` is its
/// tooltip and what VoiceOver says. It is a toggle button, so its state
/// reads as any button's (`state()`), and `action` is sent on a click.
pub fn switch(
    on: bool,
    accent: &NSColor,
    label: &str,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button = quiet_switch(on, accent, label, mtm);
    unsafe {
        button.setTarget(Some(target));
        button.setAction(Some(action));
    }
    button
}

/// A [`switch`] that tells nobody when it is clicked: a dialog reads its
/// `state()` when it is confirmed.
pub fn quiet_switch(
    on: bool,
    accent: &NSColor,
    label: &str,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let off_track = colors::TEXT_SECONDARY
        .color()
        .colorWithAlphaComponent(SWITCH_OFF_OPACITY);
    let button = unsafe {
        NSButton::buttonWithImage_target_action(&switch_image(&off_track, false), None, None, mtm)
    };
    button.setButtonType(NSButtonType::Toggle);
    button.setAlternateImage(Some(&switch_image(accent, true)));
    button.setBordered(false);
    button.setImagePosition(NSCellImagePosition::ImageOnly);
    button.setState(if on {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
    let label = NSString::from_str(label);
    button.setToolTip(Some(&label));
    button.setAccessibilityLabel(Some(&label));
    button.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    button
}

/// The picture of a switch: a capsule in `track` with a white knob at
/// the far end when `on`, at the near end otherwise.
fn switch_image(track: &NSColor, on: bool) -> Retained<NSImage> {
    let track = track.retain();
    let draw = block2::RcBlock::new(move |bounds: NSRect| {
        let capsule = radius::capsule(bounds.size.height);
        track.setFill();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(bounds, capsule, capsule).fill();
        let knob_side = bounds.size.height - 2.0 * SWITCH_KNOB_INSET;
        let knob_left = if on {
            bounds.size.width - SWITCH_KNOB_INSET - knob_side
        } else {
            SWITCH_KNOB_INSET
        };
        NSColor::whiteColor().setFill();
        NSBezierPath::bezierPathWithOvalInRect(NSRect::new(
            NSPoint::new(
                bounds.origin.x + knob_left,
                bounds.origin.y + SWITCH_KNOB_INSET,
            ),
            NSSize::new(knob_side, knob_side),
        ))
        .fill();
        Bool::YES
    });
    NSImage::imageWithSize_flipped_drawingHandler(
        NSSize::new(SWITCH_WIDTH, SWITCH_HEIGHT),
        false,
        &draw,
    )
}

/// A small outlined capsule with a word on it ("Forget", "Reset"): what
/// a row offers beside its detail (`transient::capsule_button`). Returns the
/// capsule to put into the row and the button inside it, which the
/// caller may give an identifier.
pub fn chip_button(
    title: &str,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    transient::capsule_button(title, None, action, target, mtm)
}

/// A slider for a row, its filled part in `accent`. Sends `action` to
/// `target` while it is dragged.
pub fn slider(
    value: f64,
    minimum: f64,
    maximum: f64,
    accent: &NSColor,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSSlider> {
    let slider = unsafe {
        NSSlider::sliderWithValue_minValue_maxValue_target_action(
            value,
            minimum,
            maximum,
            Some(target),
            Some(action),
            mtm,
        )
    };
    slider.setContinuous(true);
    slider.setControlSize(NSControlSize::Small);
    slider.setTrackFillColor(Some(accent));
    slider
        .widthAnchor()
        .constraintEqualToConstant(SLIDER_WIDTH)
        .setActive(true);
    slider
}

/// The check mark of a status line that says protection is working, in
/// the secondary colour: the panels carry no colour of their own.
pub fn check_mark(mtm: MainThreadMarker) -> Retained<NSView> {
    let image = controls::tinted_symbol_image(
        "checkmark",
        symbol_size::SMALL,
        Weight::Semibold,
        &palette::TEXT_SECONDARY.color(),
    );
    let view = NSImageView::imageViewWithImage(&image, mtm);
    view.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    Retained::into_super(Retained::into_super(view))
}
