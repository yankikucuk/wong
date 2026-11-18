//! Grouped cards of rows (ADR 0040), the way LookAway lays out settings:
//! a pane is a column of [`section_header`]s, each followed by one or
//! more [`card`]s; a card holds [`Row`]s separated by one-point lines
//! that stop short of the card's edges.
//!
//! Row kinds, all built from [`Row`]:
//!
//! - plain: a title at the leading end, a control at the far end; about
//!   38 points high;
//! - with an icon: a 24-point gradient tile (navigation) or a grey circle
//!   (a setting) before the title; at least 44 points high;
//! - with a subtitle: the title over a secondary line that wraps, the
//!   control beside both;
//! - [`navigation_row`]: an icon tile, a title, a secondary value and a
//!   chevron; the whole row is one button that opens a sub-page;
//! - [`text_row`]: a help paragraph inside a card;
//! - [`content_row`]: anything else (a row of choice tiles), padded like
//!   a row.
//!
//! Cards have no border and no shadow: they are one fill step above the
//! window. Every builder takes the card's width, because wrapped text
//! needs a width to measure its height before the window is sized.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSImageView, NSLayoutAttribute, NSLayoutConstraintOrientation,
    NSStackView, NSStackViewDistribution, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSString};

use super::colors;
use super::controls::{self, Weight};
use super::palette;
use super::popup;
use super::shape::{Corners, Fill, ShapeView};
use super::tokens::{radius, space, type_size};

/// A plain row's height, in points.
pub const ROW_HEIGHT: f64 = 38.0;
/// The least height of a row with an icon.
pub const ICON_ROW_HEIGHT: f64 = 44.0;
/// Above and below a row's content when it is taller than a plain row.
const ROW_VERTICAL_PADDING: f64 = 9.0;
/// Between an icon and the title, and between the trailing controls.
const ROW_GAP: f64 = space::SMALL;
/// Between the words and the first trailing control.
const TRAILING_GAP: f64 = space::MEDIUM;

/// What a row shows under its title.
pub enum Detail {
    None,
    /// A secondary line that wraps.
    Text(String),
    /// A view of the caller's (a line with marks and names).
    View(Retained<NSView>),
}

/// One row of a card. Build it with [`Row::new`] and the `with_…`
/// methods, then turn it into a view with [`Row::build`].
pub struct Row {
    leading: Option<Retained<NSView>>,
    title: String,
    title_weight: Weight,
    title_accessory: Option<Retained<NSView>>,
    detail: Detail,
    trailing: Vec<Retained<NSView>>,
    dimmed: bool,
}

impl Row {
    /// A row titled `title` with nothing else yet.
    pub fn new(title: &str) -> Row {
        Row {
            leading: None,
            title: title.to_string(),
            title_weight: Weight::Regular,
            title_accessory: None,
            detail: Detail::None,
            trailing: Vec::new(),
            dimmed: false,
        }
    }

    /// Puts `icon` (a gradient tile or a grey circle) before the title.
    pub fn with_leading(mut self, icon: Retained<NSView>) -> Row {
        self.leading = Some(icon);
        self
    }

    /// Writes the title in `weight` instead of regular.
    pub fn with_title_weight(mut self, weight: Weight) -> Row {
        self.title_weight = weight;
        self
    }

    /// Puts `accessory` right after the title (a keycap with a trigger).
    pub fn with_title_accessory(mut self, accessory: Retained<NSView>) -> Row {
        self.title_accessory = Some(accessory);
        self
    }

    /// A secondary line under the title, wrapped to the room left.
    pub fn with_subtitle(mut self, subtitle: &str) -> Row {
        self.detail = Detail::Text(subtitle.to_string());
        self
    }

    /// A view of the caller's under the title.
    pub fn with_detail_view(mut self, view: Retained<NSView>) -> Row {
        self.detail = Detail::View(view);
        self
    }

    /// Adds `control` at the far end, after the controls added before.
    pub fn with_trailing(mut self, control: Retained<NSView>) -> Row {
        self.trailing.push(control);
        self
    }

    /// Shows the words at half strength: a row that is kept but not in
    /// use (a search shortcut that is off).
    pub fn dimmed(mut self, dimmed: bool) -> Row {
        self.dimmed = dimmed;
        self
    }

    /// The row as a view `width` points wide (the card's width). A pop-up
    /// among the trailing controls gets the title as its spoken label.
    pub fn build(self, width: f64, mtm: MainThreadMarker) -> Retained<NSView> {
        let spoken_title = self.title.trim_end_matches(':').to_string();
        for control in &self.trailing {
            if let Some(found) = popup::find_popup(control) {
                popup::set_spoken_label(&found, &spoken_title);
            }
        }

        let trailing = NSStackView::new(mtm);
        trailing.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        trailing.setSpacing(ROW_GAP);
        // In the trailing gravity area: should the stack be given more
        // room than its controls need, they still end at the card's edge.
        for control in &self.trailing {
            trailing.addView_inGravity(control, objc2_app_kit::NSStackViewGravity::Trailing);
        }
        // High, not required: a stack view ignores a required hugging
        // priority, and then grew to fill the row.
        hug(&trailing, objc2_app_kit::NSLayoutPriorityDefaultHigh);
        let trailing_width = if self.trailing.is_empty() {
            0.0
        } else {
            trailing.fittingSize().width + TRAILING_GAP
        };
        let leading_width = self.leading.as_ref().map_or(0.0, |icon| {
            icon.fittingSize().width + ROW_GAP + space::EXTRA_SMALL
        });
        let accessory_width = self
            .title_accessory
            .as_ref()
            .map_or(0.0, |accessory| accessory.fittingSize().width + ROW_GAP);
        let words_width =
            (width - 2.0 * space::CARD_INSET - leading_width - trailing_width).max(80.0);

        let title = wrapping_label(
            &self.title,
            type_size::BODY,
            self.title_weight,
            palette::TEXT_PRIMARY,
            words_width - accessory_width,
            mtm,
        );
        let title_line = NSStackView::new(mtm);
        title_line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        title_line.setAlignment(NSLayoutAttribute::CenterY);
        title_line.setSpacing(ROW_GAP);
        title_line.addArrangedSubview(&title);
        if let Some(accessory) = &self.title_accessory {
            title_line.addArrangedSubview(accessory);
        }

        let words = NSStackView::new(mtm);
        words.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        words.setAlignment(NSLayoutAttribute::Leading);
        words.setSpacing(space::HAIRLINE);
        words.addArrangedSubview(&title_line);
        match self.detail {
            Detail::None => {}
            Detail::Text(subtitle) => {
                // Help text under a title: a step smaller than the title,
                // as LookAway's help paragraphs are, so long notes stay
                // calm.
                let line = wrapping_label(
                    &subtitle,
                    type_size::FOOTNOTE,
                    Weight::Regular,
                    palette::TEXT_SECONDARY,
                    words_width,
                    mtm,
                );
                words.addArrangedSubview(&line);
            }
            Detail::View(view) => words.addArrangedSubview(&view),
        }
        if self.dimmed {
            words.setAlphaValue(0.5);
        }
        // The words take the room the controls leave, so every row's
        // controls end on one line at the card's edge.
        hug(&words, objc2_app_kit::NSLayoutPriorityDefaultLow - 1.0);

        // A plain view with its own constraints: the words start at the
        // card's inset (after the icon), the controls end at the inset on
        // the far side, and both stay at least the padding away from the
        // row's top and bottom, so a wrapped row never touches its
        // separators. (A stack view here let short rows end their
        // controls short of the card's edge.)
        let line = NSView::new(mtm);
        line.setTranslatesAutoresizingMaskIntoConstraints(false);
        let content: Retained<NSView> = match &self.leading {
            Some(icon) => {
                let lead = NSStackView::new(mtm);
                lead.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                lead.setAlignment(NSLayoutAttribute::CenterY);
                lead.setSpacing(ROW_GAP + space::EXTRA_SMALL);
                lead.addArrangedSubview(icon);
                lead.addArrangedSubview(&words);
                hug(&lead, objc2_app_kit::NSLayoutPriorityDefaultLow - 1.0);
                Retained::into_super(lead)
            }
            None => Retained::into_super(words),
        };
        let minimum_height = if self.leading.is_some() {
            ICON_ROW_HEIGHT
        } else {
            ROW_HEIGHT
        };
        content.setTranslatesAutoresizingMaskIntoConstraints(false);
        line.addSubview(&content);
        let mut constraints = vec![
            line.widthAnchor().constraintEqualToConstant(width),
            line.heightAnchor()
                .constraintGreaterThanOrEqualToConstant(minimum_height),
            content
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&line.leadingAnchor(), space::CARD_INSET),
            content
                .centerYAnchor()
                .constraintEqualToAnchor(&line.centerYAnchor()),
        ];
        let mut vertically_padded = vec![content.clone()];
        if self.trailing.is_empty() {
            constraints.push(
                content
                    .trailingAnchor()
                    .constraintLessThanOrEqualToAnchor_constant(
                        &line.trailingAnchor(),
                        -space::CARD_INSET,
                    ),
            );
        } else {
            trailing.setTranslatesAutoresizingMaskIntoConstraints(false);
            line.addSubview(&trailing);
            constraints.extend([
                trailing
                    .trailingAnchor()
                    .constraintEqualToAnchor_constant(&line.trailingAnchor(), -space::CARD_INSET),
                trailing
                    .centerYAnchor()
                    .constraintEqualToAnchor(&line.centerYAnchor()),
                content
                    .trailingAnchor()
                    .constraintLessThanOrEqualToAnchor_constant(
                        &trailing.leadingAnchor(),
                        -TRAILING_GAP,
                    ),
            ]);
            // The words take the room the controls leave (a line under
            // the title is cut only when that room is used up), unless
            // that would squeeze the controls.
            let fill = content
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&trailing.leadingAnchor(), -TRAILING_GAP);
            fill.setPriority(objc2_app_kit::NSLayoutPriorityDefaultLow + 5.0);
            constraints.push(fill);
            vertically_padded.push(Retained::into_super(trailing));
        }
        for view in &vertically_padded {
            constraints.extend([
                view.topAnchor()
                    .constraintGreaterThanOrEqualToAnchor_constant(
                        &line.topAnchor(),
                        ROW_VERTICAL_PADDING,
                    ),
                view.bottomAnchor()
                    .constraintLessThanOrEqualToAnchor_constant(
                        &line.bottomAnchor(),
                        -ROW_VERTICAL_PADDING,
                    ),
            ]);
        }
        // As short as the content and padding allow.
        let snug = line
            .heightAnchor()
            .constraintEqualToConstant(minimum_height);
        snug.setPriority(objc2_app_kit::NSLayoutPriorityDefaultLow);
        constraints.push(snug);
        for constraint in constraints {
            constraint.setActive(true);
        }
        line
    }
}

/// A card of `rows`, `width` points wide, a separator between two rows.
pub fn card(rows: Vec<Retained<NSView>>, width: f64, mtm: MainThreadMarker) -> Retained<NSView> {
    let surface = ShapeView::new(
        Fill::Solid(palette::CARD),
        Corners::Radius(radius::GROUPED_CARD),
        mtm,
    );
    let column = NSStackView::new(mtm);
    column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    column.setAlignment(NSLayoutAttribute::CenterX);
    column.setSpacing(0.0);
    column.setTranslatesAutoresizingMaskIntoConstraints(false);
    for (position, row) in rows.iter().enumerate() {
        if position > 0 {
            column.addArrangedSubview(&separator(width - 2.0 * space::CARD_INSET, mtm));
        }
        column.addArrangedSubview(row);
    }
    surface.addSubview(&column);
    for constraint in [
        column
            .topAnchor()
            .constraintEqualToAnchor(&surface.topAnchor()),
        column
            .bottomAnchor()
            .constraintEqualToAnchor(&surface.bottomAnchor()),
        column
            .leadingAnchor()
            .constraintEqualToAnchor(&surface.leadingAnchor()),
        column
            .trailingAnchor()
            .constraintEqualToAnchor(&surface.trailingAnchor()),
        surface.widthAnchor().constraintEqualToConstant(width),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(surface)
}

/// The one-point line between two rows, `width` points long.
pub fn separator(width: f64, mtm: MainThreadMarker) -> Retained<NSView> {
    let line = ShapeView::new(Fill::Solid(palette::SEPARATOR), Corners::Radius(0.0), mtm);
    for constraint in [
        line.heightAnchor()
            .constraintEqualToConstant(colors::HAIRLINE_WIDTH),
        line.widthAnchor().constraintEqualToConstant(width),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(line)
}

/// A section's header outside its card: `title` in bold primary, lined
/// up with the rows' text, and `accessories` (filled buttons) at the far
/// end, `width` points wide.
pub fn section_header(
    title: &str,
    accessories: Vec<Retained<NSView>>,
    width: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let label = controls::label(title, type_size::BODY, Weight::Bold, mtm);
    label.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    label.setAccessibilityRole(Some(unsafe {
        objc2_app_kit::NSAccessibilityStaticTextRole
    }));
    hug(&label, objc2_app_kit::NSLayoutPriorityDefaultLow - 1.0);
    let line = NSStackView::new(mtm);
    line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    line.setDistribution(NSStackViewDistribution::Fill);
    line.setAlignment(NSLayoutAttribute::CenterY);
    line.setSpacing(ROW_GAP);
    line.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: space::CARD_INSET,
        bottom: 0.0,
        right: 0.0,
    });
    line.addArrangedSubview(&label);
    for accessory in &accessories {
        line.addArrangedSubview(accessory);
    }
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    line.widthAnchor()
        .constraintEqualToConstant(width)
        .setActive(true);
    Retained::into_super(line)
}

/// A help paragraph inside a card, in the secondary colour, padded like
/// a row's text and wrapped to `width` (the card's width).
pub fn text_row(content: &str, width: f64, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = wrapping_label(
        content,
        type_size::FOOTNOTE,
        Weight::Regular,
        palette::TEXT_SECONDARY,
        width - 2.0 * space::CARD_INSET,
        mtm,
    );
    content_row(&label, width, ROW_VERTICAL_PADDING + 1.0, mtm)
}

/// `view` padded like a row's content (the card inset at the sides,
/// `vertical_padding` above and below), `width` points wide.
pub fn content_row(
    view: &NSView,
    width: f64,
    vertical_padding: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let line = NSStackView::new(mtm);
    line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    line.setAlignment(NSLayoutAttribute::CenterY);
    line.setEdgeInsets(NSEdgeInsets {
        top: vertical_padding,
        left: space::CARD_INSET,
        bottom: vertical_padding,
        right: space::CARD_INSET,
    });
    line.addArrangedSubview(view);
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    line.widthAnchor()
        .constraintEqualToConstant(width)
        .setActive(true);
    Retained::into_super(line)
}

/// A row that opens a sub-page: `tile`, `title`, `value` in the secondary
/// colour and a chevron. The whole row is one button that sends `action`
/// to `target`; it is returned too, for a tag or an identifier.
pub fn navigation_row(
    tile: Retained<NSView>,
    title: &str,
    value: &str,
    action: Sel,
    target: &AnyObject,
    width: f64,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    let value_label = controls::label(value, type_size::BODY, Weight::Regular, mtm);
    value_label.setTextColor(Some(&palette::TEXT_SECONDARY.color()));
    let chevron = NSImageView::imageViewWithImage(
        &controls::tinted_symbol_image(
            "chevron.right",
            type_size::BODY,
            Weight::Semibold,
            &palette::TEXT_SECONDARY.color(),
        ),
        mtm,
    );
    chevron.setAccessibilityElement(false);
    value_label.setAccessibilityElement(false);
    let row = Row::new(title)
        .with_leading(tile)
        .with_trailing(Retained::into_super(Retained::into_super(value_label)))
        .with_trailing(Retained::into_super(Retained::into_super(chevron)))
        .build(width, mtm);
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(""),
            Some(target),
            Some(action),
            mtm,
        )
    };
    button.setTransparent(true);
    button.setAccessibilityLabel(Some(&NSString::from_str(&format!("{title}, {value}"))));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.addSubview(&button);
    for constraint in [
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
    ] {
        constraint.setActive(true);
    }
    (row, button)
}

/// A non-editable label that wraps at `width` points, in `size`,
/// `weight` and `colour`.
pub fn wrapping_label(
    content: &str,
    size: f64,
    weight: Weight,
    colour: colors::Token,
    width: f64,
    mtm: MainThreadMarker,
) -> Retained<NSTextField> {
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(content), mtm);
    label.setFont(Some(&controls::font(size, weight)));
    label.setTextColor(Some(&colour.color()));
    label.setSelectable(false);
    label.setPreferredMaxLayoutWidth(width.max(40.0));
    label
}

/// Sets how strongly `view` keeps its own width in a row.
fn hug(view: &NSView, priority: f32) {
    view.setContentHuggingPriority_forOrientation(
        priority,
        NSLayoutConstraintOrientation::Horizontal,
    );
}
