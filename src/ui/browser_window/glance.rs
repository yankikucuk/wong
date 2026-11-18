//! Glance (project decision 37, the third bigger feature): previewing a link
//! over the current page without opening a tab, like Zen's.
//!
//! ⌥-click on a link opens the page on a large card over a dimmed page.
//! The card holds the page, so it stays a plain floating surface of the
//! browser window (ADR 0034); the column of buttons beside it is Glance's
//! chrome and is a transient surface shaped as a capsule (decisions
//! 65/3A and 66, ADR 0042).
//! Three buttons beside it: Close, Open as Tab (the preview becomes a real
//! tab next to the current one, page and history kept) and Open in Split
//! View. A click on the dimmed area, Esc, or selecting another tab closes
//! it. The preview is a web view of the window's own configuration, so a
//! private window's previews stay private. (Safari uses ⌥-click to
//! download a link; Zen's choice was followed here, see ADR 0014.)

use std::cell::Cell;
use std::ptr;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSButton, NSEvent, NSEventMask, NSLayoutConstraint,
    NSStackView, NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSString, NSURLRequest};
use objc2_web_kit::WKWebView;

use super::page_card::fill;
use super::{BrowserWindowController, OPEN_WINDOWS};
use crate::localization::{Text, text};
use crate::ui::design::colors::{self, Token};
use crate::ui::design::controls::{self};
use crate::ui::design::surface::FloatingSurface;
use crate::ui::design::transient::{Tone, TransientSurface};
use crate::ui::design::{control_size, radius, space, symbol_size};

/// Space around the preview card inside the page.
const INSET: f64 = space::EXTRA_LARGE;
/// Between the column of buttons and the card, and around the buttons
/// inside their column.
const BUTTONS_GAP: f64 = space::SMALL;
const BUTTONS_PADDING: f64 = space::EXTRA_SMALL;
/// The card is a floating surface, as round as the others.
const CORNER_RADIUS: f64 = radius::OVERLAY;

/// The card's leading inset: room for the column of buttons beside it.
fn leading_inset() -> f64 {
    INSET + control_size::icon_button() + 2.0 * BUTTONS_PADDING + BUTTONS_GAP
}
/// Esc.
const ESCAPE_KEY_CODE: u16 = 53;

thread_local! {
    static ESCAPE_MONITOR_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// An open preview.
pub struct Glance {
    /// Dimmed backdrop, card and buttons; removed on close.
    overlay: Retained<NSView>,
    pub web_view: Retained<WKWebView>,
    /// The tab the preview was opened from; selecting another closes it.
    opener: Retained<WKWebView>,
}

impl BrowserWindowController {
    /// Opens `request` as a preview over the selected tab.
    pub(super) fn open_glance(&self, request: &NSURLRequest) {
        self.close_glance();
        let (Some(container), Some(opener)) =
            (self.ivars().page_container.get(), self.selected_web_view())
        else {
            return;
        };
        let mtm = self.mtm();
        let web_view = self.make_tab(None);
        super::load_request(&web_view, request);
        let overlay = build_overlay(&web_view, self, self.surfaces().floating, mtm);
        container.addSubview(&overlay);
        for constraint in fill(&overlay, container) {
            constraint.setActive(true);
        }
        if let Some(window) = self.ivars().window.get() {
            window.makeFirstResponder(Some(&web_view));
        }
        *self.ivars().glance.borrow_mut() = Some(Glance {
            overlay,
            web_view,
            opener,
        });
        install_escape_monitor();
    }

    pub(super) fn is_glance_open(&self) -> bool {
        self.ivars().glance.borrow().is_some()
    }

    /// Closes the preview and lets its page go.
    pub(super) fn close_glance(&self) {
        let Some(glance) = self.ivars().glance.borrow_mut().take() else {
            return;
        };
        glance.overlay.removeFromSuperview();
        self.release_web_view(&glance.web_view);
        self.give_page_focus();
    }

    /// Closes the preview when the selected tab is no longer its opener.
    pub(super) fn close_glance_if_tab_changed(&self) {
        let opener_changed = {
            let glance = self.ivars().glance.borrow();
            let selected = self.selected_web_view();
            glance.as_ref().is_some_and(|glance| {
                !selected.is_some_and(|selected| ptr::eq(&*selected, &*glance.opener))
            })
        };
        if opener_changed {
            self.close_glance();
        }
    }

    /// Open as Tab: the preview becomes a tab right after the current one.
    pub(super) fn expand_glance(&self) {
        let Some(glance) = self.ivars().glance.borrow_mut().take() else {
            return;
        };
        glance.overlay.removeFromSuperview();
        // Out of the overlay before the tab list shows it.
        glance.web_view.removeFromSuperview();
        self.ivars()
            .tabs
            .borrow_mut()
            .insert_after_selected(glance.web_view.clone(), true);
        self.report_tab_opened(&glance.web_view);
        self.show_selected_tab();
    }

    /// Open in Split View: the preview becomes a tab shown beside the
    /// current one.
    pub(super) fn split_glance(&self) {
        let Some(glance) = self.ivars().glance.borrow_mut().take() else {
            return;
        };
        glance.overlay.removeFromSuperview();
        glance.web_view.removeFromSuperview();
        let index = self
            .ivars()
            .tabs
            .borrow_mut()
            .insert_after_selected(glance.web_view.clone(), false);
        self.report_tab_opened(&glance.web_view);
        self.open_in_split_view(index);
    }

    pub(super) fn give_page_focus(&self) {
        if let (Some(window), Some(selected)) =
            (self.ivars().window.get(), self.selected_web_view())
        {
            window.makeFirstResponder(Some(&selected));
        }
    }
}

/// The overlay: a dimmed backdrop that closes on click, the preview card
/// and the three buttons beside it. `floating` is the window's floating
/// colour: what shows before the previewed page paints.
fn build_overlay(
    web_view: &WKWebView,
    target: &AnyObject,
    floating: Token,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let overlay = NSView::new(mtm);
    overlay.setTranslatesAutoresizingMaskIntoConstraints(false);

    // A borderless button as backdrop: one click anywhere outside the card
    // closes the preview, and VoiceOver can find it.
    let backdrop = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::new(),
            Some(target),
            Some(sel!(closeGlance:)),
            mtm,
        )
    };
    backdrop.setBordered(false);
    backdrop.setTransparent(true);
    backdrop.setTranslatesAutoresizingMaskIntoConstraints(false);
    backdrop.setAccessibilityLabel(Some(&NSString::from_str(text(Text::GlanceClose))));
    // The dimming is a box in the scrim colour under the button; a box
    // draws a colour token for the appearance it is shown in.
    let scrim = NSBox::new(mtm);
    scrim.setBoxType(NSBoxType::Custom);
    scrim.setTitlePosition(NSTitlePosition::NoTitle);
    scrim.setBorderWidth(0.0);
    scrim.setFillColor(&colors::SCRIM.color());
    scrim.setTranslatesAutoresizingMaskIntoConstraints(false);

    // The surface draws the fill, the hairline and the shadow; the page
    // is clipped to the same corners inside it. A layer's border is drawn
    // over its sublayers, so the hairline stays on top of the page.
    let card = FloatingSurface::new(floating, true, mtm);
    let clip = NSView::new(mtm);
    clip.setWantsLayer(true);
    clip.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = clip.layer() {
        layer.setCornerRadius(CORNER_RADIUS);
        layer.setCornerCurve(unsafe { objc2_quartz_core::kCACornerCurveContinuous });
        layer.setMasksToBounds(true);
    }
    web_view.setTranslatesAutoresizingMaskIntoConstraints(false);
    card.addSubview(&clip);
    clip.addSubview(web_view);

    let buttons = NSStackView::new(mtm);
    buttons.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    buttons.setSpacing(space::EXTRA_SMALL);
    buttons.setEdgeInsets(NSEdgeInsets {
        top: BUTTONS_PADDING,
        left: BUTTONS_PADDING,
        bottom: BUTTONS_PADDING,
        right: BUTTONS_PADDING,
    });
    for (symbol, label, action) in [
        ("xmark", Text::GlanceClose, sel!(closeGlance:)),
        (
            "arrow.up.left.and.arrow.down.right",
            Text::GlanceOpenAsTab,
            sel!(expandGlance:),
        ),
        (
            "rectangle.split.2x1",
            Text::MenuOpenInSplitView,
            sel!(splitGlance:),
        ),
    ] {
        buttons.addArrangedSubview(&glance_button(symbol, label, action, target, mtm));
    }
    buttons.setTranslatesAutoresizingMaskIntoConstraints(false);
    // A capsule: its corners are half its width.
    let column_radius = control_size::icon_button() / 2.0 + BUTTONS_PADDING;
    let column = TransientSurface::new(column_radius, true, mtm);
    column.addSubview(&buttons);

    overlay.addSubview(&scrim);
    overlay.addSubview(&backdrop);
    overlay.addSubview(&card);
    overlay.addSubview(&column);

    let mut constraints: Vec<Retained<NSLayoutConstraint>> = vec![
        card.topAnchor()
            .constraintEqualToAnchor_constant(&overlay.topAnchor(), INSET),
        card.bottomAnchor()
            .constraintEqualToAnchor_constant(&overlay.bottomAnchor(), -INSET),
        card.leadingAnchor()
            .constraintEqualToAnchor_constant(&overlay.leadingAnchor(), leading_inset()),
        card.trailingAnchor()
            .constraintEqualToAnchor_constant(&overlay.trailingAnchor(), -INSET),
        column
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&card.leadingAnchor(), -BUTTONS_GAP),
        column
            .topAnchor()
            .constraintEqualToAnchor(&card.topAnchor()),
    ];
    constraints.extend(fill(&scrim, &overlay));
    constraints.extend(fill(&backdrop, &overlay));
    constraints.extend(fill(&clip, &card));
    constraints.extend(fill(web_view, &clip));
    constraints.extend(fill(&buttons, &column));
    for constraint in constraints {
        constraint.setActive(true);
    }
    overlay
}

fn glance_button(
    symbol: &str,
    label: Text,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button =
        controls::symbol_button(symbol, symbol_size::LARGE, text(label), action, target, mtm);
    button.setContentTintColor(Some(&Tone::Secondary.token().color()));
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

/// Esc closes an open preview in the key window. Other keys, and Esc
/// without a preview, pass through unchanged.
fn install_escape_monitor() {
    if ESCAPE_MONITOR_INSTALLED.get() {
        return;
    }
    ESCAPE_MONITOR_INSTALLED.set(true);
    let handler = RcBlock::new(|event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event for the duration of the call.
        let event_ref = unsafe { event.as_ref() };
        let Some(mtm) = MainThreadMarker::new() else {
            return event.as_ptr();
        };
        if event_ref.keyCode() != ESCAPE_KEY_CODE {
            return event.as_ptr();
        }
        let Some(window) = event_ref.window(mtm) else {
            return event.as_ptr();
        };
        let controller = OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| {
                    controller
                        .ivars()
                        .window
                        .get()
                        .is_some_and(|own| ptr::eq(&**own, &*window))
                })
                .cloned()
        });
        match controller {
            Some(controller) if controller.is_glance_open() => {
                controller.close_glance();
                std::ptr::null_mut()
            }
            _ => event.as_ptr(),
        }
    });
    let _token = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler)
    };
}
