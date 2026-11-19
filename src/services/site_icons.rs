//! Site icons for tabs (project decision 36).
//!
//! WebKit does not load site icons by itself. When a page finishes loading,
//! the window controller asks the page (in WebKit's client content world,
//! out of reach of the page's own scripts) which icons it declares, picks
//! one here, and loads that one file through the page's own web view,
//! without cookies, under the same content blocking and in the same data
//! store (so a private window's icon requests stay in its private store).
//!
//! Only icons on the page's own site are loaded (`is_same_site`), so showing
//! an icon never contacts a site the user did not open; when a page
//! declares none there, `/favicon.ico` on the page's origin is tried.
//! Icons are kept in memory per window. Icons of sites that have a
//! bookmark or a saved tab are also kept on disk (`site_icon_store`,
//! decision 55); that cache adds no request of its own.
//!
//! This module is the pure part, tested: the site rule, choosing among the
//! declared icons and decoding the file the page hands back.

use serde::Deserialize;

/// Icons larger than this are not loaded (a tab shows 16 points).
pub const MAXIMUM_ICON_BYTES: usize = 100 * 1024;

/// Body for `callAsyncJavaScript`: the icons the page declares, as JSON.
pub const DECLARED_ICONS_SCRIPT: &str = r#"
const icons = [];
for (const link of document.querySelectorAll("link[rel][href]")) {
  const rel = link.rel.toLowerCase().split(/\s+/);
  if (!rel.includes("icon") && !rel.includes("apple-touch-icon")) continue;
  icons.push({ href: link.href, type: link.type || "", sizes: link.getAttribute("sizes") || "" });
}
return JSON.stringify({ origin: location.origin, icons });
"#;

/// The largest side, in pixels, of an icon wong hands to the image
/// decoder. The byte limit alone does not bound the decoded size: a
/// 100 KB PNG can declare 20,000 by 20,000 flat pixels, which decode to
/// more than a gigabyte the first time the icon is drawn (ADR 0035,
/// F13). Real icons are at most a few hundred pixels.
pub const MAXIMUM_DECODED_ICON_PIXELS: isize = 512;

/// Whether an icon that declares `width` by `height` pixels is decoded.
pub fn is_decodable_size(width: isize, height: isize) -> bool {
    (1..=MAXIMUM_DECODED_ICON_PIXELS).contains(&width)
        && (1..=MAXIMUM_DECODED_ICON_PIXELS).contains(&height)
}

/// Body for `callAsyncJavaScript` with argument `url`: the file as
/// base64; an empty string when the site answered and there is no usable
/// icon (not found, empty, too large); null when no answer came (offline,
/// the page was left). No cookies are sent and redirects are refused, so
/// the request cannot hop to another site. The file is read piece by
/// piece and given up past the size limit (102400, `MAXIMUM_ICON_BYTES`),
/// so an "icon" of any size is never downloaded in full.
pub const LOAD_ICON_SCRIPT: &str = r#"
try {
  const response = await fetch(url, { credentials: "omit", cache: "force-cache", redirect: "error" });
  if (!response.ok) return "";
  if (Number(response.headers.get("content-length")) > 102400) return "";
  const reader = response.body.getReader();
  const pieces = [];
  let length = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    length += value.length;
    if (length > 102400) {
      await reader.cancel();
      return "";
    }
    pieces.push(value);
  }
  if (length === 0) return "";
  let binary = "";
  for (const piece of pieces) {
    for (let start = 0; start < piece.length; start += 8192) {
      binary += String.fromCharCode(...piece.subarray(start, start + 8192));
    }
  }
  return btoa(binary);
} catch (error) {
  return null;
}
"#;

/// What [`LOAD_ICON_SCRIPT`] answered.
#[derive(Debug, PartialEq, Eq)]
pub enum IconAnswer {
    /// The icon's file: a bitmap format within the size limit.
    File(Vec<u8>),
    /// The site has no icon wong can show; asking again is pointless.
    NoIcon,
    /// No answer came (offline, the page was left before it arrived):
    /// worth asking again at the next page load. Remembering this as
    /// "no icon" left a host without its icon for the window's whole
    /// life (ADR 0035, F23).
    Unknown,
}

/// Reads the script's answer: `None` stands for null or a failed call.
pub fn read_icon_answer(answer: Option<&str>) -> IconAnswer {
    let Some(base64) = answer else {
        return IconAnswer::Unknown;
    };
    decode_base64(base64)
        .filter(|bytes| !bytes.is_empty() && bytes.len() <= MAXIMUM_ICON_BYTES)
        .filter(|bytes| is_bitmap_icon(bytes))
        .map_or(IconAnswer::NoIcon, IconAnswer::File)
}

/// What [`DECLARED_ICONS_SCRIPT`] returns.
#[derive(Debug, Deserialize)]
pub struct DeclaredIcons {
    /// `location.origin` of the page: `null` for pages not on the web.
    pub origin: String,
    /// The page's `icon` and `apple-touch-icon` links, in document order.
    pub icons: Vec<DeclaredIcon>,
}

/// One `<link rel="icon">` (or `apple-touch-icon`) of a page.
#[derive(Debug, Deserialize)]
pub struct DeclaredIcon {
    /// The absolute address, as the page's `link.href` resolves it.
    pub href: String,
    /// The `type` attribute; empty when the page gave none.
    #[serde(rename = "type")]
    pub media_type: String,
    /// The `sizes` attribute (`32x32 64x64`, `any`); empty when absent.
    pub sizes: String,
}

/// The icon address to load for a page on `page_host`: the best declared
/// icon on the same site, otherwise `/favicon.ico` on the page's origin.
/// `None` for pages that are not on the web (no origin to ask).
pub fn choose_icon(page_host: &str, declared: &DeclaredIcons) -> Option<String> {
    if !(declared.origin.starts_with("https://") || declared.origin.starts_with("http://")) {
        return None;
    }
    declared
        .icons
        .iter()
        .filter(|icon| host_of(&icon.href).is_some_and(|host| is_same_site(page_host, host)))
        .filter(|icon| !is_vector(icon))
        .min_by_key(|icon| preference(icon))
        .map(|icon| icon.href.clone())
        .or_else(|| Some(format!("{}/favicon.ico", declared.origin)))
}

/// SVG icons are skipped: icons are decoded in wong's own process, which
/// has the user's full rights, and an SVG is a whole document format with
/// far more parser surface than a bitmap (decision 46 audit).
fn is_vector(icon: &DeclaredIcon) -> bool {
    icon.media_type.contains("svg") || icon.href.to_ascii_lowercase().ends_with(".svg")
}

/// Whether `bytes` start like one of the bitmap formats wong decodes for
/// icons (PNG, ICO, JPEG, GIF). Anything else is not handed to the image
/// decoders at all.
pub fn is_bitmap_icon(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0x00, 0x00, 0x01, 0x00])
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
}

/// Lower is better: the size closest to 32 pixels (sharp at 16 points on
/// Retina), icons without a size last.
fn preference(icon: &DeclaredIcon) -> u32 {
    let size = icon
        .sizes
        .split_whitespace()
        .filter_map(|size| size.split(['x', 'X']).next()?.parse::<u32>().ok())
        .min_by_key(|size| size.abs_diff(32));
    match size {
        Some(size) => 1 + size.abs_diff(32),
        None => 10_000,
    }
}

/// Whether two hosts belong to the same site: the same registrable domain
/// (`github.com` for `www.github.com` and `gist.github.com`).
pub fn is_same_site(first: &str, second: &str) -> bool {
    let (first, second) = (first.to_ascii_lowercase(), second.to_ascii_lowercase());
    registrable_domain(&first) == registrable_domain(&second)
}

/// The last two labels of a host, or three under the common second-level
/// labels of country domains (`example.com.tr`, `example.co.uk`). A small
/// rule instead of the full public suffix list: a miss only means no icon.
fn registrable_domain(host: &str) -> &str {
    let labels: Vec<&str> = host.trim_end_matches('.').split('.').collect();
    let count = match labels.as_slice() {
        [.., second_level, top_level]
            if top_level.len() == 2
                && matches!(
                    *second_level,
                    "co" | "com" | "org" | "net" | "gov" | "edu" | "ac" | "gen" | "bel" | "k12"
                ) =>
        {
            3
        }
        _ => 2,
    };
    let start = labels.len().saturating_sub(count);
    let skipped: usize = labels[..start].iter().map(|label| label.len() + 1).sum();
    &host[skipped.min(host.len())..]
}

/// The host of an http or https address as written (no lower-casing);
/// `None` for other schemes.
fn host_of(address: &str) -> Option<&str> {
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let host = host.split(':').next()?;
    (!host.is_empty()).then_some(host)
}

/// Decodes standard base64 (as `btoa` makes it). `None` for anything else.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    fn value(byte: u8) -> Option<u32> {
        match byte {
            b'A'..=b'Z' => Some(u32::from(byte - b'A')),
            b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes = text.trim().as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut decoded = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let padding = chunk.iter().rev().take_while(|&&byte| byte == b'=').count();
        if padding > 2 {
            return None;
        }
        let mut group = 0u32;
        for &byte in &chunk[..4 - padding] {
            group = (group << 6) | value(byte)?;
        }
        group <<= 6 * padding as u32;
        let produced = [(group >> 16) as u8, (group >> 8) as u8, group as u8];
        decoded.extend_from_slice(&produced[..3 - padding]);
    }
    Some(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(href: &str, media_type: &str, sizes: &str) -> DeclaredIcon {
        DeclaredIcon {
            href: href.into(),
            media_type: media_type.into(),
            sizes: sizes.into(),
        }
    }

    #[test]
    fn only_sizes_an_icon_can_have_are_decoded() {
        assert!(is_decodable_size(16, 16));
        assert!(is_decodable_size(512, 512));
        assert!(is_decodable_size(180, 180));
        // What a crafted 100 KB file can declare.
        assert!(!is_decodable_size(20_000, 20_000));
        assert!(!is_decodable_size(513, 16));
        assert!(!is_decodable_size(16, 513));
        assert!(!is_decodable_size(0, 0));
        assert!(!is_decodable_size(-1, 16));
    }

    #[test]
    fn no_answer_is_told_apart_from_no_icon() {
        // "iVBORw0KGgo=" is the eight bytes every PNG starts with.
        assert_eq!(
            read_icon_answer(Some("iVBORw0KGgo=")),
            IconAnswer::File(b"\x89PNG\r\n\x1a\n".to_vec())
        );
        // The site answered: not found, too large, empty, or not a picture.
        assert_eq!(read_icon_answer(Some("")), IconAnswer::NoIcon);
        assert_eq!(read_icon_answer(Some("PGh0bWw+")), IconAnswer::NoIcon);
        assert_eq!(read_icon_answer(Some("not base64!")), IconAnswer::NoIcon);
        // Offline, or the page was left: ask again next time.
        assert_eq!(read_icon_answer(None), IconAnswer::Unknown);
    }

    #[test]
    fn sites_compare_by_registrable_domain() {
        assert!(is_same_site("www.github.com", "github.com"));
        assert!(is_same_site("gist.github.com", "WWW.GitHub.com"));
        assert!(is_same_site("www.example.com.tr", "cdn.example.com.tr"));
        assert!(!is_same_site("example.com.tr", "other.com.tr"));
        assert!(!is_same_site("github.com", "githubassets.com"));
        assert!(is_same_site("localhost", "localhost"));
    }

    #[test]
    fn same_site_bitmap_icons_win_and_svg_is_skipped() {
        let declared = DeclaredIcons {
            origin: "https://www.example.org".into(),
            icons: vec![
                icon("https://cdn.tracker.net/icon.png", "image/png", "32x32"),
                icon(
                    "https://www.example.org/icon-192.png",
                    "image/png",
                    "192x192",
                ),
                icon(
                    "https://static.example.org/icon.svg",
                    "image/svg+xml",
                    "any",
                ),
            ],
        };
        assert_eq!(
            choose_icon("www.example.org", &declared).as_deref(),
            Some("https://www.example.org/icon-192.png")
        );
    }

    #[test]
    fn only_bitmap_formats_are_decoded() {
        assert!(is_bitmap_icon(b"\x89PNG\r\n\x1a\nrest"));
        assert!(is_bitmap_icon(&[0x00, 0x00, 0x01, 0x00, 0x01]));
        assert!(is_bitmap_icon(&[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(is_bitmap_icon(b"GIF89a..."));
        assert!(!is_bitmap_icon(
            b"<svg xmlns=\"http://www.w3.org/2000/svg\">"
        ));
        assert!(!is_bitmap_icon(b""));
    }

    #[test]
    fn size_closest_to_32_wins_and_favicon_ico_is_the_fallback() {
        let declared = DeclaredIcons {
            origin: "https://example.org".into(),
            icons: vec![
                icon("https://example.org/a.png", "", "16x16"),
                icon("https://example.org/b.png", "", "32x32 64x64"),
                icon("https://example.org/c.png", "", ""),
            ],
        };
        assert_eq!(
            choose_icon("example.org", &declared).as_deref(),
            Some("https://example.org/b.png")
        );
        let none_on_site = DeclaredIcons {
            origin: "https://example.org".into(),
            icons: vec![icon("https://elsewhere.net/i.png", "", "32x32")],
        };
        assert_eq!(
            choose_icon("example.org", &none_on_site).as_deref(),
            Some("https://example.org/favicon.ico")
        );
    }

    #[test]
    fn pages_without_a_web_origin_get_no_icon() {
        let declared = DeclaredIcons {
            origin: "null".into(),
            icons: vec![],
        };
        assert_eq!(choose_icon("", &declared), None);
    }

    /// The script cannot read the constant, so it writes the number out.
    #[test]
    fn the_loading_script_uses_the_size_limit() {
        let limit = MAXIMUM_ICON_BYTES.to_string();
        assert_eq!(LOAD_ICON_SCRIPT.matches(limit.as_str()).count(), 2);
    }

    #[test]
    fn base64_round_trips() {
        assert_eq!(decode_base64("aGVsbG8=").as_deref(), Some(&b"hello"[..]));
        assert_eq!(decode_base64("aGk=").as_deref(), Some(&b"hi"[..]));
        assert_eq!(decode_base64("AAEC").as_deref(), Some(&[0u8, 1, 2][..]));
        assert_eq!(decode_base64("abc"), None);
        assert_eq!(decode_base64("a*bc"), None);
    }
}
