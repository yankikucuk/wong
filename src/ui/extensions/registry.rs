//! The list of installed web extensions (project decision 32, 8h).
//!
//! Each extension is copied into its own folder under
//! `~/Library/Application Support/wong/Extensions/<id>/` when installed, so
//! wong never depends on the file the user picked staying where it was. The
//! list itself is `extensions.json` next to the library. Pure Rust and
//! tested; `extensions` loads the entries into WebKit.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One installed extension.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionEntry {
    /// Folder name under `Extensions/`, also the WebKit context identifier,
    /// so the extension's own storage survives restarts.
    pub id: String,
    /// The copied folder or `.zip` inside the entry's folder.
    pub file_name: String,
    /// Whether it is loaded at launch (Settings > Extensions' switch).
    pub enabled: bool,
    /// The host of the extension pages' origin (`webkit-extension://<host>/`)
    /// when it was last turned off, so removing a turned-off extension
    /// finds its pages' website data (`data_removal`). Before 2026-11-18
    /// WebKit picked a new host at every load; since then the host is the
    /// id (`base_url_for`), so this matters for entries from before that.
    /// Kept after the extension is turned on again; absent when it was
    /// never turned off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_origin_host: Option<String>,
    /// Settings > Extensions switch for the service-worker-as-page
    /// workaround (ADR 0047): on, a Manifest V3 extension whose background
    /// is only a service worker loads from a copy that runs it as a page.
    /// On by default, also for entries saved before the switch existed,
    /// because the workaround only applies where WebKit would deadlock.
    #[serde(default = "background_as_page_by_default")]
    pub background_as_page: bool,
}

/// The workaround's switch for entries saved without it: on.
fn background_as_page_by_default() -> bool {
    true
}

impl ExtensionEntry {
    /// Where the extension's files are.
    pub fn resource_path(&self, extensions_folder: &Path) -> PathBuf {
        extensions_folder.join(&self.id).join(&self.file_name)
    }

    /// Whether both names stay inside the entry's own folder.
    ///
    /// `extensions.json` is a plain file anyone can edit or damage, and
    /// removing an extension deletes `Extensions/<id>` recursively, so an
    /// id such as `..` must never reach the file system.
    pub fn is_safe(&self) -> bool {
        is_safe_id(&self.id) && is_single_path_component(&self.file_name)
    }
}

/// Ids are what [`new_id`] makes: ASCII letters, digits and dashes.
pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// A plain file or folder name: no separators, not `.` or `..`.
fn is_single_path_component(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains('/') && !name.contains('\0')
}

/// All installed extensions, in install order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registry {
    /// The entries, oldest install first.
    pub entries: Vec<ExtensionEntry>,
}

impl Registry {
    /// The entry with `id`.
    pub fn get(&self, id: &str) -> Option<&ExtensionEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Adds `entry` at the end, replacing an entry with the same id.
    pub fn add(&mut self, entry: ExtensionEntry) {
        self.entries.retain(|existing| existing.id != entry.id);
        self.entries.push(entry);
    }

    /// Takes the entry with `id` out of the list and returns it.
    pub fn remove(&mut self, id: &str) -> Option<ExtensionEntry> {
        let index = self.entries.iter().position(|entry| entry.id == id)?;
        Some(self.entries.remove(index))
    }

    /// Remembers the pages' origin host of a turned-off extension.
    pub fn set_last_origin_host(&mut self, id: &str, host: Option<String>) {
        if let Some(entry) = self.entry_mut(id) {
            entry.last_origin_host = host;
        }
    }

    /// Turns the service-worker-as-page workaround on or off for `id`.
    pub fn set_background_as_page(&mut self, id: &str, on: bool) {
        if let Some(entry) = self.entry_mut(id) {
            entry.background_as_page = on;
        }
    }

    /// Turns the extension `id` on or off for the next loads.
    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        if let Some(entry) = self.entry_mut(id) {
            entry.enabled = enabled;
        }
    }

    /// The entry with `id`, to change in place.
    fn entry_mut(&mut self, id: &str) -> Option<&mut ExtensionEntry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }
}

/// `~/Library/Application Support/wong/Extensions`.
pub fn extensions_folder() -> PathBuf {
    crate::services::library::default_path().with_file_name("Extensions")
}

/// `~/Library/Application Support/wong/extensions.json`.
pub fn registry_path() -> PathBuf {
    crate::services::library::default_path().with_file_name("extensions.json")
}

/// Reads the registry; a missing or damaged file gives an empty one, and
/// entries whose names would leave their folder are dropped.
pub fn load(path: &Path) -> Registry {
    let mut registry: Registry = std::fs::read_to_string(path)
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    registry.entries.retain(ExtensionEntry::is_safe);
    registry
}

/// Writes the registry to `path` through a `.partial` file renamed into
/// place, so a crash mid-write never leaves a half-written list.
pub fn save(path: &Path, registry: &Registry) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let json = serde_json::to_string_pretty(registry).map_err(std::io::Error::other)?;
    let temporary = path.with_extension("json.partial");
    std::fs::write(&temporary, json)?;
    std::fs::rename(&temporary, path)
}

/// A new, unused extension id.
pub fn new_id() -> String {
    let nanoseconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!("extension-{nanoseconds:x}")
}

/// Copies a picked extension (folder or file) into `destination_folder`,
/// keeping its name. Returns the copied file or folder name.
pub fn copy_into(source: &Path, destination_folder: &Path) -> std::io::Result<String> {
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| std::io::Error::other("the extension has no name"))?;
    std::fs::create_dir_all(destination_folder)?;
    copy_tree(source, &destination_folder.join(&name))?;
    Ok(name)
}

/// Copies `source` (a folder, which it creates at `destination`, or a
/// file) the way installing does: files and folders only, links left
/// out. The service-worker-as-page copy of a folder extension is made
/// with it.
pub fn copy_tree(source: &Path, destination: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(source)?;
    if metadata.file_type().is_symlink() {
        // Links could point anywhere on disk; extensions do not need them.
        return Ok(());
    }
    if metadata.is_dir() {
        std::fs::create_dir_all(destination)?;
        for child in std::fs::read_dir(source)? {
            let child = child?;
            copy_tree(&child.path(), &destination.join(child.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(source, destination).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, enabled: bool) -> ExtensionEntry {
        ExtensionEntry {
            id: id.into(),
            file_name: "ublock.zip".into(),
            enabled,
            last_origin_host: None,
            background_as_page: true,
        }
    }

    #[test]
    fn the_background_switch_is_on_for_older_lists_and_can_be_turned_off() {
        let json = r#"{"entries":[{"id":"extension-1","file_name":"a","enabled":true}]}"#;
        let mut registry: Registry = serde_json::from_str(json).unwrap();
        assert!(registry.entries[0].background_as_page);
        registry.set_background_as_page("extension-1", false);
        assert!(!registry.entries[0].background_as_page);
        let saved = serde_json::to_string(&registry).unwrap();
        assert!(saved.contains("\"background_as_page\":false"));
        let reloaded: Registry = serde_json::from_str(&saved).unwrap();
        assert!(!reloaded.entries[0].background_as_page);
    }

    #[test]
    fn an_older_list_without_origin_hosts_still_loads() {
        let json = r#"{"entries":[{"id":"extension-1","file_name":"a","enabled":false}]}"#;
        let mut registry: Registry = serde_json::from_str(json).unwrap();
        assert_eq!(registry.entries[0].last_origin_host, None);
        registry.set_last_origin_host("extension-1", Some("abc".into()));
        assert_eq!(registry.entries[0].last_origin_host.as_deref(), Some("abc"));
        let saved = serde_json::to_string(&registry).unwrap();
        assert!(saved.contains("\"last_origin_host\":\"abc\""));
        registry.set_last_origin_host("extension-1", None);
        assert!(
            !serde_json::to_string(&registry)
                .unwrap()
                .contains("last_origin_host")
        );
    }

    #[test]
    fn entries_can_be_added_toggled_and_removed() {
        let mut registry = Registry::default();
        registry.add(entry("a", true));
        registry.add(entry("b", true));
        registry.set_enabled("a", false);
        assert!(!registry.get("a").unwrap().enabled);
        assert_eq!(
            registry.remove("b").map(|entry| entry.id),
            Some("b".to_string())
        );
        assert_eq!(registry.entries.len(), 1);
    }

    #[test]
    fn registry_round_trips_through_disk() {
        let folder =
            std::env::temp_dir().join(format!("wong-extensions-test-{}", std::process::id()));
        let path = folder.join("extensions.json");
        let mut registry = Registry::default();
        registry.add(entry("a", true));
        save(&path, &registry).unwrap();
        assert_eq!(load(&path), registry);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn entries_that_leave_their_folder_are_dropped_on_load() {
        let folder =
            std::env::temp_dir().join(format!("wong-extensions-unsafe-{}", std::process::id()));
        let path = folder.join("extensions.json");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            &path,
            r#"{"entries":[
                {"id":"..","file_name":"a","enabled":true},
                {"id":"extension-1","file_name":"../../x","enabled":true},
                {"id":"","file_name":"a","enabled":true},
                {"id":"extension-2","file_name":"ublock.zip","enabled":true}
            ]}"#,
        )
        .unwrap();
        let ids: Vec<String> = load(&path)
            .entries
            .into_iter()
            .map(|entry| entry.id)
            .collect();
        assert_eq!(ids, vec!["extension-2".to_string()]);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn new_ids_are_safe() {
        assert!(is_safe_id(&new_id()));
        assert!(!is_safe_id("../x"));
        assert!(!is_safe_id("a/b"));
    }

    #[test]
    fn copying_keeps_folders_and_skips_links() {
        let root =
            std::env::temp_dir().join(format!("wong-extensions-copy-{}", std::process::id()));
        let source = root.join("source/my-extension");
        std::fs::create_dir_all(source.join("icons")).unwrap();
        std::fs::write(source.join("manifest.json"), "{}").unwrap();
        std::fs::write(source.join("icons/a.png"), "x").unwrap();
        std::os::unix::fs::symlink("/etc/hosts", source.join("link")).unwrap();

        let name = copy_into(&source, &root.join("installed")).unwrap();
        assert_eq!(name, "my-extension");
        let copied = root.join("installed/my-extension");
        assert!(copied.join("manifest.json").exists());
        assert!(copied.join("icons/a.png").exists());
        assert!(!copied.join("link").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
