//! The small drawn previews on Settings' option cards (decision 55, step
//! S7): what a miniature window looks like with tabs in the sidebar or on
//! top, and how tall the rows of a list are in Airy and Compact density.
//!
//! Pure geometry: [`shapes`] lists the rounded rectangles of a preview in
//! the order they are drawn, and the settings window fills each with the
//! colour token of its [`Part`]. Lengths are in points, the origin is the
//! preview's top-left corner and y grows downwards.

/// Width of every preview.
pub const WIDTH: f64 = 100.0;
/// Height of every preview.
pub const HEIGHT: f64 = 60.0;

/// What an option card previews.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preview {
    /// A window with its tabs as rows beside the page.
    TabsInSidebar,
    /// A window with its tabs as pills above the page.
    TabsOnTop,
    /// A list with roomy rows.
    DensityAiry,
    /// The same list with tight rows: more of them fit.
    DensityCompact,
}

/// Which part of the interface a shape stands for, and so which colour
/// tokens it is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The window's ground: the first shape of every preview.
    Window,
    /// The page card.
    Card,
    /// A tab or list row.
    Row,
    /// The selected tab or row.
    SelectedRow,
}

/// One rounded rectangle of a preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub part: Part,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// The corner radius.
    pub radius: f64,
}

/// Between the miniature window's edge and what is inside it.
const INSET: f64 = 5.0;
/// Corner radius of the miniature window.
const WINDOW_RADIUS: f64 = 7.0;
/// Corner radius of the page card inside it.
const CARD_RADIUS: f64 = 4.0;
/// Width of the miniature sidebar's rows.
const SIDEBAR_ROW_WIDTH: f64 = 26.0;
/// Height of a miniature tab, in the sidebar or on top.
const TAB_HEIGHT: f64 = 6.0;
/// Width of a miniature tab pill on top.
const PILL_WIDTH: f64 = 20.0;
/// Between two miniature tabs.
const TAB_GAP: f64 = 3.0;
/// How many tabs a layout preview shows.
const TAB_COUNT: usize = 3;
/// Row height, gap and count of the two density previews. Compact shows
/// more rows in the same room, which is the point of the setting.
const AIRY_ROWS: (f64, f64, usize) = (10.0, 5.0, 3);
/// See [`AIRY_ROWS`].
const COMPACT_ROWS: (f64, f64, usize) = (6.0, 3.0, 5);
/// Between the miniature window's edge and the rows of a density preview.
const LIST_INSET: f64 = 9.0;

/// The shapes of `preview`, in drawing order: the window first, then
/// what lies on it. The first tab or row is the selected one.
pub fn shapes(preview: Preview) -> Vec<Shape> {
    let mut shapes = vec![Shape {
        part: Part::Window,
        x: 0.0,
        y: 0.0,
        width: WIDTH,
        height: HEIGHT,
        radius: WINDOW_RADIUS,
    }];
    match preview {
        Preview::TabsInSidebar => {
            let card_left = INSET + SIDEBAR_ROW_WIDTH + INSET;
            shapes.push(card(card_left, INSET));
            shapes.extend(rows(
                INSET,
                INSET + TAB_GAP,
                SIDEBAR_ROW_WIDTH,
                (TAB_HEIGHT, TAB_GAP, TAB_COUNT),
            ));
        }
        Preview::TabsOnTop => {
            shapes.push(card(INSET, INSET + TAB_HEIGHT + TAB_GAP));
            shapes.extend((0..TAB_COUNT).map(|position| Shape {
                part: part_at(position),
                x: INSET + position as f64 * (PILL_WIDTH + TAB_GAP),
                y: INSET,
                width: PILL_WIDTH,
                height: TAB_HEIGHT,
                radius: TAB_HEIGHT / 2.0,
            }));
        }
        Preview::DensityAiry => shapes.extend(density_rows(AIRY_ROWS)),
        Preview::DensityCompact => shapes.extend(density_rows(COMPACT_ROWS)),
    }
    shapes
}

/// The page card from (`left`, `top`) to the window's inset far corner.
fn card(left: f64, top: f64) -> Shape {
    Shape {
        part: Part::Card,
        x: left,
        y: top,
        width: WIDTH - INSET - left,
        height: HEIGHT - INSET - top,
        radius: CARD_RADIUS,
    }
}

/// The rows of a density preview: as wide as the window allows.
fn density_rows(sizes: (f64, f64, usize)) -> Vec<Shape> {
    rows(LIST_INSET, LIST_INSET, WIDTH - 2.0 * LIST_INSET, sizes)
}

/// A column of rows from (`left`, `top`) down; `sizes` is the rows'
/// height, the gap between two, and how many there are.
fn rows(left: f64, top: f64, width: f64, (height, gap, count): (f64, f64, usize)) -> Vec<Shape> {
    (0..count)
        .map(|position| Shape {
            part: part_at(position),
            x: left,
            y: top + position as f64 * (height + gap),
            width,
            height,
            radius: height / 2.0,
        })
        .collect()
}

/// The first tab or row is the selected one.
fn part_at(position: usize) -> Part {
    if position == 0 {
        Part::SelectedRow
    } else {
        Part::Row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Preview; 4] = [
        Preview::TabsInSidebar,
        Preview::TabsOnTop,
        Preview::DensityAiry,
        Preview::DensityCompact,
    ];

    fn tabs(preview: Preview) -> Vec<Shape> {
        shapes(preview)
            .into_iter()
            .filter(|shape| matches!(shape.part, Part::Row | Part::SelectedRow))
            .collect()
    }

    fn card_of(preview: Preview) -> Shape {
        shapes(preview)
            .into_iter()
            .find(|shape| shape.part == Part::Card)
            .expect("a layout preview has a card")
    }

    #[test]
    fn every_preview_starts_with_the_window_and_stays_inside_it() {
        for preview in ALL {
            let shapes = shapes(preview);
            assert_eq!(shapes[0].part, Part::Window, "{preview:?}");
            assert_eq!((shapes[0].width, shapes[0].height), (WIDTH, HEIGHT));
            for shape in &shapes[1..] {
                assert!(shape.x > 0.0 && shape.y > 0.0, "{preview:?}: {shape:?}");
                assert!(shape.x + shape.width < WIDTH, "{preview:?}: {shape:?}");
                assert!(shape.y + shape.height < HEIGHT, "{preview:?}: {shape:?}");
            }
        }
    }

    #[test]
    fn exactly_the_first_tab_or_row_is_selected() {
        for preview in ALL {
            let tabs = tabs(preview);
            assert_eq!(tabs[0].part, Part::SelectedRow, "{preview:?}");
            assert!(tabs[1..].iter().all(|tab| tab.part == Part::Row));
        }
    }

    #[test]
    fn sidebar_tabs_are_beside_the_card_and_top_tabs_above_it() {
        let card = card_of(Preview::TabsInSidebar);
        let beside = tabs(Preview::TabsInSidebar);
        assert!(beside.iter().all(|tab| tab.x + tab.width < card.x));
        // Rows are stacked: same left edge, growing y.
        assert!(beside.windows(2).all(|pair| pair[0].x == pair[1].x));
        assert!(
            beside
                .windows(2)
                .all(|pair| pair[0].y + pair[0].height < pair[1].y)
        );

        let card = card_of(Preview::TabsOnTop);
        let above = tabs(Preview::TabsOnTop);
        assert!(above.iter().all(|tab| tab.y + tab.height < card.y));
        // Pills are in one line, left-aligned with the card.
        assert_eq!(above[0].x, card.x);
        assert!(above.windows(2).all(|pair| pair[0].y == pair[1].y));
        assert!(
            above
                .windows(2)
                .all(|pair| pair[0].x + pair[0].width < pair[1].x)
        );
    }

    #[test]
    fn compact_fits_more_and_lower_rows_than_airy() {
        let airy = tabs(Preview::DensityAiry);
        let compact = tabs(Preview::DensityCompact);
        assert!(compact.len() > airy.len());
        assert!(compact[0].height < airy[0].height);
        assert!(
            shapes(Preview::DensityAiry)
                .iter()
                .all(|shape| shape.part != Part::Card)
        );
    }
}
