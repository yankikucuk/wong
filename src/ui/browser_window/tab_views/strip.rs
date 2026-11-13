//! The top layout's tab strip under the toolbar, and rebuilding a stack
//! of pills for either layout.

use super::*;

/// The top layout's tab strip, hosted as a titlebar accessory so it sits
/// inside the window's glass titlebar area right under the toolbar.
pub struct TabStrip {
    pub accessory: Retained<NSTitlebarAccessoryViewController>,
    pub stack: Retained<NSStackView>,
}

pub fn make_tab_strip(mtm: MainThreadMarker) -> TabStrip {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    // Unpinned tabs get equal widths from constraints made in `rebuild`
    // (one tab fills the strip, many share it, like Safari); pinned tabs
    // keep their compact width, which FillEqually would not allow.
    stack.setDistribution(NSStackViewDistribution::Fill);
    // 44 pt strip around 32 pt tabs (decision 50): even room above and
    // below, the same gap between tabs.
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
    for old in stack.arrangedSubviews().iter() {
        stack.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    let horizontal = orientation == NSUserInterfaceLayoutOrientation::Horizontal;
    let style = if horizontal {
        PillStyle::TopStrip
    } else {
        PillStyle::SidebarList
    };
    // Unpinned tabs share the strip's free width equally (like Safari);
    // pinned ones keep their compact width.
    let mut first_unpinned: Option<Retained<NSView>> = None;
    if !horizontal {
        rebuild_sidebar_list(stack, tabs, first_index, target, mtm);
        return;
    }
    for (offset, tab) in tabs.iter().enumerate() {
        let pill = make_pill(tab, first_index + offset, style, target, mtm);
        stack.addArrangedSubview(&pill);
        if !horizontal {
            pill.widthAnchor()
                .constraintEqualToAnchor_constant(&stack.widthAnchor(), 0.0)
                .setActive(true);
        } else if !tab.is_pinned {
            match &first_unpinned {
                Some(first) => pill
                    .widthAnchor()
                    .constraintEqualToAnchor(&first.widthAnchor())
                    .setActive(true),
                None => first_unpinned = Some(pill.clone()),
            }
        }
    }
    if horizontal && first_unpinned.is_none() {
        // Only pinned tabs: an empty view takes the rest of the strip so
        // the compact pills keep their width.
        let filler = NSView::new(mtm);
        filler.setContentHuggingPriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        stack.addArrangedSubview(&filler);
    }
}
