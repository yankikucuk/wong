//! The names and kinds of the entries in a `.zip` file, read from its
//! central directory, so an archive can be checked before anything is
//! unpacked (ADR 0047). Pure: it reads bytes it is given.
//!
//! Unpacking an extension's `.zip` (for the service-worker-as-page copy)
//! must never write outside the destination folder. The classic ways out
//! are entry names with `..` or a leading `/` ("zip slip") and symbolic
//! link entries that later entries are written through. Both are visible
//! in the central directory, so the archive is refused before the system
//! unpacker sees it. Only plain (non-ZIP64) archives are read; anything
//! else is reported as unsupported, and the caller keeps the original.

/// One entry of the archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipEntry {
    /// The name as stored (UTF-8 or the archive's legacy code page,
    /// decoded lossily: only its structure is checked).
    pub name: String,
    /// Whether the Unix mode in the external attributes is a symbolic
    /// link.
    pub is_symlink: bool,
}

/// Why an archive's listing was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZipListingError {
    /// No end-of-central-directory record: not a zip archive.
    NotAZip,
    /// ZIP64, multi-disk or damaged: not read.
    Unsupported,
}

const END_OF_CENTRAL_DIRECTORY: u32 = 0x0605_4b50;
const CENTRAL_DIRECTORY_HEADER: u32 = 0x0201_4b50;
const END_RECORD_SIZE: usize = 22;
const HEADER_SIZE: usize = 46;
/// `S_IFMT` and `S_IFLNK` from `<sys/stat.h>`.
const FILE_TYPE_MASK: u32 = 0o170_000;
const SYMLINK_TYPE: u32 = 0o120_000;
/// "Made by" host 3 is Unix: only then do the attributes hold a mode.
const UNIX_HOST: u8 = 3;

fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The entries of the archive in `bytes`.
pub fn entries(bytes: &[u8]) -> Result<Vec<ZipEntry>, ZipListingError> {
    let end = find_end_record(bytes).ok_or(ZipListingError::NotAZip)?;
    let unsupported = ZipListingError::Unsupported;
    let disk = read_u16(bytes, end + 4).ok_or(unsupported.clone())?;
    let directory_disk = read_u16(bytes, end + 6).ok_or(unsupported.clone())?;
    let count = read_u16(bytes, end + 10).ok_or(unsupported.clone())?;
    let directory_size = read_u32(bytes, end + 12).ok_or(unsupported.clone())?;
    let directory_offset = read_u32(bytes, end + 16).ok_or(unsupported.clone())?;
    if disk != 0
        || directory_disk != 0
        || count == u16::MAX
        || directory_size == u32::MAX
        || directory_offset == u32::MAX
    {
        return Err(unsupported);
    }
    let mut position = directory_offset as usize;
    let mut listed = Vec::with_capacity(count as usize);
    for _ in 0..count {
        if read_u32(bytes, position) != Some(CENTRAL_DIRECTORY_HEADER) {
            return Err(unsupported);
        }
        let made_by_host = *bytes.get(position + 5).ok_or(unsupported.clone())?;
        let name_length = read_u16(bytes, position + 28).ok_or(unsupported.clone())? as usize;
        let extra_length = read_u16(bytes, position + 30).ok_or(unsupported.clone())? as usize;
        let comment_length = read_u16(bytes, position + 32).ok_or(unsupported.clone())? as usize;
        let external = read_u32(bytes, position + 38).ok_or(unsupported.clone())?;
        let name_start = position + HEADER_SIZE;
        let name = bytes
            .get(name_start..name_start + name_length)
            .ok_or(unsupported.clone())?;
        let mode = external >> 16;
        listed.push(ZipEntry {
            name: String::from_utf8_lossy(name).into_owned(),
            is_symlink: made_by_host == UNIX_HOST && mode & FILE_TYPE_MASK == SYMLINK_TYPE,
        });
        position = name_start + name_length + extra_length + comment_length;
    }
    Ok(listed)
}

/// The end-of-central-directory record, searched from the end (it may be
/// followed by an archive comment of up to 64 KiB).
fn find_end_record(bytes: &[u8]) -> Option<usize> {
    let last = bytes.len().checked_sub(END_RECORD_SIZE)?;
    let first = last.saturating_sub(u16::MAX as usize);
    (first..=last)
        .rev()
        .find(|&at| read_u32(bytes, at) == Some(END_OF_CENTRAL_DIRECTORY))
}

/// Whether unpacking `entry` stays inside the destination: a relative
/// name of plain parts (no `..`, no leading `/`, no backslash, which some
/// unpackers read as a separator, no NUL) and not a link.
pub fn is_safe_entry(entry: &ZipEntry) -> bool {
    let name = &entry.name;
    !entry.is_symlink
        && !name.is_empty()
        && !name.starts_with('/')
        && !name.contains(['\\', '\0'])
        && name.split('/').all(|part| part != "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stored (uncompressed) archive with the given entries, as `zip`
    /// would write it, with `mode` as each entry's Unix mode.
    fn archive(entries: &[(&str, u32)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut directory = Vec::new();
        for (name, mode) in entries {
            let offset = bytes.len() as u32;
            bytes.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            bytes.extend_from_slice(&[0u8; 22]);
            bytes.extend_from_slice(&(name.len() as u16).to_le_bytes());
            bytes.extend_from_slice(&0u16.to_le_bytes());
            bytes.extend_from_slice(name.as_bytes());

            directory.extend_from_slice(&CENTRAL_DIRECTORY_HEADER.to_le_bytes());
            directory.extend_from_slice(&[20, UNIX_HOST]); // made by
            directory.extend_from_slice(&[0u8; 22]); // version .. sizes
            directory.extend_from_slice(&(name.len() as u16).to_le_bytes());
            directory.extend_from_slice(&[0u8; 8]); // extra, comment, disk, internal
            directory.extend_from_slice(&(mode << 16).to_le_bytes());
            directory.extend_from_slice(&offset.to_le_bytes());
            directory.extend_from_slice(name.as_bytes());
        }
        let directory_offset = bytes.len() as u32;
        bytes.extend_from_slice(&directory);
        bytes.extend_from_slice(&END_OF_CENTRAL_DIRECTORY.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 4]);
        bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&(directory.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&directory_offset.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes
    }

    #[test]
    fn entries_and_links_are_listed() {
        let bytes = archive(&[
            ("manifest.json", 0o100_644),
            ("js/", 0o040_755),
            ("link", 0o120_777),
        ]);
        let listed = entries(&bytes).unwrap();
        assert_eq!(listed.len(), 3);
        assert_eq!(listed[0].name, "manifest.json");
        assert!(!listed[0].is_symlink);
        assert!(listed[2].is_symlink);
        assert!(is_safe_entry(&listed[0]));
        assert!(is_safe_entry(&listed[1]));
        assert!(!is_safe_entry(&listed[2]));
    }

    #[test]
    fn names_that_leave_the_folder_are_unsafe() {
        for name in ["../evil", "a/../../evil", "/etc/evil", "a\\..\\b", ""] {
            let entry = ZipEntry {
                name: name.into(),
                is_symlink: false,
            };
            assert!(!is_safe_entry(&entry), "{name}");
        }
        let fine = ZipEntry {
            name: "a/..b/c..d".into(),
            is_symlink: false,
        };
        assert!(is_safe_entry(&fine));
    }

    #[test]
    fn other_files_are_not_zips() {
        assert_eq!(entries(b"{}"), Err(ZipListingError::NotAZip));
        assert_eq!(entries(&[]), Err(ZipListingError::NotAZip));
        let mut truncated = archive(&[("a", 0o100_644)]);
        // Point the directory past the end.
        let length = truncated.len();
        truncated[length - 6..length - 2].copy_from_slice(&9999u32.to_le_bytes());
        assert_eq!(entries(&truncated), Err(ZipListingError::Unsupported));
    }

    #[test]
    fn the_real_system_zip_tool_agrees() {
        // A real archive made by /usr/bin/zip with a symbolic link
        // stored as a link (-y).
        let root = std::env::temp_dir().join(format!("wong-zip-listing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("ext/js")).unwrap();
        std::fs::write(root.join("ext/manifest.json"), "{}").unwrap();
        std::fs::write(root.join("ext/js/a.js"), "1").unwrap();
        std::os::unix::fs::symlink("/etc/hosts", root.join("ext/hosts")).unwrap();
        let status = std::process::Command::new("/usr/bin/zip")
            .current_dir(root.join("ext"))
            .args(["-q", "-r", "-y", "../ext.zip", "."])
            .status()
            .unwrap();
        assert!(status.success());
        let listed = entries(&std::fs::read(root.join("ext.zip")).unwrap()).unwrap();
        let names: Vec<&str> = listed.iter().map(|entry| entry.name.as_str()).collect();
        assert!(names.contains(&"manifest.json"));
        assert!(names.contains(&"js/a.js"));
        let link = listed.iter().find(|entry| entry.name == "hosts").unwrap();
        assert!(link.is_symlink);
        let _ = std::fs::remove_dir_all(&root);
    }
}
