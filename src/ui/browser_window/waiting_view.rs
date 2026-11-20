//! The note a tab shows while its page waits for content blocking.
//!
//! On the first launch after the filter lists change, or when a blocking
//! category is used for the first time (ADR 0050), WebKit compiles the
//! blocking rules for up to about 40 seconds, and wong holds page loads back
//! until they are ready (ADR 0004). Instead of a blank page, the tab shows
//! this native view on top of its web view: a spinner, a short title and
//! what will happen. It is a view, not a page, so it never appears in the
//! tab's back/forward history.

use objc2::Message;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBox, NSBoxType, NSLayoutAttribute, NSProgressIndicator, NSProgressIndicatorStyle,
    NSStackView, NSTextAlignment, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::localization::{Text, text};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{space, type_size};

/// Widest the explanation runs before it wraps, so it reads as a short
/// paragraph in a wide window.
const MESSAGE_WIDTH: f64 = 340.0;

/// The overlay and the parts whose text follows the language.
pub struct WaitingView {
    /// The note, over the page container.
    pub root: Retained<NSBox>,
    title: Retained<NSTextField>,
    detail: Retained<NSTextField>,
    spinner: Retained<NSProgressIndicator>,
}

impl WaitingView {
    /// Builds the note, hidden, on `fill` (the window's card colour).
    pub fn new(fill: crate::ui::design::colors::Token, mtm: MainThreadMarker) -> WaitingView {
        let spinner = NSProgressIndicator::new(mtm);
        spinner.setStyle(NSProgressIndicatorStyle::Spinning);
        spinner.setIndeterminate(true);

        let title = controls::label("", type_size::TITLE_2, Weight::Semibold, mtm);
        title.setAlignment(NSTextAlignment::Center);

        let detail = NSTextField::wrappingLabelWithString(&NSString::from_str(""), mtm);
        detail.setFont(Some(&controls::font(type_size::BODY, Weight::Regular)));
        detail.setTextColor(Some(&crate::ui::design::colors::TEXT_SECONDARY.color()));
        detail.setAlignment(NSTextAlignment::Center);
        detail.setPreferredMaxLayoutWidth(MESSAGE_WIDTH);

        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setAlignment(NSLayoutAttribute::CenterX);
        stack.setSpacing(space::MEDIUM);
        stack.addArrangedSubview(&spinner);
        stack.addArrangedSubview(&title);
        stack.addArrangedSubview(&detail);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);

        let root = NSBox::new(mtm);
        root.setBoxType(NSBoxType::Custom);
        root.setBorderWidth(0.0);
        root.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
        root.setContentViewMargins(objc2_foundation::NSSize::new(0.0, 0.0));
        // The note covers the card, so it is the card's colour (`fill`:
        // the card token of a standard or of a private window).
        root.setFillColor(&fill.color());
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

    /// Re-reads the texts in the active language. The title names the
    /// category pages wait for ("Getting “Cookie notices” ready"; ADR
    /// 0050), or protection as a whole when none is known.
    pub fn update_texts(&self) {
        let title = match crate::services::content_blocking::preparing_category() {
            Some(category) => {
                text(Text::ProtectionPreparingCategory).replace("{category}", text(category.name()))
            }
            None => text(Text::ProtectionStartingTitle).to_string(),
        };
        self.title.setStringValue(&NSString::from_str(&title));
        self.detail
            .setStringValue(&NSString::from_str(text(Text::ProtectionStartingDetail)));
    }

    /// The root view as a plain `NSView` reference for layout code.
    pub fn view(&self) -> Retained<NSView> {
        let view: &NSView = &self.root;
        view.retain()
    }
}
