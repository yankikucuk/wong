//! Writing a password export to disk (project decision 80, 8A; ADR 0048,
//! "Phase 2: export").
//!
//! The file holds every password in plain text, so it is made as private
//! as a file can be made here:
//!
//! - created new with mode 0600 (`O_CREAT | O_EXCL`), so only its owner
//!   can read it, whatever the umask; a file the user chose to replace is
//!   removed first rather than overwritten, so it cannot keep wider
//!   permissions, and `O_EXCL` refuses to follow a symbolic link planted
//!   at the path between the removal and the creation;
//! - excluded from Time Machine and other backups
//!   (`NSURLIsExcludedFromBackupKey`), so no copy outlives its deletion
//!   there.
//!
//! The content never goes to a log; only "passwords exported" goes to the
//! crash journal, from the manager.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use objc2_foundation::{NSNumber, NSString, NSURL};

/// Owner read and write, nobody else anything.
const PRIVATE_MODE: u32 = 0o600;

/// Writes `bytes` to a new file at `path`, readable by its owner only,
/// and excludes it from backups. An existing regular file at `path` (the
/// user agreed to replace it in the save panel) is removed first; a
/// directory or anything else is left alone and refused.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(existing) if existing.file_type().is_file() || existing.file_type().is_symlink() => {
            std::fs::remove_file(path)?;
        }
        Ok(_) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "not a file",
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_MODE)
        .open(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if let Err(error) = written {
        // A half-written export is still a file of passwords: remove it.
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    exclude_from_backups(path);
    Ok(())
}

/// Marks `path` as not to be backed up. Best effort: a volume that does
/// not keep the flag still gets the private file.
fn exclude_from_backups(path: &Path) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let yes = NSNumber::new_bool(true);
    // SAFETY: the key is Foundation's constant; the value is an NSNumber
    // holding a boolean, as the key requires.
    let _ = unsafe {
        url.setResourceValue_forKey_error(
            Some(&yes),
            objc2_foundation::NSURLIsExcludedFromBackupKey,
        )
    };
}

/// Whether `path` is marked as excluded from backups.
#[cfg(test)]
fn is_excluded_from_backups(path: &Path) -> bool {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let mut value: Option<objc2::rc::Retained<objc2::runtime::AnyObject>> = None;
    // SAFETY: as above; the value is read into an optional object.
    let read = unsafe {
        url.getResourceValue_forKey_error(
            &mut value,
            objc2_foundation::NSURLIsExcludedFromBackupKey,
        )
    };
    read.is_ok()
        && value
            .and_then(|value| value.downcast::<NSNumber>().ok())
            .is_some_and(|number| number.as_bool())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A fresh folder for one test, removed at the end.
    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir()
                .join(format!("wong-export-test-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Folder(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn an_export_is_private_and_kept_out_of_backups() {
        let folder = Folder::new("new");
        let path = folder.0.join("export.csv");
        write_private(&path, b"fake,export\r\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"fake,export\r\n");
        assert_eq!(mode(&path), 0o600);
        assert!(is_excluded_from_backups(&path));
    }

    #[test]
    fn a_replaced_file_loses_its_wider_permissions() {
        let folder = Folder::new("replace");
        let path = folder.0.join("export.csv");
        std::fs::write(&path, b"old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(mode(&path), 0o600);
    }

    #[test]
    fn a_symbolic_link_is_replaced_not_followed() {
        let folder = Folder::new("link");
        let target = folder.0.join("elsewhere.txt");
        std::fs::write(&target, b"untouched").unwrap();
        let path = folder.0.join("export.csv");
        std::os::unix::fs::symlink(&target, &path).unwrap();
        write_private(&path, b"fake").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"untouched");
        assert!(
            !std::fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(mode(&path), 0o600);
    }

    #[test]
    fn a_folder_in_the_way_is_refused() {
        let folder = Folder::new("folder");
        let path = folder.0.join("export.csv");
        std::fs::create_dir(&path).unwrap();
        assert!(write_private(&path, b"fake").is_err());
        assert!(path.is_dir());
    }
}
