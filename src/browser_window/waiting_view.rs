//! The note a tab shows while its page waits for tracker and ad blocking.
//!
//! On the first launch after the filter lists change, WebKit compiles the
//! blocking rules for up to about 40 seconds, and wong holds page loads back
//! until they are ready (ADR 0004). Instead of a blank page, the tab shows
//! this native view on top of its web view: a spinner, a short title and
//! what will happen. It is a view, not a page, so it never appears in the
//! tab's back/forward history.

use objc2::Message;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSFont, NSFontWeightSemibold, NSLayoutAttribute,
    NSProgressIndicator, NSProgressIndicatorStyle, NSStackView, NSTextAlignment, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::localization::{Text, text};

const MESSAGE_WIDTH: f64 = 340.0;

/// The overlay and the parts whose text follows the language.
pub struct WaitingView {
    pub root: Retained<NSBox>,
    title: Retained<NSTextField>,
    detail: Retained<NSTextField>,
    spinner: Retained<NSProgressIndicator>,
}

impl WaitingView {
    pub fn new(mtm: MainThreadMarker) -> WaitingView {
        let spinner = NSProgressIndicator::new(mtm);
        spinner.setStyle(NSProgressIndicatorStyle::Spinning);
        spinner.setIndeterminate(true);

        let title = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        title.setFont(Some(&NSFont::systemFontOfSize_weight(17.0, unsafe {
            NSFontWeightSemibold
        })));
        title.setAlignment(NSTextAlignment::Center);

        let detail = NSTextField::wrappingLabelWithString(&NSString::from_str(""), mtm);
        detail.setTextColor(Some(&NSColor::secondaryLabelColor()));
        detail.setAlignment(NSTextAlignment::Center);
        detail.setPreferredMaxLayoutWidth(MESSAGE_WIDTH);

        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setAlignment(NSLayoutAttribute::CenterX);
        stack.setSpacing(10.0);
        stack.addArrangedSubview(&spinner);
        stack.addArrangedSubview(&title);
        stack.addArrangedSubview(&detail);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);

        // Filled with the window background colour (a dynamic system colour,
        // so it follows light and dark mode), so the note reads as part of
        // wong rather than as a web page.
        let root = NSBox::new(mtm);
        root.setBoxType(NSBoxType::Custom);
        root.setBorderWidth(0.0);
        root.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
        root.setContentViewMargins(objc2_foundation::NSSize::new(0.0, 0.0));
        root.setFillColor(&NSColor::windowBackgroundColor());
        root.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(&stack);
        stack
            .centerXAnchor()
            .constraintEqualToAnchor(&root.centerXAnchor())
            .setActive(true);
        stack
            .centerYAnchor()
            .constraintEqualToAnchor(&root.centerYAnchor())
            .setActive(true);
        root.setHidden(true);

        let view = WaitingView {
            root,
            title,
            detail,
            spinner,
        };
        view.update_texts();
        view
    }

    /// Shows or hides the note; the spinner only runs while visible.
    pub fn set_visible(&self, visible: bool) {
        if visible == !self.root.isHidden() {
            return;
        }
        self.root.setHidden(!visible);
        if visible {
            self.update_texts();
            unsafe { self.spinner.startAnimation(None) };
        } else {
            unsafe { self.spinner.stopAnimation(None) };
        }
    }

    /// Re-reads the texts in the active language.
    pub fn update_texts(&self) {
        self.title
            .setStringValue(&NSString::from_str(text(Text::ProtectionStartingTitle)));
        self.detail
            .setStringValue(&NSString::from_str(text(Text::ProtectionStartingDetail)));
    }

    /// The root view as a plain `NSView` reference for layout code.
    pub fn view(&self) -> Retained<NSView> {
        let view: &NSView = &self.root;
        view.retain()
    }
}
