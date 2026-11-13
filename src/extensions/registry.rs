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
    pub enabled: bool,
}

impl ExtensionEntry {
    /// Where the extension's files are.
    pub fn resource_path(&self, extensions_folder: &Path) -> PathBuf {
        extensions_folder.join(&self.id).join(&self.file_name)
    }
}

/// All installed extensions, in install order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registry {
    pub entries: Vec<ExtensionEntry>,
}

impl Registry {
    pub fn get(&self, id: &str) -> Option<&ExtensionEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn add(&mut self, entry: ExtensionEntry) {
        self.entries.retain(|existing| existing.id != entry.id);
        self.entries.push(entry);
    }

    pub fn remove(&mut self, id: &str) -> Option<ExtensionEntry> {
        let index = self.entries.iter().position(|entry| entry.id == id)?;
        Some(self.entries.remove(index))
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.enabled = enabled;
        }
    }
}

/// `~/Library/Application Support/wong/Extensions`.
pub fn extensions_folder() -> PathBuf {
    crate::library::default_path().with_file_name("Extensions")
}

/// `~/Library/Application Support/wong/extensions.json`.
pub fn registry_path() -> PathBuf {
    crate::library::default_path().with_file_name("extensions.json")
}

/// Reads the registry; a missing or damaged file gives an empty one.
pub fn load(path: &Path) -> Registry {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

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
    copy_recursively(source, &destination_folder.join(&name))?;
    Ok(name)
}

fn copy_recursively(source: &Path, destination: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(source)?;
    if metadata.file_type().is_symlink() {
        // Links could point anywhere on disk; extensions do not need them.
        return Ok(());
    }
    if metadata.is_dir() {
        std::fs::create_dir_all(destination)?;
        for child in std::fs::read_dir(source)? {
            let child = child?;
            copy_recursively(&child.path(), &destination.join(child.file_name()))?;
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
        }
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
