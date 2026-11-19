//! Reading QR codes from pictures with Vision (decision 82, 7A; ADR 0049,
//! "Adding codes").
//!
//! A verification code's QR code reaches wong three ways, none of which
//! needs a permission: an image file the user picks, an image on the
//! pasteboard, or a snapshot of wong's own tab
//! (`WKWebView.takeSnapshotWithConfiguration`, done by the browser window).
//! Each ends as image data (PNG, JPEG, TIFF…) that
//! `VNImageRequestHandler` reads and `VNDetectBarcodesRequest` searches.
//! Nothing is sent anywhere: Vision runs on this Mac. No ScreenCaptureKit,
//! so no Screen Recording permission (decision 82, 7A rules it out).
//!
//! Vision is called through the Objective-C runtime (its framework is
//! linked below), as LocalAuthentication is: no crate outside the objc2
//! family is needed.

use objc2::msg_send;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_app_kit::NSPasteboard;
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSString};

// VNImageRequestHandler and VNDetectBarcodesRequest live in
// Vision.framework, which wong links itself because no binding crate is
// used.
#[link(name = "Vision", kind = "framework")]
unsafe extern "C" {}

/// The largest image read: a screenshot of a 6K display is far smaller.
pub const IMAGE_LIMIT: usize = 40 * 1024 * 1024;
/// The most codes read from one picture, and the longest text kept from
/// one (a QR code holds at most about 3 KB).
const PAYLOAD_COUNT_LIMIT: usize = 16;
const PAYLOAD_LIMIT: usize = 16 * 1024;

/// The texts of the QR codes (and other barcodes) Vision finds in the
/// picture `image`, in the order it reports them. Empty when it finds none
/// or cannot read the picture.
pub fn payloads_in_image(image: &NSData) -> Vec<String> {
    if image.length() > IMAGE_LIMIT || image.length() == 0 {
        return Vec::new();
    }
    let (Some(handler_class), Some(request_class)) = (
        AnyClass::get(c"VNImageRequestHandler"),
        AnyClass::get(c"VNDetectBarcodesRequest"),
    ) else {
        return Vec::new();
    };
    let options = NSDictionary::<NSString, AnyObject>::new();
    // SAFETY: `+alloc` then `-initWithData:options:` with an NSData and an
    // NSDictionary, as VNImageRequestHandler declares; returns +1 or nil.
    let handler: Option<Retained<AnyObject>> = unsafe {
        let allocated: Allocated<AnyObject> = msg_send![handler_class, alloc];
        msg_send![allocated, initWithData: image, options: &*options]
    };
    // SAFETY: `+new` on an NSObject subclass returns a +1 object.
    let request: Option<Retained<AnyObject>> = unsafe { msg_send![request_class, new] };
    let (Some(handler), Some(request)) = (handler, request) else {
        return Vec::new();
    };
    let requests = NSArray::from_retained_slice(std::slice::from_ref(&request));
    let mut error: *mut NSError = std::ptr::null_mut();
    // SAFETY: `-performRequests:error:` takes an NSArray of requests and an
    // out-pointer for an autoreleased NSError; it runs on this thread.
    let performed: Bool =
        unsafe { msg_send![&*handler, performRequests: &*requests, error: &mut error] };
    if !performed.as_bool() {
        return Vec::new();
    }
    // SAFETY: `-results` of a VNDetectBarcodesRequest is an NSArray of
    // VNBarcodeObservation, or nil.
    let results: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![&*request, results] };
    results
        .map(|results| {
            results
                .iter()
                .filter_map(|observation| payload_of(&observation))
                .take(PAYLOAD_COUNT_LIMIT)
                .collect()
        })
        .unwrap_or_default()
}

/// The text a `VNBarcodeObservation` carries, when it has one of a
/// sensible length.
fn payload_of(observation: &AnyObject) -> Option<String> {
    // SAFETY: `-payloadStringValue` returns an NSString or nil.
    let payload: Option<Retained<NSString>> = unsafe { msg_send![observation, payloadStringValue] };
    let payload = payload?.to_string();
    (payload.len() <= PAYLOAD_LIMIT).then_some(payload)
}

/// The picture in the file at `path`, when it is not larger than
/// [`IMAGE_LIMIT`].
pub fn image_file(path: &std::path::Path) -> Option<Retained<NSData>> {
    let size = std::fs::metadata(path).ok()?.len();
    if size == 0 || size > IMAGE_LIMIT as u64 {
        return None;
    }
    NSData::dataWithContentsOfFile(&NSString::from_str(&path.to_string_lossy()))
}

/// The picture on the general pasteboard (PNG first, then TIFF, which is
/// what a screenshot copied with ⌃⇧⌘4 and most apps put there).
pub fn pasteboard_image() -> Option<Retained<NSData>> {
    let pasteboard = NSPasteboard::generalPasteboard();
    ["public.png", "public.tiff", "public.jpeg"]
        .into_iter()
        .find_map(|kind| pasteboard.dataForType(&NSString::from_str(kind)))
}
