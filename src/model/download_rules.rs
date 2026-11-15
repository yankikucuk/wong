//! The rules of a download that have nothing to do with WebKit (decision
//! 57): which folder a file goes to, what a row offers at each stage,
//! what pausing leads to and when quitting has to ask first.
//!
//! `services::downloads` keeps the downloads and does what these rules
//! say; the rows of the downloads panel and of the library ask
//! [`controls`]. Pure and tested: the file system check is passed in.

use std::path::{Path, PathBuf};

/// Where a download stands, as far as its row and quitting care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Waiting for its destination or receiving data.
    Running,
    /// Stopped by the user with the data needed to go on kept in memory.
    Paused,
    Finished,
    Failed,
}

/// What a download's row offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Controls {
    pub pause: bool,
    pub resume: bool,
    /// Stop for good; the partial file is removed.
    pub stop: bool,
}

/// The controls of a download at `stage`: a running one can be paused or
/// stopped, a paused one resumed or stopped, an ended one neither.
pub fn controls(stage: Stage) -> Controls {
    Controls {
        pause: stage == Stage::Running,
        resume: stage == Stage::Paused,
        stop: matches!(stage, Stage::Running | Stage::Paused),
    }
}

/// Something worth telling the user about one download, shown in its
/// row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// It was paused, but the server gave nothing to go on from, or going
    /// on failed: the download ended as failed.
    CannotResume,
    /// The chosen folder could not be used, so the file is in the
    /// standard Downloads folder.
    SavedToStandardFolder,
}

/// Where pausing leaves a download: paused when WebKit handed over the
/// data to go on with, failed (with [`Note::CannotResume`]) when it did
/// not, because a "paused" download that can never resume would only
/// mislead.
pub fn stage_after_pause(has_resume_data: bool) -> (Stage, Option<Note>) {
    if has_resume_data {
        (Stage::Paused, None)
    } else {
        (Stage::Failed, Some(Note::CannotResume))
    }
}

/// How many of `stages` quitting would stop: running and paused
/// downloads. Quitting asks first when this is not zero.
pub fn stopped_by_quitting(stages: impl IntoIterator<Item = Stage>) -> usize {
    stages
        .into_iter()
        .filter(|stage| matches!(stage, Stage::Running | Stage::Paused))
        .count()
}

/// The folder chosen in Settings, from what is stored: a plain absolute
/// path (wong is not sandboxed, so no bookmark is needed). `None` means
/// the standard Downloads folder: nothing stored, or something that is
/// not an absolute path (a hand-edited setting must not send files
/// relative to wherever wong was started).
pub fn chosen_folder(stored: Option<&str>) -> Option<PathBuf> {
    let stored = stored?.trim();
    let path = Path::new(stored);
    (!stored.is_empty() && path.is_absolute()).then(|| path.to_path_buf())
}

/// The folder a download goes to and whether it is the fallback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFolder {
    pub folder: PathBuf,
    /// The chosen folder could not be used; `folder` is the standard one.
    pub fell_back: bool,
}

/// Picks the folder for a download: `chosen` when there is one and
/// `ready` says it exists or could be created, the `standard` Downloads
/// folder otherwise. `ready` is also asked about the standard folder, so
/// that it is created when missing; if even that fails the download
/// fails on its own and is listed as failed.
pub fn save_folder(
    chosen: Option<&Path>,
    standard: &Path,
    ready: impl Fn(&Path) -> bool,
) -> SaveFolder {
    if let Some(chosen) = chosen.filter(|chosen| *chosen != standard) {
        if ready(chosen) {
            return SaveFolder {
                folder: chosen.to_path_buf(),
                fell_back: false,
            };
        }
        ready(standard);
        return SaveFolder {
            folder: standard.to_path_buf(),
            fell_back: true,
        };
    }
    ready(standard);
    SaveFolder {
        folder: standard.to_path_buf(),
        fell_back: false,
    }
}

/// `folder` as Settings shows it: with `~` for the home folder.
pub fn display_folder(folder: &Path, home: &Path) -> String {
    match folder.strip_prefix(home) {
        Ok(inside) if !home.as_os_str().is_empty() => {
            if inside.as_os_str().is_empty() {
                "~".to_string()
            } else {
                format!("~/{}", inside.display())
            }
        }
        _ => folder.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_offer_what_the_stage_allows() {
        assert_eq!(
            controls(Stage::Running),
            Controls {
                pause: true,
                resume: false,
                stop: true
            }
        );
        assert_eq!(
            controls(Stage::Paused),
            Controls {
                pause: false,
                resume: true,
                stop: true
            }
        );
        for ended in [Stage::Finished, Stage::Failed] {
            assert_eq!(
                controls(ended),
                Controls {
                    pause: false,
                    resume: false,
                    stop: false
                }
            );
        }
    }

    #[test]
    fn a_pause_without_resume_data_is_a_failure_with_a_reason() {
        assert_eq!(stage_after_pause(true), (Stage::Paused, None));
        assert_eq!(
            stage_after_pause(false),
            (Stage::Failed, Some(Note::CannotResume))
        );
    }

    #[test]
    fn quitting_asks_only_about_unfinished_downloads() {
        assert_eq!(stopped_by_quitting([]), 0);
        assert_eq!(stopped_by_quitting([Stage::Finished, Stage::Failed]), 0);
        assert_eq!(
            stopped_by_quitting([
                Stage::Running,
                Stage::Paused,
                Stage::Finished,
                Stage::Running
            ]),
            3
        );
    }

    #[test]
    fn only_an_absolute_path_is_a_chosen_folder() {
        assert_eq!(chosen_folder(None), None);
        assert_eq!(chosen_folder(Some("")), None);
        assert_eq!(chosen_folder(Some("  ")), None);
        assert_eq!(chosen_folder(Some("Desktop/files")), None);
        assert_eq!(chosen_folder(Some("~/Desktop")), None);
        assert_eq!(
            chosen_folder(Some("/Volumes/Disk/files")),
            Some(PathBuf::from("/Volumes/Disk/files"))
        );
    }

    #[test]
    fn the_chosen_folder_is_used_when_it_can_be() {
        let standard = Path::new("/Users/someone/Downloads");
        let chosen = Path::new("/Volumes/Disk/files");
        assert_eq!(
            save_folder(Some(chosen), standard, |_| true),
            SaveFolder {
                folder: chosen.to_path_buf(),
                fell_back: false
            }
        );
        assert_eq!(
            save_folder(None, standard, |_| true),
            SaveFolder {
                folder: standard.to_path_buf(),
                fell_back: false
            }
        );
        // Choosing the standard folder itself is not a fallback, even
        // when it cannot be made.
        assert_eq!(
            save_folder(Some(standard), standard, |_| false),
            SaveFolder {
                folder: standard.to_path_buf(),
                fell_back: false
            }
        );
    }

    #[test]
    fn an_unusable_chosen_folder_falls_back_to_the_standard_one() {
        let standard = Path::new("/Users/someone/Downloads");
        let chosen = Path::new("/Volumes/Gone/files");
        let asked = std::cell::RefCell::new(Vec::new());
        let result = save_folder(Some(chosen), standard, |folder| {
            asked.borrow_mut().push(folder.to_path_buf());
            folder == standard
        });
        assert_eq!(
            result,
            SaveFolder {
                folder: standard.to_path_buf(),
                fell_back: true
            }
        );
        // The standard folder was made ready too, not only named.
        assert_eq!(
            *asked.borrow(),
            vec![chosen.to_path_buf(), standard.to_path_buf()]
        );
    }

    #[test]
    fn folders_inside_home_are_shown_with_a_tilde() {
        let home = Path::new("/Users/someone");
        assert_eq!(
            display_folder(Path::new("/Users/someone/Downloads"), home),
            "~/Downloads"
        );
        assert_eq!(display_folder(home, home), "~");
        assert_eq!(
            display_folder(Path::new("/Volumes/Disk/files"), home),
            "/Volumes/Disk/files"
        );
        assert_eq!(
            display_folder(Path::new("/Users/someone-else/x"), home),
            "/Users/someone-else/x"
        );
        assert_eq!(display_folder(Path::new("/tmp/x"), Path::new("")), "/tmp/x");
    }
}
