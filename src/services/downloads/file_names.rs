//! Choosing where a download is saved: a safe file name inside the
//! download folder that never overwrites an existing file.
//!
//! Pure Rust and unit tested; the file system check is passed in.

use std::path::{Path, PathBuf};

/// Used when a site suggests no usable name.
const FALLBACK_NAME: &str = "download";

/// Turns a server-suggested file name into one that is safe to create:
/// no folders (`../`), no hidden files, no control characters, no `:`
/// (Finder shows it as `/`), and no invisible formatting characters: a
/// right-to-left override would show `invoice\u{202E}fdp.command` as
/// `invoicednammoc.pdf`, hiding what the file really is.
pub fn sanitize(suggested: &str) -> String {
    let last_component = suggested.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last_component
        .chars()
        .map(|character| {
            if character.is_control() || character == ':' {
                '_'
            } else {
                character
            }
        })
        .filter(|character| !is_invisible_formatting(*character))
        .collect();
    // Dots and spaces go together: trimming them one after the other let
    // `. .bashrc` become the hidden `.bashrc`.
    let cleaned = cleaned
        .trim_start_matches(|character: char| character == '.' || character.is_whitespace())
        .trim_end();
    if cleaned.is_empty() {
        FALLBACK_NAME.to_string()
    } else {
        shortened(cleaned)
    }
}

/// The longest file name wong asks the file system for, in bytes. macOS
/// allows 255 per name; the rest is room for ` (2)`, ` (3)`, … and for
/// the suffix WebKit gives the file while it downloads. A longer name
/// used to fail when the file was created (ADR 0035, F28).
const LONGEST_NAME_BYTES: usize = 200;

/// Extensions longer than this are not treated as one when a name is
/// shortened: nothing real is that long, and a "name" that is mostly
/// extension would otherwise keep all of it.
const LONGEST_KEPT_EXTENSION_BYTES: usize = 16;

/// `name` cut to [`LONGEST_NAME_BYTES`]: the stem loses its end, on a
/// character boundary, and the extension stays.
fn shortened(name: &str) -> String {
    if name.len() <= LONGEST_NAME_BYTES {
        return name.to_string();
    }
    let (stem, extension) = match split_extension(name) {
        (stem, extension) if extension.len() <= LONGEST_KEPT_EXTENSION_BYTES => (stem, extension),
        _ => (name, ""),
    };
    let mut end = LONGEST_NAME_BYTES - extension.len();
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{extension}", stem[..end].trim_end())
}

/// Unicode format characters that change how text is shown without being
/// seen: direction marks and overrides, zero-width characters, the byte
/// order mark and the soft hyphen.
fn is_invisible_formatting(character: char) -> bool {
    matches!(
        character,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// `folder/name` if free, otherwise `name (2).ext`, `name (3).ext`, ...
/// like Safari. `exists` reports whether a path is taken on disk;
/// `reserved` are the destinations already given to downloads that are
/// still running. WebKit creates a download's file only after its
/// destination was decided, so two downloads decided back to back (a
/// double click on a download link) both found the name free and were
/// sent to the same file (ADR 0035, F28).
pub fn unique_destination(
    folder: &Path,
    suggested: &str,
    reserved: &[PathBuf],
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let is_taken = |path: &Path| reserved.iter().any(|taken| taken == path) || exists(path);
    let name = sanitize(suggested);
    let first = folder.join(&name);
    if !is_taken(&first) {
        return first;
    }
    let (stem, extension) = split_extension(&name);
    (2..)
        .map(|number| folder.join(format!("{stem} ({number}){extension}")))
        .find(|candidate| !is_taken(candidate))
        .expect("an unused name exists")
}

/// `report.final.pdf` -> (`report.final`, `.pdf`); `archive.tar.gz` keeps
/// both parts of the double extension together.
fn split_extension(name: &str) -> (&str, &str) {
    if let Some(stem) = name.strip_suffix(".tar.gz") {
        return (stem, ".tar.gz");
    }
    match name.rfind('.') {
        Some(index) if index > 0 => (&name[..index], &name[index..]),
        _ => (name, ""),
    }
}

/// The user's standard Downloads folder, `$HOME/Downloads` (wong is not
/// sandboxed, so this is the real one). Without `HOME`, which macOS
/// always sets for an app, it is the relative path `Downloads`.
pub fn downloads_folder() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join("Downloads")
}

/// Makes sure `folder` exists, creating it (and what is missing above
/// it) when it does not: a download into a folder that is not there
/// fails, and a home without `Downloads` is not the user's mistake (a
/// new account, a folder moved away by a tidying tool). Returns what
/// went wrong when the folder cannot be made.
pub fn ensure_folder(folder: &Path) -> std::io::Result<()> {
    if folder.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn names_are_made_safe() {
        assert_eq!(sanitize("report.pdf"), "report.pdf");
        assert_eq!(sanitize("../../etc/passwd"), "passwd");
        assert_eq!(sanitize("C:\\Users\\x\\evil.exe"), "evil.exe");
        assert_eq!(sanitize(".bashrc"), "bashrc");
        assert_eq!(sanitize(". .bashrc"), "bashrc");
        assert_eq!(sanitize(" . ..profile "), "profile");
        assert_eq!(sanitize("a:b\u{7}.txt"), "a_b_.txt");
        assert_eq!(sanitize("  "), "download");
        assert_eq!(sanitize("Türkçe belge.pdf"), "Türkçe belge.pdf");
    }

    #[test]
    fn existing_files_are_never_overwritten() {
        let folder = Path::new("/Downloads");
        let taken: HashSet<PathBuf> = ["/Downloads/a.pdf", "/Downloads/a (2).pdf"]
            .iter()
            .map(PathBuf::from)
            .collect();
        let exists = |path: &Path| taken.contains(path);
        assert_eq!(
            unique_destination(folder, "b.pdf", &[], exists),
            PathBuf::from("/Downloads/b.pdf")
        );
        assert_eq!(
            unique_destination(folder, "a.pdf", &[], exists),
            PathBuf::from("/Downloads/a (3).pdf")
        );
    }

    #[test]
    fn extensions_stay_at_the_end() {
        let folder = Path::new("/D");
        let exists = |path: &Path| !path.to_string_lossy().contains("(2)");
        assert_eq!(
            unique_destination(folder, "x.tar.gz", &[], exists),
            PathBuf::from("/D/x (2).tar.gz")
        );
        assert_eq!(
            unique_destination(folder, "README", &[], exists),
            PathBuf::from("/D/README (2)")
        );
    }

    #[test]
    fn direction_overrides_cannot_disguise_a_name() {
        assert_eq!(sanitize("invoice\u{202E}fdp.command"), "invoicefdp.command");
        assert_eq!(sanitize("a\u{200B}b\u{FEFF}.txt"), "ab.txt");
    }

    #[test]
    fn two_downloads_decided_back_to_back_get_different_files() {
        let folder = Path::new("/Downloads");
        // Nothing is on disk yet: WebKit creates the file later.
        let nothing_on_disk = |_: &Path| false;
        let first = unique_destination(folder, "statement.pdf", &[], nothing_on_disk);
        assert_eq!(first, PathBuf::from("/Downloads/statement.pdf"));
        let second = unique_destination(
            folder,
            "statement.pdf",
            std::slice::from_ref(&first),
            nothing_on_disk,
        );
        assert_eq!(second, PathBuf::from("/Downloads/statement (2).pdf"));
        let third = unique_destination(folder, "statement.pdf", &[first, second], nothing_on_disk);
        assert_eq!(third, PathBuf::from("/Downloads/statement (3).pdf"));
    }

    #[test]
    fn very_long_names_are_shortened_and_keep_their_extension() {
        let long_ascii = format!("{}.pdf", "a".repeat(300));
        let name = sanitize(&long_ascii);
        assert_eq!(name.len(), LONGEST_NAME_BYTES);
        assert!(name.ends_with(".pdf"));

        // Two-byte letters: the cut never lands inside one.
        let long_turkish = format!("{}.tar.gz", "ç".repeat(200));
        let name = sanitize(&long_turkish);
        assert!(name.len() <= LONGEST_NAME_BYTES);
        assert!(name.ends_with("ç.tar.gz"));

        // With the counter added the name still fits a macOS file name.
        let numbered = unique_destination(Path::new("/D"), &long_ascii, &[], |path| {
            !path.to_string_lossy().contains("(2)")
        });
        let file_name = numbered.file_name().unwrap().to_string_lossy().into_owned();
        assert!(file_name.len() <= 255 && file_name.ends_with(" (2).pdf"));

        // A dot far from the end is not an extension worth keeping whole.
        let odd = format!("report.{}", "x".repeat(400));
        assert_eq!(sanitize(&odd).len(), LONGEST_NAME_BYTES);
        assert_eq!(sanitize("short.pdf"), "short.pdf");
    }

    #[test]
    fn a_missing_downloads_folder_is_created_on_demand() {
        let home =
            std::env::temp_dir().join(format!("wong-downloads-folder-test-{}", std::process::id()));
        let folder = home.join("Downloads");
        let _ = std::fs::remove_dir_all(&home);
        assert!(!folder.exists());
        ensure_folder(&folder).expect("the folder can be made");
        assert!(folder.is_dir());
        // A folder that is there is left as it is, with what it holds.
        std::fs::write(folder.join("kept.txt"), b"kept").unwrap();
        ensure_folder(&folder).expect("an existing folder is fine");
        assert!(folder.join("kept.txt").is_file());
        // A file in the folder's place cannot become a folder.
        assert!(ensure_folder(&folder.join("kept.txt")).is_err());
        std::fs::remove_dir_all(&home).unwrap();
    }
}
