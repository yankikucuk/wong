//! Find in page (⌘F): a small glass bar floating at the top right of the
//! page, like Safari's.
//!
//! The search runs while typing. Enter or ⌘G moves to the next match,
//! ⇧Enter or ⇧⌘G to the previous one, Esc or Done closes the bar. WebKit
//! highlights and scrolls to each match (`findString`); it does not report
//! how many there are, so the bar only says when nothing matches.
//!
//! The window controller owns the bar, forwards keys from its search field
//! and runs the searches; this module builds the views.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSButton, NSColor, NSFont, NSGlassEffectView, NSImage, NSSearchField, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::{WKFindConfiguration, WKFindResult, WKWebView};

use crate::localization::{Text, text};

const SEARCH_FIELD_WIDTH: f64 = 220.0;

/// The bar and the controls the controller talks to.
pub struct FindBar {
    pub root: Retained<NSGlassEffectView>,
    pub field: Retained<NSSearchField>,
    status: Retained<NSTextField>,
    done: Retained<NSButton>,
}

impl FindBar {
    /// Builds the hidden bar. Its buttons send `findPrevious:`,
    /// `findNext:` and `hideFindBar:` to `target`.
    pub fn new(target: &AnyObject, mtm: MainThreadMarker) -> FindBar {
        let field = NSSearchField::initWithFrame(
            NSSearchField::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(SEARCH_FIELD_WIDTH, 24.0),
            ),
        );
        field
            .widthAnchor()
            .constraintEqualToConstant(SEARCH_FIELD_WIDTH)
            .setActive(true);
        // Searching is driven by the controller on every keystroke.
        field.setSendsSearchStringImmediately(false);
        field.setSendsWholeSearchString(true);

        let status = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        status.setFont(Some(&NSFont::systemFontOfSize(11.0)));
        status.setTextColor(Some(&NSColor::secondaryLabelColor()));

        let previous = symbol_button("chevron.up", sel!(findPrevious:), target, mtm);
        let next = symbol_button("chevron.down", sel!(findNext:), target, mtm);
        let done = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(""),
                Some(target),
                Some(sel!(hideFindBar:)),
                mtm,
            )
        };
        done.setBordered(false);

        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(6.0);
        row.setEdgeInsets(NSEdgeInsets {
            top: 6.0,
            left: 10.0,
            bottom: 6.0,
            right: 10.0,
        });
        for view in [&*field as &NSView, &status, &previous, &next, &done] {
            row.addArrangedSubview(view);
        }

        let root = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), NSRect::ZERO);
        root.setCornerRadius(14.0);
        // Pages are often white; tinting the glass with the window colour
        // keeps the controls readable over any page.
        root.setTintColor(Some(&NSColor::windowBackgroundColor()));
        root.setContentView(Some(&row));
        root.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.setHidden(true);

        let bar = FindBar {
            root,
            field,
            status,
            done,
        };
        bar.update_texts();
        bar
    }

    pub fn is_visible(&self) -> bool {
        !self.root.isHidden()
    }

    pub fn show(&self) {
        self.update_texts();
        self.root.setHidden(false);
    }

    pub fn hide(&self) {
        self.root.setHidden(true);
        self.status.setStringValue(&NSString::from_str(""));
    }

    pub fn query(&self) -> String {
        self.field.stringValue().to_string()
    }

    /// Localized placeholder and button title.
    pub fn update_texts(&self) {
        self.field
            .setPlaceholderString(Some(&NSString::from_str(text(Text::FindPlaceholder))));
        self.done
            .setTitle(&NSString::from_str(text(Text::FindDone)));
    }

    /// Searches `web_view` for the bar's text, forwards or backwards, and
    /// shows "Not found" when nothing matches.
    pub fn search(&self, web_view: &WKWebView, backwards: bool, mtm: MainThreadMarker) {
        let query = self.query();
        if query.is_empty() {
            self.status.setStringValue(&NSString::from_str(""));
            return;
        }
        let configuration = unsafe { WKFindConfiguration::new(mtm) };
        unsafe {
            configuration.setBackwards(backwards);
            configuration.setWraps(true);
            configuration.setCaseSensitive(false);
        }
        let status = self.status.clone();
        let completion = RcBlock::new(move |result: std::ptr::NonNull<WKFindResult>| {
            // SAFETY: WebKit passes a valid result object.
            let found = unsafe { result.as_ref().matchFound() };
            let message = if found { "" } else { text(Text::FindNotFound) };
            status.setStringValue(&NSString::from_str(message));
        });
        unsafe {
            web_view.findString_withConfiguration_completionHandler(
                &NSString::from_str(&query),
                Some(&configuration),
                &completion,
            );
        }
    }
}

fn symbol_button(
    symbol: &str,
    action: objc2::runtime::Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(symbol),
        None,
    )
    .expect("SF Symbols ship with macOS");
    let button =
        unsafe { NSButton::buttonWithImage_target_action(&image, Some(target), Some(action), mtm) };
    button.setBordered(false);
    button
}
