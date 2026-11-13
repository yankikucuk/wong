//! File > Print… (⌘P) and File > Export as PDF….
//!
//! Printing uses the standard macOS print sheet, which also offers
//! "Save as PDF" with page settings. Export as PDF saves the whole page as
//! one continuous PDF (WebKit's `createPDF`) through a save sheet, which is
//! handy for receipts and articles.

use block2::RcBlock;
use objc2::Message;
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
    let panel = NSSavePanel::savePanel(mtm);
    panel.setNameFieldStringValue(&NSString::from_str(&format!(
        "{}.pdf",
        file_name_for(title)
    )));
    panel.setCanCreateDirectories(true);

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
            let Some(data) = (unsafe { data.as_ref() }) else {
                return;
            };
            if !data.writeToURL_atomically(&destination, true) {
                eprintln!("wong: could not save the PDF");
            }
        });
        unsafe { target.createPDFWithConfiguration_completionHandler(None, &written) };
    });
    panel.beginSheetModalForWindow_completionHandler(window, &completion);
}

/// A page title made safe as a file name (no `/` or `:`), or "page".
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
    fn titles_become_safe_file_names() {
        assert_eq!(file_name_for("Fatura: Kasım/2026"), "Fatura- Kasım-2026");
        assert_eq!(file_name_for("   "), "page");
    }
}
