//! The download animation (project decision 42), like Zen's: when a
//! download starts, a download symbol flies along an arc from the middle
//! of the page to the downloads button, shrinking as it lands, so it is
//! clear where the file went.
//!
//! The path is a quadratic curve (`arc_point`, tested) drawn with a short
//! timer, which needs nothing beyond AppKit. With the system's Reduce
//! Motion setting on, nothing flies.

use std::cell::Cell;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSImage, NSImageSymbolConfiguration, NSImageView, NSView, NSWorkspace};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::BrowserWindowController;

/// How long the flight takes (seconds) and in how many steps.
const DURATION: f64 = 0.6;
const STEPS: u32 = 36;
/// The symbol's size where it takes off and where it lands, in points.
const START_SIZE: f64 = 44.0;
const END_SIZE: f64 = 16.0;
/// How high above the straight line the arc rises, as a share of the
/// distance.
const ARC_LIFT: f64 = 0.35;

/// The point at `progress` (0–1) on a quadratic curve from `start` to
/// `end` whose middle is lifted above the straight line (upwards on
/// screen, where y grows upwards).
fn arc_point(start: (f64, f64), end: (f64, f64), progress: f64) -> (f64, f64) {
    let progress = progress.clamp(0.0, 1.0);
    let distance = ((end.0 - start.0).powi(2) + (end.1 - start.1).powi(2)).sqrt();
    let control = (
        (start.0 + end.0) / 2.0,
        start.1.max(end.1) + distance * ARC_LIFT,
    );
    let rest = 1.0 - progress;
    (
        rest * rest * start.0 + 2.0 * rest * progress * control.0 + progress * progress * end.0,
        rest * rest * start.1 + 2.0 * rest * progress * control.1 + progress * progress * end.1,
    )
}

/// Eases in and out, so the flight starts and lands softly.
fn ease(progress: f64) -> f64 {
    progress * progress * (3.0 - 2.0 * progress)
}

impl BrowserWindowController {
    /// A download just started in this window.
    pub(super) fn animate_download_start(&self) {
        if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
            return;
        }
        let Some(root) = self
            .ivars()
            .window_layout
            .get()
            .map(|layout| layout.root.clone())
        else {
            return;
        };
        let Some(container) = self.ivars().page_container.get() else {
            return;
        };
        let page = container.convertRect_toView(container.bounds(), Some(&root));
        let start = (
            page.origin.x + page.size.width / 2.0,
            page.origin.y + page.size.height / 2.0,
        );
        let end = self.download_target(&root).unwrap_or((
            root.bounds().size.width - 40.0,
            root.bounds().size.height - 26.0,
        ));
        let Some(icon) = flying_icon(self.mtm()) else {
            return;
        };
        root.addSubview(&icon);
        place(&icon, start, START_SIZE);
        let step = Rc::new(Cell::new(0_u32));
        let tick =
            block2::RcBlock::new(move |timer: std::ptr::NonNull<objc2_foundation::NSTimer>| {
                let current = step.get() + 1;
                step.set(current);
                let progress = ease(f64::from(current) / f64::from(STEPS));
                let point = arc_point(start, end, progress);
                place(
                    &icon,
                    point,
                    START_SIZE + (END_SIZE - START_SIZE) * progress,
                );
                icon.setAlphaValue(1.0 - 0.6 * progress);
                if current >= STEPS {
                    icon.removeFromSuperview();
                    // SAFETY: AppKit passes the running timer.
                    unsafe { timer.as_ref() }.invalidate();
                }
            });
        let _timer = unsafe {
            objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                DURATION / f64::from(STEPS),
                true,
                &tick,
            )
        };
    }

    /// The centre of the sidebar's downloads button in `root`'s
    /// coordinates, when it is on screen.
    fn download_target(&self, root: &NSView) -> Option<(f64, f64)> {
        let button = self.ivars().sidebar_downloads_button.borrow().clone()?;
        if button.window().is_none() || button.isHiddenOrHasHiddenAncestor() {
            return None;
        }
        let frame = button.convertRect_toView(button.bounds(), Some(root));
        Some((
            frame.origin.x + frame.size.width / 2.0,
            frame.origin.y + frame.size.height / 2.0,
        ))
    }
}

/// The download symbol that flies, at its starting size; `None` when the
/// symbol cannot be loaded, in which case the download simply starts
/// without the animation (it is decoration, never worth a crash).
fn flying_icon(mtm: objc2_foundation::MainThreadMarker) -> Option<Retained<NSImageView>> {
    let configuration =
        NSImageSymbolConfiguration::configurationWithPointSize_weight(START_SIZE, unsafe {
            objc2_app_kit::NSFontWeightSemibold
        });
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str("arrow.down.circle.fill"),
        None,
    )?;
    let image = image
        .imageWithSymbolConfiguration(&configuration)
        .unwrap_or(image);
    let view = NSImageView::imageViewWithImage(&image, mtm);
    // Neutral, like the downloads button it lands on (decision 55: the
    // accent is not used for decoration).
    view.setContentTintColor(Some(&crate::ui::design::colors::TEXT_PRIMARY.color()));
    view.setImageScaling(objc2_app_kit::NSImageScaling::ScaleProportionallyUpOrDown);
    Some(view)
}

/// Centres `view` on `point` at `size`.
fn place(view: &NSView, point: (f64, f64), size: f64) {
    view.setFrame(NSRect::new(
        NSPoint::new(point.0 - size / 2.0, point.1 - size / 2.0),
        NSSize::new(size, size),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arc_starts_and_ends_at_its_points_and_rises_between() {
        let start = (500.0, 300.0);
        let end = (40.0, 20.0);
        assert_eq!(arc_point(start, end, 0.0), start);
        assert_eq!(arc_point(start, end, 1.0), end);
        let middle = arc_point(start, end, 0.5);
        assert!(middle.1 > 300.0, "rises above the start: {middle:?}");
        assert_eq!(arc_point(start, end, 7.0), end);
    }

    #[test]
    fn easing_keeps_the_ends() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!(ease(0.25) < 0.25);
    }
}
