//! The instance variables of `BrowserWindowController`: everything one
//! browser window keeps. The class itself is declared in `mod.rs`; its
//! state lives here so that file holds the Objective-C methods.

use super::*;

/// The tabs of a window that show a page wong generated (the reader, an
/// error page), each with the address it stands for and, while the page
/// is on its way, the navigation that loads it (`page_overrides`).
pub(super) type GeneratedPages =
    page_overrides::PageOverrides<Retained<NSURL>, Retained<WKNavigation>>;

/// Instance variables of `BrowserWindowController`. Views are created after
/// the controller because they need it as target and delegate, hence
/// `OnceCell`.
pub struct BrowserWindowState {
    /// Standard or private; fixed for the window's lifetime.
    pub(super) mode: BrowsingMode,
    /// The downloads this window lists (`services::downloads`): the list
    /// all standard windows share, or this private window's own.
    pub(super) download_list: downloads::DownloadList,
    /// Set while the window is being torn down, so web extensions are
    /// told that its tabs close with their window.
    pub(super) window_is_closing: Cell<bool>,
    /// Shared by every tab of this window (one private session per window).
    pub(super) data_store: Retained<WKWebsiteDataStore>,
    /// The shown workspace's tabs, their order, pins and selection.
    pub(super) tabs: RefCell<TabList<Retained<WKWebView>>>,
    /// Tabs on top or in the sidebar (Settings), as last applied.
    pub(super) layout: Cell<TabLayout>,
    /// Set while a deferred refresh is queued, so bursts of changes cause
    /// one rebuild.
    pub(super) refresh_scheduled: Cell<bool>,
    /// Whether the controls currently show the selected tab as loading, so
    /// progress updates only redraw them when that flips.
    pub(super) controls_show_loading: Cell<bool>,
    /// Whether the sidebar has the keyboard (F6; `keyboard_focus`).
    pub(super) sidebar_has_keyboard: Cell<bool>,
    /// Whether `sidebar_bookmarks` must be read from the library again.
    pub(super) bookmarks_stale: Cell<bool>,
    /// The enabled menu commands while the address field is being edited
    /// (`command_suggestions`).
    pub(super) command_entries: RefCell<Option<Vec<crate::app::menu_shortcuts::Entry>>>,
    /// Set right before wong itself loads a `wong://` page (address field,
    /// menu), so `decide_navigation` can tell it from a website trying to
    /// open one. Kept per tab and address, so a page in another tab cannot
    /// use it (decision 53d).
    pub(super) trusted_internal_loads: RefCell<TrustedInternalLoads>,
    /// The window this controller is the delegate of.
    pub(super) window: OnceCell<Retained<NSWindow>>,
    /// Site icons by host, as this window loaded them (`site_icons`);
    /// `None` marks a host that was tried without success. Icons of
    /// bookmarks and saved tabs are also kept on disk (`site_icon_store`).
    pub(super) site_icons: RefCell<std::collections::HashMap<String, Option<Retained<NSImage>>>>,
    /// The address palette (⌘L, ⌘T); see `address_palette`.
    pub(super) address_palette: OnceCell<address_palette::AddressPalette>,
    /// Background, sidebar and page card (the window's content view).
    pub(super) window_layout: OnceCell<window_layout::WindowLayout>,
    /// The workspace whose tabs `tabs` holds (decision 37); empty in
    /// private windows, which have no workspaces.
    pub(super) workspace: RefCell<String>,
    /// The tabs of this window's other workspaces; see `workspace_tabs`.
    pub(super) waiting_workspaces: RefCell<Vec<workspace_tabs::WaitingWorkspace>>,
    /// Tabs shown side by side (decision 37); see `split_view`.
    pub(super) split_group: RefCell<Vec<Retained<WKWebView>>>,
    /// The web views last placed on the card, in order (`split_view`).
    pub(super) placed_web_views: RefCell<Vec<Retained<WKWebView>>>,
    /// Names users gave tabs, and the open rename field (`tab_rename`).
    pub(super) custom_titles: RefCell<tab_rename::CustomTitles>,
    pub(super) renaming: RefCell<Option<tab_rename::Renaming>>,
    /// Page keys, most recently shown first, and the open ⌃Tab list
    /// (`tab_switcher`).
    pub(super) recent_tabs: RefCell<Vec<usize>>,
    pub(super) tab_switcher: RefCell<Option<tab_switcher::TabSwitcher>>,
    /// Page keys of tabs selected together (⌘/⇧-click) and the split hint
    /// shown while a tab is dragged over the page (`tab_selection`).
    pub(super) multi_selection: RefCell<Vec<usize>>,
    pub(super) split_hint: RefCell<Option<Retained<NSView>>>,
    /// Tab folders of all of the window's workspaces (`folder_actions`).
    pub(super) folders: RefCell<crate::model::tab_folders::Folders>,
    /// The site the Boost editor is open for (`site_style_views`).
    pub(super) boost_site: RefCell<Option<String>>,
    /// Essentials and pinned tabs' homes (`essentials`).
    pub(super) pinned_book: RefCell<essentials::PinnedBook>,
    /// The open workspace theme panel (`theme_panel`).
    pub(super) theme_panel: RefCell<Option<theme_panel::ThemePanel>>,
    /// The library, while the sidebar shows it instead of the tabs
    /// (`library_panel`).
    pub(super) library_panel: RefCell<Option<library_panel::LibraryPanel>>,
    /// The panel shown over the page card, while one is open
    /// (`floating_panel`): site information, Boost, theme or downloads.
    pub(super) open_panel: RefCell<Option<floating_panel::OpenPanel>>,
    /// Tabs whose page reads like an article (`reader_detection`).
    pub(super) readable_pages: RefCell<std::collections::HashSet<usize>>,
    /// The shield badge inside the address field (decision 43).
    pub(super) address_shield: OnceCell<Retained<NSButton>>,
    /// The camera and microphone indicator inside the address field,
    /// shown while the selected tab's page holds one (`tab_capture`).
    pub(super) address_capture_badge: OnceCell<Retained<NSButton>>,
    /// Tabs whose page is scrolled away from its top, and the shade along
    /// the card's top edge that shows it (`page_scroll`).
    pub(super) scrolled_pages: RefCell<std::collections::HashSet<usize>>,
    pub(super) scroll_edge: OnceCell<Retained<NSView>>,
    /// Tabs listed at the last rebuild, so new rows can fade in (`motion`).
    pub(super) listed_rows: RefCell<std::collections::HashSet<usize>>,
    /// Focus mode, and whether the sidebar was shown before it (`focus_mode`).
    pub(super) focus_mode: Cell<bool>,
    pub(super) sidebar_before_focus: Cell<bool>,
    /// The tab the sidebar's media card shows (`media_card`).
    pub(super) media: RefCell<Option<media_card::MediaSession>>,
    /// A trackpad swipe over the sidebar in progress (`workspace_swipe`).
    pub(super) swipe: RefCell<workspace_swipe::Swipe>,
    /// Sleeping tabs and idle times (`tab_sleeping`).
    pub(super) sleep: RefCell<tab_sleeping::SleepBook>,
    /// A link previewed over the page (⌥-click); see `glance`.
    pub(super) glance: RefCell<Option<glance::Glance>>,
    /// Whether the sidebar is shown in the sidebar layout (View > Show or
    /// Hide Sidebar).
    pub(super) sidebar_shown: Cell<bool>,
    /// The tab list of each layout; both are built, the layout shows one.
    pub(super) sidebar: OnceCell<TabSidebar>,
    pub(super) tab_strip: OnceCell<TabStrip>,
    /// Inside of the page card: web views, waiting note, loading line,
    /// find bar.
    pub(super) page_container: OnceCell<Retained<NSView>>,
    /// The address field's minimum and preferred widths, which only apply
    /// in the toolbar; in the sidebar the field fills its row.
    pub(super) address_width_constraints:
        OnceCell<[Retained<objc2_app_kit::NSLayoutConstraint>; 2]>,
    /// The sidebar's downloads button, present once something was
    /// downloaded (sidebar layout only).
    pub(super) sidebar_downloads_button: RefCell<Option<Retained<NSButton>>>,
    /// Covers the page while it waits for the blocking rules.
    pub(super) waiting_view: OnceCell<waiting_view::WaitingView>,
    /// The one address field (an `address_field::AddressField`), moved
    /// between toolbar, sidebar and the address palette.
    pub(super) address_field: OnceCell<Retained<NSTextField>>,
    /// Recreated with the toolbar; shows whether the tab is in reader view.
    pub(super) reader_item: RefCell<Option<Retained<NSToolbarItem>>>,
    /// Recreated with the toolbar; present while downloads exist.
    pub(super) downloads_item: RefCell<Option<Retained<NSToolbarItem>>>,
    /// Tabs showing the reader view, with the article's original address.
    pub(super) reader_pages: RefCell<GeneratedPages>,
    /// Tabs showing an error page, with the address that failed.
    pub(super) error_pages: RefCell<GeneratedPages>,
    /// What was set per site in this private window (decision 57): kept
    /// here until the window closes, never stored. Unused in a standard
    /// window, which reads and writes the stored choices.
    pub(super) private_site_choices: RefCell<crate::model::site_settings::SiteChoicesBook>,
    /// Tabs whose page came from a submitted form (a request that was
    /// not a plain GET); wong does not load those again by itself.
    pub(super) posted_pages: RefCell<std::collections::HashSet<usize>>,
    /// Whether the "may this site open a pop-up window?" question is on
    /// screen; further windows are dropped until it is answered.
    pub(super) pop_up_question_open: Cell<bool>,
    /// The right click the page's context menu was last built for
    /// (`page_menu`); its commands act on it.
    pub(super) page_menu_click: RefCell<Option<page_menu::MenuClick>>,
    /// The share picker shown last, kept alive with its delegate
    /// (`page_sharing`).
    pub(super) share_picker: RefCell<Option<page_sharing::OpenSharePicker>>,
    /// The secure connections that failed, by the tab that shows the
    /// explanation, and the connection the certificate panel shows while
    /// it is open (`certificate_panel`).
    pub(super) failed_connections:
        RefCell<std::collections::HashMap<usize, certificate_panel::ShownConnection>>,
    pub(super) shown_connection: RefCell<Option<certificate_panel::ShownConnection>>,
    /// The address of the generated page each tab was last told to load
    /// and WebKit has not asked about yet (`navigation`): that one
    /// question is not a navigation to the site.
    pub(super) generated_page_loads: RefCell<std::collections::HashMap<usize, String>>,
    /// The hosts allowed over plain http in this private window; unused
    /// in a standard window, which shares `STANDARD_HTTP_HOSTS`.
    pub(super) private_http_hosts: RefCell<crate::model::https_only::SessionHosts>,
    /// The address field with the "Not Secure" badge in front of it.
    pub(super) address_container: OnceCell<Retained<objc2_app_kit::NSStackView>>,
    /// Insecure (http) pages found to contain a password field.
    pub(super) password_pages: RefCell<std::collections::HashSet<usize>>,
    /// Whether the "Allow downloads from this site?" question is on
    /// screen; further downloads are refused until it is answered.
    pub(super) download_question_open: Cell<bool>,
    /// The hover preview of a tab, waiting or on screen (`tab_preview`).
    pub(super) tab_preview: RefCell<Option<tab_preview::TabPreview>>,
    /// Set when the layout changed: the next scheduled refresh lines the
    /// sidebar's navigation row up with the window buttons once more.
    pub(super) navigation_alignment_due: Cell<bool>,
    /// Web extension toolbar buttons by extension id (popups anchor here).
    pub(super) extension_buttons: RefCell<std::collections::HashMap<String, Retained<NSButton>>>,
    /// Find in page (⌘F).
    pub(super) find_bar: OnceCell<find_bar::FindBar>,
    /// The "Save password?" bar over the page (decision 80).
    pub(super) password_bar: OnceCell<password_bar::PasswordBar>,
    /// The bar's pending offer, the login field each tab focused last and
    /// the field menu on its way (`password_fill`).
    pub(super) passwords: RefCell<password_fill::PasswordState>,
    /// The thin progress bar over the top of the page and its width.
    pub(super) loading_bar: OnceCell<(
        Retained<objc2_app_kit::NSBox>,
        Retained<objc2_app_kit::NSLayoutConstraint>,
    )>,
    /// Recreated with the toolbar; turns into Stop while a page loads.
    pub(super) reload_item: RefCell<Option<Retained<NSToolbarItem>>>,
    /// Top-level bookmarks the sidebar shows, looked up by the row tag.
    pub(super) sidebar_bookmarks: RefCell<Vec<library::BookmarkNode>>,
    /// What the sidebar's bookmark rows and its workspace header and
    /// marks were last built from (`fingerprint_of`); they are built
    /// again only when that changed.
    pub(super) built_bookmarks: Cell<Option<u64>>,
    pub(super) built_workspaces: Cell<Option<u64>>,
    /// Set while a refresh is queued for a little later
    /// (`schedule_refresh_soon`).
    pub(super) later_refresh_scheduled: Cell<bool>,
    /// The list under the address field while typing.
    pub(super) suggestions: RefCell<Option<address_suggestions::AddressSuggestions>>,
    /// Which tabs are muted or playing sound, and their reporting frames.
    pub(super) tab_audio: RefCell<tab_audio::TabAudio<Retained<objc2_web_kit::WKFrameInfo>>>,
}
