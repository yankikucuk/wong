//! Commands added for keyboard use in decision 50, each with a default
//! shortcut chosen to match Safari and Chrome where they agree (see the
//! README's keyboard table): close other tabs, move the tab, search tabs,
//! commands only, find the selection, reload from origin, the start page,
//! workspaces by number, and split view from the keyboard.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods, which call these.

use super::*;
use objc2_web_kit::WKContentWorld;

/// The link hints script and the content world it runs in.
const LINK_HINTS_SCRIPT: &str = include_str!("assets/link_hints.js");
const LINK_HINTS_WORLD: &str = "wong-link-hints";

/// What the address bar lists when its text starts with this: open tabs
/// only (Search Tabs, ⇧⌘A).
pub const TAB_SCOPE: &str = "@";
/// What the address bar lists when its text starts with this: commands
/// only (Commands, ⌘K).
pub const COMMAND_SCOPE: &str = ">";

impl BrowserWindowController {
    /// File > Close Other Tabs (⌥⌘W): closes every tab of the shown
    /// workspace except the selected one and pinned tabs.
    pub(super) fn close_other_tabs(&self) {
        let Some(selected) = self.selected_web_view() else {
            return;
        };
        let others: Vec<Retained<WKWebView>> = {
            let tabs = self.ivars().tabs.borrow();
            tabs.iter()
                .enumerate()
                .filter(|(index, tab)| !tabs.is_pinned(*index) && !ptr::eq(&***tab, &*selected))
                .map(|(_, tab)| tab.clone())
                .collect()
        };
        self.close_tabs_together(&others);
    }

    /// Window > Move Tab Left / Right (⌃⇧⇞ / ⌃⇧⇟).
    pub(super) fn move_selected_tab(&self, step: isize) {
        let tabs = self.ivars().tabs.borrow();
        let Some(from) = tabs.selected_index() else {
            return;
        };
        let last = tabs.len().saturating_sub(1) as isize;
        let to = (from as isize + step).clamp(0, last) as usize;
        drop(tabs);
        self.move_tab_and_report(from, to);
        self.schedule_refresh();
    }

    /// Opens the address bar with `scope` typed, so the list shows only
    /// open tabs (`TAB_SCOPE`) or commands (`COMMAND_SCOPE`).
    pub(super) fn open_scoped_address_bar(&self, scope: &str) {
        self.focus_address();
        let Some(field) = self.ivars().address_field.get() else {
            return;
        };
        let typed = format!("{scope} ");
        field.setStringValue(&NSString::from_str(&typed));
        if let Some(editor) = field.currentEditor() {
            let end = typed.encode_utf16().count();
            editor.setSelectedRange(objc2_foundation::NSRange::new(end, 0));
        }
        self.update_suggestions();
    }

    /// Edit > Use Selection for Find (⌘E): searches the page for the text
    /// selected on it.
    pub(super) fn use_selection_for_find(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let controller = self.retain();
        let completion =
            block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes a valid object or null.
                let selection = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<NSString>())
                    .map(|text| text.to_string())
                    .filter(|text| !text.trim().is_empty());
                let (Some(selection), Some(bar)) = (selection, controller.ivars().find_bar.get())
                else {
                    return;
                };
                bar.show();
                bar.field
                    .setStringValue(&NSString::from_str(selection.trim()));
                controller.find(false);
            });
        unsafe {
            web_view.evaluateJavaScript_completionHandler(
                &NSString::from_str("String(window.getSelection())"),
                Some(&completion),
            )
        };
    }

    /// View > Reload From Origin (⌥⌘R, shown while ⌥ is held): reloads
    /// without the cache.
    pub(super) fn reload_from_origin(&self) {
        if let Some(web_view) = self.selected_web_view() {
            unsafe { web_view.reloadFromOrigin() };
        }
    }

    /// View > Start Page (⇧⌘H): the new tab page in the selected tab.
    pub(super) fn go_to_start_page(&self) {
        let start = if self.is_private() {
            internal_pages::PRIVATE_START_URL
        } else {
            internal_pages::START_URL
        };
        self.load_in_selected_tab(start);
    }

    /// ⌃1…⌃9: the workspace at that place in the list.
    pub(super) fn select_workspace_number(&self, number: usize) {
        let workspaces = settings::workspaces();
        if let Some(workspace) = number
            .checked_sub(1)
            .and_then(|index| workspaces.list.get(index))
        {
            self.switch_workspace(&workspace.id);
        }
    }

    /// View > Split With Previous Tab (⌃⇧=): the tab used before this one
    /// joins it in split view.
    pub(super) fn split_with_previous_tab(&self) {
        let Some(selected) = self.selected_web_view() else {
            return;
        };
        let selected_key = page_key(&selected);
        let previous = self
            .ivars()
            .recent_tabs
            .borrow()
            .iter()
            .copied()
            .find(|key| *key != selected_key);
        let index = previous.and_then(|key| {
            self.ivars()
                .tabs
                .borrow()
                .position(|tab| page_key(tab) == key)
        });
        if let Some(index) = index {
            self.open_in_split_view(index);
        }
    }

    /// View > Next / Previous Pane (⌃⇧] / ⌃⇧[): moves to the neighbouring
    /// page in split view.
    pub(super) fn focus_neighbour_pane(&self, step: isize) {
        let panes = self.shown_web_views();
        if panes.len() < 2 {
            return;
        }
        let Some(selected) = self.selected_web_view() else {
            return;
        };
        let current = panes
            .iter()
            .position(|pane| ptr::eq(&**pane, &*selected))
            .unwrap_or(0) as isize;
        let next = (current + step).rem_euclid(panes.len() as isize) as usize;
        self.select_web_view(&panes[next]);
        if let Some(window) = self.ivars().window.get() {
            window.makeFirstResponder(Some(&panes[next]));
        }
    }

    /// View > Click with the Keyboard (⌃⌥F): labels the page's links and
    /// controls with letters (`assets/link_hints.js`); typing one clicks
    /// it. ⇧ on the last letter opens a link in a background tab.
    pub(super) fn show_link_hints(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        // The labels wait for typing on the page, so the page needs the
        // keyboard: leave the address bar first.
        self.hide_suggestions();
        self.close_address_palette();
        self.refresh_address_field();
        self.give_page_focus();
        let mtm = self.mtm();
        let controller = self.retain();
        let handler = block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit passes the resolved value or null.
            let address = unsafe { result.as_ref() }
                .and_then(|object| object.downcast_ref::<NSString>())
                .map(|text| text.to_string());
            if let Some(address) = address {
                controller.open_in_background_tab(&address);
            }
        });
        let body = format!("{LINK_HINTS_SCRIPT}\nreturn await globalThis.wongShowHints(theme);");
        // The labels are drawn with the window's colour tokens.
        let theme: Retained<AnyObject> = Retained::into_super(Retained::into_super(
            NSString::from_str(&page_theme::json_text(self.surfaces())),
        ));
        let arguments =
            objc2_foundation::NSDictionary::<NSString, AnyObject>::from_retained_objects(
                &[&*NSString::from_str(page_theme::ARGUMENT)],
                &[theme],
            );
        let world =
            unsafe { WKContentWorld::worldWithName(&NSString::from_str(LINK_HINTS_WORLD), mtm) };
        unsafe {
            web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(&body),
                Some(&arguments),
                None,
                &world,
                Some(&handler),
            );
        }
    }

    /// Opens `address` in a new tab after the selected one, staying here.
    fn open_in_background_tab(&self, address: &str) {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else {
            return;
        };
        let tab = self.make_tab(None);
        load_url(&tab, &url);
        self.ivars()
            .tabs
            .borrow_mut()
            .insert_after_selected(tab.clone(), false);
        self.report_tab_opened(&tab);
        self.schedule_refresh();
    }
}
