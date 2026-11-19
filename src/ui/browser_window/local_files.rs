//! Loading pages, local files included (decision 48).
//!
//! WebKit only shows a local file when it is loaded with
//! `loadFileURL:allowingReadAccessToURL:`, which also says what else on the
//! disk the page may read. wong allows the file's own folder, so an HTML
//! file's pictures and style sheets next to it load, and nothing beyond
//! it. Scripts in a local page still cannot read other files: file access
//! from file pages stays off (`web_view_configuration`).
//!
//! Every place that loads an address into a web view goes through
//! [`load_url`] or [`load_request`], so a `file:` address never ends up as
//! a plain request (which WebKit would refuse).

use objc2_foundation::{NSURL, NSURLRequest};
use objc2_web_kit::WKWebView;

/// Media types WebKit says it can show but cannot play on macOS: it opens
/// a player that stays broken. AVI and Matroska need decoders macOS does
/// not ship (DivX, Xvid; the Matroska container), measured with test files
/// on 2026-11-13. Such local files get the "can't show" page instead.
const UNPLAYABLE_MEDIA_TYPES: [&str; 5] = [
    "video/avi",
    "video/msvideo",
    "video/x-msvideo",
    "video/x-matroska",
    "audio/x-matroska",
];

/// Whether `mime` is a media type WebKit cannot play (see above).
pub fn is_unplayable_media(mime: &str) -> bool {
    let mime = mime.trim().to_ascii_lowercase();
    UNPLAYABLE_MEDIA_TYPES.contains(&mime.as_str())
}

/// Loads `url` in `web_view`; local files get read access to their folder.
pub fn load_url(web_view: &WKWebView, url: &NSURL) {
    super::password_fill::note_own_load(web_view, url);
    if url.isFileURL() {
        let folder = url.URLByDeletingLastPathComponent();
        let access = folder.as_deref().unwrap_or(url);
        unsafe { web_view.loadFileURL_allowingReadAccessToURL(url, access) };
    } else {
        unsafe { web_view.loadRequest(&NSURLRequest::requestWithURL(url)) };
    }
}

/// Loads `request` in `web_view`, as [`load_url`] does for local files.
pub fn load_request(web_view: &WKWebView, request: &NSURLRequest) {
    match request.URL() {
        Some(url) if url.isFileURL() => load_url(web_view, &url),
        Some(url) => {
            super::password_fill::note_own_load(web_view, &url);
            unsafe { web_view.loadRequest(request) };
        }
        None => unsafe {
            web_view.loadRequest(request);
        },
    }
}

#[cfg(test)]
mod tests {
    use super::is_unplayable_media;

    #[test]
    fn avi_and_matroska_are_known_not_to_play() {
        assert!(is_unplayable_media("video/x-msvideo"));
        assert!(is_unplayable_media("Video/AVI"));
        assert!(is_unplayable_media("video/x-matroska"));
        assert!(!is_unplayable_media("video/mp4"));
        assert!(!is_unplayable_media("audio/ogg"));
    }
}
