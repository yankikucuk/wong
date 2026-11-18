//! The preview card of a tab under a resting pointer (decision 57, ADR
//! 0036 "Tab preview on hover"); when it may show is decided by
//! `model::tab_preview`.
//!
//! A tab's row tells its window when the pointer enters and leaves it.
//! Half a second after entering, if the pointer is still there and the
//! tab is not the one on screen, a card of indigo glass appears beside
//! the row (under it with tabs on top; decision 65/3A, ADR 0042): a
//! picture of the page for an awake tab, the page's title in white and
//! its host in 66 % white. A sleeping tab is not
//! woken; its card has no picture.
//!
//! The picture is taken when the card opens and lives in the card's
//! image view only. Nothing is cached, written or shared between
//! windows, so a private window's page is never pictured anywhere else,
//! and the picture is gone when the card closes.
//!
//! The tab list is rebuilt often, and a rebuilt row under a pointer that
//! does not move sends no "left" message. So while a card is up, a timer
//! asks the rule again: the card goes as soon as the pointer is no
//! longer on the tab's row, a button is pressed or the tab is shown.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAppearanceCustomization, NSEvent, NSImage,
    NSLineBreakMode, NSStackView, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSError, NSNumber, NSRect, NSTimer};
use objc2_web_kit::{WKSnapshotConfiguration, WKWebView};

use super::tab_views::TabRow;
use super::{BrowserWindowController, TabLayout, motion, page_key};
use crate::model::tab_preview::{self, Hover};
use crate::services::settings;
use crate::ui::design::controls::Weight;
use crate::ui::design::glass::{self, GlassSurface, Tone};
use crate::ui::design::{colors, palette, space, type_size};

/// How wide the card is.
const CARD_WIDTH: f64 = 264.0;
/// The room between the card's edge and what it holds: with the
/// picture's corner it makes the glass's corner, so the two are
/// concentric.
const CARD_INSET: f64 = glass::SURFACE_RADIUS - PICTURE_RADIUS;
/// The corner of the page's picture.
const PICTURE_RADIUS: f64 = glass::ROW_RADIUS;
/// The room between the card and the tab's row, and the window's edges.
const CARD_GAP: f64 = space::SMALL;
/// The picture is never taller than this share of its width.
const TALLEST_PICTURE: f64 = 0.75;
/// How often the open card asks whether it may stay (seconds).
const WATCH_SECONDS: f64 = 0.2;
/// How many lines the title may take.
const TITLE_LINES: isize = 2;

/// A tab's preview: waiting for the pointer to rest, or on screen.
pub struct TabPreview {
    /// The page key of the tab the preview is for.
    tab: usize,
    /// The delay before the card shows, then the watch while it is up.
    timer: Retained<NSTimer>,
    /// The card, once shown.
    card: Option<Retained<GlassSurface>>,
    /// Where the picture of the page goes when it arrives.
    picture: Option<Retained<NSView>>,
}

impl BrowserWindowController {
    /// The pointer entered the row of the tab at `index`: its preview is
    /// due in half a second.
    pub(super) fn tab_hover_began(&self, index: usize) {
        let Some(tab) = self
            .ivars()
            .tabs
            .borrow()
            .get(index)
            .map(|tab| page_key(tab))
        else {
            return;
        };
        let already_due = self
            .ivars()
            .tab_preview
            .borrow()
            .as_ref()
            .is_some_and(|preview| preview.tab == tab);
        if already_due || !settings::tab_previews() {
            return;
        }
        self.dismiss_tab_preview();
        let controller = self.retain();
        let due = RcBlock::new(move |_timer: NonNull<NSTimer>| controller.tab_preview_due(tab));
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                tab_preview::HOVER_DELAY_SECONDS,
                false,
                &due,
            )
        };
        *self.ivars().tab_preview.borrow_mut() = Some(TabPreview {
            tab,
            timer,
            card: None,
            picture: None,
        });
    }

    /// The pointer left the row of the tab at `index`.
    pub(super) fn tab_hover_ended(&self, index: usize) {
        let left = self
            .ivars()
            .tabs
            .borrow()
            .get(index)
            .map(|tab| page_key(tab));
        let is_previewed = self
            .ivars()
            .tab_preview
            .borrow()
            .as_ref()
            .is_some_and(|preview| Some(preview.tab) == left);
        if is_previewed {
            self.dismiss_tab_preview();
        }
    }

    /// Takes the preview away, whether it was still waiting or on
    /// screen. The picture goes with the card.
    pub(super) fn dismiss_tab_preview(&self) {
        if let Some(preview) = self.ivars().tab_preview.borrow_mut().take() {
            preview.timer.invalidate();
            if let Some(card) = preview.card {
                card.removeFromSuperview();
            }
        }
    }

    /// The pointer has rested for the delay: shows the card if the rule
    /// still allows it.
    fn tab_preview_due(&self, tab: usize) {
        let Some((web_view, row)) = self.previewed_tab(tab) else {
            return self.dismiss_tab_preview();
        };
        let Some(card) = self.make_preview_card(&web_view, &row) else {
            return self.dismiss_tab_preview();
        };
        let controller = self.retain();
        let watch = RcBlock::new(move |_timer: NonNull<NSTimer>| {
            if controller.previewed_tab(tab).is_none() {
                controller.dismiss_tab_preview();
            }
        });
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(WATCH_SECONDS, true, &watch)
        };
        let mut preview = self.ivars().tab_preview.borrow_mut();
        if let Some(preview) = preview.as_mut().filter(|preview| preview.tab == tab) {
            preview.timer.invalidate();
            preview.timer = timer;
            preview.card = Some(card.surface);
            preview.picture = card.picture;
        } else {
            timer.invalidate();
            card.surface.removeFromSuperview();
        }
    }

    /// The web view and the row of the tab with page key `tab`, when its
    /// preview may show or stay (`tab_preview::may_show`).
    fn previewed_tab(&self, tab: usize) -> Option<(Retained<WKWebView>, Retained<TabRow>)> {
        let ivars = self.ivars();
        let (index, web_view) = {
            let tabs = ivars.tabs.borrow();
            let index = tabs.position(|candidate| page_key(candidate) == tab)?;
            (index, tabs.get(index)?.clone())
        };
        let row = self.tab_row_at(index)?;
        let window = ivars.window.get()?;
        let pointer = row.convertPoint_fromView(window.mouseLocationOutsideOfEventStream(), None);
        let hover = Hover {
            previews_enabled: settings::tab_previews(),
            tab_is_shown: self.is_selected_web_view(&web_view) || self.is_in_shown_split(&web_view),
            pointer_on_tab: row.mouse_inRect(pointer, row.bounds()),
            button_down: NSEvent::pressedMouseButtons() != 0,
        };
        tab_preview::may_show(hover).then_some((web_view, row))
    }

    /// The row that shows the tab at `index` in the tab list on screen.
    fn tab_row_at(&self, index: usize) -> Option<Retained<TabRow>> {
        let ivars = self.ivars();
        let root: Retained<NSView> = match ivars.layout.get() {
            TabLayout::Sidebar => ivars.sidebar.get()?.root.clone(),
            TabLayout::Top => Retained::into_super(ivars.tab_strip.get()?.stack.clone()),
        };
        motion::tab_rows(&root)
            .into_iter()
            .find(|row| row.ivars().tab_index == index)
    }

    /// Builds the card for `web_view` and puts it beside `row`: after
    /// the row's far end in the sidebar, under it with tabs on top, kept
    /// inside the window.
    fn make_preview_card(&self, web_view: &WKWebView, row: &TabRow) -> Option<PreviewCard> {
        let ivars = self.ivars();
        let mtm = self.mtm();
        let root = &ivars.window_layout.get()?.root;
        let content_width = CARD_WIDTH - 2.0 * CARD_INSET;
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        stack.setSpacing(space::EXTRA_SMALL);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);

        let picture = tab_preview::shows_picture(self.is_asleep(web_view)).then(|| {
            let picture = picture_view(content_width, picture_height(web_view, content_width), mtm);
            stack.addArrangedSubview(&picture);
            stack.setCustomSpacing_afterView(space::SMALL, &picture);
            picture
        });
        let shown_title = self.display_title(web_view);
        let title = glass::label(
            &shown_title,
            type_size::BODY,
            Weight::Medium,
            Tone::Primary,
            mtm,
        );
        title.setMaximumNumberOfLines(TITLE_LINES);
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setPreferredMaxLayoutWidth(content_width);
        if let Some(cell) = title.cell() {
            cell.setWraps(true);
        }
        stack.addArrangedSubview(&title);
        let host = self
            .page_url(web_view)
            .and_then(|url| url.host())
            .map(|host| host.to_string());
        if let Some(host) = tab_preview::host_line(host.as_deref(), &shown_title) {
            let host = glass::label(
                &host,
                type_size::CAPTION,
                Weight::Regular,
                Tone::Secondary,
                mtm,
            );
            host.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
            stack.addArrangedSubview(&host);
            host.widthAnchor()
                .constraintLessThanOrEqualToConstant(content_width)
                .setActive(true);
        }

        let surface = GlassSurface::new(glass::SURFACE_RADIUS, true, mtm);
        surface.addSubview(&stack);
        root.addSubview(&surface);
        // Where the row is, measured from the window content's top left.
        let row_in_root =
            root.convertRect_fromView(row.convertRect_toView(row.bounds(), None), None);
        let bounds = root.bounds();
        let (row_left, row_right) = (
            row_in_root.origin.x - bounds.origin.x,
            row_in_root.origin.x + row_in_root.size.width - bounds.origin.x,
        );
        let (row_top, row_bottom) = distances_from_top(root, row_in_root);
        let height = stack.fittingSize().height + 2.0 * CARD_INSET;
        let (wanted_x, wanted_y) = match ivars.layout.get() {
            TabLayout::Sidebar => (row_right + CARD_GAP, row_top),
            TabLayout::Top => (row_left, row_bottom + CARD_GAP),
        };
        let x = wanted_x
            .min(bounds.size.width - CARD_WIDTH - CARD_GAP)
            .max(CARD_GAP);
        let y = wanted_y
            .min(bounds.size.height - height - CARD_GAP)
            .max(CARD_GAP);
        for constraint in [
            surface.widthAnchor().constraintEqualToConstant(CARD_WIDTH),
            surface
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&root.leadingAnchor(), x),
            surface
                .topAnchor()
                .constraintEqualToAnchor_constant(&root.topAnchor(), y),
            stack
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&surface.leadingAnchor(), CARD_INSET),
            stack
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&surface.trailingAnchor(), -CARD_INSET),
            stack
                .topAnchor()
                .constraintEqualToAnchor_constant(&surface.topAnchor(), CARD_INSET),
            stack
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&surface.bottomAnchor(), -CARD_INSET),
        ] {
            constraint.setActive(true);
        }
        fade_in(&surface);
        if picture.is_some() {
            self.take_preview_picture(web_view);
        }
        Some(PreviewCard { surface, picture })
    }

    /// Asks WebKit for a small picture of `web_view`'s page and puts it
    /// into the card when it arrives, if the card is still the one for
    /// that tab. The picture is kept nowhere else.
    fn take_preview_picture(&self, web_view: &WKWebView) {
        let tab = page_key(web_view);
        let configuration = unsafe { WKSnapshotConfiguration::new(self.mtm()) };
        unsafe {
            configuration.setSnapshotWidth(Some(&NSNumber::new_f64(tab_preview::SNAPSHOT_WIDTH)));
        }
        let controller = self.retain();
        let taken = RcBlock::new(move |image: *mut NSImage, _error: *mut NSError| {
            // SAFETY: WebKit passes an image that is valid for the call,
            // or null with an error; it is retained before returning.
            let Some(image) = (unsafe { Retained::retain(image) }) else {
                return;
            };
            let preview = controller.ivars().tab_preview.borrow();
            if let Some(picture) = preview
                .as_ref()
                .filter(|preview| preview.tab == tab)
                .and_then(|preview| preview.picture.as_ref())
            {
                show_picture(picture, &image);
            }
        });
        unsafe {
            web_view.takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &taken);
        }
    }
}

/// A card just built: its surface and where its picture goes.
struct PreviewCard {
    surface: Retained<GlassSurface>,
    picture: Option<Retained<NSView>>,
}

/// How far the top and the bottom of `rect` (in `view`'s coordinates)
/// are below `view`'s top edge, whichever way `view`'s y axis runs.
fn distances_from_top(view: &NSView, rect: NSRect) -> (f64, f64) {
    let bounds = view.bounds();
    if view.isFlipped() {
        let top = rect.origin.y - bounds.origin.y;
        (top, top + rect.size.height)
    } else {
        let bottom = bounds.origin.y + bounds.size.height - rect.origin.y;
        (bottom - rect.size.height, bottom)
    }
}

/// How high the picture is for a page shown at `web_view`'s size: the
/// page's own shape, up to [`TALLEST_PICTURE`] of the width.
fn picture_height(web_view: &WKWebView, width: f64) -> f64 {
    let page = web_view.bounds().size;
    let shape = if page.width > 0.0 && page.height > 0.0 {
        page.height / page.width
    } else {
        TALLEST_PICTURE
    };
    (width * shape.min(TALLEST_PICTURE)).round()
}

/// Puts `image` into the picture's place, filling its width. A page
/// taller than the place shows its top; the rest is cut off, not
/// squeezed.
fn show_picture(picture: &NSView, image: &NSImage) {
    let (Some(layer), place, size) = (picture.layer(), picture.bounds().size, image.size()) else {
        return;
    };
    if size.width <= 0.0 || size.height <= 0.0 || place.width <= 0.0 {
        return;
    }
    // The share of the image's height that fits when its width fills
    // the place.
    let shown = ((place.height / place.width) / (size.height / size.width)).min(1.0);
    layer.setContentsGravity(unsafe { objc2_quartz_core::kCAGravityResize });
    // A layer's unit coordinates start at the bottom: the top share.
    layer.setContentsRect(NSRect::new(
        objc2_foundation::NSPoint::new(0.0, 1.0 - shown),
        objc2_foundation::NSSize::new(1.0, shown),
    ));
    // SAFETY: a layer accepts an NSImage as its contents.
    unsafe { layer.setContents(Some(image)) };
}

/// The place of the page's picture: a glass card's fill until it
/// arrives, its corners concentric with the glass.
fn picture_view(
    width: f64,
    height: f64,
    mtm: objc2_foundation::MainThreadMarker,
) -> Retained<NSView> {
    let picture = NSView::new(mtm);
    picture.setWantsLayer(true);
    if let Some(layer) = picture.layer() {
        layer.setCornerRadius(PICTURE_RADIUS);
        layer.setMasksToBounds(true);
        // Glass tokens are the same in both appearances.
        let appearance = picture.effectiveAppearance();
        layer.setBackgroundColor(Some(&palette::glass::ROW.resolved(&appearance).CGColor()));
        // A page's edge against the indigo.
        layer.setBorderWidth(colors::HAIRLINE_WIDTH);
        layer.setBorderColor(Some(&palette::glass::RIM.resolved(&appearance).CGColor()));
    }
    // VoiceOver hears the title and the host; the picture adds nothing.
    objc2_app_kit::NSAccessibility::setAccessibilityElement(&*picture, false);
    for constraint in [
        picture.widthAnchor().constraintEqualToConstant(width),
        picture.heightAnchor().constraintEqualToConstant(height),
    ] {
        constraint.setActive(true);
    }
    picture
}

/// Lets `card` appear: with a short fade, or at once with Reduce Motion
/// on (`tab_preview::fade_seconds`).
fn fade_in(card: &GlassSurface) {
    let seconds = tab_preview::fade_seconds(!motion::allowed());
    if seconds <= 0.0 {
        return;
    }
    card.setAlphaValue(0.0);
    let card = card.retain();
    let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
        // SAFETY: AppKit passes the current animation context.
        unsafe { context.as_ref() }.setDuration(seconds);
        // SAFETY: a view's animator proxy answers the view's own methods
        // (AppKit's documented pattern), as in `motion`.
        let proxy: Retained<NSView> = unsafe { Retained::cast_unchecked(card.animator()) };
        proxy.setAlphaValue(1.0);
    });
    NSAnimationContext::runAnimationGroup_completionHandler(&changes, None);
}
