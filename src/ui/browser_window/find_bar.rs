//! Find in page (⌘F): a small bar floating at the top right of the page,
//! like Safari's. It is one of the transient surfaces (decisions 65/3A
//! and 66, ADR 0042): a capsule holding the search field in a well, the
//! arrows and a "Done esc" capsule.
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
use objc2::sel;
use objc2_app_kit::{
    NSButton, NSColor, NSSearchField, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSString};
use objc2_web_kit::{WKFindConfiguration, WKFindResult, WKWebView};

use crate::localization::{Text, text};
use crate::ui::design::colors;
use crate::ui::design::controls;
use crate::ui::design::transient::{self, Tone, TransientSurface};
use crate::ui::design::{fields, space, symbol_size, type_size};

const SEARCH_FIELD_WIDTH: f64 = 220.0;
/// From the bar's edge to the field and the buttons.
const BAR_INSET: f64 = space::SMALL;
/// The bar is a capsule: half its height (the field and its insets).
const BAR_RADIUS: f64 = (fields::HEIGHT + 2.0 * BAR_INSET) / 2.0;

/// The bar and the controls the controller talks to.
pub struct FindBar {
    pub root: Retained<TransientSurface>,
    pub field: Retained<NSSearchField>,
    status: Retained<NSTextField>,
    done: Retained<NSButton>,
}

impl FindBar {
    /// Builds the hidden bar on its surface. Its buttons send
    /// `findPrevious:`, `findNext:` and `hideFindBar:` to `target`.
    pub fn new(target: &AnyObject, mtm: MainThreadMarker) -> FindBar {
        let field = fields::search_field(&colors::ACCENT.color(), mtm);
        // Searching is driven by the controller on every keystroke.
        field.setSendsSearchStringImmediately(false);
        field.setSendsWholeSearchString(true);
        let field_surface = fields::surface(&field, fields::HEIGHT, mtm);
        transient::restyle_field(&field_surface, fields::HEIGHT);
        field_surface
            .widthAnchor()
            .constraintEqualToConstant(SEARCH_FIELD_WIDTH)
            .setActive(true);

        let status = transient::label(
            "",
            type_size::CAPTION,
            controls::Weight::Regular,
            Tone::Secondary,
            mtm,
        );

        let previous = controls::symbol_button(
            "chevron.up",
            symbol_size::MEDIUM,
            text(Text::MenuFindPrevious),
            sel!(findPrevious:),
            target,
            mtm,
        );
        let next = controls::symbol_button(
            "chevron.down",
            symbol_size::MEDIUM,
            text(Text::MenuFindNext),
            sel!(findNext:),
            target,
            mtm,
        );
        for arrow in [&previous, &next] {
            arrow.setContentTintColor(Some(&Tone::Secondary.token().color()));
        }
        let (done_chip, done) =
            transient::capsule_button("", Some("esc"), sel!(hideFindBar:), target, mtm);

        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        row.setEdgeInsets(NSEdgeInsets {
            top: BAR_INSET,
            left: BAR_INSET,
            bottom: BAR_INSET,
            right: BAR_INSET,
        });
        for view in [&*field_surface, &status, &previous, &next, &done_chip] {
            row.addArrangedSubview(view);
        }
        row.setTranslatesAutoresizingMaskIntoConstraints(false);

        let root = TransientSurface::new(BAR_RADIUS, true, mtm);
        root.addSubview(&row);
        for constraint in super::page_card::fill(&row, &root) {
            constraint.setActive(true);
        }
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

    /// The accent the search field marks its focus with: the window's,
    /// which changes with the shown workspace.
    pub fn set_accent(&self, accent: &NSColor) {
        fields::set_accent(&self.field, accent);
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
