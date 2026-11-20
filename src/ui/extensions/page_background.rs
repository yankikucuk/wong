//! The service-worker-as-page copy of an extension (project decision 78,
//! ADR 0047): the file work around `model::service_worker_as_page`.
//!
//! WebKit runs a Manifest V3 extension's service worker on the
//! WebContent main thread, where `new WebSocket()` deadlocks (ADR 0044).
//! For an extension whose background is only a service worker, wong
//! keeps a private copy next to the installed original,
//! `Extensions/<id>/page-background/`, whose `manifest.json` also lists
//! the worker under `background.scripts` with
//! `preferred_environment: ["document"]`, so WebKit runs the same code in
//! a background page. Nothing else in the copy differs from the original.
//!
//! The copy is made once and reused while the original's files keep
//! their names, sizes and modification times
//! (`model::service_worker_as_page::cache_key_text`); the outcome, also a
//! refusal, is remembered in `Extensions/<id>/page-background.json`, so a
//! launch only reads file metadata. The extension's context keeps its
//! identifier and base URL (`super::base_url_for`) whichever folder it is
//! loaded from, so its storage and sign-in stay.
//!
//! Everything here runs on the main thread before an extension loads; the
//! first preparation of a large `.zip` takes a moment (unpacking), later
//! launches do not.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::registry::{self, ExtensionEntry};
use crate::model::service_worker_as_page::{
    self as rules, BackgroundShape, FileStamp, ServiceWorkerFeature,
};
use crate::model::zip_listing;

/// The prepared copy's folder name inside `Extensions/<id>/`.
const COPY_FOLDER: &str = "page-background";
/// The remembered outcome, next to the copy.
const OUTCOME_FILE: &str = "page-background.json";
/// Where a copy is built before it replaces the previous one, so a
/// half-made copy is never loaded.
const PARTIAL_FOLDER: &str = "page-background.partial";
/// The system unpacker: it keeps every byte and the folder layout, and
/// ships with macOS, so wong needs no zip code of its own.
const DITTO: &str = "/usr/bin/ditto";
/// A worker or module bigger than this is not read for the scan; the
/// extension then keeps its service worker. Bitwarden's bundle is 3.4 MB.
const LARGEST_SCANNED_FILE: u64 = 32 * 1024 * 1024;
/// At most this many module files are followed from the worker.
const MOST_SCANNED_FILES: usize = 512;
/// `manifest.json` is never larger than this in practice.
const LARGEST_MANIFEST: u64 = 4 * 1024 * 1024;

/// What happened to an extension's background, as remembered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// Not a service-worker-only MV3 extension: loaded as it is.
    NotApplicable,
    /// The copy exists; loaded from it when the entry's switch is on.
    Prepared,
    /// The worker uses something only a service worker has (`features`
    /// are [`ServiceWorkerFeature::key`]s): loaded as it is.
    Refused { features: Vec<String> },
    /// The copy could not be made (an unsafe or unreadable archive, an
    /// invalid manifest): loaded as it is.
    Failed { reason: String },
}

/// The outcome file's content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Remembered {
    /// SHA-256 (hexadecimal) of the original's cache key text.
    key: String,
    #[serde(flatten)]
    outcome: Outcome,
}

/// How Settings describes an extension's background.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Nothing to say: not an extension this concerns, or not known yet.
    NotApplicable,
    /// The background runs as a page; `on` is the entry's switch (off:
    /// the copy exists, but the original is loaded).
    Prepared { on: bool },
    /// Kept a service worker because the worker uses `features`.
    Refused { features: Vec<ServiceWorkerFeature> },
}

/// The folder or `.zip` WebKit should load for `entry`: the prepared copy
/// when the workaround applies and its switch is on, otherwise the
/// installed original. Prepares (or reuses) the copy first.
pub fn resource_to_load(entry: &ExtensionEntry, extensions_folder: &Path) -> PathBuf {
    let original = entry.resource_path(extensions_folder);
    let entry_folder = extensions_folder.join(&entry.id);
    let outcome = prepare(entry, &entry_folder);
    match outcome {
        Outcome::Prepared if entry.background_as_page => {
            eprintln!(
                "wong: extension {} runs its background service worker as a page (ADR 0047)",
                entry.id
            );
            entry_folder.join(COPY_FOLDER)
        }
        Outcome::Prepared | Outcome::NotApplicable => original,
        Outcome::Refused { features } => {
            eprintln!(
                "wong: extension {} keeps its service worker; it uses {}",
                entry.id,
                features
                    .iter()
                    .map(|key| ServiceWorkerFeature::from_key(key)
                        .map_or(key.as_str(), |feature| feature.label()))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            original
        }
        Outcome::Failed { reason } => {
            eprintln!(
                "wong: extension {} keeps its service worker; no page copy: {reason}",
                entry.id
            );
            original
        }
    }
}

/// What Settings shows for `entry`, read from the remembered outcome only
/// (no preparation, no file walk).
pub fn status(entry: &ExtensionEntry, extensions_folder: &Path) -> Status {
    let Some(remembered) = read_remembered(&extensions_folder.join(&entry.id)) else {
        return Status::NotApplicable;
    };
    match remembered.outcome {
        Outcome::Prepared => Status::Prepared {
            on: entry.background_as_page,
        },
        Outcome::Refused { features } => Status::Refused {
            features: features
                .iter()
                .filter_map(|key| ServiceWorkerFeature::from_key(key))
                .collect(),
        },
        Outcome::NotApplicable | Outcome::Failed { .. } => Status::NotApplicable,
    }
}

/// Deletes the prepared copy and the remembered outcome of the extension
/// whose folder is `entry_folder` (removing the extension, `data_removal`).
pub fn remove_copy(entry_folder: &Path) {
    for name in [COPY_FOLDER, PARTIAL_FOLDER] {
        let _ = std::fs::remove_dir_all(entry_folder.join(name));
    }
    let _ = std::fs::remove_file(entry_folder.join(OUTCOME_FILE));
}

/// The remembered outcome when it still matches the original, otherwise
/// a new one (and a new copy when the workaround applies).
fn prepare(entry: &ExtensionEntry, entry_folder: &Path) -> Outcome {
    // A user's own folder may carry one of wong's names; then the copy
    // would overwrite the original, so the workaround stays out.
    if [COPY_FOLDER, OUTCOME_FILE, PARTIAL_FOLDER].contains(&entry.file_name.as_str())
        || !entry.is_safe()
    {
        return Outcome::NotApplicable;
    }
    let original = entry_folder.join(&entry.file_name);
    let Some(key) = cache_key(&original, &entry.file_name) else {
        return Outcome::Failed {
            reason: "the installed extension could not be read".into(),
        };
    };
    if let Some(remembered) = read_remembered(entry_folder)
        && remembered.key == key
        && (remembered.outcome != Outcome::Prepared
            || entry_folder
                .join(COPY_FOLDER)
                .join("manifest.json")
                .is_file())
    {
        return remembered.outcome;
    }
    remove_copy(entry_folder);
    let outcome = build_copy(&original, entry_folder).unwrap_or_else(|reason| {
        let _ = std::fs::remove_dir_all(entry_folder.join(PARTIAL_FOLDER));
        Outcome::Failed { reason }
    });
    let remembered = Remembered {
        key,
        outcome: outcome.clone(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&remembered) {
        let _ = std::fs::write(entry_folder.join(OUTCOME_FILE), json);
    }
    outcome
}

/// Makes the copy, or says why the extension keeps its service worker.
fn build_copy(original: &Path, entry_folder: &Path) -> Result<Outcome, String> {
    let is_folder = original.is_dir();
    let manifest_text = if is_folder {
        read_limited(&original.join("manifest.json"), LARGEST_MANIFEST)?
    } else {
        manifest_from_zip(original)?
    };
    let manifest: serde_json::Value = match serde_json::from_str(
        manifest_text
            .strip_prefix('\u{feff}')
            .unwrap_or(&manifest_text),
    ) {
        Ok(manifest) => manifest,
        // WebKit refuses it too; nothing to work around.
        Err(_) => return Ok(Outcome::NotApplicable),
    };
    let BackgroundShape::ServiceWorkerOnly { worker, is_module } = rules::classify(&manifest)
    else {
        return Ok(Outcome::NotApplicable);
    };

    let partial = entry_folder.join(PARTIAL_FOLDER);
    let _ = std::fs::remove_dir_all(&partial);
    if is_folder {
        registry::copy_tree(original, &partial).map_err(|error| error.to_string())?;
    } else {
        unpack_zip(original, &partial)?;
    }
    if contains_symlink(&partial) {
        return Err("the unpacked extension contains a symbolic link".into());
    }

    // The copy's own manifest is the one WebKit will read; check that
    // one, not the earlier reading.
    let copied_manifest = read_limited(&partial.join("manifest.json"), LARGEST_MANIFEST)?;
    let features = scan_worker(&partial, &worker, is_module)?;
    if !features.is_empty() {
        let _ = std::fs::remove_dir_all(&partial);
        return Ok(Outcome::Refused {
            features: features
                .iter()
                .map(|feature| feature.key().to_string())
                .collect(),
        });
    }
    let rewritten = rules::rewrite_manifest(&copied_manifest).map_err(|error| error.to_string())?;
    std::fs::write(partial.join("manifest.json"), rewritten).map_err(|error| error.to_string())?;
    std::fs::rename(&partial, entry_folder.join(COPY_FOLDER)).map_err(|error| error.to_string())?;
    Ok(Outcome::Prepared)
}

/// The service-worker-only features the worker, and the modules it
/// imports, use (`rules::scan`).
fn scan_worker(
    root: &Path,
    worker: &str,
    is_module: bool,
) -> Result<Vec<ServiceWorkerFeature>, String> {
    let worker = rules::relative_resource_path(worker)
        .ok_or_else(|| "the service worker path leaves the extension".to_string())?;
    let mut pending = vec![worker];
    let mut seen: Vec<String> = Vec::new();
    let mut found: Vec<ServiceWorkerFeature> = Vec::new();
    while let Some(path) = pending.pop() {
        if seen.contains(&path) {
            continue;
        }
        if seen.len() >= MOST_SCANNED_FILES {
            return Err("the worker imports too many modules to check".into());
        }
        let source = read_limited(&root.join(&path), LARGEST_SCANNED_FILE)?;
        for feature in rules::scan(&source) {
            if !found.contains(&feature) {
                found.push(feature);
            }
        }
        // Only an ES module worker has static imports; a classic one
        // loads code with importScripts, which the scan already refuses.
        if is_module {
            pending.extend(
                rules::static_imports(&source)
                    .iter()
                    .filter_map(|specifier| rules::resolve_import(&path, specifier)),
            );
        }
        seen.push(path);
    }
    Ok(found)
}

/// Reads `manifest.json` out of the archive without unpacking it, so
/// extensions this does not concern (MV2, document backgrounds) are never
/// unpacked. `unzip -p` writes the entry to standard output only.
fn manifest_from_zip(zip: &Path) -> Result<String, String> {
    let output = Command::new("/usr/bin/unzip")
        .arg("-p")
        .arg(zip)
        .arg("manifest.json")
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() || output.stdout.len() as u64 > LARGEST_MANIFEST {
        return Err("the archive has no readable manifest.json at its top".into());
    }
    String::from_utf8(output.stdout).map_err(|_| "manifest.json is not UTF-8".to_string())
}

/// Unpacks `zip` into `destination` after checking every entry
/// (`zip_listing::is_safe_entry`): no names leaving the folder, no links.
fn unpack_zip(zip: &Path, destination: &Path) -> Result<(), String> {
    let bytes = std::fs::read(zip).map_err(|error| error.to_string())?;
    let entries = zip_listing::entries(&bytes)
        .map_err(|error| format!("the archive could not be listed ({error:?})"))?;
    if let Some(unsafe_entry) = entries
        .iter()
        .find(|entry| !zip_listing::is_safe_entry(entry))
    {
        return Err(format!(
            "the archive has an unsafe entry: {:?}",
            unsafe_entry.name
        ));
    }
    std::fs::create_dir_all(destination).map_err(|error| error.to_string())?;
    // Fixed arguments; the paths are wong's own folders. `--noqtn` leaves
    // a downloaded zip's quarantine flag off the unpacked files: they are
    // data WebKit reads, never opened by Launch Services, and the
    // installed original keeps its own flag.
    let status = Command::new(DITTO)
        .args(["-x", "-k", "--noqtn"])
        .arg(zip)
        .arg(destination)
        .status()
        .map_err(|error| error.to_string())?;
    if !status.success() {
        return Err(format!("ditto could not unpack the archive ({status})"));
    }
    Ok(())
}

/// Whether anything under `folder` is a symbolic link.
fn contains_symlink(folder: &Path) -> bool {
    let Ok(children) = std::fs::read_dir(folder) else {
        return false;
    };
    children.flatten().any(|child| match child.file_type() {
        Ok(kind) if kind.is_symlink() => true,
        Ok(kind) if kind.is_dir() => contains_symlink(&child.path()),
        _ => false,
    })
}

/// The text of `path`, refused when it is larger than `limit` bytes; the
/// error is the sentence the outcome remembers.
fn read_limited(path: &Path, limit: u64) -> Result<String, String> {
    let metadata = std::fs::metadata(path).map_err(|_| {
        format!(
            "{} is missing",
            path.file_name().unwrap_or_default().to_string_lossy()
        )
    })?;
    if metadata.len() > limit {
        return Err(format!(
            "{} is too large to check",
            path.file_name().unwrap_or_default().to_string_lossy()
        ));
    }
    std::fs::read_to_string(path).map_err(|error| error.to_string())
}

/// SHA-256 (hexadecimal) of the original's cache key text: its name and
/// every file's path, size and modification time.
fn cache_key(original: &Path, resource_name: &str) -> Option<String> {
    let mut files = Vec::new();
    collect_stamps(original, "", &mut files).ok()?;
    let text = rules::cache_key_text(resource_name, &files);
    let digest = crate::services::sha256::digest(text.as_bytes())?;
    Some(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Adds the stamp (path relative to the original, size, modification
/// time) of every file under `path` to `files`; links are skipped, as
/// copying skips them.
fn collect_stamps(path: &Path, relative: &str, files: &mut Vec<FileStamp>) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() {
        return Ok(());
    }
    if metadata.is_dir() {
        for child in std::fs::read_dir(path)? {
            let child = child?;
            let name = child.file_name().to_string_lossy().into_owned();
            let child_relative = if relative.is_empty() {
                name
            } else {
                format!("{relative}/{name}")
            };
            collect_stamps(&child.path(), &child_relative, files)?;
        }
        return Ok(());
    }
    let modified_nanoseconds = metadata
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    files.push(FileStamp {
        path: relative.to_string(),
        size: metadata.len(),
        modified_nanoseconds,
    });
    Ok(())
}

/// The outcome remembered in `entry_folder`, if its file is there and
/// readable.
fn read_remembered(entry_folder: &Path) -> Option<Remembered> {
    let json = std::fs::read_to_string(entry_folder.join(OUTCOME_FILE)).ok()?;
    serde_json::from_str(&json).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let path = std::env::temp_dir().join(format!(
                "wong-page-background-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Scratch(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn entry(file_name: &str, on: bool) -> ExtensionEntry {
        ExtensionEntry {
            id: "extension-1".into(),
            file_name: file_name.into(),
            enabled: true,
            last_origin_host: None,
            background_as_page: on,
        }
    }

    const MANIFEST: &str = "{\n  \"manifest_version\": 3,\n  \"name\": \"Demo\",\n  \"background\": { \"service_worker\": \"sw.js\" }\n}\n";

    fn install_folder(extensions: &Path, worker: &str) -> ExtensionEntry {
        let folder = extensions.join("extension-1/demo");
        std::fs::create_dir_all(folder.join("img")).unwrap();
        std::fs::write(folder.join("manifest.json"), MANIFEST).unwrap();
        std::fs::write(folder.join("sw.js"), worker).unwrap();
        std::fs::write(folder.join("img/icon.png"), [0u8, 1, 2, 255]).unwrap();
        entry("demo", true)
    }

    #[test]
    fn a_service_worker_folder_gets_a_page_copy_with_only_the_manifest_changed() {
        let scratch = Scratch::new("folder");
        let entry = install_folder(&scratch.0, "setTimeout(() => new WebSocket('wss://x'), 1)");
        let loaded = resource_to_load(&entry, &scratch.0);
        let copy = scratch.0.join("extension-1/page-background");
        assert_eq!(loaded, copy);
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(copy.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["background"]["scripts"][0], "sw.js");
        assert_eq!(manifest["background"]["service_worker"], "sw.js");
        assert_eq!(
            std::fs::read(copy.join("img/icon.png")).unwrap(),
            vec![0u8, 1, 2, 255]
        );
        assert_eq!(
            std::fs::read_to_string(copy.join("sw.js")).unwrap(),
            std::fs::read_to_string(scratch.0.join("extension-1/demo/sw.js")).unwrap()
        );
        // The original is untouched.
        assert_eq!(
            std::fs::read_to_string(scratch.0.join("extension-1/demo/manifest.json")).unwrap(),
            MANIFEST
        );
        assert_eq!(status(&entry, &scratch.0), Status::Prepared { on: true });
    }

    #[test]
    fn the_switch_off_loads_the_original_and_keeps_the_copy() {
        let scratch = Scratch::new("switch");
        let mut entry = install_folder(&scratch.0, "self.x = 1");
        entry.background_as_page = false;
        assert_eq!(
            resource_to_load(&entry, &scratch.0),
            scratch.0.join("extension-1/demo")
        );
        assert!(
            scratch
                .0
                .join("extension-1/page-background/manifest.json")
                .is_file()
        );
        assert_eq!(status(&entry, &scratch.0), Status::Prepared { on: false });
        entry.background_as_page = true;
        assert_eq!(
            resource_to_load(&entry, &scratch.0),
            scratch.0.join("extension-1/page-background")
        );
    }

    #[test]
    fn the_copy_is_reused_while_unchanged_and_rebuilt_when_replaced() {
        let scratch = Scratch::new("cache");
        let entry = install_folder(&scratch.0, "self.x = 1");
        let copy_manifest = scratch.0.join("extension-1/page-background/manifest.json");
        resource_to_load(&entry, &scratch.0);
        // Mark the copy: a reuse keeps the mark, a rebuild drops it.
        let marked = scratch.0.join("extension-1/page-background/mark");
        std::fs::write(&marked, "x").unwrap();
        resource_to_load(&entry, &scratch.0);
        assert!(marked.exists());
        assert!(copy_manifest.is_file());

        // Replacing the worker with one that needs a service worker
        // rebuilds, and this time refuses.
        std::fs::write(
            scratch.0.join("extension-1/demo/sw.js"),
            "self.addEventListener('install', e => self.skipWaiting())",
        )
        .unwrap();
        assert_eq!(
            resource_to_load(&entry, &scratch.0),
            scratch.0.join("extension-1/demo")
        );
        assert!(!marked.exists());
        assert!(!copy_manifest.exists());
        assert_eq!(
            status(&entry, &scratch.0),
            Status::Refused {
                features: vec![
                    ServiceWorkerFeature::SkipWaiting,
                    ServiceWorkerFeature::LifecycleListener
                ]
            }
        );
    }

    #[test]
    fn module_imports_are_scanned_too() {
        let scratch = Scratch::new("modules");
        let folder = scratch.0.join("extension-1/demo");
        std::fs::create_dir_all(folder.join("lib")).unwrap();
        std::fs::write(
            folder.join("manifest.json"),
            r#"{"manifest_version":3,"background":{"service_worker":"sw.js","type":"module"}}"#,
        )
        .unwrap();
        std::fs::write(folder.join("sw.js"), "import './lib/a.js';").unwrap();
        std::fs::write(folder.join("lib/a.js"), "export * from './b.js';").unwrap();
        std::fs::write(folder.join("lib/b.js"), "clients.claim()").unwrap();
        let entry = entry("demo", true);
        assert_eq!(resource_to_load(&entry, &scratch.0), folder);
        assert_eq!(
            status(&entry, &scratch.0),
            Status::Refused {
                features: vec![ServiceWorkerFeature::Clients]
            }
        );
    }

    #[test]
    fn other_backgrounds_are_left_alone() {
        let scratch = Scratch::new("other");
        let folder = scratch.0.join("extension-1/demo");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("manifest.json"),
            r#"{"manifest_version":2,"background":{"scripts":["bg.js"],"persistent":false}}"#,
        )
        .unwrap();
        let entry = entry("demo", true);
        assert_eq!(resource_to_load(&entry, &scratch.0), folder);
        assert!(!scratch.0.join("extension-1/page-background").exists());
        assert_eq!(status(&entry, &scratch.0), Status::NotApplicable);
    }

    #[test]
    fn a_zip_is_unpacked_and_removing_deletes_the_copy() {
        let scratch = Scratch::new("zip");
        let source = scratch.0.join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("manifest.json"), MANIFEST).unwrap();
        std::fs::write(source.join("sw.js"), "fetch('/x')").unwrap();
        std::fs::create_dir_all(scratch.0.join("extension-1")).unwrap();
        let zipped = Command::new("/usr/bin/zip")
            .current_dir(&source)
            .args(["-q", "-r", "../extension-1/demo.zip", "."])
            .status()
            .unwrap();
        assert!(zipped.success());
        let entry = entry("demo.zip", true);
        let copy = scratch.0.join("extension-1/page-background");
        assert_eq!(resource_to_load(&entry, &scratch.0), copy);
        assert_eq!(
            std::fs::read_to_string(copy.join("sw.js")).unwrap(),
            "fetch('/x')"
        );

        remove_copy(&scratch.0.join("extension-1"));
        assert!(!copy.exists());
        assert!(!scratch.0.join("extension-1/page-background.json").exists());
        assert!(scratch.0.join("extension-1/demo.zip").exists());
    }

    #[test]
    fn a_zip_with_a_link_is_refused_before_unpacking() {
        let scratch = Scratch::new("ziplink");
        let source = scratch.0.join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("manifest.json"), MANIFEST).unwrap();
        std::fs::write(source.join("sw.js"), "1").unwrap();
        std::os::unix::fs::symlink("/etc", source.join("out")).unwrap();
        std::fs::create_dir_all(scratch.0.join("extension-1")).unwrap();
        let zipped = Command::new("/usr/bin/zip")
            .current_dir(&source)
            .args(["-q", "-r", "-y", "../extension-1/demo.zip", "."])
            .status()
            .unwrap();
        assert!(zipped.success());
        let entry = entry("demo.zip", true);
        assert_eq!(
            resource_to_load(&entry, &scratch.0),
            scratch.0.join("extension-1/demo.zip")
        );
        assert!(!scratch.0.join("extension-1/page-background").exists());
        assert!(
            !scratch
                .0
                .join("extension-1/page-background.partial")
                .exists()
        );
    }

    #[test]
    fn a_folder_named_like_the_copy_is_left_alone() {
        let scratch = Scratch::new("names");
        let folder = scratch.0.join("extension-1/page-background");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("manifest.json"), MANIFEST).unwrap();
        std::fs::write(folder.join("sw.js"), "1").unwrap();
        let entry = entry("page-background", true);
        assert_eq!(resource_to_load(&entry, &scratch.0), folder);
        assert_eq!(
            std::fs::read_to_string(folder.join("manifest.json")).unwrap(),
            MANIFEST
        );
    }
}
