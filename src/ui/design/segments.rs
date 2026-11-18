//! A segmented picker in the round's own look (decision 55, ADR 0034 step
//! S6): a strip in the field colour with one word per segment; the chosen
//! segment is a neutral fill with a hairline, as a selected row is, and
//! its word is in the primary colour. The system's segmented control
//! fills its chosen segment with the system accent, which the round keeps
//! for other things.
//!
//! The strip is as high as the address field, so it can stand in the
//! field's place (the library in the sidebar).

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSButton, NSLayoutConstraint, NSStackView,
    NSStackViewDistribution, NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSSize, NSString};

use super::colors;
use super::controls::{self, Weight};
use super::tokens::{control_size, radius, space, type_size};

/// Between the strip's edge and its segments.
const STRIP_INSET: f64 = space::HAIRLINE;

/// The picker: the strip and its segments.
pub struct Segments {
    strip: Retained<NSBox>,
    segments: Vec<Segment>,
}

struct Segment {
    /// The fill and hairline behind the word; drawn for the chosen
    /// segment only.
    surface: Retained<NSBox>,
    button: Retained<NSButton>,
}

impl Segments {
    /// A picker with one segment per title, `chosen` being the one that
    /// starts selected. A click on a segment sends `action` to `target`;
    /// the sender is a button whose tag is the segment's position. The
    /// caller answers with [`Segments::choose`].
    pub fn new(
        titles: &[&str],
        chosen: usize,
        action: Sel,
        target: &AnyObject,
        mtm: MainThreadMarker,
    ) -> Segments {
        let strip = NSBox::new(mtm);
        strip.setBoxType(NSBoxType::Custom);
        strip.setTitlePosition(NSTitlePosition::NoTitle);
        strip.setContentViewMargins(NSSize::new(0.0, 0.0));
        strip.setCornerRadius(radius::FIELD);
        strip.setBorderWidth(0.0);
        strip.setFillColor(&colors::FIELD.color());
        strip.setTranslatesAutoresizingMaskIntoConstraints(false);

        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        // Equal shares where the words allow, but never narrower than a
        // segment's word: with eight panes in Settings, a fixed equal share
        // cut "Containers" and "Extensions" ("Contain…").
        row.setDistribution(NSStackViewDistribution::Fill);
        row.setSpacing(STRIP_INSET);
        row.setTranslatesAutoresizingMaskIntoConstraints(false);
        strip.addSubview(&row);

        let segments: Vec<Segment> = titles
            .iter()
            .enumerate()
            .map(|(position, title)| make_segment(title, position, action, target, mtm))
            .collect();
        let mut constraints: Vec<Retained<NSLayoutConstraint>> = vec![
            strip
                .heightAnchor()
                .constraintEqualToConstant(control_size::field()),
            row.topAnchor()
                .constraintEqualToAnchor_constant(&strip.topAnchor(), STRIP_INSET),
            row.bottomAnchor()
                .constraintEqualToAnchor_constant(&strip.bottomAnchor(), -STRIP_INSET),
            row.leadingAnchor()
                .constraintEqualToAnchor_constant(&strip.leadingAnchor(), STRIP_INSET),
            row.trailingAnchor()
                .constraintEqualToAnchor_constant(&strip.trailingAnchor(), -STRIP_INSET),
        ];
        for segment in &segments {
            row.addArrangedSubview(&segment.surface);
            constraints.push(
                segment
                    .surface
                    .heightAnchor()
                    .constraintEqualToAnchor(&row.heightAnchor()),
            );
            let word_width = segment.button.fittingSize().width.ceil() + 2.0 * space::SMALL;
            let at_least_the_word = segment
                .surface
                .widthAnchor()
                .constraintGreaterThanOrEqualToConstant(word_width);
            at_least_the_word.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
            constraints.push(at_least_the_word);
            if let Some(first) = segments.first() {
                let equal_share = segment
                    .surface
                    .widthAnchor()
                    .constraintEqualToAnchor(&first.surface.widthAnchor());
                equal_share.setPriority(objc2_app_kit::NSLayoutPriorityDefaultLow);
                constraints.push(equal_share);
            }
        }
        for constraint in constraints {
            constraint.setActive(true);
        }
        let picker = Segments { strip, segments };
        picker.choose(chosen);
        picker
    }

    /// The picker's view.
    pub fn view(&self) -> &NSView {
        &self.strip
    }

    /// Shows the segment at `position` as the chosen one.
    pub fn choose(&self, position: usize) {
        for (index, segment) in self.segments.iter().enumerate() {
            let chosen = index == position;
            segment.surface.setTransparent(!chosen);
            let word_colour = if chosen {
                colors::TEXT_PRIMARY
            } else {
                colors::TEXT_SECONDARY
            };
            segment
                .button
                .setContentTintColor(Some(&word_colour.color()));
            segment.button.setAccessibilitySelected(chosen);
        }
    }
}

/// One segment: a word on a surface that shows only while chosen.
fn make_segment(
    title: &str,
    position: usize,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Segment {
    let surface = NSBox::new(mtm);
    surface.setBoxType(NSBoxType::Custom);
    surface.setTitlePosition(NSTitlePosition::NoTitle);
    surface.setContentViewMargins(NSSize::new(0.0, 0.0));
    // Concentric with the strip's corner.
    surface.setCornerRadius(radius::FIELD - STRIP_INSET);
    surface.setBorderWidth(colors::HAIRLINE_WIDTH);
    surface.setBorderColor(&colors::HAIRLINE.color());
    surface.setFillColor(&colors::SELECTED_ROW.color());
    surface.setTranslatesAutoresizingMaskIntoConstraints(false);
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
    // The segments share the strip, each at least as wide as its word
    // (`Segments::new`); when even that does not fit, a long word is cut,
    // not the strip widened.
    button.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    surface.addSubview(&button);
    for constraint in [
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
    Segment { surface, button }
}
