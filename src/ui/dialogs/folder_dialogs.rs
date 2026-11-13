//! Dialogs for tab folders and live folders (project decision 39): naming a
//! folder, and adding a live folder (its source and name).
//!
//! They are app-modal alerts, like the workspace dialogs.

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSPopUpButton, NSTextField};
use objc2_foundation::{MainThreadMarker, NSRect, NSString};

use crate::localization::{Text, text};
use crate::model::live_folders::{Source, feed_address, github_repository};
use crate::ui::dialogs::library_dialogs::form;

/// Asks for a folder's name, starting from `current`. `None` when
/// cancelled or left empty.
pub fn ask_folder_name(current: &str, mtm: MainThreadMarker) -> Option<String> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(text(Text::FolderNameTitle)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::WorkspaceSave)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
    let field = NSTextField::textFieldWithString(&NSString::from_str(current), mtm);
    field.setFrameSize(objc2_foundation::NSSize::new(240.0, 24.0));
    alert.setAccessoryView(Some(&field));
    alert.window().setInitialFirstResponder(Some(&field));
    if alert.runModal() != NSAlertFirstButtonReturn {
        return None;
    }
    let name = field.stringValue().to_string();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The kinds of source, in the order the pop-up lists them.
const SOURCE_KINDS: [Text; 3] = [
    Text::LiveFolderFeed,
    Text::LiveFolderGitHubIssues,
    Text::LiveFolderGitHubPullRequests,
];

/// Asks for a new live folder: the kind of source, its address (a feed
/// address or a GitHub repository) and an optional name. Returns the name
/// (the source's default when left empty) and the source; `None` when
/// cancelled. An address that does not check out is reported and asked
/// again.
pub fn ask_new_live_folder(mtm: MainThreadMarker) -> Option<(String, Source)> {
    let kind_popup =
        NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
    for kind in SOURCE_KINDS {
        kind_popup.addItemWithTitle(&NSString::from_str(text(kind)));
    }
    let address_field = NSTextField::textFieldWithString(&NSString::new(), mtm);
    address_field.setPlaceholderString(Some(&NSString::from_str(text(
        Text::LiveFolderAddressPlaceholder,
    ))));
    let name_field = NSTextField::textFieldWithString(&NSString::new(), mtm);
    name_field.setPlaceholderString(Some(&NSString::from_str(text(
        Text::LiveFolderNamePlaceholder,
    ))));
    let mut message = text(Text::LiveFolderNewMessage).to_string();
    loop {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(text(Text::LiveFolderNewTitle)));
        alert.setInformativeText(&NSString::from_str(&message));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::WorkspaceCreate)));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
        let accessory = form(
            &[
                (
                    Text::LiveFolderKind,
                    Retained::into_super(Retained::into_super(Retained::into_super(
                        kind_popup.clone(),
                    ))),
                ),
                (
                    Text::LiveFolderAddress,
                    Retained::into_super(Retained::into_super(address_field.clone())),
                ),
                (
                    Text::WorkspaceName,
                    Retained::into_super(Retained::into_super(name_field.clone())),
                ),
            ],
            mtm,
        );
        alert.setAccessoryView(Some(&accessory));
        alert
            .window()
            .setInitialFirstResponder(Some(&address_field));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return None;
        }
        let input = address_field.stringValue().to_string();
        let source = match kind_popup.indexOfSelectedItem() {
            0 => feed_address(&input).map(|address| Source::Feed { address }),
            1 => github_repository(&input).map(|repository| Source::GitHubIssues { repository }),
            _ => github_repository(&input)
                .map(|repository| Source::GitHubPullRequests { repository }),
        };
        let Some(source) = source else {
            message = text(Text::LiveFolderAddressInvalid).to_string();
            continue;
        };
        let name = name_field.stringValue().to_string();
        let name = if name.trim().is_empty() {
            source.default_name()
        } else {
            name.trim().to_string()
        };
        return Some((name, source));
    }
}
