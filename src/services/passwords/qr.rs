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
//!
//! A picture comes from outside (a file, the pasteboard), so it is bounded
//! before anything decodes it (security review L3): at most
//! [`IMAGE_LIMIT`] bytes, and at most [`PIXEL_LIMIT`] pixels on each side,
//! read from the file's header with ImageIO (`CGImageSourceCopyPropertiesAtIndex`)
//! without decoding it. Vision then runs on a thread of its own
//! ([`scan_in_background`]), so a slow picture never stops wong's windows;
//! the answer comes back on the main thread. The pasteboard gives no size
//! before its data is read (`NSPasteboard` has no such query), so its
//! picture is checked right after it is read and before it is decoded.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;

use block2::RcBlock;
use objc2::msg_send;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_app_kit::NSPasteboard;
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSError, NSNumber, NSOperationQueue, NSString,
};

use crate::model::passwords::secret::wipe;

// VNImageRequestHandler and VNDetectBarcodesRequest live in
// Vision.framework, which wong links itself because no binding crate is
// used.
#[link(name = "Vision", kind = "framework")]
unsafe extern "C" {}

// CGImageSource lives in ImageIO.framework; only its header reader is
// used, to learn a picture's size before anything decodes it.
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    fn CGImageSourceCreateWithData(data: *const c_void, options: *const c_void) -> *mut c_void;
    fn CGImageSourceCopyPropertiesAtIndex(
        source: *mut c_void,
        index: usize,
        options: *const c_void,
    ) -> *mut c_void;
    static kCGImagePropertyPixelWidth: *const c_void;
    static kCGImagePropertyPixelHeight: *const c_void;
}

unsafe extern "C" {
    /// CoreFoundation's release, for the two objects ImageIO creates.
    fn CFRelease(object: *const c_void);
}

/// The largest picture read, in bytes: a QR code's picture is a few
/// hundred kilobytes, and a tab's snapshot, taken at one pixel per point,
/// is a few megabytes (an uncompressed 1920 by 1200 TIFF is under 10 MB).
pub const IMAGE_LIMIT: usize = 40 * 1024 * 1024;
/// The most pixels a picture may have on either side.
pub const PIXEL_LIMIT: u64 = 8192;
/// The most codes read from one picture, and the longest text kept from
/// one (a QR code holds at most about 3 KB).
const PAYLOAD_COUNT_LIMIT: usize = 16;
const PAYLOAD_LIMIT: usize = 16 * 1024;

/// Why a picture is not searched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageProblem {
    /// Empty, not a picture ImageIO can read, or without a size.
    Unreadable,
    /// More than [`IMAGE_LIMIT`] bytes or [`PIXEL_LIMIT`] pixels a side.
    TooLarge,
}

/// Whether a picture of `width` × `height` pixels may be decoded.
pub fn within_pixel_limit(width: u64, height: u64) -> bool {
    width > 0 && height > 0 && width <= PIXEL_LIMIT && height <= PIXEL_LIMIT
}

/// The size of the picture `image`, read from its header without decoding
/// its pixels; `None` when ImageIO cannot read it.
pub fn pixel_size(image: &NSData) -> Option<(u64, u64)> {
    // SAFETY: NSData is toll-free bridged to CFData; ImageIO returns +1
    // objects (or null), released below; the properties are a CFDictionary
    // bridged to NSDictionary whose keys are the CFString constants.
    unsafe {
        let source = CGImageSourceCreateWithData((image as *const NSData).cast(), std::ptr::null());
        if source.is_null() {
            return None;
        }
        let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, std::ptr::null());
        CFRelease(source);
        if properties.is_null() {
            return None;
        }
        let dictionary = &*(properties as *const NSDictionary<NSString, AnyObject>);
        let number = |key: *const c_void| {
            dictionary
                .objectForKey(&*key.cast::<NSString>())
                .and_then(|value| value.downcast::<NSNumber>().ok())
                .map(|value| value.unsignedLongLongValue())
        };
        let size = number(kCGImagePropertyPixelWidth).zip(number(kCGImagePropertyPixelHeight));
        CFRelease(properties);
        size
    }
}

/// Checks `image` against the byte and pixel limits.
pub fn check_image(image: &NSData) -> Result<(), ImageProblem> {
    if image.length() == 0 {
        return Err(ImageProblem::Unreadable);
    }
    if image.length() > IMAGE_LIMIT {
        return Err(ImageProblem::TooLarge);
    }
    let (width, height) = pixel_size(image).ok_or(ImageProblem::Unreadable)?;
    if within_pixel_limit(width, height) {
        Ok(())
    } else {
        Err(ImageProblem::TooLarge)
    }
}

/// What to do with the answer of a scan, by scan number. Main thread only.
type PendingScan = Box<dyn FnOnce(Result<Vec<String>, ImageProblem>)>;

thread_local! {
    static PENDING_SCANS: RefCell<HashMap<u64, PendingScan>> = RefCell::new(HashMap::new());
    static NEXT_SCAN: Cell<u64> = const { Cell::new(1) };
}

/// Searches `image` for QR codes on a thread of its own, after checking it
/// against the limits on this one; `then` gets the texts found (or why the
/// picture was refused) later, on the main thread. Main thread only.
pub fn scan_in_background(
    image: &NSData,
    then: impl FnOnce(Result<Vec<String>, ImageProblem>) + 'static,
) {
    if let Err(problem) = check_image(image) {
        then(Err(problem));
        return;
    }
    let scan = NEXT_SCAN.get();
    NEXT_SCAN.set(scan + 1);
    PENDING_SCANS.with_borrow_mut(|pending| pending.insert(scan, Box::new(then)));
    // NSData may not cross threads in Rust's types; its bytes do, and are
    // wiped on the other side once Vision has read them.
    let bytes = image.to_vec();
    std::thread::spawn(move || {
        let mut bytes = bytes;
        let payloads = objc2::rc::autoreleasepool(|_| {
            let data = NSData::with_bytes(&bytes);
            payloads_in_image(&data)
        });
        wipe(&mut bytes);
        let payloads = Cell::new(Some(payloads));
        let deliver = RcBlock::new(move || {
            if let Some(payloads) = payloads.take() {
                finish_scan(scan, payloads);
            }
        });
        // SAFETY: the block holds a number and strings, both safe to send;
        // the main queue runs it on the main thread.
        unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&deliver) };
    });
}

/// Hands the texts of scan `scan` to whoever asked, on the main thread.
fn finish_scan(scan: u64, payloads: Vec<String>) {
    let pending = PENDING_SCANS.with_borrow_mut(|pending| pending.remove(&scan));
    if let Some(then) = pending {
        then(Ok(payloads));
    }
}

/// The texts of the QR codes (and other barcodes) Vision finds in the
/// picture `image`, in the order it reports them. Empty when it finds none
/// or cannot read the picture. Runs on any thread; call
/// [`scan_in_background`] from the interface.
fn payloads_in_image(image: &NSData) -> Vec<String> {
    if check_image(image).is_err() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_bounded_on_each_side() {
        assert!(within_pixel_limit(1, 1));
        assert!(within_pixel_limit(PIXEL_LIMIT, PIXEL_LIMIT));
        assert!(!within_pixel_limit(PIXEL_LIMIT + 1, 10));
        assert!(!within_pixel_limit(10, PIXEL_LIMIT + 1));
        assert!(!within_pixel_limit(0, 10));
    }

    #[test]
    fn data_that_is_no_picture_is_refused_before_decoding() {
        assert_eq!(check_image(&NSData::new()), Err(ImageProblem::Unreadable));
        assert_eq!(
            check_image(&NSData::with_bytes(b"not a picture at all")),
            Err(ImageProblem::Unreadable)
        );
    }
}
