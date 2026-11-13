//! Choosing where a download is saved: a safe file name inside the
//! Downloads folder that never overwrites an existing file.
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
    let cleaned = cleaned.trim().trim_start_matches('.').trim();
    if cleaned.is_empty() {
        FALLBACK_NAME.to_string()
    } else {
        cleaned.to_string()
    }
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
/// like Safari. `exists` reports whether a path is taken.
pub fn unique_destination(
    folder: &Path,
    suggested: &str,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let name = sanitize(suggested);
    let first = folder.join(&name);
    if !exists(&first) {
        return first;
    }
    let (stem, extension) = split_extension(&name);
    (2..)
        .map(|number| folder.join(format!("{stem} ({number}){extension}")))
        .find(|candidate| !exists(candidate))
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

/// The user's Downloads folder.
pub fn downloads_folder() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join("Downloads")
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
            unique_destination(folder, "b.pdf", exists),
            PathBuf::from("/Downloads/b.pdf")
        );
        assert_eq!(
            unique_destination(folder, "a.pdf", exists),
            PathBuf::from("/Downloads/a (3).pdf")
        );
    }

    #[test]
    fn extensions_stay_at_the_end() {
        let folder = Path::new("/D");
        let exists = |path: &Path| !path.to_string_lossy().contains("(2)");
        assert_eq!(
            unique_destination(folder, "x.tar.gz", exists),
            PathBuf::from("/D/x (2).tar.gz")
        );
        assert_eq!(
            unique_destination(folder, "README", exists),
            PathBuf::from("/D/README (2)")
        );
    }

    #[test]
    fn direction_overrides_cannot_disguise_a_name() {
        assert_eq!(sanitize("invoice\u{202E}fdp.command"), "invoicefdp.command");
        assert_eq!(sanitize("a\u{200B}b\u{FEFF}.txt"), "ab.txt");
    }
}
