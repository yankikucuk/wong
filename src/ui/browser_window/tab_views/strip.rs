//! The top layout's tab strip under the toolbar, and rebuilding a stack
//! of pills for either layout.

use super::*;

/// The top layout's tab strip, hosted as a titlebar accessory so it sits
/// inside the window's glass titlebar area right under the toolbar.
pub struct TabStrip {
    /// Added to the window in the top layout, removed in the sidebar one.
    pub accessory: Retained<NSTitlebarAccessoryViewController>,
    /// The pills, in tab order.
    pub stack: Retained<NSStackView>,
}

/// Builds the strip, empty; `rebuild` fills it.
pub fn make_tab_strip(mtm: MainThreadMarker) -> TabStrip {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    // The pills get their widths from constraints made in `rebuild`
    // (left-aligned, equally wide, shrinking together when they do not
    // fit); pinned tabs keep their compact width, which FillEqually
    // would not allow.
    stack.setDistribution(NSStackViewDistribution::Fill);
    // 44 pt strip around 32 pt tabs (decision 50): even room above and
    // below, the same gap between tabs. The side inset is the page
    // card's, so the first pill starts on the card's edge.
    stack.setSpacing(space::TIGHT);
    stack.setEdgeInsets(NSEdgeInsets {
        top: space::TIGHT,
        left: space::SMALL,
        bottom: space::TIGHT,
        right: space::SMALL,
    });
    stack.setFrameSize(NSSize::new(800.0, tab_strip_height()));

    let accessory = NSTitlebarAccessoryViewController::new(mtm);
    accessory.setView(&stack);
    accessory.setLayoutAttribute(NSLayoutAttribute::Bottom);
    TabStrip { accessory, stack }
}

/// Replaces the pills in `stack` with one per tab.
/// `first_index` is the tab index of `tabs[0]` (the sidebar list starts
/// after the pinned tabs, which have their own grid).
pub fn rebuild(
    stack: &NSStackView,
    tabs: &[TabSummary],
    orientation: NSUserInterfaceLayoutOrientation,
    first_index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    clear_arranged(stack);
    if orientation != NSUserInterfaceLayoutOrientation::Horizontal {
        rebuild_sidebar_list(stack, tabs, first_index, target, mtm);
        return;
    }
    // Pills stand at the strip's leading end (decision 55, step S8), each
    // as wide as `TOP_PILL_WIDTH` while there is room. With more tabs than
    // fit they shrink together: all unpinned pills are equally wide, and
    // the wish for the full width is the first thing to give. Pinned ones
    // keep their compact width.
    let mut first_unpinned: Option<Retained<NSView>> = None;
    for (offset, tab) in tabs.iter().enumerate() {
        let pill = make_pill(tab, first_index + offset, PillStyle::TopStrip, target, mtm);
        stack.addArrangedSubview(&pill);
        if tab.is_pinned {
            continue;
        }
        match &first_unpinned {
            Some(first) => pill
                .widthAnchor()
                .constraintEqualToAnchor(&first.widthAnchor())
                .setActive(true),
            None => {
                let full_width = pill.widthAnchor().constraintEqualToConstant(TOP_PILL_WIDTH);
                full_width.setPriority(objc2_app_kit::NSLayoutPriorityDefaultLow);
                full_width.setActive(true);
                pill.widthAnchor()
                    .constraintLessThanOrEqualToConstant(TOP_PILL_WIDTH)
                    .setActive(true);
                first_unpinned = Some(pill.clone());
            }
        }
    }
    // An empty view takes the rest of the strip, so the pills keep their
    // width and stay at the leading end.
    let filler = NSView::new(mtm);
    filler.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    stack.addArrangedSubview(&filler);
}
