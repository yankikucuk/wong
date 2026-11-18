//! Builders for controls that repeat across windows, so each looks and
//! behaves the same everywhere: every symbol button has a tooltip and a
//! spoken label, labels use the type scale and the text colour tokens.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSButton, NSColor, NSControlSize, NSFont, NSFontWeight,
    NSFontWeightBold, NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold, NSImage,
    NSImageSymbolConfiguration, NSLayoutConstraintOrientation, NSTextField, NSTitlePosition,
    NSView,
};
use objc2_foundation::{MainThreadMarker, NSString};

use super::colors;
use super::tokens::{control_size, radius, space, symbol_size, type_size};
/// Font weights the interface uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
    Bold,
}

impl Weight {
    fn font_weight(self) -> NSFontWeight {
        unsafe {
            match self {
                Weight::Regular => NSFontWeightRegular,
                Weight::Medium => NSFontWeightMedium,
                Weight::Semibold => NSFontWeightSemibold,
                Weight::Bold => NSFontWeightBold,
            }
        }
    }
}

/// The system's monospaced font at `size` (one of `type_size`) and
/// `weight`, for values read digit by digit.
pub fn monospaced_font(size: f64, weight: Weight) -> Retained<NSFont> {
    NSFont::monospacedSystemFontOfSize_weight(size, weight.font_weight())
}

/// The system font at `size` (one of `type_size`) and `weight`.
pub fn font(size: f64, weight: Weight) -> Retained<NSFont> {
    NSFont::systemFontOfSize_weight(size, weight.font_weight())
}

/// SF Pro Rounded at `size` and `weight`: the redesign's numerals (the
/// new tab page's clock, counters on glass; ADR 0040). Falls back to the
/// plain system font if the rounded design is missing.
pub fn rounded_font(size: f64, weight: Weight) -> Retained<NSFont> {
    let plain = font(size, weight);
    // SAFETY: the design name is a constant AppKit exports.
    let rounded = unsafe {
        plain
            .fontDescriptor()
            .fontDescriptorWithDesign(objc2_app_kit::NSFontDescriptorSystemDesignRounded)
    };
    rounded
        .and_then(|descriptor| NSFont::fontWithDescriptor_size(&descriptor, size))
        .unwrap_or(plain)
}

/// An SF Symbol at `point_size` (one of `symbol_size`). `label` is what
/// VoiceOver says for the image; pass `None` when the control around it
/// carries the label.
pub fn symbol_image(
    name: &str,
    point_size: f64,
    weight: Weight,
    label: Option<&str>,
) -> Retained<NSImage> {
    let description = label.map(NSString::from_str);
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        description.as_deref(),
    )
    .expect("SF Symbols ship with macOS");
    let configuration = NSImageSymbolConfiguration::configurationWithPointSize_weight(
        point_size,
        weight.font_weight(),
    );
    image
        .imageWithSymbolConfiguration(&configuration)
        .unwrap_or(image)
}

/// An SF Symbol drawn in `color` whatever the control around it is tinted
/// with, for a quiet glyph next to a title in another colour.
pub fn tinted_symbol_image(
    name: &str,
    point_size: f64,
    weight: Weight,
    color: &NSColor,
) -> Retained<NSImage> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    )
    .expect("SF Symbols ship with macOS");
    let size = NSImageSymbolConfiguration::configurationWithPointSize_weight(
        point_size,
        weight.font_weight(),
    );
    let palette = NSImageSymbolConfiguration::configurationWithPaletteColors(
        &objc2_foundation::NSArray::from_slice(&[color]),
    );
    image
        .imageWithSymbolConfiguration(&size.configurationByApplyingConfiguration(&palette))
        .unwrap_or(image)
}

/// An SF Symbol in two colours: its first layer in `primary`, the rest in
/// `secondary` (ⓧ: the cross in the colour of what is behind, the disc
/// in a quiet grey), for glyphs whose layers must differ.
pub fn two_tone_symbol_image(
    name: &str,
    point_size: f64,
    weight: Weight,
    primary: &NSColor,
    secondary: &NSColor,
) -> Retained<NSImage> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    )
    .expect("SF Symbols ship with macOS");
    let size = NSImageSymbolConfiguration::configurationWithPointSize_weight(
        point_size,
        weight.font_weight(),
    );
    let palette = NSImageSymbolConfiguration::configurationWithPaletteColors(
        &objc2_foundation::NSArray::from_slice(&[primary, secondary]),
    );
    image
        .imageWithSymbolConfiguration(&size.configurationByApplyingConfiguration(&palette))
        .unwrap_or(image)
}

/// A borderless button showing `symbol`, with `label` as its tooltip and
/// spoken label.
pub fn symbol_button(
    symbol: &str,
    point_size: f64,
    label: &str,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let image = symbol_image(symbol, point_size, Weight::Regular, Some(label));
    let button =
        unsafe { NSButton::buttonWithImage_target_action(&image, Some(target), Some(action), mtm) };
    button.setBordered(false);
    set_label(&button, label);
    button
}

/// A square, borderless icon button of `control_size::icon_button()`, with a
/// `symbol_size::LARGE` symbol: the toolbar and sidebar controls, so rows
/// of them line up.
pub fn icon_button(
    symbol: &str,
    label: &str,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button = symbol_button(symbol, symbol_size::LARGE, label, action, target, mtm);
    button.setControlSize(NSControlSize::Large);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        button
            .widthAnchor()
            .constraintEqualToConstant(control_size::icon_button()),
        button
            .heightAnchor()
            .constraintEqualToConstant(control_size::icon_button()),
    ] {
        constraint.setActive(true);
    }
    button
}

/// Changes a symbol button's symbol together with its tooltip and spoken
/// label.
pub fn set_symbol(button: &NSButton, symbol: &str, point_size: f64, label: &str) {
    button.setImage(Some(&symbol_image(
        symbol,
        point_size,
        Weight::Regular,
        Some(label),
    )));
    set_label(button, label);
}

fn set_label(button: &NSButton, label: &str) {
    let label = NSString::from_str(label);
    button.setToolTip(Some(&label));
    button.setAccessibilityLabel(Some(&label));
}

/// A non-editable label in the type scale and the primary text colour.
pub fn label(
    content: &str,
    size: f64,
    weight: Weight,
    mtm: MainThreadMarker,
) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(content), mtm);
    label.setFont(Some(&font(size, weight)));
    label.setTextColor(Some(&colors::TEXT_PRIMARY.color()));
    label
}

/// A label in the secondary text colour, for notes and empty states.
pub fn secondary_label(content: &str, size: f64, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = label(content, size, Weight::Regular, mtm);
    label.setTextColor(Some(&colors::TEXT_SECONDARY.color()));
    label
}

/// A key label: the keys' glyphs ("esc", "↩", "⌘T") in a small outlined
/// chip, the way every floating surface names a key (decision 55).
pub fn key_label(keys: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let chip = NSBox::new(mtm);
    chip.setBoxType(NSBoxType::Custom);
    chip.setTitlePosition(NSTitlePosition::NoTitle);
    chip.setCornerRadius(radius::KEY);
    chip.setBorderWidth(colors::HAIRLINE_WIDTH);
    chip.setBorderColor(&colors::HAIRLINE.color());
    chip.setFillColor(&NSColor::clearColor());
    chip.setTranslatesAutoresizingMaskIntoConstraints(false);
    let glyphs = label(keys, type_size::CAPTION, Weight::Medium, mtm);
    glyphs.setTextColor(Some(&colors::TEXT_SECONDARY.color()));
    glyphs.setTranslatesAutoresizingMaskIntoConstraints(false);
    // The chip is as large as its glyphs plus padding, and never squeezed.
    for orientation in [
        NSLayoutConstraintOrientation::Horizontal,
        NSLayoutConstraintOrientation::Vertical,
    ] {
        glyphs.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            orientation,
        );
        chip.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            orientation,
        );
    }
    chip.addSubview(&glyphs);
    for constraint in [
        glyphs
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&chip.leadingAnchor(), space::EXTRA_SMALL),
        glyphs
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&chip.trailingAnchor(), -space::EXTRA_SMALL),
        glyphs
            .topAnchor()
            .constraintEqualToAnchor_constant(&chip.topAnchor(), space::HAIRLINE),
        glyphs
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&chip.bottomAnchor(), -space::HAIRLINE),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(chip)
}

/// A keycap (ADR 0040): `keys` ("Esc", "⌘L") in 11-point semibold inside
/// a one-point outlined rounded rectangle, the way LookAway names a key
/// in a hint ("Press [Esc] twice"). Unlike [`key_label`], which serves
/// the Quiet Graphite surfaces, it is drawn with the redesign's palette.
pub fn keycap(keys: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    use super::palette;
    use super::shape::{Corners, Fill, ShapeView};
    let cap = ShapeView::new(Fill::None, Corners::Radius(radius::KEY), mtm);
    cap.set_rim(Some((palette::RECORDER_RIM, colors::HAIRLINE_WIDTH)));
    let glyphs = label(keys, type_size::CAPTION, Weight::Semibold, mtm);
    glyphs.setTextColor(Some(&palette::TEXT_SECONDARY.color()));
    glyphs.setTranslatesAutoresizingMaskIntoConstraints(false);
    cap.addSubview(&glyphs);
    for orientation in [
        NSLayoutConstraintOrientation::Horizontal,
        NSLayoutConstraintOrientation::Vertical,
    ] {
        glyphs.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            orientation,
        );
        cap.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            orientation,
        );
    }
    for constraint in [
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
    ] {
        constraint.setActive(true);
    }
    cap.setAccessibilityElement(true);
    cap.setAccessibilityRole(Some(unsafe {
        objc2_app_kit::NSAccessibilityStaticTextRole
    }));
    cap.setAccessibilityLabel(Some(&NSString::from_str(keys)));
    Retained::into_super(cap)
}

/// A small tag that names a state of the window ("Private"): `content`
/// in `colour` on the selected-row fill, shaped like a key label.
pub fn tag_label(content: &str, colour: &NSColor, mtm: MainThreadMarker) -> Retained<NSView> {
    let tag = NSBox::new(mtm);
    tag.setBoxType(NSBoxType::Custom);
    tag.setTitlePosition(NSTitlePosition::NoTitle);
    tag.setCornerRadius(radius::KEY);
    tag.setBorderWidth(colors::HAIRLINE_WIDTH);
    tag.setBorderColor(&colors::HAIRLINE.color());
    tag.setFillColor(&colors::SELECTED_ROW.color());
    tag.setTranslatesAutoresizingMaskIntoConstraints(false);
    let words = label(content, type_size::CAPTION, Weight::Semibold, mtm);
    words.setTextColor(Some(colour));
    words.setTranslatesAutoresizingMaskIntoConstraints(false);
    words.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    tag.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    tag.addSubview(&words);
    for constraint in [
        words
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&tag.leadingAnchor(), space::TIGHT),
        words
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&tag.trailingAnchor(), -space::TIGHT),
        words
            .topAnchor()
            .constraintEqualToAnchor_constant(&tag.topAnchor(), space::HAIRLINE),
        words
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&tag.bottomAnchor(), -space::HAIRLINE),
    ] {
        constraint.setActive(true);
    }
    tag.setAccessibilityElement(true);
    tag.setAccessibilityRole(Some(unsafe {
        objc2_app_kit::NSAccessibilityStaticTextRole
    }));
    tag.setAccessibilityLabel(Some(&NSString::from_str(content)));
    Retained::into_super(tag)
}

/// A one-point line in the hairline colour, as wide as whatever it is
/// pinned to: what separates the parts of a surface.
pub fn hairline(mtm: MainThreadMarker) -> Retained<NSView> {
    let line = NSBox::new(mtm);
    line.setBoxType(NSBoxType::Custom);
    line.setTitlePosition(NSTitlePosition::NoTitle);
    line.setBorderWidth(0.0);
    line.setFillColor(&colors::HAIRLINE.color());
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    line.heightAnchor()
        .constraintEqualToConstant(colors::HAIRLINE_WIDTH)
        .setActive(true);
    Retained::into_super(line)
}

/// A push button in the round's look: `title` on a small rounded surface
/// with a hairline, for the few places a window offers plain commands
/// (the welcome window's Skip, Back and Next). The system's push button
/// fills its default one with the system accent, which the round keeps
/// out of its windows.
///
/// `prominent` is for the command Return triggers: the selected-row fill
/// and a heavier word, where the others are on the field colour. Returns
/// the surface to lay out and the button inside it, which the caller may
/// give a key equivalent.
pub fn push_button(
    title: &str,
    prominent: bool,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    let surface = NSBox::new(mtm);
    surface.setBoxType(NSBoxType::Custom);
    surface.setTitlePosition(NSTitlePosition::NoTitle);
    surface.setContentViewMargins(objc2_foundation::NSSize::new(0.0, 0.0));
    surface.setCornerRadius(radius::CONTROL);
    surface.setBorderWidth(colors::HAIRLINE_WIDTH);
    surface.setBorderColor(&colors::HAIRLINE.color());
    surface.setFillColor(
        &if prominent {
            colors::SELECTED_ROW
        } else {
            colors::FIELD
        }
        .color(),
    );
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
    let weight = if prominent {
        Weight::Semibold
    } else {
        Weight::Regular
    };
    button.setFont(Some(&font(type_size::BODY, weight)));
    button.setContentTintColor(Some(&colors::TEXT_PRIMARY.color()));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    surface.addSubview(&button);
    for constraint in [
        button
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&surface.leadingAnchor(), space::MEDIUM),
        button
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&surface.trailingAnchor(), -space::MEDIUM),
        button
            .topAnchor()
            .constraintEqualToAnchor_constant(&surface.topAnchor(), space::EXTRA_SMALL),
        button
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&surface.bottomAnchor(), -space::EXTRA_SMALL),
    ] {
        constraint.setActive(true);
    }
    for view in [&*surface as &NSView, &*button] {
        view.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            NSLayoutConstraintOrientation::Horizontal,
        );
    }
    (Retained::into_super(surface), button)
}
