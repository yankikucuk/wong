//! The site icon cache on disk (decision 55, ADR 0034 step S5).
//!
//! Site icons are loaded once per site and window and kept in memory
//! (`site_icons`). So that a bookmark and a tab restored asleep show their
//! icon after a restart, the icons of those sites are also kept in
//! `~/Library/Application Support/wong/site-icons/`.
//!
//! What is stored, and when it goes (`model::site_icon_cache` holds the
//! rules):
//!
//! - Only icons of sites that have a bookmark or a tab saved in the
//!   session (pinned tabs included): addresses that are on disk already.
//!   Never for sites that were merely visited, never from a private
//!   window.
//! - Only the picture: the loaded icon is drawn into a new bitmap of at
//!   most 64 by 64 pixels and written as PNG, so nothing of the site's
//!   file (metadata, other formats, trailing bytes) reaches the disk. The
//!   file's name is a hash of the host ([`file_name`]; the system's
//!   SHA-256, `services::sha256`).
//! - A file is removed when no bookmark and no saved tab is on its site
//!   any more ([`prune_to`]: at launch, after the session is saved, when
//!   bookmarks change, at quit), and all files are removed when website
//!   data is cleared ([`forget_all`]).
//!
//! The cache never makes a request: it stores what a window loaded
//! anyway, and reading it is a file read.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace,
    NSGraphicsContext, NSImage,
};
use objc2_foundation::{NSData, NSDictionary, NSPoint, NSRect, NSSize};

use crate::model::session::Session;
use crate::model::site_icon_cache as rules;

/// How many pixels a side an icon is drawn at to judge its contrast
/// (`needs_light_plate`): enough to tell a dark mark from a light one.
const CONTRAST_SAMPLE_PIXELS: isize = 32;

thread_local! {
    /// Icons read from disk this run, by host, so drawing a row does not
    /// read a file each time. `None` remembers that a host has no file.
    /// Emptied whenever files are removed.
    static READ_ICONS: RefCell<HashMap<String, Option<Retained<NSImage>>>> =
        RefCell::new(HashMap::new());
    /// [`host_needs_light_plate`]'s answers this run, by host: working
    /// one out draws the icon, and wong's pages ask for every bookmark
    /// each time they read their data. Emptied with `READ_ICONS`.
    static LIGHT_PLATES: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
    /// Whether an icon was written since the folder was last pruned. A
    /// tab that opened and closed between two saves of the session leaves
    /// the session unchanged but its icon behind; this asks for the prune
    /// that removes it.
    static WROTE_SINCE_PRUNE: Cell<bool> = const { Cell::new(false) };
}

/// Where the icons are kept for the current user: next to the library.
pub fn default_folder() -> PathBuf {
    super::library::default_path().with_file_name("site-icons")
}

/// The name of the file that holds `host`'s icon: made from the SHA-256
/// of the normalised host, so it is hexadecimal digits and `.png`
/// whatever the host contains. `None` when `host` is not a host.
pub fn file_name(host: &str) -> Option<String> {
    let host = rules::normalized_host(host)?;
    let digest = super::sha256::digest(host.as_bytes())?;
    Some(rules::file_name(&digest))
}

/// The hosts whose icons may be on disk right now: the sites of every
/// bookmark and of every tab in `session` (the open standard windows, as
/// they are saved).
pub fn cacheable_hosts(session: &Session) -> BTreeSet<String> {
    let bookmarks =
        super::library::with_library(|library| library.bookmark_addresses()).unwrap_or_default();
    rules::cacheable_hosts(bookmarks.iter().map(String::as_str), session.addresses())
}

/// The cached icon of `host`, if there is one. Reads the file the first
/// time and remembers the answer.
pub fn icon(host: &str) -> Option<Retained<NSImage>> {
    let host = rules::normalized_host(host)?;
    if let Some(known) = READ_ICONS.with_borrow(|icons| icons.get(&host).cloned()) {
        return known;
    }
    let image = read_icon(&default_folder(), &host)
        .and_then(|png| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&png)));
    READ_ICONS.with_borrow_mut(|icons| icons.insert(host, image.clone()));
    image
}

/// Whether `host`'s cached icon needs a light plate under it on a dark
/// surface (`model::icon_contrast`), for wong's own pages, which draw the
/// plate themselves. `false` when no icon is kept for `host`.
pub fn host_needs_light_plate(host: &str) -> bool {
    let Some(key) = rules::normalized_host(host) else {
        return false;
    };
    if let Some(known) = LIGHT_PLATES.with_borrow(|plates| plates.get(&key).copied()) {
        return known;
    }
    let needs_plate = icon(host).is_some_and(|image| needs_light_plate(&image));
    LIGHT_PLATES.with_borrow_mut(|plates| plates.insert(key, needs_plate));
    needs_plate
}

/// Drops what was read from the folder this run, after files changed.
fn forget_read_icons() {
    READ_ICONS.with_borrow_mut(HashMap::clear);
    LIGHT_PLATES.with_borrow_mut(HashMap::clear);
}

/// Whether `image`, a site's icon, needs a light plate under it on a
/// dark surface: its visible part is dark and it has no ground of its
/// own. The icon is drawn small and the rule asked about those pixels
/// (`model::icon_contrast::needs_light_plate`).
pub fn needs_light_plate(image: &NSImage) -> bool {
    let Some(bitmap) = drawn_into_bitmap(image, CONTRAST_SAMPLE_PIXELS) else {
        return false;
    };
    let side = CONTRAST_SAMPLE_PIXELS as usize;
    let row_bytes = usize::try_from(bitmap.bytesPerRow()).unwrap_or(0);
    let data = bitmap.bitmapData();
    if data.is_null() || row_bytes < side * 4 {
        return false;
    }
    // SAFETY: the bitmap owns `bytesPerRow * pixelsHigh` bytes at
    // `bitmapData` and lives until the end of this function.
    let bytes = unsafe { std::slice::from_raw_parts(data, row_bytes * side) };
    // Rows may be padded: only each row's pixels are handed on.
    let pixels: Vec<u8> = bytes
        .chunks_exact(row_bytes)
        .flat_map(|row| &row[..side * 4])
        .copied()
        .collect();
    crate::model::icon_contrast::needs_light_plate(&pixels)
}

/// The cached icon of `host` as PNG data, for wong's own pages.
pub fn png(host: &str) -> Option<Vec<u8>> {
    read_icon(&default_folder(), host)
}

/// Whether `host` has a cached icon.
pub fn has_icon(host: &str) -> bool {
    file_name(host).is_some_and(|name| default_folder().join(name).is_file())
}

/// Keeps `image` as `host`'s icon if `host` is one of the `cacheable`
/// hosts; does nothing otherwise. The caller must not call this for a
/// private window.
pub fn keep(host: &str, image: &NSImage, cacheable: &BTreeSet<String>) {
    if !rules::may_cache(host, cacheable) {
        return;
    }
    let Some(png) = encoded_as_png(image) else {
        return;
    };
    match write_icon(&default_folder(), host, &png) {
        Ok(()) => {
            WROTE_SINCE_PRUNE.set(true);
            // The next lookup reads the new file.
            if let Some(host) = rules::normalized_host(host) {
                READ_ICONS.with_borrow_mut(|icons| icons.remove(&host));
                LIGHT_PLATES.with_borrow_mut(|plates| plates.remove(&host));
            }
        }
        Err(error) => eprintln!("wong: could not keep a site icon: {error}"),
    }
}

/// Whether an icon was written since the last [`prune_to`], so that
/// pruning is due even though nothing else changed.
pub fn wrote_since_prune() -> bool {
    WROTE_SINCE_PRUNE.get()
}

/// Removes every icon whose site is not among the `cacheable` hosts.
pub fn prune_to(cacheable: &BTreeSet<String>) {
    WROTE_SINCE_PRUNE.set(false);
    match prune(&default_folder(), cacheable) {
        Ok(outcome) => {
            report_failed_removals(&outcome);
            // File names are hashes, so the removed files cannot be told
            // apart by host: everything read this run is read again.
            if outcome.removed > 0 {
                forget_read_icons();
            }
        }
        Err(error) => eprintln!("wong: could not tidy the site icons: {error}"),
    }
}

/// Writes each file [`prune`] could not remove to standard error; the
/// next prune tries it again.
fn report_failed_removals(outcome: &PruneOutcome) {
    for (name, error) in &outcome.failed {
        eprintln!("wong: could not remove the site icon file {name}: {error}");
    }
}

/// Removes the icons of `hosts` (a site's data was removed).
pub fn forget_hosts<'a>(hosts: impl IntoIterator<Item = &'a str>) {
    let folder = default_folder();
    for name in hosts.into_iter().filter_map(file_name) {
        // A host without a file is the usual case.
        let _ = std::fs::remove_file(folder.join(name));
    }
    forget_read_icons();
    super::change_notices::post(super::change_notices::Change::SiteIconsRemoved);
}

/// Removes every cached icon (all website data was cleared).
pub fn forget_all() {
    match prune(&default_folder(), &BTreeSet::new()) {
        Ok(outcome) => report_failed_removals(&outcome),
        Err(error) => eprintln!("wong: could not remove the site icons: {error}"),
    }
    forget_read_icons();
    super::change_notices::post(super::change_notices::Change::SiteIconsRemoved);
}

/// Writes `png` as `host`'s icon in `folder`. Refuses anything that is
/// not a PNG within the size limit.
pub fn write_icon(folder: &Path, host: &str, png: &[u8]) -> std::io::Result<()> {
    let name = file_name(host)
        .filter(|_| rules::is_storable(png))
        .ok_or_else(|| std::io::Error::other("not an icon the cache stores"))?;
    std::fs::create_dir_all(folder)?;
    // Write next to the file, then rename: a crash never leaves half an
    // icon. The partial file's name is not an icon's, so pruning removes
    // one that was left behind.
    let temporary = folder.join(format!("{name}.partial"));
    std::fs::write(&temporary, png)?;
    std::fs::rename(&temporary, folder.join(name))
}

/// Reads `host`'s icon from `folder`: `None` when there is none, or when
/// the file is not a PNG within the size limit (it is then left for
/// pruning and never handed on).
pub fn read_icon(folder: &Path, host: &str) -> Option<Vec<u8>> {
    let path = folder.join(file_name(host)?);
    let size = std::fs::metadata(&path).ok()?.len();
    if size > rules::MAXIMUM_FILE_BYTES as u64 {
        return None;
    }
    std::fs::read(path)
        .ok()
        .filter(|bytes| rules::is_storable(bytes))
}

/// What one [`prune`] did.
#[derive(Debug, Default)]
pub struct PruneOutcome {
    /// How many files were removed.
    pub removed: usize,
    /// The files that should have gone but could not be removed, with
    /// why. They stay for the next prune.
    pub failed: Vec<(String, std::io::Error)>,
}

/// Removes from `folder` every file that is not the icon of one of the
/// `cacheable` hosts. A file that cannot be removed does not stop the
/// others: it is listed in [`PruneOutcome::failed`] and the rest still
/// go, so the caller always learns how many were removed and can drop
/// what it read from them. A missing folder has nothing to remove; only
/// a folder that cannot be listed is an error.
pub fn prune(folder: &Path, cacheable: &BTreeSet<String>) -> std::io::Result<PruneOutcome> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(PruneOutcome::default());
        }
        Err(error) => return Err(error),
    };
    let present: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    let wanted: BTreeSet<String> = cacheable
        .iter()
        .filter_map(|host| file_name(host))
        .collect();
    let mut outcome = PruneOutcome::default();
    for name in rules::stale_files(&present, &wanted) {
        match std::fs::remove_file(folder.join(&name)) {
            Ok(()) => outcome.removed += 1,
            Err(error) => outcome.failed.push((name, error)),
        }
    }
    Ok(outcome)
}

/// A copy of a site's icon that is safe to keep and to draw: at most
/// `MAXIMUM_ICON_PIXELS` a side, holding pixels only. `None` when the
/// file declares a size no icon has
/// (`site_icons::MAXIMUM_DECODED_ICON_PIXELS`); such a file is never
/// decoded. The window keeps this copy, not the site's file, so drawing
/// a row never decodes more than a small bitmap.
pub fn small_copy(image: &NSImage) -> Option<Retained<NSImage>> {
    let representations = image.representations();
    let decodable = !representations.is_empty()
        && representations.iter().all(|representation| {
            super::site_icons::is_decodable_size(
                representation.pixelsWide(),
                representation.pixelsHigh(),
            )
        });
    if !decodable {
        return None;
    }
    let png = encoded_as_png(image)?;
    NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&png))
}

/// `image` drawn into a new square bitmap of at most
/// `MAXIMUM_ICON_PIXELS` a side and encoded as PNG. Only pixels are
/// carried over from the site's file.
fn encoded_as_png(image: &NSImage) -> Option<Vec<u8>> {
    let largest_side = image
        .representations()
        .iter()
        .map(|representation| representation.pixelsWide().max(representation.pixelsHigh()))
        .max()
        .unwrap_or(0);
    let side = rules::stored_side(usize::try_from(largest_side).unwrap_or(0)) as isize;
    let bitmap = drawn_into_bitmap(image, side)?;
    let data = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }?;
    Some(data.to_vec()).filter(|png| rules::is_storable(png))
}

/// `image` drawn into a new square bitmap of `side` pixels: 8-bit red,
/// green, blue and alpha, the colours premultiplied by alpha.
fn drawn_into_bitmap(image: &NSImage, side: isize) -> Option<Retained<NSBitmapImageRep>> {
    // SAFETY: a null planes pointer asks AppKit to allocate the bitmap's
    // memory itself; the other arguments describe plain 8-bit RGBA.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            side,
            side,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    image.drawInRect_fromRect_operation_fraction(
        fitted(image.size(), side as f64),
        NSRect::ZERO,
        NSCompositingOperation::Copy,
        1.0,
    );
    NSGraphicsContext::restoreGraphicsState_class();
    Some(bitmap)
}

/// The rectangle a picture of `size` takes in a square of `side`: as
/// large as fits with its proportions kept, centred.
fn fitted(size: NSSize, side: f64) -> NSRect {
    let longest = size.width.max(size.height);
    if longest <= 0.0 {
        return NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(side, side));
    }
    let width = side * size.width / longest;
    let height = side * size.height / longest;
    NSRect::new(
        NSPoint::new((side - width) / 2.0, (side - height) / 2.0),
        NSSize::new(width, height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\npicture";

    fn hosts(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|host| (*host).to_string()).collect()
    }

    /// A folder of its own for one test, removed when the test ends.
    struct TemporaryFolder(PathBuf);

    impl TemporaryFolder {
        fn new(test: &str) -> TemporaryFolder {
            let path =
                std::env::temp_dir().join(format!("wong-site-icons-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            TemporaryFolder(path)
        }
    }

    impl Drop for TemporaryFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The names must stay what the hand-written hash of step S5 made
    /// them, or existing caches would be orphaned and pruned.
    #[test]
    fn a_file_name_is_a_hash_and_never_a_path() {
        assert_eq!(
            file_name("example.org").unwrap(),
            "bfabc37432958b063360d3ad6461c9c4.png"
        );
        assert_eq!(file_name("Example.ORG."), file_name("example.org"));
        assert_ne!(file_name("example.org"), file_name("www.example.org"));
        for host in [
            "../../../etc/passwd",
            "../..",
            "a/b",
            "a\\b",
            "evil.example/../../x",
            ".hidden",
            "host\0name",
        ] {
            let name = file_name(host).unwrap();
            let (key, extension) = name.split_once('.').unwrap();
            assert_eq!(extension, rules::FILE_EXTENSION);
            assert_eq!(key.len(), rules::KEY_LENGTH);
            assert!(key.chars().all(|digit| digit.is_ascii_hexdigit()));
        }
        assert_eq!(file_name(".."), None);
        assert_eq!(file_name(""), None);
    }

    #[test]
    fn an_icon_is_written_and_read_back_by_host() {
        let folder = TemporaryFolder::new("round-trip");
        write_icon(&folder.0, "Example.org", PNG).unwrap();
        assert_eq!(read_icon(&folder.0, "example.org").as_deref(), Some(PNG));
        assert_eq!(read_icon(&folder.0, "other.example"), None);
        // The folder holds exactly the hashed name, nothing else.
        let names: Vec<String> = std::fs::read_dir(&folder.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, [file_name("example.org").unwrap()]);
    }

    #[test]
    fn a_host_cannot_name_a_file_outside_the_folder() {
        let folder = TemporaryFolder::new("escape");
        write_icon(&folder.0, "../../outside", PNG).unwrap();
        let outside = folder.0.parent().unwrap().join("outside");
        assert!(!outside.exists());
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 1);
    }

    #[test]
    fn only_png_data_is_written_or_handed_out() {
        let folder = TemporaryFolder::new("validation");
        assert!(write_icon(&folder.0, "example.org", b"<svg/>").is_err());
        assert!(write_icon(&folder.0, "", PNG).is_err());
        assert!(!folder.0.exists());
        // A file that was put there by other means is not handed out.
        std::fs::create_dir_all(&folder.0).unwrap();
        let name = file_name("example.org").unwrap();
        std::fs::write(folder.0.join(name), b"GIF89a not a png").unwrap();
        assert_eq!(read_icon(&folder.0, "example.org"), None);
    }

    #[test]
    fn pruning_keeps_cacheable_hosts_and_removes_the_rest() {
        let folder = TemporaryFolder::new("prune");
        write_icon(&folder.0, "bookmarked.example", PNG).unwrap();
        write_icon(&folder.0, "closed-tab.example", PNG).unwrap();
        std::fs::write(folder.0.join("stray.partial"), b"x").unwrap();

        let outcome = prune(&folder.0, &hosts(&["bookmarked.example"])).unwrap();
        assert_eq!(outcome.removed, 2);
        assert!(outcome.failed.is_empty());
        assert!(read_icon(&folder.0, "bookmarked.example").is_some());
        assert_eq!(read_icon(&folder.0, "closed-tab.example"), None);

        // Clearing website data: nothing is cacheable, everything goes.
        assert_eq!(prune(&folder.0, &BTreeSet::new()).unwrap().removed, 1);
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 0);
    }

    #[test]
    fn pruning_a_folder_that_does_not_exist_removes_nothing() {
        let folder = TemporaryFolder::new("missing");
        let outcome = prune(&folder.0, &BTreeSet::new()).unwrap();
        assert_eq!(outcome.removed, 0);
        assert!(outcome.failed.is_empty());
    }

    /// A file that cannot be removed (here a folder, which `remove_file`
    /// refuses) is reported, and every other stale file still goes.
    #[test]
    fn pruning_goes_on_past_a_file_it_cannot_remove() {
        let folder = TemporaryFolder::new("stubborn");
        write_icon(&folder.0, "first.example", PNG).unwrap();
        write_icon(&folder.0, "second.example", PNG).unwrap();
        std::fs::create_dir_all(folder.0.join("stubborn")).unwrap();

        let outcome = prune(&folder.0, &BTreeSet::new()).unwrap();
        assert_eq!(outcome.removed, 2);
        let failed: Vec<&str> = outcome
            .failed
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(failed, ["stubborn"]);
        assert_eq!(read_icon(&folder.0, "first.example"), None);
        assert_eq!(read_icon(&folder.0, "second.example"), None);
    }

    #[test]
    fn a_picture_keeps_its_proportions_in_the_square() {
        let wide = fitted(NSSize::new(200.0, 100.0), 64.0);
        assert_eq!((wide.size.width, wide.size.height), (64.0, 32.0));
        assert_eq!((wide.origin.x, wide.origin.y), (0.0, 16.0));
        let empty = fitted(NSSize::new(0.0, 0.0), 64.0);
        assert_eq!((empty.size.width, empty.size.height), (64.0, 64.0));
    }
}
