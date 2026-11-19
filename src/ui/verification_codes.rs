//! Adding and importing verification codes (phase 3, decision 82, 6B and
//! 7A; ADR 0049, "Adding codes" and "Imports").
//!
//! **Adding a code** to one login ([`add_code`]), from Settings > Passwords
//! ("Add Code…") or from the field menu of a code field ("Add Code for
//! …"), reads it from one of four sources: the setup key or `otpauth://`
//! link typed into the dialog, a QR image file (`NSOpenPanel`), a QR image
//! on the clipboard, or a QR code in the current tab (a snapshot of wong's
//! own web view; no screen capture, no permission). QR codes are read by
//! Vision (`services::passwords::qr`). wong then shows the issuer, the
//! account and how the code is made, and saves only after the user
//! confirms and the lock gate lets it through.
//!
//! **Importing codes** from Google Authenticator ([`import_codes`]) reads
//! one `otpauth-migration://` export at a time (its picture or its pasted
//! link), proposes a login for each code (`codes::mapping`), lets the user
//! confirm or change every line, and saves after the lock gate. Nothing is
//! attached without the user seeing it.

use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSData, NSError, NSString};
use objc2_web_kit::WKWebView;

use crate::localization::{Text, text};
use crate::model::passwords::codes::mapping;
use crate::model::passwords::codes::migration::{self, MigrationBatch, MigrationError};
use crate::model::passwords::codes::{CodeEntry, uri};
use crate::model::passwords::login::{LoginId, LoginMetadata};
use crate::model::passwords::origin::Origin;
use crate::model::passwords::secret::wipe_string;
use crate::services::passwords::{self, qr};
use crate::ui::dialogs::code_dialogs::{self, CodeSource, MappingLine, TabSource};
use crate::ui::dialogs::password_dialogs;

/// Adds a code to `login`: asks for the source, reads it, shows what it
/// is, and saves it after the user's confirmation and the lock gate.
/// `tab` is the web view whose QR code "the current tab" reads, if any.
pub fn add_code(login: LoginMetadata, tab: Option<Retained<WKWebView>>, mtm: MainThreadMarker) {
    let Some((source, typed)) = code_dialogs::ask_source(&login, tab.is_some(), mtm) else {
        return;
    };
    match source {
        CodeSource::Typed => use_texts(&login, vec![typed], None, mtm),
        CodeSource::ImageFile => {
            let image = choose_image_file(mtm);
            if image.is_some() || !cancelled_panel() {
                use_picture(&login, image.as_deref(), None, mtm);
            }
        }
        CodeSource::Clipboard => use_picture(&login, qr::pasteboard_image().as_deref(), None, mtm),
        CodeSource::CurrentTab => match tab {
            Some(web_view) => {
                // Where the tab is when its picture is taken: the
                // confirmation names it and warns when it is not the
                // login's site (security review L2).
                let source = tab_source(&web_view);
                snapshot(&web_view, move |image| {
                    use_picture(&login, image.as_deref(), Some(source), mtm);
                });
            }
            None => tell(text(Text::CodeProblemNoTab), mtm),
        },
    }
}

/// The QR codes in `image` (searched on a thread of their own), then the
/// code they hold.
fn use_picture(
    login: &LoginMetadata,
    image: Option<&NSData>,
    tab: Option<TabSource>,
    mtm: MainThreadMarker,
) {
    let Some(image) = image else {
        tell(text(Text::CodeProblemNoPicture), mtm);
        return;
    };
    let login = login.clone();
    qr::scan_in_background(image, move |scanned| {
        if let Some(payloads) = found_payloads(scanned, mtm) {
            use_texts(&login, payloads, tab.as_ref(), mtm);
        }
    });
}

/// The texts a scan found, or `None` after saying why there are none: the
/// picture was too large, unreadable, or held no QR code.
fn found_payloads(
    scanned: Result<Vec<String>, qr::ImageProblem>,
    mtm: MainThreadMarker,
) -> Option<Vec<String>> {
    match scanned {
        Err(qr::ImageProblem::TooLarge) => {
            tell(text(Text::CodeProblemTooLarge), mtm);
            None
        }
        Err(qr::ImageProblem::Unreadable) => {
            tell(text(Text::CodeProblemNoPicture), mtm);
            None
        }
        Ok(payloads) if payloads.is_empty() => {
            tell(text(Text::CodeProblemNoQr), mtm);
            None
        }
        Ok(payloads) => Some(payloads),
    }
}

/// Overwrites every text that held a secret key or link (typed, pasted or
/// read from a QR code) once it has been parsed (security review L8).
fn wipe_texts(texts: &mut [String]) {
    for text in texts {
        wipe_string(text);
    }
}

/// The one code among `texts` (typed, or read from QR codes): confirmed
/// and saved. None, or more than one, is said in a dialog; a text that is
/// not a code is said with its reason. The texts are wiped once parsed.
fn use_texts(
    login: &LoginMetadata,
    mut texts: Vec<String>,
    tab: Option<&TabSource>,
    mtm: MainThreadMarker,
) {
    let mut first_problem = None;
    let mut codes: Vec<CodeEntry> = Vec::new();
    for candidate in &texts {
        match uri::parse(candidate) {
            Ok(code) => codes.push(code),
            Err(problem) => {
                first_problem.get_or_insert(problem);
            }
        }
    }
    wipe_texts(&mut texts);
    match codes.len() {
        0 => tell(
            first_problem.map_or(text(Text::CodeProblemNoQr), code_dialogs::problem_sentence),
            mtm,
        ),
        1 => {
            if let Some(code) = codes.pop() {
                confirm_and_save(login, code, tab, mtm);
            }
        }
        _ => tell(text(Text::CodeProblemSeveral), mtm),
    }
}

/// Shows `code` for `login` and saves it once confirmed (replacing the
/// login's code, which the dialog says).
fn confirm_and_save(
    login: &LoginMetadata,
    code: CodeEntry,
    tab: Option<&TabSource>,
    mtm: MainThreadMarker,
) {
    let replacing = passwords::with(|manager| manager.has_code(&login.id));
    if !code_dialogs::confirm_code(login, &code, replacing, tab, mtm) {
        return;
    }
    passwords::with(|manager| {
        manager.add_code(
            login,
            code,
            replacing,
            text(Text::PasswordReasonCodeAdd),
            move |result| {
                if result.is_err() {
                    password_dialogs::tell(
                        Text::CodeSaveFailed,
                        text(Text::PasswordSaveFailedNote),
                        mtm,
                    );
                }
            },
        );
    });
}

/// Imports the codes of one Google Authenticator export (one QR code of
/// it): the source, the mapping to logins, the lock gate, the result.
pub fn import_codes(mtm: MainThreadMarker) {
    let mut logins = passwords::with(|manager| manager.logins());
    if logins.is_empty() {
        tell(text(Text::CodeImportNoLogins), mtm);
        return;
    }
    logins.sort_by(|left, right| {
        left.origin
            .display_host()
            .cmp(&right.origin.display_host())
            .then_with(|| left.username.cmp(&right.username))
    });
    let Some((source, typed)) = code_dialogs::ask_import_source(mtm) else {
        return;
    };
    match source {
        CodeSource::Typed => import_from_texts(&logins, vec![typed], mtm),
        CodeSource::ImageFile => {
            let image = choose_image_file(mtm);
            if image.is_some() || !cancelled_panel() {
                import_from_picture(&logins, image.as_deref(), mtm);
            }
        }
        CodeSource::Clipboard => {
            import_from_picture(&logins, qr::pasteboard_image().as_deref(), mtm)
        }
        CodeSource::CurrentTab => {}
    }
}

fn import_from_picture(logins: &[LoginMetadata], image: Option<&NSData>, mtm: MainThreadMarker) {
    let Some(image) = image else {
        tell(text(Text::CodeProblemNoPicture), mtm);
        return;
    };
    let logins = logins.to_vec();
    qr::scan_in_background(image, move |scanned| {
        if let Some(payloads) = found_payloads(scanned, mtm) {
            import_from_texts(&logins, payloads, mtm);
        }
    });
}

/// The first export among `texts`, mapped and saved.
fn import_from_texts(logins: &[LoginMetadata], mut texts: Vec<String>, mtm: MainThreadMarker) {
    let mut problem = None;
    let batch = texts
        .iter()
        .find_map(|candidate| match migration::parse_uri(candidate) {
            Ok(batch) => Some(batch),
            Err(error) => {
                problem.get_or_insert(error);
                None
            }
        });
    wipe_texts(&mut texts);
    let Some(batch) = batch else {
        let sentence = match problem {
            Some(MigrationError::TooManyEntries) => text(Text::CodeImportTooMany)
                .replace("{limit}", &migration::ENTRY_LIMIT.to_string()),
            _ => text(Text::CodeImportBroken).to_string(),
        };
        tell(&sentence, mtm);
        return;
    };
    if batch.entries.is_empty() {
        tell(&with_skipped(text(Text::CodeImportNothing), &batch), mtm);
        return;
    }
    map_and_save(logins, batch, mtm);
}

/// Asks the user to confirm the proposed logins, then saves.
fn map_and_save(logins: &[LoginMetadata], batch: MigrationBatch, mtm: MainThreadMarker) {
    let has_code = |id: &LoginId| passwords::with(|manager| manager.has_code(id));
    let proposals = mapping::propose_all(&batch.entries, logins, has_code);
    let lines: Vec<MappingLine<'_>> = batch
        .entries
        .iter()
        .zip(&proposals)
        .map(|(entry, proposal)| MappingLine {
            entry,
            proposal,
            choice: mapping::initial_choice(proposal),
        })
        .collect();
    let Some(choices) = code_dialogs::ask_mapping(&lines, logins, &heading(&batch), mtm) else {
        return;
    };
    let (attach, left_out) = mapping::plan_attachments(&choices, has_code);
    let attachments: Vec<(CodeEntry, LoginMetadata)> = attach
        .iter()
        .filter_map(|(index, id)| {
            let entry = batch.entries.get(*index)?.duplicate();
            let login = logins.iter().find(|login| login.id == *id)?.clone();
            Some((entry, login))
        })
        .collect();
    if attachments.is_empty() {
        code_dialogs::tell_imported(0, left_out, false, mtm);
        return;
    }
    passwords::with(|manager| {
        manager.import_codes(
            attachments,
            text(Text::PasswordReasonCodeImport),
            move |outcome| {
                if let Some((saved, error)) = outcome {
                    code_dialogs::tell_imported(saved, left_out, error.is_some(), mtm);
                }
            },
        );
    });
}

/// Which QR code of the export this is, and what it held that wong skips.
fn heading(batch: &MigrationBatch) -> String {
    let mut lines = Vec::new();
    if let (Some(index), Some(count)) = (batch.batch_index, batch.batch_size)
        && count > 1
    {
        lines.push(
            text(Text::CodeImportBatch)
                .replace("{index}", &(index.saturating_add(1)).to_string())
                .replace("{count}", &count.to_string()),
        );
    }
    with_skipped(&lines.join("\n"), batch)
}

/// `sentence` with the count of skipped entries after it, if any.
fn with_skipped(sentence: &str, batch: &MigrationBatch) -> String {
    let skipped = batch.skipped.total();
    if skipped == 0 {
        return sentence.to_string();
    }
    let note = text(Text::CodeImportSkipped).replace("{count}", &skipped.to_string());
    if sentence.is_empty() {
        note
    } else {
        format!("{sentence}\n{note}")
    }
}

/// A plain sentence in a dialog, titled "No verification code".
fn tell(sentence: &str, mtm: MainThreadMarker) {
    password_dialogs::tell(Text::CodeFailedTitle, sentence, mtm);
}

/// The origin and host of the page `web_view` shows now.
fn tab_source(web_view: &WKWebView) -> TabSource {
    let address = unsafe { web_view.URL() }
        .and_then(|url| url.absoluteString())
        .map(|address| address.to_string())
        .unwrap_or_default();
    let origin = Origin::parse(&address);
    let host = origin.as_ref().map_or_else(
        || text(Text::CodeUnknownName).to_string(),
        Origin::display_host,
    );
    TabSource { origin, host }
}

/// Takes a picture of what `web_view` shows and hands its TIFF data to
/// `then` (`None` when WebKit could not). Only wong's own web view is read:
/// no screen capture, no permission.
///
/// The picture is taken at one pixel per point (security review L4): on a
/// large Retina window an uncompressed TIFF at the display's scale passes
/// the 40 MB limit, while a QR code the page shows for scanning is legible
/// at one pixel per point. [`snapshot_width`] gives the width in points
/// that makes WebKit draw that many pixels.
fn snapshot(web_view: &WKWebView, then: impl FnOnce(Option<Retained<NSData>>) + 'static) {
    let then = std::cell::Cell::new(Some(then));
    let completion = block2::RcBlock::new(
        move |image: *mut objc2_app_kit::NSImage, _error: *mut NSError| {
            // SAFETY: WebKit passes a valid image or null.
            let data = unsafe { image.as_ref() }.and_then(|image| image.TIFFRepresentation());
            #[cfg(debug_assertions)]
            if let Some(data) = &data {
                eprintln!(
                    "wong snapshot for a QR code: {} bytes, {:?} pixels",
                    data.length(),
                    qr::pixel_size(data)
                );
            }
            if let Some(then) = then.take() {
                then(data);
            }
        },
    );
    let scale = web_view
        .window()
        .map_or(1.0, |window| window.backingScaleFactor());
    let width = snapshot_width(web_view.bounds().size.width, scale);
    // SAFETY: a snapshot of the visible page; the completion runs on the
    // main thread.
    unsafe {
        let configuration =
            objc2_web_kit::WKSnapshotConfiguration::new(MainThreadMarker::from(web_view));
        configuration.setSnapshotWidth(Some(&objc2_foundation::NSNumber::new_f64(width)));
        web_view.takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &completion);
    }
}

/// The snapshot width, in points, that gives one pixel per point of a view
/// `points` wide on a display of `scale` pixels per point: WebKit draws a
/// snapshot at the display's scale, so the width is divided by it.
fn snapshot_width(points: f64, scale: f64) -> f64 {
    let scale = if scale.is_finite() && scale >= 1.0 {
        scale
    } else {
        1.0
    };
    (points / scale).max(1.0).floor()
}

thread_local! {
    /// Whether the last image panel was cancelled (so no "no picture"
    /// sentence follows a cancel). Main thread only.
    static PANEL_CANCELLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn cancelled_panel() -> bool {
    PANEL_CANCELLED.get()
}

/// The picture file the user picks (PNG, JPEG, HEIC, TIFF, GIF…), read
/// into memory; `None` when cancelled or unreadable.
fn choose_image_file(mtm: MainThreadMarker) -> Option<Retained<NSData>> {
    let path = choose_image_path(mtm);
    PANEL_CANCELLED.set(path.is_none());
    qr::image_file(&path?)
}

fn choose_image_path(mtm: MainThreadMarker) -> Option<std::path::PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(answer) = crate::ui::settings_window::test_panel_answer() {
        return answer;
    }
    let panel = objc2_app_kit::NSOpenPanel::openPanel(mtm);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    panel.setMessage(Some(&NSString::from_str(text(Text::CodeSourceFile))));
    if panel.runModal() != objc2_app_kit::NSModalResponseOK {
        return None;
    }
    panel
        .URL()
        .and_then(|url| url.path())
        .map(|path| std::path::PathBuf::from(path.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_is_drawn_at_one_pixel_per_point() {
        assert_eq!(snapshot_width(1280.0, 2.0), 640.0);
        assert_eq!(snapshot_width(1280.0, 1.0), 1280.0);
        assert_eq!(snapshot_width(3000.0, 3.0), 1000.0);
        assert_eq!(snapshot_width(1280.0, f64::NAN), 1280.0);
        assert_eq!(snapshot_width(0.0, 2.0), 1.0);
    }
}
