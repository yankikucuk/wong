//! Glance (project decision 37, the third bigger feature): previewing a link
//! over the current page without opening a tab, like Zen's.
//!
//! ⌥-click on a link opens the page on a large card over a dimmed page.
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
    NSAccessibility, NSButton, NSColor, NSEvent, NSEventMask, NSGlassEffectView, NSImage,
    NSLayoutConstraint, NSStackView, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSRect, NSSize, NSString, NSURLRequest};
use objc2_web_kit::WKWebView;

use super::page_card::fill;
use super::{BrowserWindowController, OPEN_WINDOWS};
use crate::localization::{Text, text};

/// Space around the preview card inside the page; the left side leaves
/// room for the buttons.
const INSET: f64 = 28.0;
const INSET_LEADING: f64 = 64.0;
const CORNER_RADIUS: f64 = 10.0;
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
        unsafe { web_view.loadRequest(request) };
        let overlay = build_overlay(&web_view, self, mtm);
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

    fn give_page_focus(&self) {
        if let (Some(window), Some(selected)) =
            (self.ivars().window.get(), self.selected_web_view())
        {
            window.makeFirstResponder(Some(&selected));
        }
    }
}

/// The overlay: a dimmed backdrop that closes on click, the preview card
/// with a shadow, and the three buttons beside it.
fn build_overlay(
    web_view: &WKWebView,
    target: &AnyObject,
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
    backdrop.setTranslatesAutoresizingMaskIntoConstraints(false);
    backdrop.setWantsLayer(true);
    if let Some(layer) = backdrop.layer() {
        layer.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.0, 0.35).CGColor()));
    }
    backdrop.setAccessibilityLabel(Some(&NSString::from_str(text(Text::GlanceClose))));

    let card = NSView::new(mtm);
    card.setWantsLayer(true);
    card.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = card.layer() {
        layer.setShadowOpacity(0.35);
        layer.setShadowRadius(16.0);
        layer.setShadowOffset(NSSize::new(0.0, -4.0));
        layer.setCornerRadius(CORNER_RADIUS);
    }
    let clip = NSView::new(mtm);
    clip.setWantsLayer(true);
    clip.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = clip.layer() {
        layer.setCornerRadius(CORNER_RADIUS);
        layer.setMasksToBounds(true);
    }
    web_view.setTranslatesAutoresizingMaskIntoConstraints(false);
    card.addSubview(&clip);
    clip.addSubview(web_view);

    let buttons = NSStackView::new(mtm);
    buttons.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    buttons.setSpacing(4.0);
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
    let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), NSRect::ZERO);
    glass.setCornerRadius(18.0);
    glass.setContentView(Some(&buttons));
    glass.setTranslatesAutoresizingMaskIntoConstraints(false);

    overlay.addSubview(&backdrop);
    overlay.addSubview(&card);
    overlay.addSubview(&glass);

    let mut constraints: Vec<Retained<NSLayoutConstraint>> = vec![
        card.topAnchor()
            .constraintEqualToAnchor_constant(&overlay.topAnchor(), INSET),
        card.bottomAnchor()
            .constraintEqualToAnchor_constant(&overlay.bottomAnchor(), -INSET),
        card.leadingAnchor()
            .constraintEqualToAnchor_constant(&overlay.leadingAnchor(), INSET_LEADING),
        card.trailingAnchor()
            .constraintEqualToAnchor_constant(&overlay.trailingAnchor(), -INSET),
        glass
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&card.leadingAnchor(), -10.0),
        glass.topAnchor().constraintEqualToAnchor(&card.topAnchor()),
    ];
    constraints.extend(fill(&backdrop, &overlay));
    constraints.extend(fill(&clip, &card));
    constraints.extend(fill(web_view, &clip));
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
    let label = NSString::from_str(text(label));
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(symbol),
        Some(&label),
    )
    .expect("SF Symbols ship with macOS");
    let button =
        unsafe { NSButton::buttonWithImage_target_action(&image, Some(target), Some(action), mtm) };
    button.setBordered(false);
    button.setToolTip(Some(&label));
    button.setAccessibilityLabel(Some(&label));
    for constraint in [
        button.widthAnchor().constraintEqualToConstant(32.0),
        button.heightAnchor().constraintEqualToConstant(32.0),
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
