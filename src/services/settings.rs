//! User preferences, stored in `NSUserDefaults` (the standard macOS
//! preferences store, kept on this Mac only).
//!
//! Values are stored as short strings so they stay readable with
//! `defaults read` and survive enum reordering.

use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSDictionary, NSLocale, NSString, NSUserDefaults};

use crate::localization::Language;
use crate::model::containers::ProxyScope;
use crate::model::new_tab_page::{ClockFormat, NewTabSections};
use crate::model::search_engine::SearchEngines;
use crate::model::search_shortcuts::{SearchShortcuts, WindowScope};
use crate::model::site_permissions::{self, Capability, Decision};
use crate::services::content_blocking::catalog::{self, Category};

const TAB_LAYOUT_KEY: &str = "TabLayout";
const LANGUAGE_KEY: &str = "Language";
const PROTECTION_DISABLED_SITES_KEY: &str = "ProtectionDisabledSites";
const HISTORY_RETENTION_KEY: &str = "HistoryRetention";
const PROTECTION_ENABLED_KEY: &str = "ProtectionEnabled";
const BLOCKING_CATEGORIES_KEY: &str = "BlockingCategories";
const PAGE_ZOOM_KEY: &str = "PageZoom";
const MEDIA_PERMISSIONS_KEY: &str = "MediaPermissions";
const LOCATION_REQUESTS_KEY: &str = "LocationRequests";
const SEARCH_ENGINE_KEY: &str = "SearchEngine";
const SITE_SETTINGS_KEY: &str = "SiteSettings";
const CUSTOM_SEARCH_ENGINES_KEY: &str = "CustomSearchEngines";
const SEARCH_SHORTCUTS_KEY: &str = "SearchShortcuts";
const PRIVATE_WINDOW_PROXY_KEY: &str = "PrivateWindowProxy";
const MINIMUM_FONT_SIZE_KEY: &str = "MinimumFontSize";
const DEVELOPER_TOOLS_KEY: &str = "DeveloperTools";
const DOWNLOAD_FOLDER_KEY: &str = "DownloadFolder";
const TAB_PREVIEWS_KEY: &str = "TabPreviews";
const ASK_WHERE_TO_SAVE_KEY: &str = "AskWhereToSave";
const BLOCK_AUTOPLAY_KEY: &str = "BlockAutoplayWithSound";
const FORMAT_JSON_KEY: &str = "FormatJSON";
const COMPACT_DENSITY_KEY: &str = "CompactDensity";
const SIDEBAR_RAIL_KEY: &str = "HideSidebarToRail";
const START_FAVOURITES_KEY: &str = "StartShowsFavourites";
const START_RECENT_KEY: &str = "StartShowsRecent";
const START_CLOCK_KEY: &str = "StartShowsClock";
const SETTINGS_PANE_KEY: &str = "SettingsPane";
const LIBRARY_SECTION_KEY: &str = "LibrarySection";
const CONTROL_TAB_ORDER_KEY: &str = "ControlTabOrder";
const SIDEBAR_WIDTH_KEY: &str = "SidebarWidth";
const WINDOW_SIZE_KEY: &str = "WindowSize";
const WORKSPACES_KEY: &str = "Workspaces";
const CONTAINERS_KEY: &str = "Containers";
const SLEEP_TABS_AFTER_KEY: &str = "SleepTabsAfter";
const SITE_ROUTES_KEY: &str = "SiteRoutes";
const LIVE_FOLDERS_KEY: &str = "LiveFolders";
const SITE_STYLES_KEY: &str = "SiteStyles";
const SHORTCUTS_KEY: &str = "Shortcuts";
const GITHUB_LOGIN_KEY: &str = "GitHubLogin";
const WELCOME_SHOWN_KEY: &str = "WelcomeShown";
const PASSWORD_LOCK_TIMEOUT_KEY: &str = "PasswordLockTimeout";
const PASSWORD_NEVER_SITES_KEY: &str = "PasswordNeverSites";
const PASSWORD_GENERATOR_KEY: &str = "PasswordGenerator";
const VERIFICATION_CODE_LOCK_KEY: &str = "VerificationCodeLock";
const VERIFICATION_CODE_COPY_KEY: &str = "VerificationCodeCopyAfterFill";

/// How long visits stay in the history (project decisions 16 and 23).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryRetention {
    /// Visits older than this many days are removed at launch.
    Days(i64),
    /// Nothing is removed by age.
    Forever,
}

impl HistoryRetention {
    /// The choices the settings window offers, shortest first.
    pub const CHOICES: [HistoryRetention; 5] = [
        HistoryRetention::Days(1),
        HistoryRetention::Days(7),
        HistoryRetention::Days(30),
        HistoryRetention::Days(365),
        HistoryRetention::Forever,
    ];

    /// The stored value: the number of days, or `forever`.
    fn code(self) -> String {
        match self {
            HistoryRetention::Days(days) => days.to_string(),
            HistoryRetention::Forever => "forever".to_string(),
        }
    }

    /// Reads a stored value; `None` for anything [`Self::code`] does not
    /// write (zero or negative days included).
    fn from_code(code: &str) -> Option<HistoryRetention> {
        match code {
            "forever" => Some(HistoryRetention::Forever),
            days => days
                .parse()
                .ok()
                .filter(|days| *days > 0)
                .map(HistoryRetention::Days),
        }
    }
}

/// Where a window shows its tabs (decision 6 in the project rules).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabLayout {
    /// A horizontal tab strip under the toolbar, like Safari and Chrome.
    Top,
    /// A vertical list in a collapsible sidebar.
    Sidebar,
}

impl TabLayout {
    /// The stored value.
    fn code(self) -> &'static str {
        match self {
            TabLayout::Top => "top",
            TabLayout::Sidebar => "sidebar",
        }
    }

    /// Reads a stored value.
    fn from_code(code: &str) -> Option<TabLayout> {
        match code {
            "top" => Some(TabLayout::Top),
            "sidebar" => Some(TabLayout::Sidebar),
            _ => None,
        }
    }
}

/// Which language the interface uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanguagePreference {
    /// Follow the macOS language list (the default).
    System,
    /// The language picked in Settings.
    Fixed(Language),
}

/// The saved tab layout; the sidebar until the user picks otherwise.
pub fn tab_layout() -> TabLayout {
    read_string(TAB_LAYOUT_KEY)
        .and_then(|code| TabLayout::from_code(&code))
        // The sidebar is the default since the design round (decision 36).
        .unwrap_or(TabLayout::Sidebar)
}

/// Saves the tab layout.
pub fn set_tab_layout(layout: TabLayout) {
    write_string(TAB_LAYOUT_KEY, Some(layout.code()));
}

/// The saved interface language choice; following macOS when none is
/// saved or the saved code is not a supported language.
pub fn language_preference() -> LanguagePreference {
    read_string(LANGUAGE_KEY)
        .and_then(|code| Language::from_code(&code))
        .map_or(LanguagePreference::System, LanguagePreference::Fixed)
}

/// Saves the interface language choice; following macOS removes the key.
pub fn set_language_preference(preference: LanguagePreference) {
    match preference {
        LanguagePreference::System => write_string(LANGUAGE_KEY, None),
        LanguagePreference::Fixed(language) => write_string(LANGUAGE_KEY, Some(language.code())),
    }
}

/// The language the interface should use right now: the fixed choice, or
/// the first supported one from the macOS language list.
pub fn resolved_language() -> Language {
    match language_preference() {
        LanguagePreference::Fixed(language) => language,
        LanguagePreference::System => {
            let preferred: Vec<String> = NSLocale::preferredLanguages()
                .iter()
                .map(|tag| tag.to_string())
                .collect();
            Language::from_system_preferences(preferred.iter().map(String::as_str))
        }
    }
}

/// The saved history retention; 30 days until the user picks otherwise.
pub fn history_retention() -> HistoryRetention {
    read_string(HISTORY_RETENTION_KEY)
        .and_then(|code| HistoryRetention::from_code(&code))
        .unwrap_or(HistoryRetention::Days(30))
}

/// Saves the history retention. Settings prunes at once after saving
/// (`library::prune_history`); launch and a daily timer do too.
pub fn set_history_retention(retention: HistoryRetention) {
    write_string(HISTORY_RETENTION_KEY, Some(&retention.code()));
}

/// Whether content blocking is on at all (decision 28): the switch above
/// the categories. On unless the user turned it off in Settings: privacy
/// first. Its meaning did not change with categories (decision 87).
pub fn protection_enabled() -> bool {
    protection_enabled_from(read_string(PROTECTION_ENABLED_KEY).as_deref())
}

/// The blocking switch from its stored value: off only when it says so.
fn protection_enabled_from(stored: Option<&str>) -> bool {
    stored.is_none_or(|value| value != "off")
}

/// Saves the blocking switch. `content_blocking::set_enabled` calls this
/// and also loads or drops the lists.
pub fn set_protection_enabled(enabled: bool) {
    write_switch(PROTECTION_ENABLED_KEY, enabled);
}

/// The blocking categories that are on (decision 87). Nothing stored
/// means ads and trackers, which keeps what earlier versions blocked
/// (`catalog::categories_from_stored`).
pub fn blocking_categories() -> Vec<Category> {
    catalog::categories_from_stored(read_string(BLOCKING_CATEGORIES_KEY).as_deref())
}

/// Turns one blocking category on or off.
/// `content_blocking::set_category_enabled` calls this and also attaches
/// or loads the lists.
pub fn set_blocking_category(category: Category, enabled: bool) {
    let mut categories = blocking_categories();
    categories.retain(|other| *other != category);
    if enabled {
        categories.push(category);
    }
    write_string(
        BLOCKING_CATEGORIES_KEY,
        Some(&catalog::stored_categories(&categories)),
    );
}

/// The workspaces shared by every window (decision 37). A fresh install
/// has one, named in the interface language.
pub fn workspaces() -> crate::model::workspaces::Workspaces {
    crate::model::workspaces::Workspaces::from_json(
        read_string(WORKSPACES_KEY).as_deref(),
        crate::localization::text(crate::localization::Text::WorkspaceDefaultName),
    )
}

/// Saves the workspaces as JSON.
pub fn set_workspaces(workspaces: &crate::model::workspaces::Workspaces) {
    write_string(WORKSPACES_KEY, Some(&workspaces.to_json()));
}

/// The containers (decision 38). A fresh install has four, named in the
/// interface language.
pub fn containers() -> crate::model::containers::Containers {
    use crate::localization::{Text, text};
    crate::model::containers::Containers::from_json(
        read_string(CONTAINERS_KEY).as_deref(),
        [
            text(Text::ContainerPersonal),
            text(Text::ContainerWork),
            text(Text::ContainerBanking),
            text(Text::ContainerShopping),
        ],
    )
}

/// Stores the containers and their proxies. When the change took away
/// the proxy chosen for private windows (its proxy set to None, or its
/// container deleted), that choice is cleared and stored as None too
/// (decision 63/2, `Containers::private_proxy_source_kept`).
pub fn set_containers(containers: &crate::model::containers::Containers) {
    write_string(CONTAINERS_KEY, Some(&containers.to_json()));
    forget_lost_private_window_proxy(containers);
}

/// How long a tab may stay unseen before it sleeps (decision 39).
pub fn sleep_tabs_after() -> crate::model::tab_sleep::SleepAfter {
    read_string(SLEEP_TABS_AFTER_KEY)
        .and_then(|code| crate::model::tab_sleep::SleepAfter::from_code(&code))
        .unwrap_or(crate::model::tab_sleep::SleepAfter::DEFAULT)
}

/// Saves how long tabs may stay unseen.
pub fn set_sleep_tabs_after(choice: crate::model::tab_sleep::SleepAfter) {
    write_string(SLEEP_TABS_AFTER_KEY, Some(&choice.code()));
}

/// Sites that always open in a chosen workspace (decision 39).
pub fn site_routes() -> crate::model::site_routes::Routes {
    crate::model::site_routes::Routes::from_json(read_string(SITE_ROUTES_KEY).as_deref())
}

/// Saves the site routes as JSON.
pub fn set_site_routes(routes: &crate::model::site_routes::Routes) {
    write_string(SITE_ROUTES_KEY, Some(&routes.to_json()));
}

/// The live folders (decision 39), shared by all windows.
pub fn live_folders() -> crate::model::live_folders::LiveFolders {
    crate::model::live_folders::LiveFolders::from_json(read_string(LIVE_FOLDERS_KEY).as_deref())
}

/// Saves the live folders as JSON (their entries are never stored).
pub fn set_live_folders(folders: &crate::model::live_folders::LiveFolders) {
    write_string(LIVE_FOLDERS_KEY, Some(&folders.to_json()));
}

/// Boosts and Zaps per site (decision 39).
pub fn site_styles() -> crate::model::site_styles::SiteStyles {
    crate::model::site_styles::SiteStyles::from_json(read_string(SITE_STYLES_KEY).as_deref())
}

/// Saves the Boosts and Zaps as JSON.
pub fn set_site_styles(styles: &crate::model::site_styles::SiteStyles) {
    write_string(SITE_STYLES_KEY, Some(&styles.to_json()));
}

/// The keyboard shortcuts the user changed (decision 39).
pub fn shortcut_overrides() -> crate::model::shortcuts::Overrides {
    crate::model::shortcuts::Overrides::from_json(read_string(SHORTCUTS_KEY).as_deref())
}

/// Saves the changed shortcuts as JSON.
pub fn set_shortcut_overrides(overrides: &crate::model::shortcuts::Overrides) {
    write_string(SHORTCUTS_KEY, Some(&overrides.to_json()));
}

/// The GitHub user name wong is signed in as (decision 42); the token
/// itself is in the Keychain, never here.
pub fn github_login() -> Option<String> {
    read_string(GITHUB_LOGIN_KEY).filter(|login| !login.is_empty())
}

/// Saves the GitHub user name, or removes it with `None`.
pub fn set_github_login(login: Option<&str>) {
    write_string(GITHUB_LOGIN_KEY, login);
}

/// How long the password manager stays unlocked (decision 80, 2A); 15
/// minutes unless the user chose otherwise.
pub fn password_lock_timeout() -> crate::model::passwords::lock::LockTimeout {
    read_string(PASSWORD_LOCK_TIMEOUT_KEY)
        .and_then(|code| crate::model::passwords::lock::LockTimeout::from_code(&code))
        .unwrap_or(crate::model::passwords::lock::LockTimeout::DEFAULT)
}

/// Saves the password manager's lock timeout.
pub fn set_password_lock_timeout(timeout: crate::model::passwords::lock::LockTimeout) {
    write_string(PASSWORD_LOCK_TIMEOUT_KEY, Some(&timeout.code()));
}

/// The sites the password bar was answered "Never" for, per container
/// (decision 80). Sites and container ids only; never a user name or a
/// password.
pub fn password_never_list() -> crate::model::passwords::never_list::NeverList {
    crate::model::passwords::never_list::NeverList::from_json(
        read_string(PASSWORD_NEVER_SITES_KEY).as_deref(),
    )
}

/// Saves the "Never" sites as JSON.
pub fn set_password_never_list(list: &crate::model::passwords::never_list::NeverList) {
    write_string(PASSWORD_NEVER_SITES_KEY, Some(&list.to_json()));
}

/// The password generator's length and switches (decision 80, 7A); the
/// default (24, groups, no symbols) unless the user chose otherwise.
pub fn password_generator() -> crate::model::passwords::generator::GeneratorSettings {
    read_string(PASSWORD_GENERATOR_KEY)
        .and_then(|code| crate::model::passwords::generator::GeneratorSettings::from_code(&code))
        .unwrap_or_default()
}

/// Saves the generator's settings. The default removes the key.
pub fn set_password_generator(generator: crate::model::passwords::generator::GeneratorSettings) {
    let is_default = generator == crate::model::passwords::generator::GeneratorSettings::DEFAULT;
    write_string(
        PASSWORD_GENERATOR_KEY,
        (!is_default).then(|| generator.code()).as_deref(),
    );
}

/// The verification code lock (decision 82, 4C): "ask every time"
/// unless the user chose "same as passwords".
pub fn verification_code_lock() -> crate::model::passwords::codes::access::CodeLock {
    use crate::model::passwords::codes::access::CodeLock;
    read_string(VERIFICATION_CODE_LOCK_KEY)
        .and_then(|code| CodeLock::from_code(&code))
        .unwrap_or(CodeLock::DEFAULT)
}

/// Saves the verification code lock.
pub fn set_verification_code_lock(lock: crate::model::passwords::codes::access::CodeLock) {
    write_string(VERIFICATION_CODE_LOCK_KEY, Some(lock.code()));
}

/// Whether a password fill copies the login's code (decision 82, 5C); on
/// unless switched off.
pub fn verification_code_copy_after_fill() -> bool {
    switch_on_unless_off(VERIFICATION_CODE_COPY_KEY)
}

/// Saves whether a password fill copies the login's code.
pub fn set_verification_code_copy_after_fill(on: bool) {
    write_switch(VERIFICATION_CODE_COPY_KEY, on);
}

/// Whether the welcome window was shown once (decision 42).
pub fn welcome_shown() -> bool {
    read_string(WELCOME_SHOWN_KEY).is_some()
}

/// Remembers that the welcome window was shown.
pub fn set_welcome_shown() {
    write_string(WELCOME_SHOWN_KEY, Some("yes"));
}

/// The sidebar width the user last dragged to, in points, if any. Callers
/// clamp it to the allowed range.
pub fn sidebar_width() -> Option<f64> {
    read_string(SIDEBAR_WIDTH_KEY).and_then(|value| value.parse().ok())
}

/// Saves the sidebar width, rounded to whole points.
pub fn set_sidebar_width(width: f64) {
    write_string(SIDEBAR_WIDTH_KEY, Some(&format!("{width:.0}")));
}

/// The browser window size last given by the user, if any
/// (`model::window_size`). Callers fit it to the screen.
pub fn window_size() -> Option<crate::model::window_size::WindowSize> {
    read_string(WINDOW_SIZE_KEY)
        .and_then(|text| crate::model::window_size::WindowSize::parse(&text))
}

/// Saves the browser window size.
pub fn set_window_size(size: crate::model::window_size::WindowSize) {
    write_string(WINDOW_SIZE_KEY, Some(&size.to_text()));
}

/// The zoom level saved for `site`, if the user changed it there.
pub fn page_zoom(site: &str) -> Option<f64> {
    read_string_map(PAGE_ZOOM_KEY)
        .into_iter()
        .find(|(name, _)| name == site)
        .and_then(|(_, value)| value.parse().ok())
}

/// The stored permission answers. Entries from before answers were kept
/// per origin (decision 53c) are rewritten the first time they are read.
fn read_site_permissions() -> Vec<(String, String)> {
    let (entries, changed) = site_permissions::migrated(read_string_map(MEDIA_PERMISSIONS_KEY));
    if changed {
        write_string_map(MEDIA_PERMISSIONS_KEY, &entries);
    }
    entries
}

/// The remembered answer for `origin` (`site_permissions::origin`).
pub fn media_permission(origin: &str, capability: Capability) -> Option<Decision> {
    let wanted = site_permissions::key(origin, capability);
    read_site_permissions()
        .into_iter()
        .find(|(name, _)| *name == wanted)
        .and_then(|(_, value)| Decision::from_code(&value))
}

/// Remembers an answer, or forgets it with `None`.
pub fn set_media_permission(origin: &str, capability: Capability, decision: Option<Decision>) {
    let wanted = site_permissions::key(origin, capability);
    let mut entries = read_site_permissions();
    entries.retain(|(name, _)| *name != wanted);
    if let Some(decision) = decision {
        entries.push((wanted, decision.code().to_string()));
    }
    write_string_map(MEDIA_PERMISSIONS_KEY, &entries);
}

/// The per-site choices for pop-up windows, autoplay and JavaScript
/// (decision 57). Standard windows only: a private window keeps its own
/// in memory.
pub fn site_choices() -> crate::model::site_settings::SiteChoicesBook {
    crate::model::site_settings::SiteChoicesBook::from_stored(&read_string_map(SITE_SETTINGS_KEY))
}

/// Saves the per-site choices.
pub fn set_site_choices(book: &crate::model::site_settings::SiteChoicesBook) {
    write_string_map(SITE_SETTINGS_KEY, &book.to_stored());
}

/// Every site with a saved zoom level and that level, sorted by site.
pub fn page_zooms() -> Vec<(String, f64)> {
    let mut zooms: Vec<(String, f64)> = read_string_map(PAGE_ZOOM_KEY)
        .into_iter()
        .filter_map(|(site, level)| Some((site, level.parse().ok()?)))
        .collect();
    zooms.sort_by(|left, right| left.0.cmp(&right.0));
    zooms
}

/// The smallest size web pages may show text in (decision 57; off by
/// default).
pub fn minimum_font_size() -> crate::model::minimum_font_size::MinimumFontSize {
    read_string(MINIMUM_FONT_SIZE_KEY).map_or_else(Default::default, |code| {
        crate::model::minimum_font_size::MinimumFontSize::from_code(&code)
    })
}

/// Saves the minimum font size.
pub fn set_minimum_font_size(choice: crate::model::minimum_font_size::MinimumFontSize) {
    write_string(MINIMUM_FONT_SIZE_KEY, Some(&choice.code()));
}

/// Whether the Developer switch is on (decision 57; off by default):
/// web views outside private windows are then inspectable
/// (`model::developer_tools`). Anything but a stored "on" counts as off.
pub fn developer_tools() -> bool {
    switch_off_unless_on(DEVELOPER_TOOLS_KEY)
}

/// Saves the Developer switch. Off removes the key, so the settings of
/// someone who never used it hold nothing about it.
pub fn set_developer_tools(on: bool) {
    write_string(DEVELOPER_TOOLS_KEY, on.then_some("on"));
}

/// The folder downloads are saved to when it is not the standard
/// Downloads folder (decision 57): a plain path, since wong is not
/// sandboxed (`model::download_rules::chosen_folder`).
pub fn download_folder() -> Option<std::path::PathBuf> {
    crate::model::download_rules::chosen_folder(read_string(DOWNLOAD_FOLDER_KEY).as_deref())
}

/// Saves the folder for downloads; `None` goes back to the standard
/// Downloads folder and removes the key.
pub fn set_download_folder(folder: Option<&std::path::Path>) {
    let folder = folder.map(|folder| folder.to_string_lossy().into_owned());
    write_string(DOWNLOAD_FOLDER_KEY, folder.as_deref());
}

/// Whether a save panel names each download before it starts (off by
/// default).
pub fn ask_where_to_save() -> bool {
    switch_off_unless_on(ASK_WHERE_TO_SAVE_KEY)
}

/// Saves "Ask where to save each file". Off removes the key.
pub fn set_ask_where_to_save(ask: bool) {
    write_string(ASK_WHERE_TO_SAVE_KEY, ask.then_some("on"));
}

/// Whether resting the pointer on a tab shows its preview card (on by
/// default; decision 57).
pub fn tab_previews() -> bool {
    switch_on_unless_off(TAB_PREVIEWS_KEY)
}

/// Saves the tab preview switch. On is the default and removes the key.
pub fn set_tab_previews(on: bool) {
    write_string(TAB_PREVIEWS_KEY, (!on).then_some("off"));
}

/// Whether pages must wait for a click before playing sound (on by default).
pub fn block_autoplay_with_sound() -> bool {
    switch_on_unless_off(BLOCK_AUTOPLAY_KEY)
}

/// Saves whether media with sound waits for a click; web views made
/// from now on follow it (`make_configuration`).
pub fn set_block_autoplay_with_sound(block: bool) {
    write_switch(BLOCK_AUTOPLAY_KEY, block);
}

/// Whether the interface uses Compact density instead of the default
/// Airy one (decision 50).
pub fn compact_density() -> bool {
    switch_off_unless_on(COMPACT_DENSITY_KEY)
}

/// Saves the density choice.
pub fn set_compact_density(compact: bool) {
    write_switch(COMPACT_DENSITY_KEY, compact);
}

/// Whether hiding the sidebar (⇧⌘L) narrows it to the icon rail instead
/// of hiding it completely (decision 50; off by default).
pub fn sidebar_hides_to_rail() -> bool {
    switch_off_unless_on(SIDEBAR_RAIL_KEY)
}

/// Saves whether hiding the sidebar keeps the icon rail.
pub fn set_sidebar_hides_to_rail(rail: bool) {
    write_switch(SIDEBAR_RAIL_KEY, rail);
}

/// What the new tab page shows: its clock, favourites and recently
/// visited sites (decisions 50, 55 and 65/5; Settings > Tabs > New Tab
/// Page and the page's own Customise card). The search field is always
/// shown.
pub fn new_tab_sections() -> NewTabSections {
    NewTabSections::from_stored(
        read_string(START_CLOCK_KEY).as_deref(),
        read_string(START_FAVOURITES_KEY).as_deref(),
        read_string(START_RECENT_KEY).as_deref(),
    )
}

/// Saves what the new tab page shows. Open new tab pages follow the next
/// time they are shown.
pub fn set_new_tab_sections(sections: NewTabSections) {
    write_string(
        START_CLOCK_KEY,
        Some(NewTabSections::stored(sections.clock)),
    );
    write_string(
        START_FAVOURITES_KEY,
        Some(NewTabSections::stored(sections.favourites)),
    );
    write_string(
        START_RECENT_KEY,
        Some(NewTabSections::stored(sections.recent)),
    );
}

/// The clock the Mac shows the time with (System Settings > General >
/// Date & Time > 24-hour time), read from the current locale's hour
/// pattern, which follows that switch. Not a wong preference: the new
/// tab page's clock simply matches the menu bar's.
pub fn system_clock_format() -> ClockFormat {
    let pattern = objc2_foundation::NSDateFormatter::dateFormatFromTemplate_options_locale(
        &NSString::from_str("j"),
        0,
        Some(&NSLocale::currentLocale()),
    );
    pattern.map_or(ClockFormat::TwentyFourHour, |pattern| {
        ClockFormat::from_hour_pattern(&pattern.to_string())
    })
}

/// The Settings pane last shown (its toolbar identifier), so Settings
/// reopens there (decision 50, as Apple's guidelines ask).
pub fn last_settings_pane() -> Option<String> {
    read_string(SETTINGS_PANE_KEY)
}

/// Remembers the Settings pane shown.
pub fn set_last_settings_pane(identifier: &str) {
    write_string(SETTINGS_PANE_KEY, Some(identifier));
}

/// The library panel's section last shown (its position in the picker).
pub fn last_library_section() -> usize {
    read_string(LIBRARY_SECTION_KEY)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
}

/// Remembers the library panel's section.
pub fn set_last_library_section(index: usize) {
    write_string(LIBRARY_SECTION_KEY, Some(&index.to_string()));
}

/// Whether ⌃Tab steps through tabs in their order instead of the most
/// recently used first (decision 50; recently used by default).
pub fn control_tab_in_tab_order() -> bool {
    read_string(CONTROL_TAB_ORDER_KEY).is_some_and(|value| value == "tabs")
}

/// Saves the ⌃Tab order choice.
pub fn set_control_tab_in_tab_order(in_order: bool) {
    write_string(
        CONTROL_TAB_ORDER_KEY,
        Some(if in_order { "tabs" } else { "recent" }),
    );
}

/// Whether JSON pages are shown formatted (decision 48; on by default).
pub fn format_json() -> bool {
    switch_on_unless_off(FORMAT_JSON_KEY)
}

/// Saves the JSON formatting switch.
pub fn set_format_json(format: bool) {
    write_switch(FORMAT_JSON_KEY, format);
}

/// The engines the address field searches with: the built-in ones, the
/// ones the user added (decision 57) and the default among them
/// (DuckDuckGo until the user picks another).
pub fn search_engines() -> SearchEngines {
    SearchEngines::from_stored(
        read_string(SEARCH_ENGINE_KEY).as_deref(),
        read_string(CUSTOM_SEARCH_ENGINES_KEY).as_deref(),
    )
}

/// Saves the default engine and the custom engines; no custom engine
/// removes their key.
pub fn set_search_engines(engines: &SearchEngines) {
    // Engines are written without keywords now: the keywords must have
    // become search shortcuts before that (decision 60d).
    migrate_search_shortcuts();
    write_string(SEARCH_ENGINE_KEY, Some(&engines.default_code()));
    if engines.custom().is_empty() {
        write_string(CUSTOM_SEARCH_ENGINES_KEY, None);
    } else {
        write_string(CUSTOM_SEARCH_ENGINES_KEY, Some(&engines.custom_json()));
    }
}

/// The engines for text typed in a window at `scope`: [`search_engines`]
/// with the search shortcuts that are on and apply there (decision 60d).
pub fn search_engines_for(scope: &WindowScope) -> SearchEngines {
    search_engines().with_shortcuts(search_shortcuts().active_for(scope))
}

/// The search shortcuts (decision 60d, ADR 0039). The first read after
/// the update makes them ([`migrate_search_shortcuts`]). Unedited
/// built-in addresses follow the interface language as it is now.
pub fn search_shortcuts() -> SearchShortcuts {
    migrate_search_shortcuts();
    read_string(SEARCH_SHORTCUTS_KEY)
        .and_then(|json| SearchShortcuts::from_json(&json, resolved_language()))
        .unwrap_or_else(|| SearchShortcuts::stock(resolved_language()))
}

/// Saves the search shortcuts as JSON.
pub fn set_search_shortcuts(shortcuts: &SearchShortcuts) {
    write_string(SEARCH_SHORTCUTS_KEY, Some(&shortcuts.to_json()));
}

/// Makes the search shortcuts once, on the first run that has them: the
/// built-ins plus one shortcut for each custom engine's keyword, then
/// writes the engines again without their keywords. Does nothing once the
/// shortcuts are stored, so it runs at launch and before any write of
/// the engines, and never twice.
pub fn migrate_search_shortcuts() {
    if read_string(SEARCH_SHORTCUTS_KEY).is_some() {
        return;
    }
    let stored_engines = read_string(CUSTOM_SEARCH_ENGINES_KEY);
    let keywords = crate::model::search_engine::legacy_keywords(stored_engines.as_deref());
    let mut new_uuid = || objc2_foundation::NSUUID::new().UUIDString().to_string();
    let shortcuts = SearchShortcuts::migrated(&keywords, resolved_language(), &mut new_uuid);
    set_search_shortcuts(&shortcuts);
    if stored_engines.is_some() {
        let engines = search_engines();
        write_string(CUSTOM_SEARCH_ENGINES_KEY, Some(&engines.custom_json()));
    }
}

/// Which proxy private windows open with (decision 61a): the shared
/// store's or a container's, by scope; `None` (the default) for none.
/// The choice names the source rather than copying it, so a later change
/// to that proxy is followed; when the source loses its proxy, the choice
/// is cleared ([`forget_lost_private_window_proxy`]).
pub fn private_window_proxy_source() -> Option<ProxyScope> {
    read_string(PRIVATE_WINDOW_PROXY_KEY).map(|code| ProxyScope::from_code(&code))
}

/// Saves the private windows' proxy choice; `None` removes the key.
pub fn set_private_window_proxy_source(source: Option<&ProxyScope>) {
    write_string(PRIVATE_WINDOW_PROXY_KEY, source.map(ProxyScope::code));
}

/// Clears the private-window proxy choice when its source has no proxy
/// in `containers` (decision 63/2). Called by [`set_containers`], and at
/// launch with the stored containers, so a choice whose source went away
/// in an earlier version is cleared as well.
pub fn forget_lost_private_window_proxy(containers: &crate::model::containers::Containers) {
    let Some(source) = private_window_proxy_source() else {
        return;
    };
    if containers.private_proxy_source_kept(Some(source)).is_none() {
        set_private_window_proxy_source(None);
    }
}

/// The proxy private windows open with, and the scope whose Keychain
/// item holds its password: the chosen source's proxy as it is now, or
/// `None` when nothing is chosen or the source lost its proxy.
pub fn private_window_proxy() -> Option<(ProxyScope, crate::model::proxies::Proxy)> {
    let source = private_window_proxy_source()?;
    let proxy = containers().proxy(&source)?.clone();
    Some((source, proxy))
}

/// Whether sites may ask for the location (decision 31). Off by default:
/// every location request is refused without asking.
pub fn location_requests_allowed() -> bool {
    read_string(LOCATION_REQUESTS_KEY).is_some_and(|value| value == "ask")
}

/// Saves whether sites may ask for the location.
pub fn set_location_requests_allowed(allowed: bool) {
    write_string(
        LOCATION_REQUESTS_KEY,
        Some(if allowed { "ask" } else { "deny" }),
    );
}

/// Every remembered permission answer (camera, microphone, location,
/// downloads), sorted by site.
pub fn media_permissions() -> Vec<site_permissions::Entry> {
    let mut entries: Vec<_> = read_site_permissions()
        .iter()
        .filter_map(|(name, value)| site_permissions::parse_entry(name, value))
        .collect();
    entries.sort_by(|left, right| left.site.cmp(&right.site));
    entries
}

/// Saves `level` for `site`; actual size removes the entry.
pub fn set_page_zoom(site: &str, level: f64) {
    let mut entries = read_string_map(PAGE_ZOOM_KEY);
    entries.retain(|(name, _)| name != site);
    if (level - crate::model::zoom::ACTUAL_SIZE).abs() > f64::EPSILON {
        entries.push((site.to_string(), format!("{level}")));
    }
    write_string_map(PAGE_ZOOM_KEY, &entries);
}

/// Reads a dictionary of strings stored under `key`.
fn read_string_map(key: &str) -> Vec<(String, String)> {
    let Some(saved) =
        NSUserDefaults::standardUserDefaults().dictionaryForKey(&NSString::from_str(key))
    else {
        return Vec::new();
    };
    saved
        .allKeys()
        .iter()
        .filter_map(|name| {
            let value = saved.objectForKey(&name)?;
            let value = value.downcast_ref::<NSString>()?.to_string();
            Some((name.to_string(), value))
        })
        .collect()
}

/// Replaces the dictionary of strings stored under `key`.
fn write_string_map(key: &str, entries: &[(String, String)]) {
    let names: Vec<Retained<NSString>> = entries
        .iter()
        .map(|(name, _)| NSString::from_str(name))
        .collect();
    let values: Vec<Retained<NSString>> = entries
        .iter()
        .map(|(_, value)| NSString::from_str(value))
        .collect();
    let name_references: Vec<&NSString> = names.iter().map(|name| &**name).collect();
    let dictionary = NSDictionary::from_retained_objects(&name_references, &values);
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&dictionary), &NSString::from_str(key));
    }
}

/// Whether the user turned tracker and ad blocking off for `site` (a key
/// from `content_blocking::site_key`).
pub fn is_protection_disabled_for(site: &str) -> bool {
    protection_disabled_sites()
        .iter()
        .any(|entry| entry == site)
}

/// Turns blocking off (`disabled = true`) or back on for `site`.
pub fn set_protection_disabled_for(site: &str, disabled: bool) {
    let mut sites = protection_disabled_sites();
    sites.retain(|entry| entry != site);
    if disabled {
        sites.push(site.to_string());
        sites.sort();
    }
    let values: Vec<_> = sites.iter().map(|site| NSString::from_str(site)).collect();
    let array = NSArray::from_retained_slice(&values);
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&array),
            &NSString::from_str(PROTECTION_DISABLED_SITES_KEY),
        );
    }
}

/// Sites with tracker and ad blocking turned off, sorted.
pub fn protection_disabled_sites() -> Vec<String> {
    NSUserDefaults::standardUserDefaults()
        .stringArrayForKey(&NSString::from_str(PROTECTION_DISABLED_SITES_KEY))
        .map(|sites| sites.iter().map(|site| site.to_string()).collect())
        .unwrap_or_default()
}

/// A switch that is on unless "off" is stored under `key`: nothing
/// stored (a new install) or anything else reads as on.
fn switch_on_unless_off(key: &str) -> bool {
    read_string(key).is_none_or(|value| value != "off")
}

/// A switch that is off unless "on" is stored under `key`: nothing
/// stored (a new install) or anything else reads as off.
fn switch_off_unless_on(key: &str) -> bool {
    read_string(key).is_some_and(|value| value == "on")
}

/// Stores a switch as "on" or "off", readable with `defaults read`.
fn write_switch(key: &str, on: bool) {
    write_string(key, Some(if on { "on" } else { "off" }));
}

/// The string stored under `key`; `None` when there is none, or the
/// value is not a string.
fn read_string(key: &str) -> Option<String> {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(key))
        .map(|value| value.to_string())
}

/// Writes `value`, or removes the key when `value` is `None`.
fn write_string(key: &str, value: Option<&str>) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(key);
    match value {
        Some(value) => unsafe { defaults.setObject_forKey(Some(&NSString::from_str(value)), &key) },
        None => defaults.removeObjectForKey(&key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new install, and anyone who never touched the switches, blocks
    /// with ads and trackers on (decisions 28 and 87/2A).
    #[test]
    fn blocking_defaults_to_on_with_ads_and_trackers() {
        assert!(protection_enabled_from(None));
        assert!(protection_enabled_from(Some("on")));
        assert!(!protection_enabled_from(Some("off")));
        assert_eq!(
            catalog::categories_from_stored(None),
            vec![Category::Ads, Category::Trackers]
        );
    }

    #[test]
    fn history_retention_codes_round_trip() {
        for choice in HistoryRetention::CHOICES {
            assert_eq!(HistoryRetention::from_code(&choice.code()), Some(choice));
        }
        assert_eq!(HistoryRetention::from_code("0"), None);
        assert_eq!(HistoryRetention::from_code("soon"), None);
    }
}
