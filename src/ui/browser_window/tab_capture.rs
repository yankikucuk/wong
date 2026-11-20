//! Camera and microphone in use (project decision 57, ADR 0036): what a
//! tab's page holds, the indicator in the address field for the selected
//! tab, and taking a device away from a page.
//!
//! WebKit keeps the state per web view (`cameraCaptureState`,
//! `microphoneCaptureState`) and tells observers when it changes; the
//! window observes both and reads them when it refreshes, so nothing
//! about capture is kept here. What follows from the two states is in
//! `model::media_capture`.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use objc2_web_kit::WKMediaCaptureState;

use super::*;
use crate::model::media_capture::{CaptureIndicator, Device, TabCapture};

/// The symbol of the camera.
const CAMERA_SYMBOL: &str = "video.fill";
/// The symbol of the microphone.
const MICROPHONE_SYMBOL: &str = "mic.fill";

/// What the page in `web_view` holds of camera and microphone.
pub fn capture_of(web_view: &WKWebView) -> TabCapture {
    let (camera, microphone) = unsafe {
        (
            web_view.cameraCaptureState(),
            web_view.microphoneCaptureState(),
        )
    };
    TabCapture::from_webkit(camera.0, microphone.0)
}

/// The picture of `indicator`: the camera, the microphone, or both side
/// by side. A template image, so the control that shows it colours it.
/// `None` when nothing is captured.
pub fn indicator_image(indicator: CaptureIndicator, point_size: f64) -> Option<Retained<NSImage>> {
    let symbol = |name: &str| controls::symbol_image(name, point_size, Weight::Semibold, None);
    match indicator {
        CaptureIndicator::None => None,
        CaptureIndicator::Camera => Some(symbol(CAMERA_SYMBOL)),
        CaptureIndicator::Microphone => Some(symbol(MICROPHONE_SYMBOL)),
        CaptureIndicator::CameraAndMicrophone => Some(side_by_side(
            &symbol(CAMERA_SYMBOL),
            &symbol(MICROPHONE_SYMBOL),
        )),
    }
}

/// `first` and `second` in one template image, `space::HAIRLINE` apart
/// and centred on one line.
fn side_by_side(first: &NSImage, second: &NSImage) -> Retained<NSImage> {
    let (first_size, second_size) = (first.size(), second.size());
    let size = NSSize::new(
        first_size.width + space::HAIRLINE + second_size.width,
        first_size.height.max(second_size.height),
    );
    let (first, second) = (first.retain(), second.retain());
    let draw = block2::RcBlock::new(move |bounds: NSRect| {
        let centred = |left: f64, part: NSSize| {
            NSRect::new(
                NSPoint::new(
                    bounds.origin.x + left,
                    bounds.origin.y + (bounds.size.height - part.height) / 2.0,
                ),
                part,
            )
        };
        first.drawInRect(centred(0.0, first_size));
        second.drawInRect(centred(first_size.width + space::HAIRLINE, second_size));
        Bool::YES
    });
    let image = NSImage::imageWithSize_flipped_drawingHandler(size, false, &draw);
    image.setTemplate(true);
    image
}

/// The tooltip and spoken label of an indicator: what is in use and what
/// a click does ("Camera in use — Stop Camera").
pub fn indicator_label(indicator: CaptureIndicator) -> Option<String> {
    let (description, stop) = (indicator.description()?, indicator.stop_title()?);
    Some(format!("{} — {}", text(description), text(stop)))
}

/// The colour of a capture indicator: the system's red, as on the
/// warning of an http page with a password field. Being watched or heard
/// is the one state of a tab that must not pass for decoration.
pub fn indicator_color() -> Retained<objc2_app_kit::NSColor> {
    objc2_app_kit::NSColor::systemRedColor()
}

impl BrowserWindowController {
    /// Takes `devices` away from the page in `web_view`: WebKit ends the
    /// capture, and the page's stream ends as if the device was
    /// unplugged. The page has to ask again to capture again. The
    /// indicator goes when WebKit reports the new state.
    pub(super) fn stop_capture(&self, web_view: &WKWebView, devices: &[Device]) {
        for device in devices {
            unsafe {
                match device {
                    Device::Camera => web_view
                        .setCameraCaptureState_completionHandler(WKMediaCaptureState::None, None),
                    Device::Microphone => web_view.setMicrophoneCaptureState_completionHandler(
                        WKMediaCaptureState::None,
                        None,
                    ),
                }
            }
        }
        self.schedule_refresh();
    }

    /// [`Self::stop_capture`] for the tab at `index`: `devices`, or
    /// everything its page holds when `devices` is `None` (a click on
    /// the tab's indicator).
    pub(super) fn stop_capture_at(&self, index: usize, devices: Option<&[Device]>) {
        let Some(web_view) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        match devices {
            Some(devices) => self.stop_capture(&web_view, devices),
            None => self.stop_capture(&web_view, &capture_of(&web_view).held_devices()),
        }
    }

    /// A click on the indicator in the address field: stops everything
    /// the selected tab's page holds.
    pub(super) fn stop_capture_of_selected_tab(&self) {
        if let Some(web_view) = self.selected_web_view() {
            self.stop_capture(&web_view, &capture_of(&web_view).held_devices());
        }
    }

    /// Shows in the address field what the selected tab's page holds of
    /// camera and microphone, or nothing.
    pub(super) fn refresh_capture_badge(&self) {
        let Some(badge) = self.ivars().address_capture_badge.get() else {
            return;
        };
        let indicator = self
            .selected_web_view()
            .map_or(CaptureIndicator::None, |web_view| {
                capture_of(&web_view).indicator()
            });
        let shown = indicator_image(indicator, symbol_size::MEDIUM).zip(indicator_label(indicator));
        badge.setHidden(shown.is_none());
        if let Some((image, label)) = shown {
            let label = NSString::from_str(&label);
            badge.setImage(Some(&image));
            badge.setToolTip(Some(&label));
            objc2_app_kit::NSAccessibility::setAccessibilityLabel(&**badge, Some(&label));
        }
    }
}
