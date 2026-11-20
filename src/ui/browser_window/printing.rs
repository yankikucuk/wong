//! File > Print… (⌘P), File > Export as PDF… and the screenshots
//! (decision 39): File > Save Screenshot… (⇧⌘S, the visible part) and
//! Save Screenshot of Whole Page….
//!
//! Printing uses the standard macOS print sheet, which also offers
//! "Save as PDF" with page settings. Export as PDF saves the whole page as
//! one continuous PDF (WebKit's `createPDF`) through a save sheet, which is
//! handy for receipts and articles.

use block2::RcBlock;
use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSModalResponseOK, NSPrintInfo, NSPrintingPaginationMode, NSSavePanel, NSWindow,
};
use objc2_foundation::{MainThreadMarker, NSData, NSError, NSString};
use objc2_web_kit::WKWebView;

/// Opens the print sheet for the page in `web_view`.
pub fn print_page(web_view: &WKWebView, window: &NSWindow) {
    let print_info = NSPrintInfo::sharedPrintInfo();
    // Fit the page width to the paper, as browsers do.
    print_info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
    print_info.setVerticallyCentered(false);
    let operation = unsafe { web_view.printOperationWithPrintInfo(&print_info) };
    operation.setShowsPrintPanel(true);
    operation.setShowsProgressPanel(true);
    // WebKit's print view starts with an empty frame and prints blank pages
    // unless it is given the web view's size first.
    if let Some(view) = operation.view() {
        view.setFrame(web_view.bounds());
    }
    let none: Option<&AnyObject> = None;
    unsafe {
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            window,
            none,
            None,
            std::ptr::null_mut(),
        );
    }
}

/// Asks where to save, then writes the page as a PDF named after its title.
pub fn export_pdf(web_view: &WKWebView, window: &NSWindow, title: &str, mtm: MainThreadMarker) {
    let panel = save_panel(&format!("{}.pdf", file_name_for(title)), mtm);
    let target = web_view.retain();
    let chosen_panel = panel.clone();
    let completion = RcBlock::new(move |response: isize| {
        if response != NSModalResponseOK {
            return;
        }
        let Some(destination) = chosen_panel.URL() else {
            return;
        };
        let written = RcBlock::new(move |data: *mut NSData, _error: *mut NSError| {
            // SAFETY: WebKit passes valid PDF data or null.
            match unsafe { data.as_ref() } {
                Some(data) if data.writeToURL_atomically(&destination, true) => {}
                // No data (WebKit could not make the PDF) is a failure too.
                _ => eprintln!("wong: could not save the PDF"),
            }
        });
        unsafe { target.createPDFWithConfiguration_completionHandler(None, &written) };
    });
    panel.beginSheetModalForWindow_completionHandler(window, &completion);
}

/// Asks where to save, then writes a PNG of the visible part of the page
/// (`whole_page` false) or of the whole page. WebKit snapshots only the
/// visible part, so the whole page is drawn from its one-page PDF.
pub fn save_screenshot(
    web_view: &WKWebView,
    window: &NSWindow,
    title: &str,
    whole_page: bool,
    mtm: MainThreadMarker,
) {
    let panel = save_panel(&format!("{}.png", file_name_for(title)), mtm);
    let target = web_view.retain();
    let chosen_panel = panel.clone();
    let completion = RcBlock::new(move |response: isize| {
        if response != NSModalResponseOK {
            return;
        }
        let Some(destination) = chosen_panel.URL() else {
            return;
        };
        if whole_page {
            let written = RcBlock::new(move |data: *mut NSData, _error: *mut NSError| {
                // SAFETY: WebKit passes valid PDF data or null.
                let png = unsafe { data.as_ref() }.and_then(png_from_pdf);
                write_png(png.as_deref(), &destination);
            });
            unsafe { target.createPDFWithConfiguration_completionHandler(None, &written) };
        } else {
            let taken = RcBlock::new(
                move |image: *mut objc2_app_kit::NSImage, _error: *mut NSError| {
                    // SAFETY: WebKit passes a valid image or null.
                    let png = unsafe { image.as_ref() }.and_then(png_from_image);
                    write_png(png.as_deref(), &destination);
                },
            );
            unsafe { target.takeSnapshotWithConfiguration_completionHandler(None, &taken) };
        }
    });
    panel.beginSheetModalForWindow_completionHandler(window, &completion);
}

/// A save sheet's panel offering `file_name`, which may create folders.
fn save_panel(file_name: &str, mtm: MainThreadMarker) -> Retained<NSSavePanel> {
    let panel = NSSavePanel::savePanel(mtm);
    panel.setNameFieldStringValue(&NSString::from_str(file_name));
    panel.setCanCreateDirectories(true);
    panel
}

/// Writes the screenshot to `destination`; a failure to make or to write
/// it is reported on standard error only.
fn write_png(png: Option<&NSData>, destination: &objc2_foundation::NSURL) {
    match png {
        Some(png) if png.writeToURL_atomically(destination, true) => {}
        _ => eprintln!("wong: could not save the screenshot"),
    }
}

/// PNG data of a snapshot image.
fn png_from_image(image: &objc2_app_kit::NSImage) -> Option<Retained<NSData>> {
    let tiff = image.TIFFRepresentation()?;
    let bitmap = objc2_app_kit::NSBitmapImageRep::imageRepWithData(&tiff)?;
    unsafe {
        bitmap.representationUsingType_properties(
            objc2_app_kit::NSBitmapImageFileType::PNG,
            &objc2_foundation::NSDictionary::new(),
        )
    }
}

/// Most pixels a whole-page screenshot may have (about 160 MB in memory);
/// long pages are drawn at a smaller scale to stay under it.
const MAXIMUM_SCREENSHOT_PIXELS: f64 = 40_000_000.0;

/// PNG data of the first page of `pdf` (WebKit makes the whole web page one
/// PDF page), drawn at up to twice its size for Retina sharpness.
fn png_from_pdf(pdf: &NSData) -> Option<Retained<NSData>> {
    use objc2_app_kit::{NSBitmapImageRep, NSGraphicsContext, NSPDFImageRep};
    let page = NSPDFImageRep::imageRepWithData(pdf)?;
    let size = page.bounds().size;
    let scale = screenshot_scale(size.width, size.height);
    let pixels_wide = (size.width * scale).round() as isize;
    let pixels_high = (size.height * scale).round() as isize;
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            <NSBitmapImageRep as objc2::AnyThread>::alloc(),
            std::ptr::null_mut(),
            pixels_wide,
            pixels_high,
            8,
            4,
            true,
            false,
            objc2_app_kit::NSDeviceRGBColorSpace,
            0,
            0,
        )
    }?;
    // Points stay the page's size; the bitmap has `scale` pixels per point.
    bitmap.setSize(size);
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    page.drawInRect(objc2_foundation::NSRect::new(
        objc2_foundation::NSPoint::new(0.0, 0.0),
        size,
    ));
    NSGraphicsContext::restoreGraphicsState_class();
    unsafe {
        bitmap.representationUsingType_properties(
            objc2_app_kit::NSBitmapImageFileType::PNG,
            &objc2_foundation::NSDictionary::new(),
        )
    }
}

/// Pixels per point for a whole-page screenshot of `width` × `height`
/// points: 2 (Retina), or less so the image stays under
/// [`MAXIMUM_SCREENSHOT_PIXELS`].
fn screenshot_scale(width: f64, height: f64) -> f64 {
    let area = (width * height).max(1.0);
    (MAXIMUM_SCREENSHOT_PIXELS / area).sqrt().min(2.0)
}

/// A page title made safe as a file name: `/`, `:`, `\` and control
/// characters become `-`, the result is cut at 120 characters, and an
/// empty title becomes "page".
fn file_name_for(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|character| {
            if matches!(character, '/' | ':' | '\\') || character.is_control() {
                '-'
            } else {
                character
            }
        })
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "page".to_string()
    } else {
        cleaned.chars().take(120).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_pages_are_drawn_smaller() {
        assert_eq!(screenshot_scale(1000.0, 3000.0), 2.0);
        let scale = screenshot_scale(1000.0, 14_400.0);
        assert!(
            scale < 2.0 && 1000.0 * 14_400.0 * scale * scale <= MAXIMUM_SCREENSHOT_PIXELS + 1.0
        );
    }

    #[test]
    fn titles_become_safe_file_names() {
        assert_eq!(file_name_for("Fatura: Kasım/2026"), "Fatura- Kasım-2026");
        assert_eq!(file_name_for("   "), "page");
    }
}
