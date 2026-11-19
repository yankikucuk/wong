//! English interface strings. Follows Apple's macOS menu wording.

use super::Text;

/// The English string for `key`; the exhaustive `match` makes a missing
/// string a compile error.
pub fn text(key: Text) -> &'static str {
    match key {
        Text::MenuAbout => "About wong",
        Text::MenuLanguage => "Language",
        Text::MenuLanguageSystem => "Use System Language",
        Text::MenuHide => "Hide wong",
        Text::MenuHideOthers => "Hide Others",
        Text::MenuShowAll => "Show All",
        Text::MenuQuit => "Quit wong",

        Text::MenuFile => "File",
        Text::MenuNewTab => "New Tab",
        Text::MenuNewWindow => "New Window",
        Text::MenuNewPrivateWindow => "New Private Window",
        Text::MenuOpenLocation => "Open Location…",
        Text::MenuOpenFile => "Open File…",
        Text::MenuCloseOtherTabs => "Close Other Tabs",
        Text::MenuUseSelectionForFind => "Use Selection for Find",
        Text::MenuReloadFromOrigin => "Reload From Origin",
        Text::MenuStartPage => "Start Page",
        Text::MenuCommands => "Commands…",
        Text::MenuSplitWithPreviousTab => "Split With Previous Tab",
        Text::MenuNextPane => "Next Pane",
        Text::MenuPreviousPane => "Previous Pane",
        Text::MenuSearchTabs => "Search Tabs…",
        Text::MenuMoveTabLeft => "Move Tab Left",
        Text::MenuMoveTabRight => "Move Tab Right",
        Text::MenuClearTabs => "Clear Tabs",
        Text::SidebarClear => "Clear",
        Text::SidebarClearTip => {
            "Close this workspace's unpinned tabs. Reopen Closed Tab brings them back."
        }
        Text::SidebarWorkspaces => "Workspaces",
        Text::MenuLinkHints => "Click with the Keyboard",
        Text::MenuFocusNextArea => "Move Focus to Next Area",
        Text::MenuFocusPreviousArea => "Move Focus to Previous Area",
        Text::MenuCloseTab => "Close Tab",
        Text::MenuCloseWindow => "Close Window",

        Text::MenuEdit => "Edit",
        Text::MenuUndo => "Undo",
        Text::MenuRedo => "Redo",
        Text::MenuCut => "Cut",
        Text::MenuCopy => "Copy",
        Text::MenuPaste => "Paste",
        Text::MenuSelectAll => "Select All",

        Text::MenuView => "View",
        Text::MenuReloadPage => "Reload Page",
        Text::MenuTabsOnTop => "Tabs on Top",
        Text::MenuTabsInSidebar => "Tabs in Sidebar",
        Text::MenuToggleSidebar => "Show or Hide Sidebar",
        Text::MenuEnterFullScreen => "Enter Full Screen",

        Text::MenuHistory => "History",
        Text::MenuBack => "Back",
        Text::MenuForward => "Forward",

        Text::MenuWindow => "Window",
        Text::MenuMinimize => "Minimize",
        Text::MenuZoom => "Zoom",
        Text::MenuNextTab => "Show Next Tab",
        Text::MenuPreviousTab => "Show Previous Tab",

        Text::ToolbarBack => "Back",
        Text::ToolbarForward => "Forward",
        Text::ToolbarReload => "Reload",
        Text::ToolbarAddress => "Address",
        Text::ToolbarNewTab => "New Tab",
        Text::AddressPlaceholder => "Search or enter address",
        Text::PrivateWindowTitleSuffix => "Private",
        Text::PrivateWindowLabel => "Private",

        Text::ToolbarProtection => "Protection",
        Text::ProtectionOn => "Content blocking is on",
        Text::ProtectionPartlyUnavailable => {
            "Content blocking is on; some categories could not be used"
        }
        Text::ProtectionOffForSite => "Protection is off for this site",
        Text::ProtectionStarting => "Protection is starting…",
        Text::ProtectionUnavailable => "Protection could not start",
        Text::ProtectionTurnOffForSite => "Turn Off for {site}",
        Text::ProtectionTurnOnForSite => "Turn On for {site}",
        Text::ProtectionNoSite => "Open a page to manage protection",

        Text::MenuShowAllHistory => "Show All History",
        Text::MenuClearHistory => "Clear History…",
        Text::MenuRecentlyVisited => "Recently Visited",
        Text::MenuBookmarks => "Bookmarks",
        Text::MenuAddBookmark => "Add Bookmark…",
        Text::MenuShowBookmarks => "Show All Bookmarks",
        Text::MenuBookmarksEmpty => "No Bookmarks",
        Text::AddBookmarkTitle => "Add Bookmark",
        Text::AddBookmarkName => "Name",
        Text::AddBookmarkFolder => "Folder",
        Text::AddBookmarkTopLevel => "Bookmarks",
        Text::DialogAdd => "Add",
        Text::DialogCancel => "Cancel",
        Text::DialogClear => "Clear",
        Text::ClearHistoryTitle => "Clear History",
        Text::ClearHistoryMessage => {
            "Removes what you tick, for the chosen period, from this Mac. Bookmarks are kept."
        }
        Text::ClearHistoryLastHour => "The Last Hour",
        Text::ClearHistoryToday => "Today",
        Text::ClearHistoryTodayAndYesterday => "Today and Yesterday",
        Text::ClearHistoryAll => "All Time",
        Text::HistoryPageTitle => "History",
        Text::HistoryPageSearch => "Search history",
        Text::HistoryPageEmpty => {
            "Pages you visit appear here. Private windows are never recorded."
        }
        Text::HistoryPageNoResults => "No matching pages",
        Text::HistoryPageToday => "Today",
        Text::HistoryPageYesterday => "Yesterday",
        Text::BookmarksPageTitle => "Bookmarks",
        Text::BookmarksPageEmpty => "Add a bookmark with ⌘D.",
        Text::BookmarksPageNewFolder => "New Folder",
        Text::BookmarksPageUntitledFolder => "Untitled Folder",
        Text::BookmarksPageRename => "Rename",
        Text::BookmarksPageDeleteFolderConfirm => "Delete this folder and everything in it?",
        Text::PageDelete => "Delete",

        Text::ToolbarReader => "Reader",
        Text::MenuShowReader => "Show Reader",
        Text::MenuHideReader => "Hide Reader",
        Text::ToolbarDownloads => "Downloads",
        Text::DownloadPreparing => "Preparing…",
        Text::DownloadFailed => "Failed",
        Text::DownloadCancel => "Cancel Download",
        Text::DownloadsShowFolder => "Show Downloads folder",
        Text::DownloadsClear => "Clear list",

        Text::MenuSettings => "Settings…",
        Text::SettingsGeneral => "General",
        Text::SettingsPrivacy => "Privacy",
        Text::SettingsTabsTop => "On top",
        Text::SettingsTabsSidebar => "In the sidebar",
        Text::SettingsLanguage => "Language:",
        Text::SettingsHistory => "Keep history:",
        Text::RetentionOneDay => "One day",
        Text::RetentionOneWeek => "One week",
        Text::RetentionThirtyDays => "30 days",
        Text::RetentionOneYear => "One year",
        Text::RetentionForever => "Forever",
        Text::SettingsHistoryNote => "Private windows are never recorded.",
        Text::SettingsProtectionOff => "Protection off:",
        Text::SettingsNoSites => "No sites",
        Text::SettingsTurnProtectionOn => "Turn On",
        Text::SettingsWebsiteData => "Website data:",
        Text::SettingsClearWebsiteData => "Remove All Website Data…",
        Text::SettingsClearWebsiteDataNote => {
            "Cookies, caches and site storage. You will be signed out of websites."
        }
        Text::ClearWebsiteDataTitle => "Remove all website data?",
        Text::DialogRemove => "Remove",

        Text::DialogOK => "OK",
        Text::PageDialogFrom => "From {site}",

        Text::ProtectionStartingTitle => "Getting protection ready",
        Text::ProtectionStartingDetail => {
            "The page opens as soon as blocking is ready. This happens once after an update, or when a category is used for the first time."
        }

        Text::ProtectionOffEverywhere => "Content blocking is off",
        Text::ProtectionTurnOnEverywhere => "Turn On Protection",
        Text::SettingsBlockTrackers => "Block unwanted content",
        Text::SettingsProtectionNote => {
            "The switch for every category below. While off, pages load without blocking and nothing is prepared."
        }

        Text::SettingsBlockingSection => "Content blocking",
        Text::SettingsBlockingCategoriesNote => {
            "Turning a category on or off applies at once. One used for the first time is prepared first; pages wait for it."
        }
        Text::CategoryAds => "Ads",
        Text::CategoryAdsNote => "Ads and ad servers (EasyList).",
        Text::CategoryTrackers => "Trackers",
        Text::CategoryTrackersNote => {
            "Scripts and pixels that follow you across sites (EasyPrivacy)."
        }
        Text::CategoryCookieNotices => "Cookie notices",
        Text::CategoryCookieNoticesNote => {
            "Hides cookie banners without answering them; a few sites then stop scrolling (EasyList Cookie)."
        }
        Text::CategorySocialWidgets => "Social widgets",
        Text::CategorySocialWidgetsNote => {
            "Share buttons and embedded social media feeds (Fanboy Social)."
        }
        Text::CategoryAnnoyances => "Annoyances",
        Text::CategoryAnnoyancesNote => {
            "Newsletter pop-ups, notification prompts, chat widgets and the like (EasyList)."
        }
        Text::CategoryTurkish => "Turkish sites",
        Text::CategoryTurkishNote => "Ads on Turkish-language sites (AdGuard Turkish).",
        Text::CategoryYouTubeAds => "YouTube ads",
        Text::CategoryYouTubeAdsNote => {
            "Video ads, ad cards and ad requests on youtube.com (wong's own rules and script)."
        }
        Text::SettingsYouTubeAdsNote => {
            "YouTube changes how ads are served often; if videos stop playing, turn this off. It only works on youtube.com."
        }
        Text::ListYouTubeAdsName => "YouTube ads rules and script",
        Text::ListUpdatedWithWong => "Written for wong · updated with wong, not by Update Lists",
        Text::CategoryPreparing => "Getting ready…",
        Text::CategoryUpdating => "Updating…",
        Text::CategoryUnavailable => "Could not be used: {reason}",
        Text::ProtectionPreparingCategory => "Getting “{category}” ready",
        Text::SettingsFilterLists => "Filter lists",
        Text::SettingsUpdateLists => "Update Lists",
        Text::SettingsUpdateAllLists => "Update All Lists",
        Text::SettingsUseBundledLists => "Use Bundled Lists",
        Text::SettingsListsChecking => "Checking the lists…",
        Text::SettingsListsLastCheck => "Last checked {date}",
        Text::SettingsListsNeverChecked => {
            "Never checked; the lists that came with wong are in use."
        }
        Text::SettingsUpdateListsNothingInUse => {
            "Update Lists is off: YouTube ads, the only category on, has no list to fetch."
        }
        Text::SettingsListsPrivacyNote => {
            "Each list's server sees your IP address and the time, your network sees the servers' names, and which lists you fetch shows the categories you use; nothing is downloaded unless you press the button."
        }
        Text::SettingsListsLicenceNote => {
            "AdGuard Turkish is under the GPL-3.0; its text ships with wong, in Contents/Resources/FilterLists."
        }
        Text::SettingsListHomepage => "Homepage",
        Text::ListVersion => "version {version}",
        Text::ListModified => "modified {date}",
        Text::ListBundled => "bundled {date}",
        Text::ListUpdatedCopy => "updated copy in use",
        Text::ListResultUpdated => "Updated",
        Text::ListResultUpToDate => "Up to date",
        Text::ListResultNotKept => "Updated until wong quits, but it could not be saved: {reason}",
        Text::ListResultRefused => "Kept the previous copy: {reason}",
        Text::RefusalNoAnswer => "the server did not answer",
        Text::RefusalStatus => "the server answered {status}",
        Text::RefusalTooLarge => "larger than {size}",
        Text::RefusalNotTextFile => "not a text file",
        Text::RefusalWrongHeader => "its header is not this list's",
        Text::RefusalFilterCount => "{found} filters instead of about {bundled}",
        Text::RefusalTooManyRules => "{rules} rules do not fit WebKit's lists",
        Text::RefusalWholeSiteExceptions => {
            "it adds {count} exceptions that turn blocking off for whole sites"
        }
        Text::RefusalCompile => "WebKit could not compile it ({message})",
        Text::SiteBlockingCategories => "Blocking",

        Text::ErrorOfflineTitle => "You're offline",
        Text::ErrorOfflineDetail => "Check your Wi-Fi or network connection, then try again.",
        Text::ErrorHostTitle => "Can't find this site",
        Text::ErrorHostDetail => "No server answers to {site}; check the address for typos.",
        Text::ErrorTimeoutTitle => "The site took too long to answer",
        Text::ErrorTimeoutDetail => "{site} may be busy or down; try again in a moment.",
        Text::ErrorSecureTitle => "Can't connect securely",
        Text::ErrorSecureDetail => {
            "wong couldn't verify the identity of {site}, so it didn't open the page."
        }
        Text::ErrorHttpOnlyTitle => "This site has no secure connection",
        Text::ErrorHttpOnlyDetail => {
            "{site} was asked for over plain http, where others on the network can read and change what you see and send, so wong has sent it nothing."
        }
        Text::ErrorOpenAnyway => "Open Anyway",
        Text::ErrorShowCertificate => "Show Certificate",
        Text::CertificateShow => "Show Certificate…",
        Text::CertificateChain => "Certificates",
        Text::CertificateName => "Name",
        Text::CertificateOrganization => "Organisation",
        Text::CertificateIssuer => "Issued by",
        Text::CertificateValidFrom => "Valid from",
        Text::CertificateValidUntil => "Valid until",
        Text::CertificateFingerprint => "SHA-256 fingerprint",
        Text::CertificateUnnamed => "Unnamed certificate",
        Text::CertificateNotStated => "Not stated",
        Text::CertificateHint => {
            "This is what the server sent. A certificate macOS does not trust cannot be accepted here."
        }
        Text::CertificateProblemExpired => "The site's certificate expired on {date}.",
        Text::CertificateProblemNotYetValid => {
            "The site's certificate is not valid before {date}. Check this Mac's date and time."
        }
        Text::CertificateProblemWrongHost => "The certificate is for other sites, not for {site}.",
        Text::CertificateProblemSelfSigned => {
            "The site issued its certificate itself; no authority this Mac trusts vouches for it."
        }
        Text::CertificateProblemUntrustedIssuer => {
            "The certificate's issuer is not one this Mac trusts."
        }
        Text::CertificateProblemUnverified => "macOS could not verify the site's certificate.",
        Text::CertificateMissingNotSecureAnswer => {
            "No certificate arrived: something answered without a secure connection, such as a filter on this network or a server with an outdated protocol."
        }
        Text::CertificateMissingEndedEarly => {
            "No certificate arrived: the connection ended before the server sent one."
        }
        Text::ErrorOpenAnywayNote => {
            "Open Anyway lets {site} open without encryption until you quit wong; in a private window, until that window closes."
        }
        Text::ErrorBlockedTitle => "Blocked by protection",
        Text::ErrorBlockedDetail => "{site} is on the tracker and ad lists wong blocks.",
        Text::ErrorBlockedTip => {
            "To open it anyway, turn protection off for the site you came from."
        }
        Text::ErrorGenericTitle => "Can't open this page",
        Text::ErrorGenericDetail => "Something went wrong while opening {site}.",
        Text::ErrorFileTitle => "wong can't show this file",
        Text::ErrorFileDetail => {
            "{site} is in a format wong can't show or play, but the app macOS uses for it can open it."
        }
        Text::ErrorOpenInDefaultApp => "Open in Default App",
        Text::SuggestSearchFor => "Search for “{query}”",
        Text::SuggestGoTo => "Go to {site}",
        Text::SuggestSearchSiteFor => "Search {name} for “{query}”",
        Text::SuggestOpenShortcutSite => "Open {name}",
        Text::SuggestSwitchToTab => "Switch to Tab",
        Text::SuggestOpenTabs => "Open tabs",
        Text::SuggestPages => "Bookmarks and history",
        Text::SuggestCommands => "Commands",
        Text::SuggestHintSelect => "select",
        Text::SuggestHintOpen => "open",
        Text::SuggestHintNewTab => "new tab",
        Text::SuggestHintClose => "close",
        Text::ErrorTipConnection => "Check that Wi-Fi or the cable is connected.",
        Text::ErrorTipVpn => "If a VPN or proxy is on, try turning it off.",
        Text::ErrorTipLater => "Try again in a moment.",
        Text::ErrorTipOtherSites => "See whether other sites open.",
        Text::ErrorRetry => "Try Again",
        Text::ErrorStoppedTitle => "This page stopped working",
        Text::ErrorStoppedDetail => {
            "The page on {site} ran into a problem and was stopped; your other tabs are not affected."
        }
        Text::ErrorReload => "Reload",
        Text::MenuStop => "Stop",

        Text::MenuFind => "Find…",
        Text::MenuFindNext => "Find Next",
        Text::MenuFindPrevious => "Find Previous",
        Text::FindPlaceholder => "Find on page",
        Text::FindDone => "Done",
        Text::FindNoMatches => "No matches",
        Text::FindMatchFound => "Found",
        Text::FindMatchOf => "Match {current} of {total}",
        Text::FindOneMatch => "{count} match",
        Text::FindMatches => "{count} matches",
        Text::FindMatchCase => "Match Case",

        Text::MenuZoomIn => "Zoom In",
        Text::MenuZoomOut => "Zoom Out",
        Text::MenuActualSize => "Actual Size",

        Text::MenuPrint => "Print…",
        Text::MenuExportPDF => "Export as PDF…",

        Text::MenuReopenClosedTab => "Reopen Closed Tab",

        Text::PermissionCamera => "{site} wants to use your camera.",
        Text::PermissionMicrophone => "{site} wants to use your microphone.",
        Text::PermissionCameraAndMicrophone => "{site} wants to use your camera and microphone.",
        Text::PermissionAllow => "Allow",
        Text::PermissionDeny => "Don't Allow",
        Text::PermissionRemember => "Remember my decision for this site",
        Text::SettingsSitePermissions => "Site permissions:",
        Text::SettingsCamera => "Camera",
        Text::SettingsMicrophone => "Microphone",
        Text::SettingsAllowed => "allowed",
        Text::SettingsDenied => "not allowed",
        Text::SettingsForget => "Forget",
        Text::SettingsSitePermissionsNote => "Sites ask each time unless you chose to remember.",

        Text::PermissionLocation => "{site} wants to use your location.",
        Text::PermissionThisPage => "This page",
        Text::PermissionDownloads => "Allow downloads from {site}?",
        Text::SettingsDownloadsName => "Downloads",
        Text::SiteDownloads => "Downloads",
        Text::SettingsLocation => "Location:",
        Text::SettingsLocationDeny => "Always refuse",
        Text::SettingsLocationAsk => "Ask",
        Text::SettingsLocationName => "Location",
        Text::PanelChoose => "Choose",

        Text::AuthTitle => "Log in to {site}",
        Text::AuthRealm => "The site says: “{realm}”",
        Text::AuthRetry => "The user name or password was not accepted. Try again.",
        Text::AuthInsecure => "This connection is not secure: the password is sent unencrypted.",
        Text::AuthUser => "User name",
        Text::AuthPassword => "Password",
        Text::AuthLogIn => "Log In",

        Text::SecurityNotSecure => "Not Secure",
        Text::SecurityTitle => "Your connection to {site} is not secure",
        Text::SecurityDetail => {
            "Anything you send to this page, such as passwords or card numbers, can be read by others on the network."
        }
        Text::SecurityPasswordDetail => {
            "This page has a password field. Don't enter a password here."
        }

        Text::SettingsSearchEngine => "Search engine:",
        Text::SettingsSearchEngines => "Your search engines:",
        Text::SettingsAddSearchEngine => "Add Search Engine…",
        Text::SettingsSearchEnginesNote => {
            "An engine you add can be the default search engine. To search a site with a word typed before or after your words, such as !w, add a search shortcut in Settings > Search. wong contacts an engine only when you search with it."
        }
        Text::SearchEngineNewTitle => "Add a search engine",
        Text::SearchEngineNewNote => {
            "The address must start with https:// and contain %s once, where your words go."
        }
        Text::SearchEngineName => "Name:",
        Text::SearchEngineAddress => "Address:",
        Text::SearchEngineAddressExample => "https://example.com/search?q=%s",
        Text::SearchEngineProblemName => "Give the engine a name of up to 40 characters.",
        Text::SearchEngineProblemNameTaken => "Another search engine already has this name.",
        Text::SearchEngineProblemHttps => {
            "The address must start with https://. Engines without a secure connection cannot be added."
        }
        Text::SearchEngineProblemAddress => {
            "The address needs a site after https:// and must not contain spaces or a user name."
        }
        Text::SearchEngineProblemNoPlaceholder => {
            "The address must contain %s where your search words go."
        }
        Text::SearchEngineProblemManyPlaceholders => "The address may contain %s only once.",
        Text::SearchEngineProblemPlaceholderInHost => {
            "%s must come after the site's name, so your words cannot choose the site."
        }

        Text::SettingsBlockAutoplay => "Don't start videos with sound by themselves",
        Text::SettingsAutoplayNote => {
            "Applies to new tabs, and to an open tab from its next page. Muted previews still play. A site can be set apart in View > Site Information…."
        }
        Text::SettingsDensity => "Density:",
        Text::SettingsDensityAiry => "Airy",
        Text::SettingsHideSidebar => "Hiding the sidebar:",
        Text::SettingsControlTab => "⌃Tab:",
        Text::SettingsControlTabRecent => "Recently used tabs",
        Text::SettingsControlTabOrder => "Tabs in order",
        Text::SettingsHideSidebarFully => "Hides it completely",
        Text::SettingsHideSidebarToRail => "Leaves an icon rail",
        Text::SettingsDensityCompact => "Compact",
        Text::SettingsDensityNote => {
            "Compact fits more tabs. Open windows change fully once reopened."
        }
        Text::SettingsFormatJson => "Show JSON formatted",
        Text::SettingsFormatJsonNote => {
            "JSON from websites and files is shown as a readable tree. Raw shows the original text."
        }
        Text::JsonFormatted => "Formatted",
        Text::JsonRaw => "Raw",
        Text::JsonFilter => "Filter",
        Text::JsonFilterHint => "⌘F to filter",
        Text::JsonOneKey => "{count} key",
        Text::JsonKeys => "{count} keys",
        Text::JsonOneItem => "{count} item",
        Text::JsonItems => "{count} items",
        Text::JsonCopiedPath => "Path copied",
        Text::JsonInvalid => "This JSON has an error:",

        Text::MenuImportBookmarks => "Import Bookmarks…",
        Text::MenuExportBookmarks => "Export Bookmarks…",
        Text::ImportedFolderName => "Imported Bookmarks",
        Text::ImportDoneTitle => "{count} bookmarks imported",
        Text::ImportDoneDetail => "They are in the “{folder}” folder.",
        Text::ImportNothingTitle => "No bookmarks found",
        Text::ImportNothingDetail => {
            "Choose a bookmarks file (HTML) exported from Safari, Chrome or Firefox."
        }
        Text::ExportFileName => "wong Bookmarks.html",

        Text::ExtensionInstallTitle => "Add “{name}”?",
        Text::ExtensionInstallPermissions => "It asks for: {permissions}",
        Text::ExtensionInstallSites => "It can read and change: {sites}",
        Text::ExtensionInstallNone => "It asks for no permissions.",
        Text::ExtensionAdd => "Add",
        Text::ExtensionLoadFailed => "This extension could not be loaded",
        Text::ExtensionPermissionRequest => "“{name}” asks for more access: {items}",
        Text::SettingsAddExtension => "Add Extension…",
        Text::SettingsNoExtensions => "No extensions",
        Text::SettingsRemove => "Remove",
        Text::SettingsExtensionOptions => "Options…",
        Text::SettingsExtensionsNote => {
            "A folder or .zip with a manifest.json (a Chrome or Firefox extension). Extensions never run in private windows."
        }
        Text::SettingsExtensionBackgroundAsPage => "Background as a page",
        Text::SettingsExtensionBackgroundAsPageNote => {
            "Background runs as a page (WebKit workaround)"
        }
        Text::SettingsExtensionBackgroundAsPageOff => {
            "Off: the background runs as a service worker, where a WebSocket stops the extension."
        }
        Text::SettingsExtensionBackgroundKept => {
            "Background stays a service worker: it uses {features}"
        }

        Text::NewTabTitle => "New Tab",
        Text::CloseTab => "Close Tab",
        Text::MenuPinTab => "Pin Tab",
        Text::MenuRenameTab => "Rename Tab",
        Text::MenuSleepTab => "Put Tab to Sleep",
        Text::StartFavourites => "Favourites",
        Text::StartEmptyTitle => "Make this page yours",
        Text::StartEmptyBody => {
            "Bookmark the sites you visit most (⌘D) and they appear here as favourites. Customise can add the sites you visited lately."
        }
        Text::StartRecentlyVisited => "Recently visited",
        Text::StartCustomise => "Customise",
        Text::StartSearchShortcuts => "Search shortcuts",
        Text::StartPrivateBody => {
            "Pages you open here are not added to history, and their cookies and site data are forgotten when the window closes."
        }
        Text::MenuFocusMode => "Focus Mode",
        Text::MenuWelcome => "Welcome to wong…",
        Text::WelcomeWindowTitle => "Welcome",
        Text::WelcomePageOf => "{page} of {count}",
        Text::WelcomeBack => "Back",
        Text::WelcomeNext => "Next",
        Text::WelcomeDone => "Get Started",
        Text::WelcomeTitle => "Welcome to wong",
        Text::WelcomeIntro => {
            "A calm, fast browser that keeps to itself: no telemetry, trackers and ads blocked, and nothing leaves your Mac unless you ask. A few choices and you are ready."
        }
        Text::WelcomeLayoutTitle => "Where should tabs go?",
        Text::WelcomeLayoutBody => "You can change this any time in Settings > Tabs.",
        Text::WelcomeSidebar => "In the sidebar",
        Text::WelcomeTop => "On top",
        Text::WelcomeBringTitle => "Bring your things",
        Text::WelcomeBringBody => {
            "Import bookmarks exported from another browser as an HTML file, and make wong the browser that opens links."
        }
        Text::WelcomeImportBookmarks => "Import Bookmarks…",
        Text::WelcomeBookmarksRow => "Bookmarks from another browser",
        Text::WelcomeDefaultRow => "Default browser",
        Text::WelcomeTipsTitle => "Good to know",
        Text::WelcomeTipsBody => "A few things that make wong yours.",
        Text::WelcomeTipCommands => {
            "⌘T or ⌘L opens the address bar: type an address, a search or a command."
        }
        Text::WelcomeTipSwitch => "⌃Tab goes back to the tab you were just on.",
        Text::WelcomeTipGlance => "⌥-click a link to preview it without leaving the page.",
        Text::WelcomeSkip => "Skip",
        Text::MenuImportShared => "Import…",
        Text::MenuExportWorkspace => "Export Workspace…",
        Text::MenuExportSplitView => "Export Split View…",
        Text::ShareExportFolder => "Export Folder…",
        Text::ShareExportBoost => "Export…",
        Text::ShareSplitViewName => "Split View",
        Text::ShareFailed => "The file could not be saved.",
        Text::ShareTooNew => "This file comes from a newer wong.",
        Text::ShareUnreadable => "This is not a wong share file.",
        Text::ShareNotInPrivate => {
            "Workspaces and Boosts can only be imported in a standard window."
        }
        Text::ShareImportWorkspace => "Import the workspace “{name}” with {count} tabs?",
        Text::ShareImportFolder => "Import the folder “{name}” with {count} tabs?",
        Text::ShareImportSplit => "Open a split view of {count} tabs?",
        Text::ShareImportBoost => "Apply the Boost for {name} ({count} hidden elements)?",
        Text::ShareImportNote => {
            "Only web addresses, names and looks are imported. Pages open as new tabs."
        }
        Text::ShareImport => "Import",
        Text::MenuSiteInformation => "Site Information…",
        Text::SitePopUps => "Pop-up windows",
        Text::SiteAutoplay => "Autoplay with sound",
        Text::SiteJavaScript => "JavaScript",
        Text::SiteAsInSettings => "As in Settings",
        Text::SiteSwitchedOn => "On",
        Text::SiteSwitchedOff => "Off",
        Text::PermissionPopUp => "Allow {site} to open a pop-up window?",
        Text::SettingsMinimumFontSize => "Minimum font size:",
        Text::SettingsMinimumFontOff => "Off",
        Text::SettingsMinimumFontPoints => "{points} pt",
        Text::SettingsMinimumFontNote => {
            "Web pages never show text smaller than this. Open tabs follow at once."
        }
        Text::SettingsSiteSettings => "Site settings:",
        Text::SettingsSiteSettingsNote => {
            "Pop-up windows, autoplay, JavaScript and zoom are set per site in View > Site Information…. Private windows keep their own until they close."
        }
        Text::SiteSecure => "Secure connection",
        Text::SiteNotSecure => "Connection is not secure",
        Text::SiteBlockTrackers => "Block content on this site",
        Text::SiteCamera => "Camera",
        Text::SiteMicrophone => "Microphone",
        Text::SiteLocation => "Location",
        Text::SiteAllowed => "Allowed",
        Text::SiteZoom => "Zoom",
        Text::SiteZoomValue => "{percent} %",
        Text::SiteTrackers => "Trackers and ads",
        Text::SiteOtherCookies => "Cookies from other sites",
        Text::SiteCameraAndMicrophone => "Camera and microphone",
        Text::SiteBlocked => "Blocked",
        Text::SiteNotBlocked => "Not blocked",
        Text::SiteAsks => "Ask each time",
        Text::SiteBoost => "Boost this site…",
        Text::SiteBrokenHint => "Site looks broken? Turn the switch off for this site.",
        Text::SiteResetZoom => "Reset",
        Text::SiteRemoveData => "Remove cookies and data…",
        Text::SiteRemoveDataTitle => "Remove cookies and data of {site}?",
        Text::SiteRemoveDataNote => {
            "You will be signed out of this site in this workspace's cookie jar. The page reloads."
        }
        Text::MenuShowLibrary => "Show Library",
        Text::LibraryDownloads => "Downloads",
        Text::LibraryHistory => "History",
        Text::LibraryBookmarks => "Bookmarks",
        Text::LibraryBackToTabs => "Back to Tabs",
        Text::LibrarySearchHistory => "Search history",
        Text::LibraryNoDownloads => "No downloads in this session.",
        Text::LibraryNoHistory => "Nothing found.",
        Text::LibraryNoBookmarks => "No bookmarks yet.",
        Text::LibraryFinished => "Finished — click to show in Finder",
        Text::MenuWorkspaceTheme => "Workspace Theme…",
        Text::ThemeTitle => "Theme: {name}",
        Text::ThemeColorCount => "Colours",
        Text::ThemeStrength => "Strength",
        Text::ThemeNone => "No theme",
        Text::MenuAddToEssentials => "Add to Essentials",
        Text::MenuRemoveFromEssentials => "Remove from Essentials",
        Text::MenuGoToPinnedHome => "Back to Pinned Page",
        Text::GitHubRevoke => "Revoke on GitHub…",
        Text::SettingsGitHub => "GitHub:",
        Text::GitHubNotConfigured => "Signing in to GitHub is not set up in this build yet.",
        Text::GitHubSignIn => "Sign In to GitHub…",
        Text::GitHubFailed => "Signing in did not finish (denied, expired or offline).",
        Text::GitHubEnterCode => {
            "Enter this code on GitHub to let wong read your issues and pull requests:"
        }
        Text::GitHubCopyAndOpen => "Copy Code and Open GitHub",
        Text::GitHubSignedInAs => "Signed in as {login}.",
        Text::GitHubChooseRepositories => "Choose Repositories…",
        Text::GitHubSignOut => "Sign Out",
        Text::GitHubNote => {
            "Lets live folders show private repositories. wong may only read issues, pull requests and repository names, only in the repositories you choose. The token stays in your Keychain and goes only to api.github.com. To revoke it, use GitHub's Settings > Applications."
        }
        Text::SettingsPaneShortcuts => "Shortcuts",
        Text::SettingsShortcutRecording => "Type shortcut…",
        Text::SettingsShortcutChange => "Change shortcut",
        Text::SettingsShortcutReset => "Back to built-in shortcut",
        Text::SettingsShortcutResetAll => "Reset All Shortcuts",
        Text::SettingsShortcutSearch => "Search commands or keys",
        Text::SettingsShortcutFilterAll => "All commands",
        Text::SettingsShortcutFilterChanged => "Changed",
        Text::SettingsShortcutFilterUnassigned => "Without a shortcut",
        Text::SettingsShortcutApplyPreset => "Apply",
        Text::SettingsShortcutPresetWong => "wong (Safari)",
        Text::SettingsShortcutPresetConfirm => "Replace your shortcuts with the {preset} set?",
        Text::SettingsShortcutExport => "Export…",
        Text::SettingsShortcutImport => "Import…",
        Text::SettingsShortcutImportFailed => "This file is not a wong shortcuts file.",
        Text::SettingsShortcutConflict => {
            "{shortcut} is used by {command}. Press it again to move it here, or Esc to cancel."
        }
        Text::SettingsShortcutAddExtra => "Add another shortcut",
        Text::SettingsShortcutRemoveExtra => "Remove {shortcut}",
        Text::SettingsShortcutNoMatch => "No command matches.",
        Text::MenuHelp => "Help",
        Text::MenuKeyboardShortcuts => "Keyboard Shortcuts",
        Text::MenuShowCrashLogs => "Show Crash Logs",
        Text::CrashNoticeTitle => "wong quit unexpectedly",
        Text::CrashNoticeMessage => {
            "A crash log was saved on this Mac. It lists what wong was doing and the sites open, by name only. Nothing was sent anywhere."
        }
        Text::CrashNoticeShow => "Show Crash Log",
        Text::CrashNoticeLater => "Not Now",
        Text::SettingsShortcutsNote => {
            "Click a shortcut, then press the new keys (with ⌘ or ⌃, or an F-key). Delete removes it, Esc cancels. Changed commands are bold."
        }
        Text::MenuZapElements => "Zap Elements…",
        Text::MenuShowZappedElements => "Show Hidden Elements",
        Text::ZapHint => "Click something to hide it on this site. Esc to finish.",
        Text::MenuBoostSite => "Boost Site…",
        Text::BoostTitle => "Boost {site}",
        Text::BoostFont => "Font",
        Text::BoostFontPage => "Site's own",
        Text::BoostFontSystem => "System",
        Text::BoostFontSerif => "Serif",
        Text::BoostFontMonospaced => "Monospaced",
        Text::BoostBrightness => "Brightness",
        Text::BoostContrast => "Contrast",
        Text::BoostSaturation => "Saturation",
        Text::BoostInvert => "Invert colours",
        Text::BoostCss => "Your own CSS",
        Text::BoostNote => {
            "Applies to this site in every window and is saved. Your CSS applies when you leave the field."
        }
        Text::BoostReset => "Reset",
        Text::SettingsSiteLooks => "Site looks:",
        Text::SettingsBoosted => "Boost",
        Text::SettingsZappedCount => "{count} hidden",
        Text::SettingsSiteLooksNote => {
            "Change a site's look with View > Boost Site…, or hide parts of it with View > Zap Elements…."
        }
        Text::SettingsTabLayout => "Layout:",
        Text::SettingsCookieJars => "Cookie jars:",
        Text::SettingsInstalledExtensions => "Installed:",
        Text::SettingsPaneTabs => "Tabs",
        Text::SettingsPaneWebsites => "Websites",
        Text::SettingsPaneContainers => "Containers",
        Text::SettingsPaneExtensions => "Extensions",
        Text::MenuNewLiveFolder => "New Live Folder…",
        Text::LiveFolderNewTitle => "New Live Folder",
        Text::LiveFolderNewMessage => {
            "wong will fetch this address itself every 30 minutes, without cookies, and list it in Settings > Privacy."
        }
        Text::LiveFolderKind => "Source:",
        Text::LiveFolderAddress => "Address:",
        Text::LiveFolderFeed => "News feed (RSS or Atom)",
        Text::LiveFolderGitHubIssues => "GitHub issues",
        Text::LiveFolderGitHubPullRequests => "GitHub pull requests",
        Text::LiveFolderAddressPlaceholder => "https://example.com/feed or owner/repository",
        Text::LiveFolderNamePlaceholder => "Optional",
        Text::LiveFolderAddressInvalid => {
            "That address does not work for this source. Feeds need an https address; GitHub needs owner/repository of a public repository."
        }
        Text::LiveFolderLabel => "live folder",
        Text::LiveFolderRefresh => "Refresh",
        Text::LiveFolderRemove => "Remove Live Folder",
        Text::LiveFolderLoading => "Loading…",
        Text::LiveFolderFailed => "Could not load",
        Text::LiveFolderEmpty => "Nothing here",
        Text::SettingsLiveFolders => "Live folders:",
        Text::SettingsLiveFoldersNote => {
            "wong itself fetches only these addresses, every 30 minutes and on Refresh, without cookies; nothing is stored. Add live folders with Window > New Live Folder…."
        }
        Text::FolderAddTo => "Add to Folder",
        Text::FolderNew => "New Folder…",
        Text::FolderNewWithTabs => "New Folder with {count} Tabs",
        Text::FolderRemoveTab => "Remove from Folder",
        Text::FolderRename => "Rename Folder…",
        Text::FolderRemove => "Remove Folder",
        Text::FolderCloseTabs => "Close Tabs in Folder",
        Text::FolderCollapsed => "closed",
        Text::FolderExpanded => "open",
        Text::FolderDefaultName => "New Folder",
        Text::FolderNameTitle => "Folder Name",
        Text::MenuSplitTabs => "Split {count} Tabs",
        Text::MenuCloseTabs => "Close {count} Tabs",
        Text::MenuRouteSite => "Always Open This Site In",
        Text::RouteAnywhere => "Any Workspace",
        Text::SettingsSiteRoutes => "Site routing:",
        Text::SettingsSiteRoutesNote => {
            "Pages of these sites opened from the address field or another app go to their workspace. Add one from a tab's menu."
        }
        Text::MediaPlay => "Play",
        Text::MediaPause => "Pause",
        Text::MediaClose => "Stop and Close",
        Text::MediaShowTab => "Show Tab",
        Text::MediaCardLabel => "Playing in another tab",
        Text::SettingsSleepTabs => "Sleep tabs:",
        Text::SleepNever => "Never",
        Text::SleepAfter15 => "After 15 minutes",
        Text::SleepAfter30 => "After 30 minutes",
        Text::SleepAfter60 => "After 1 hour",
        Text::SleepAfter120 => "After 2 hours",
        Text::SettingsSleepTabsNote => {
            "Tabs you have not looked at give back their memory and load again when selected. Pinned tabs and tabs playing sound stay awake."
        }
        Text::MenuCopyAddress => "Copy Address",
        Text::MenuCopyAddressMarkdown => "Copy Address as Markdown",
        Text::MenuScreenshot => "Save Screenshot…",
        Text::MenuScreenshotWholePage => "Save Screenshot of Whole Page…",
        Text::WorkspaceDefaultName => "Main",
        Text::MenuNewWorkspace => "New Workspace…",
        Text::MenuEditWorkspace => "Edit Workspace…",
        Text::MenuDeleteWorkspace => "Delete Workspace…",
        Text::MenuNextWorkspace => "Next Workspace",
        Text::MenuPreviousWorkspace => "Previous Workspace",
        Text::MenuMoveToWorkspace => "Move to Workspace",
        Text::MenuOpenInSplitView => "Open in Split View",
        Text::MenuCloseSplitView => "Close Split View",
        Text::GlanceClose => "Close Preview",
        Text::GlanceOpenAsTab => "Open as Tab",
        Text::ContainerPersonal => "Personal",
        Text::ContainerWork => "Work",
        Text::ContainerBanking => "Banking",
        Text::ContainerShopping => "Shopping",
        Text::WorkspaceContainer => "Container:",
        Text::ContainerNone => "None (shared cookies)",
        Text::SettingsContainersNote => {
            "Each container keeps its own cookies and site data. Choose one for a workspace in Window > Edit Workspace."
        }
        Text::SettingsAddContainer => "Add Container…",
        Text::SettingsEditContainer => "Edit…",
        Text::SettingsProxyButton => "Proxy…",
        Text::SettingsSharedStore => "No container (shared)",
        Text::SettingsProxiesNote => {
            "A proxy carries the traffic of its own row only. When it cannot be reached, pages fail instead of connecting around it. Passwords are kept in the Keychain."
        }
        Text::ProxyDialogTitle => "Proxy for {name}",
        Text::ProxyDialogNote => {
            "Choose None to connect directly. Sites under the excluded domains (separated by commas) connect directly too. With a proxy, http sites on .i2p, .ygg and Yggdrasil addresses open without the warning."
        }
        Text::ProxyType => "Type:",
        Text::ProxyTypeNone => "None (direct)",
        Text::ProxyTypeHttpConnect => "HTTP (CONNECT)",
        Text::ProxyTypeSocks5 => "SOCKS5",
        Text::ProxyServer => "Server:",
        Text::ProxyPort => "Port:",
        Text::ProxyUsername => "User name:",
        Text::ProxyPassword => "Password:",
        Text::ProxyExcluded => "Excluded:",
        Text::ProxyServerExample => "127.0.0.1 or proxy.example",
        Text::ProxyPortExample => "1080",
        Text::ProxyOptional => "Optional",
        Text::ProxyExcludedExample => "example.com, intranet.lan",
        Text::ProxyOnlyOverlay => "Only for .i2p and .ygg sites",
        Text::ProxyOnlyOverlayLabel => "Use:",
        Text::ProxyProblemHostMissing => "Enter the proxy server's name or IP address.",
        Text::ProxyProblemHostMalformed => {
            "The server must be a host name (letters, digits, hyphens and dots) or an IP address, without a scheme or a port."
        }
        Text::ProxyProblemPort => "The port must be a whole number from 1 to 65535.",
        Text::ProxyProblemUsername => {
            "The user name may be at most 255 bytes long and may not contain line breaks."
        }
        Text::ProxyProblemPassword => {
            "The password may be at most 255 bytes long and may not contain line breaks."
        }
        Text::ProxyProblemPasswordWithoutUsername => "A password needs a user name.",
        Text::ProxyProblemExcludedDomain => "“{domain}” is not a domain name or an IP address.",
        Text::ProxyProblemKeychain => {
            "The password could not be saved in the Keychain, so nothing was changed."
        }
        Text::DialogSave => "Save",
        Text::ProxyRestartTitle => "Restart wong to finish the change?",
        Text::ProxyRestartMessage => {
            "New connections of “{name}” use the new setting at once. Connections that are already open can go on the old way until they close. Restart wong so that every connection uses the new setting; your windows and tabs come back."
        }
        Text::ProxyRestartNow => "Restart wong",
        Text::ProxyRestartLater => "Later",
        Text::ContainerNewTitle => "New Container",
        Text::ContainerEditTitle => "Edit Container",
        Text::ContainerColor => "Colour:",
        Text::ContainerDeleteMessage => {
            "Its cookies and site data are removed the next time wong starts. Workspaces using it go back to shared cookies."
        }
        Text::ColorNone => "None",
        Text::ColorBlue => "Blue",
        Text::ColorTurquoise => "Turquoise",
        Text::ColorGreen => "Green",
        Text::ColorYellow => "Yellow",
        Text::ColorOrange => "Orange",
        Text::ColorRed => "Red",
        Text::ColorPink => "Pink",
        Text::ColorPurple => "Purple",
        Text::WorkspaceNewTitle => "New Workspace",
        Text::WorkspaceEditTitle => "Edit Workspace",
        Text::WorkspaceName => "Name:",
        Text::WorkspaceIcon => "Icon:",
        Text::WorkspaceCreate => "Create",
        Text::WorkspaceSave => "Save",
        Text::WorkspaceDeleteTitle => "Delete “{name}”?",
        Text::WorkspaceDeleteMessage => "Its tabs close in every window.",
        Text::WorkspaceDelete => "Delete",
        Text::MenuUnpinTab => "Unpin Tab",
        Text::MenuMuteTab => "Mute Tab",
        Text::MenuUnmuteTab => "Unmute Tab",
        Text::TabPlayingSound => "This tab is playing sound",
        Text::TabMuted => "This tab is muted",
        Text::ClearHistoryLastWeek => "The Last Week",
        Text::ClearDataHistory => "History",
        Text::ClearDataCookies => "Cookies and website data (signs you out of sites)",
        Text::ClearDataCache => "Cached files",
        Text::ClearDataDownloads => "Downloads list (the files stay)",
        Text::SettingsDefaultBrowser => "Default browser:",
        Text::SettingsMakeDefault => "Make wong the Default Browser",
        Text::SettingsIsDefault => "wong is your default browser.",
        Text::SettingsDefaultIsOther => "Links open in {name}.",
        Text::SettingsDefaultNoneSet => "No app is set to open web links.",
        Text::SettingsDefaultNotInstalled => {
            "Only the installed wong.app can become the default browser."
        }
        Text::SettingsDefaultNote => "macOS asks you to confirm the change.",

        Text::PageMenuOpenLinkInNewTab => "Open Link in New Tab",
        Text::PageMenuOpenLinkInBackgroundTab => "Open Link in Background Tab",
        Text::PageMenuOpenLinkInPrivateWindow => "Open Link in Private Window",
        Text::PageMenuDownloadLinkedFile => "Download Linked File",
        Text::PageMenuBookmarkLink => "Bookmark Link…",
        Text::PageMenuCopyLink => "Copy Link",
        Text::PageMenuOpenImageInNewTab => "Open Image in New Tab",
        Text::PageMenuSaveImage => "Save Image…",
        Text::PageMenuCopyImage => "Copy Image",
        Text::PageMenuSearchWith => "Search with {engine}",
        Text::PageMenuBookmarkPage => "Bookmark This Page…",
        Text::TabCameraInUse => "Camera in use",
        Text::TabMicrophoneInUse => "Microphone in use",
        Text::TabCameraAndMicrophoneInUse => "Camera and microphone in use",
        Text::MenuStopCamera => "Stop Camera",
        Text::MenuStopMicrophone => "Stop Microphone",
        Text::MenuStopCameraAndMicrophone => "Stop Camera and Microphone",
        Text::MenuShare => "Share…",
        Text::MenuViewPageSource => "View Page Source",
        Text::SourcePageTitle => "Source of {address}",
        Text::SourcePageLabel => "Source of",
        Text::SourcePageLines => "{count} lines",
        Text::SourcePageCut => "Only the beginning is shown; the page is very long.",
        Text::SourcePageGone => {
            "This page's source is no longer here. Open the page again and choose View > View Page Source."
        }
        Text::SettingsDeveloper => "Developer:",
        Text::SettingsDeveloperSwitch => "Let Web Inspector look into pages",
        Text::SettingsDeveloperNote => {
            "Off by default. While it is on, Safari's Web Inspector can open wong's pages (in Safari: Develop menu, this Mac, wong), and so can other developer tools on this Mac: they read a page, run scripts in it and see what it loads and stores. Pages in private windows can never be inspected. wong has no inspector window of its own."
        }
        Text::DownloadPause => "Pause Download",
        Text::DownloadResume => "Resume Download",
        Text::DownloadPaused => "Paused",
        Text::DownloadCannotResume => "Could not be resumed",
        Text::DownloadSavedToStandardFolder => {
            "Saved to Downloads: the chosen folder could not be used"
        }
        Text::SettingsDownloads => "Downloads:",
        Text::SettingsDownloadsSaveTo => "Save downloads to {folder}",
        Text::SettingsDownloadsChoose => "Choose…",
        Text::SettingsDownloadsUseStandard => "Use Downloads",
        Text::SettingsDownloadsAsk => "Ask where to save each file",
        Text::SettingsDownloadsNote => {
            "Wherever a file is saved, it keeps its safe name, never replaces another file and is checked by macOS before it first opens. A missing folder is created; if that cannot be done, the file goes to Downloads."
        }
        Text::QuitDownloadsOne => "Quit and stop the download?",
        Text::QuitDownloadsMany => "Quit and stop {count} downloads?",
        Text::QuitDownloadsDetail => {
            "Running and paused downloads cannot go on after wong quits. Their unfinished files are removed."
        }
        Text::QuitDownloadsQuit => "Quit",
        Text::DownloadInStandardFolder => "Saved to Downloads",
        Text::MenuMoveTabToNewWindow => "Move Tab to New Window",
        Text::TabMenuMoveToNewWindow => "Move to New Window",
        Text::SettingsTabPreviewsSwitch => "Show tab previews on hover",
        Text::SettingsTabPreviewsNote => {
            "A small card with the page's title, its site and a picture of the page. The picture is taken when the card opens and dropped when it closes; a sleeping tab is not woken for it."
        }
        Text::SettingsPaneSearch => "Search",
        Text::SettingsAddSearchShortcut => "Add Shortcut…",
        Text::SettingsRestoreSearchShortcuts => "Restore Defaults…",
        Text::SettingsSearchShortcutsNote => {
            "Type a shortcut before or after your words to search that site: !w rust or rust !w. Typed alone, it opens the site. Shortcuts limited to some containers work in the workspaces that use them; private windows use only the ones for every container. wong contacts a site only when you search it."
        }
        Text::SettingsSearchShortcutsEmpty => {
            "No search shortcuts. Add one, or restore the built-in ones."
        }
        Text::SettingsSearchShortcutOn => "On: click to turn off",
        Text::SettingsSearchShortcutOff => "Off: click to turn on",
        Text::SettingsSearchShortcutCannotTurnOn => "This shortcut can't be turned on",
        Text::SearchShortcutNewTitle => "Add a search shortcut",
        Text::SearchShortcutEditTitle => "Edit search shortcut",
        Text::SearchShortcutDialogNote => {
            "Type the shortcut after ! in the address field. The address must start with https:// and contain %s once, where your words go."
        }
        Text::SearchShortcutTriggerExample => "for example !w",
        Text::SearchShortcutTrigger => "Shortcut:",
        Text::SearchShortcutScope => "Use in:",
        Text::SearchShortcutScopeList => "Containers:",
        Text::SearchShortcutScopeAll => "Every container",
        Text::SearchShortcutScopeChosen => "Only the ones below",
        Text::SearchShortcutProblemName => "Give the shortcut a name of up to 40 characters.",
        Text::SearchShortcutProblemTrigger => {
            "The shortcut is one word of up to 20 letters, digits, hyphens, underscores or dots, typed after !."
        }
        Text::SearchShortcutProblemTriggerTaken => {
            "{trigger} is already used by “{name}” where this shortcut applies. Choose another shortcut, or turn that one off first."
        }
        Text::SearchShortcutProblemNoContainer => {
            "Choose at least one container, or use the shortcut in every container."
        }
        Text::SearchShortcutDeleteTitle => "Delete the search shortcut “{name}”?",
        Text::SearchShortcutDeleteBuiltInNote => "It is built in: Restore Defaults brings it back.",
        Text::SearchShortcutDeleteOwnNote => "This can't be undone.",
        Text::SearchShortcutRestoreTitle => "Restore the built-in search shortcuts?",
        Text::SearchShortcutRestoreNote => {
            "Built-in shortcuts you edited, turned off or deleted come back as they ship. Your own shortcuts stay; a built-in whose shortcut one of yours uses comes back turned off."
        }
        Text::SearchShortcutRestore => "Restore",
        Text::SearchShortcutExportFailed => "The search shortcuts could not be saved to that file.",
        Text::SearchShortcutImportUnreadable => {
            "That file could not be read, or is larger than 1 MB."
        }
        Text::SearchShortcutImportNotAFile => "That file is not a wong search shortcuts file.",
        Text::SearchShortcutImportNewer => {
            "That file was made by a newer wong. Update wong to import it."
        }
        Text::SearchShortcutImportTitle => "Import search shortcuts?",
        Text::SearchShortcutImportSummary => {
            "“{file}” has {count} usable shortcuts: {added} are added and {updated} update ones you already have (the same shortcut, or the same word). Your other shortcuts stay as they are."
        }
        Text::SearchShortcutImportSkipped => "{count} entries are left out:",
        Text::SearchShortcutImportMore => "…and {count} more.",
        Text::SearchShortcutImportSwitchedOff => {
            "Turned off because another shortcut uses the same word: {names}."
        }
        Text::SearchShortcutImportConfirm => "Import",
        Text::SearchShortcutEntryMalformed => "a name, shortcut or address is missing",
        Text::SearchShortcutEntryNoContainer => "none of its containers exist here",
        Text::SearchShortcutEntryTooMany => "there would be more than 500 shortcuts",
        Text::SearchShortcutEntryNumber => "Entry {number}",
        Text::SearchShortcutScopeEverywhere => "Every container",
        Text::SearchShortcutScopeShared => "No container",
        Text::SearchShortcutScopeNowhere => "No container left: not in use",
        Text::SettingsPrivateWindowProxy => "Private windows:",
        Text::SettingsPrivateWindowProxyNone => "No proxy",
        Text::SettingsPrivateWindowProxyNote => {
            "Private windows open with a copy of the proxy you pick here, password included, and follow it when it changes. Without a proxy they connect directly, as before. Private windows already open may keep connections they made before a change."
        }
        Text::SettingsGroupBrowsing => "Browsing",
        Text::SettingsGroupPrivacy => "Privacy & Security",
        Text::SettingsGroupCustomisation => "Customisation",
        Text::SettingsBack => "Back",
        Text::SettingsForward => "Forward",
        Text::SettingsNewTabPage => "New Tab Page",
        Text::SettingsNewTabClock => "Clock",
        Text::SettingsNewTabClockNote => {
            "The time in large numerals above the search field, in the 24-hour or 12-hour format your Mac uses."
        }
        Text::SettingsNewTabSearch => "Search",
        Text::SettingsNewTabFavourites => "Favourites",
        Text::SettingsNewTabFavouritesNote => "Your top-level bookmarks as one row of tiles.",
        Text::SettingsNewTabRecent => "Recently visited",
        Text::SettingsNewTabRecentNote => {
            "One small chip per site from your history. Never in private windows."
        }
        Text::SettingsNewTabSearchNote => {
            "The search field is always shown. With everything above switched off, it is all the page holds."
        }
        Text::SettingsSectionBehaviour => "Behaviour",
        Text::SettingsNoSearchEngines => "No search engines added",
        Text::GitHubNotSignedIn => "Not signed in",
        Text::SettingsNoLiveFolders => "No live folders",
        Text::SettingsPrivateWindowProxyTitle => "Proxy for private windows",
        Text::SettingsSearchShortcutsTitle => "Search shortcuts",
        Text::SettingsShortcutCommands => "Commands",
        Text::SettingsShortcutPreset => "Preset",
        Text::SettingsShortcutFilter => "Show",
        Text::SettingsShortcutRecord => "Record Shortcut",
        Text::SettingsShortcutClear => "Remove shortcut",
        Text::MenuFillPassword => "Fill Password",
        Text::SettingsPanePasswords => "Passwords",
        Text::PasswordBarSaveTitle => "Save password for {host}?",
        Text::PasswordBarSaveDetail => "{username} · kept in the Keychain on this Mac",
        Text::PasswordBarUpdateTitle => "Update password?",
        Text::PasswordBarUpdateDetail => "{username} · {host} · a different password is saved",
        Text::PasswordBarUpdate => "Update",
        Text::PasswordBarNever => "Never",
        Text::PasswordBarNotNow => "Not Now",
        Text::PasswordNoUsername => "No user name",
        Text::PasswordSaveFailed => "The password could not be saved",
        Text::PasswordSaveFailedNote => {
            "The Keychain refused the change. Check that the login keychain is unlocked in Keychain Access."
        }
        Text::PasswordDeleteFailed => "The password could not be deleted",
        Text::PasswordMenuManage => "Manage Passwords…",
        Text::PasswordMenuNone => "No saved passwords for {host}",
        Text::PasswordMenuNotHere => "Passwords are filled only on secure (https) pages",
        Text::PasswordReasonFill => "fill your password for {host}",
        Text::PasswordReasonReveal => "show a saved password",
        Text::PasswordReasonCopy => "copy a saved password",
        Text::PasswordReasonEdit => "edit a saved password",
        Text::PasswordReasonImport => "import passwords",
        Text::PasswordAllContainers => "All containers",
        Text::PasswordNoContainer => "No container",
        Text::PasswordContainerGone => "A removed container",
        Text::PasswordSubdomainsTag => "and subdomains",
        Text::PasswordLockEveryTime => "Ask every time",
        Text::PasswordLockOneMinute => "1 minute",
        Text::PasswordLockFiveMinutes => "5 minutes",
        Text::PasswordLockFifteenMinutes => "15 minutes",
        Text::PasswordLockOneHour => "1 hour",
        Text::SettingsPasswordsTitle => "Saved passwords",
        Text::SettingsPasswordsImport => "Import Passwords…",
        Text::SettingsPasswordsSearch => "Search sites and user names",
        Text::SettingsPasswordsEmpty => "No saved passwords yet",
        Text::SettingsPasswordsNoMatch => "No saved password matches",
        Text::SettingsPasswordsUnreadable => {
            "{count} of wong's Keychain items could not be read; they are left as they are."
        }
        Text::SettingsPasswordsKeychainError => "The Keychain could not be read",
        Text::SettingsPasswordsNote => {
            "Passwords stay in the Keychain on this Mac and go to no server. wong offers to save one when you log in, fills one only when you pick it (in the field's menu or with ⌘\\), and only on the exact secure site it was saved for."
        }
        Text::SettingsPasswordShow => "Show",
        Text::SettingsPasswordHide => "Hide",
        Text::SettingsPasswordDelete => "Delete…",
        Text::SettingsPasswordsLockTitle => "Lock",
        Text::SettingsPasswordsLock => "Stay unlocked for",
        Text::SettingsPasswordsLockSubtitle => "After Touch ID or your Mac's password",
        Text::SettingsPasswordsLockNote => {
            "Showing, copying or filling a password asks for Touch ID or your Mac's password first. wong locks again at once when the screen locks, the Mac sleeps, you switch users or wong quits."
        }
        Text::SettingsPasswordsNeverTitle => "Never saved",
        Text::PasswordEditTitle => "Edit password for {host}",
        Text::PasswordEditNote => "Changes are saved in the Keychain.",
        Text::PasswordEditUsername => "User name:",
        Text::PasswordEditPassword => "Password:",
        Text::PasswordEditAllContainers => "Containers:",
        Text::PasswordEditAllContainersSwitch => "Offer in every container and private windows",
        Text::PasswordEditSubdomains => "Subdomains:",
        Text::PasswordEditSubdomainsSwitch => "Also offer on sites under {host}",
        Text::PasswordEditEmpty => "The password cannot be empty.",
        Text::PasswordEditUsernameBad => {
            "That user name is too long or holds characters a user name cannot have."
        }
        Text::PasswordDeleteTitle => "Delete the password for {username} on {host}?",
        Text::PasswordDeleteNote => "It is removed from the Keychain. This cannot be undone.",
        Text::PasswordImportTitle => "Import passwords",
        Text::PasswordImportPanelMessage => {
            "Choose an unencrypted export: Bitwarden (.json or .csv), Chrome, Firefox or Safari (.csv). wong reads it once and does not copy it."
        }
        Text::PasswordImportSummary => "{count} logins can be imported.",
        Text::PasswordImportSkippedNotLogin => {
            "{count} items are not logins (notes, cards, identities) and are left out."
        }
        Text::PasswordImportSkippedNoHttps => {
            "{count} logins have no secure (https) address and are left out."
        }
        Text::PasswordImportSkippedNoPassword => {
            "{count} logins have no password and are left out."
        }
        Text::PasswordImportSkippedRepeated => {
            "{count} appear twice in the file and are imported once."
        }
        Text::PasswordImportUnlockNote => {
            "wong asks for Touch ID or your Mac's password before it saves them."
        }
        Text::PasswordImportInto => "Import into:",
        Text::PasswordImportDoneTitle => "Delete the export file",
        Text::PasswordImportDone => "{count} passwords were imported.",
        Text::PasswordImportAlreadySaved => "{count} were saved already and are left as they are.",
        Text::PasswordImportDifferent => {
            "{count} are saved with another password and were not changed."
        }
        Text::PasswordImportDeleteWarning => {
            "The export file still holds all your passwords unencrypted. Delete it now, and empty the Trash."
        }
        Text::PasswordImportMoveToTrash => "Move File to Trash",
        Text::PasswordImportKeepFile => "Keep File",
        Text::PasswordImportFailedTitle => "The file cannot be imported",
        Text::PasswordImportNothingTitle => "Nothing to import",
        Text::PasswordImportNothing => {
            "The export holds no login with a password and a secure (https) address."
        }
        Text::PasswordImportTooLarge => "The file is too large to be a password export.",
        Text::PasswordImportUnreadable => "The file could not be read as text.",
        Text::PasswordImportEncrypted => {
            "This is an encrypted Bitwarden export, which wong cannot read. Export again in Bitwarden choosing .json or .csv (not the encrypted kind)."
        }
        Text::PasswordImportUnknownFormat => {
            "This file is not an export wong can read (Bitwarden, Chrome, Firefox or Safari)."
        }
        Text::PasswordImportBrokenCsv => "The file's quoting is broken near line {line}.",
        Text::SettingsPasswordsLockNow => "Lock Now",
        Text::SettingsPasswordsUnlocked => "Unlocked now",
        Text::SettingsPasswordsLocked => "Locked",
        Text::PasswordReasonDelete => "delete a saved password",
        Text::PasswordReasonLockTimeout => "keep saved passwords unlocked for longer",
        Text::PasswordImportTooMany => {
            "The export has more than {limit} entries, more than wong imports at once."
        }
        Text::PasswordImportSkippedBadUsername => {
            "{count} logins have a user name that is too long or holds control characters, and are left out."
        }
        Text::SettingsPasswordDamaged => "damaged: changed outside wong, never filled",
        Text::PasswordBarAutoFill => "Auto-fill on this site",
        Text::PasswordGeneratorUse => "Use Strong Password",
        Text::PasswordGeneratorStrength => "{password} · {bits} bits",
        Text::PasswordGeneratorShortened => "A weaker password: {count} characters, under 80 bits",
        Text::PasswordGeneratorRulesIgnored => {
            "The site's password rules could not all be met: check that it accepts this one"
        }
        Text::PasswordGeneratorPrivate => "Private window: this password will not be saved",
        Text::PasswordGeneratorAnother => "Generate Another",
        Text::PasswordGeneratorUnavailable => {
            "This site's password limits contradict each other: type a password yourself"
        }
        Text::PasswordGeneratorRefusedTitle => "The password was not filled",
        Text::PasswordGeneratorRefused => {
            "The field's own rules refuse the generated password. Type a password yourself, or change the generator in Settings > Passwords."
        }
        Text::SettingsPasswordsGeneratorTitle => "Password Generator",
        Text::SettingsPasswordsGeneratorLength => "Length",
        Text::SettingsPasswordsGeneratorLengthSubtitle => {
            "Letters, digits and symbols; the dashes between groups come on top"
        }
        Text::SettingsPasswordsGeneratorGroups => "Readable groups",
        Text::SettingsPasswordsGeneratorGroupsSubtitle => {
            "Groups of six joined by dashes; used from 24 characters, where they reach 80 bits"
        }
        Text::SettingsPasswordsGeneratorSymbols => "Symbols",
        Text::SettingsPasswordsGeneratorSymbolsSubtitle => "Adds !#$%&*+.:=?@_~",
        Text::SettingsPasswordsGeneratorExample => "Example: {password} · {bits} bits",
        Text::SettingsPasswordsGeneratorNote => {
            "New-password fields offer a generated password in their menu, after your click. Generating needs no unlock: it shows nothing saved. Sites' own limits (maxlength, passwordrules) come first."
        }
        Text::SettingsPasswordsSecurityTitle => "Security",
        Text::SettingsPasswordsSecurityCheck => "Check Passwords",
        Text::SettingsPasswordsSecurityUnchecked => "Find weak and reused passwords",
        Text::SettingsPasswordsSecurityCounts => "{weak} weak · {reused} reused · {count} checked",
        Text::SettingsPasswordsSecurityFine => "No weak or reused passwords among {count}",
        Text::SettingsPasswordsSecurityFilter => "Show only weak and reused",
        Text::SettingsPasswordsSecurityNote => {
            "Checked on this Mac only, after an unlock: nothing is sent anywhere, and the result is kept in memory until the lock closes. A password is weak when it is short, easy to guess, or one of the most common ones."
        }
        Text::PasswordTagWeak => "weak",
        Text::PasswordTagReused => "reused",
        Text::PasswordTagAutoFill => "auto-fill",
        Text::PasswordReasonSecurity => "check your saved passwords",
        Text::PasswordReasonExport => "export your passwords to an unencrypted file",
        Text::SettingsPasswordsExport => "Export Passwords…",
        Text::PasswordExportTitle => "Export passwords to an unencrypted file?",
        Text::PasswordExportFormulaWarning => {
            "Some user names start with =, +, -, @ or a tab: a spreadsheet would run them as formulas. They are written unchanged, so the file can be imported back."
        }
        Text::PasswordExportWarning => {
            "The file is not encrypted: it holds every saved password in plain text, and the two-step verification secrets of logins that have a code, so anything that can read the file has both factors. Save it outside synced folders, import it where you need it, then delete it: until then Spotlight may index its contents. Do not open it in a spreadsheet. You will be asked to unlock again."
        }
        Text::PasswordExportConfirm => "Export…",
        Text::PasswordExportPanelMessage => {
            "Choose where to save the unencrypted file. Avoid folders that sync to iCloud or other services."
        }
        Text::PasswordExportDoneTitle => "Passwords exported",
        Text::PasswordExportDone => {
            "{count} passwords were written to {file}. Only you can read the file, and it is left out of backups. Delete it as soon as you have imported it."
        }
        Text::PasswordExportLeftOut => "{count} damaged or unreadable items were left out.",
        Text::PasswordExportFailedTitle => "The file could not be written",
        Text::PasswordExportFailed => "Nothing was exported. Choose another place.",
        Text::PasswordEditAutoFill => "Auto-fill:",
        Text::PasswordEditAutoFillSwitch => "Fill when the page loads (if unlocked)",
        Text::PasswordMenuUnknownPlace => {
            "Passwords are off in this tab: wong cannot tell which container it belongs to"
        }
        Text::PasswordImportSkippedCode => {
            "{count} verification codes could not be read or are not supported (HOTP, MD5, a short secret…); their logins are imported without them."
        }
        Text::PasswordImportCodes => "{count} of them come with a verification code.",
        Text::PasswordImportShortCodes => {
            "{count} codes have a secret under 128 bits: they work, but are weaker than recommended."
        }
        Text::PasswordImportCodesLeftOut => {
            "{count} codes were left out: their login already has a code or is saved with another password."
        }
        Text::SettingsCodeTag => "code",
        Text::SettingsCodeDamaged => "code damaged: changed outside wong, never used",
        Text::SettingsCodeAdd => "Add Code…",
        Text::SettingsCodeRowTitle => "Verification code",
        Text::SettingsCodeCopy => "Copy Code",
        Text::SettingsCodeReplace => "Replace…",
        Text::SettingsCodeDelete => "Delete Code…",
        Text::SettingsCodeSummary => "{digits} digits every {period} s · {algorithm}",
        Text::SettingsCodeSteam => "Steam Guard · 5 characters every 30 s",
        Text::SettingsCodesTitle => "Verification codes",
        Text::SettingsCodeLock => "Verification codes",
        Text::SettingsCodeLockSubtitle => {
            "Touch ID or your Mac's password before a code is filled or copied"
        }
        Text::CodeLockEveryTime => "Ask every time",
        Text::CodeLockSameAsPasswords => "Same as passwords",
        Text::SettingsCodeCopyAfterFill => "Copy the code after filling a password",
        Text::SettingsCodeCopyAfterFillSubtitle => {
            "Concealed, on this Mac only, cleared after 60 seconds; never in private windows or on auto-fill"
        }
        Text::SettingsCodesNote => {
            "Keeping a code next to its password means whoever unlocks wong has both. \"Ask every time\" keeps a Touch ID of its own for every code; the copy right after you fill a password asks at most once, and not at all when the fill itself asked. Keep recovery codes somewhere else."
        }
        Text::SettingsCodesImport => "Import Codes…",
        Text::SettingsCodesUnreadable => "{count} code items could not be read and are left alone.",
        Text::SettingsPasskeysNote => "Passkeys need an Apple entitlement wong does not have yet.",
        Text::PasswordReasonCodeFill => "fill your verification code for {host}",
        Text::PasswordReasonCodeCopy => "copy a verification code",
        Text::PasswordReasonCodeAdd => "save a verification code",
        Text::PasswordReasonCodeDelete => "delete a verification code",
        Text::PasswordReasonCodeLock => "unlock verification codes with your passwords",
        Text::PasswordReasonCodeImport => "import verification codes",
        Text::CodeMenuFill => "Verification code for {username}",
        Text::CodeMenuSecondsLeft => "{host} · {seconds} s left",
        Text::CodeMenuShownSubtitle => "{username} · {host} · {seconds} s left",
        Text::CodeMenuAdd => "Add Code for {username}…",
        Text::CodeMenuNone => "No verification codes for {host}",
        Text::PasskeyMenuNote => "This field asks for a passkey: wong cannot use passkeys yet",
        Text::CodeCopiedTitle => "Code copied",
        Text::CodeCopiedDetail => {
            "Concealed, on this Mac only; cleared from the clipboard in 60 seconds"
        }
        Text::CodeAddTitle => "Add a verification code for {username} on {host}",
        Text::CodeAddMessage => {
            "Type the setup key or paste the otpauth:// link the site shows, or read the site's QR code from a picture."
        }
        Text::CodeAddSource => "Source:",
        Text::CodeAddSecret => "Key or link:",
        Text::CodeSourceTyped => "Typed key or link",
        Text::CodeSourceFile => "QR image file…",
        Text::CodeSourceClipboard => "QR image on the clipboard",
        Text::CodeSourceTab => "QR code in the current tab",
        Text::CodeSourcePasted => "Pasted link",
        Text::CodeConfirmTitle => "Save this verification code?",
        Text::CodeConfirmDetail => {
            "Issuer: {issuer}\nAccount: {account}\n{summary}\nFor {username} on {host}"
        }
        Text::CodeConfirmReplace => "This login already has a code; it will be replaced.",
        Text::CodeConfirmShort => {
            "This secret is {bits} bits, under the 128 recommended: it works, but is weaker."
        }
        Text::CodeConfirmUnlockNote => "Saving asks for Touch ID or your Mac's password.",
        Text::CodeUnknownName => "(none)",
        Text::CodeFailedTitle => "No verification code",
        Text::CodeProblemNoQr => "No QR code was found in the picture.",
        Text::CodeProblemNoPicture => {
            "No picture could be read: the file or the clipboard holds no image."
        }
        Text::CodeProblemNoTab => {
            "There is no tab to read: open the page with the QR code in a standard window."
        }
        Text::CodeProblemSeveral => {
            "More than one verification code was found. Show only one and try again."
        }
        Text::CodeReasonHotp => "Counter-based codes (HOTP) are not supported.",
        Text::CodeReasonMigration => {
            "This is a Google Authenticator export: use Import Codes… in Settings > Passwords."
        }
        Text::CodeReasonUnsupported => {
            "Only SHA-1, SHA-256 and SHA-512 codes of 6 to 8 digits with a period of 1 to 300 seconds, and Steam Guard codes, are supported."
        }
        Text::CodeReasonShort => "The secret key is shorter than 80 bits.",
        Text::CodeReasonBadSecret => {
            "The secret key is not valid Base32 (letters A to Z and digits 2 to 7)."
        }
        Text::CodeReasonForm => "This is neither an otpauth:// link nor a secret key.",
        Text::CodeSaveFailed => "The code could not be saved",
        Text::CodeDeleteTitle => "Delete the verification code of {username} on {host}?",
        Text::CodeDeleteNote => {
            "The login stays. Make sure you can still sign in to the site, with another authenticator or a recovery code, before you delete it."
        }
        Text::CodeImportTitle => "Import verification codes",
        Text::CodeImportMessage => {
            "In Google Authenticator, choose Transfer accounts > Export accounts, then read each QR code here, one at a time: from a picture of it, or as its pasted otpauth-migration:// link."
        }
        Text::CodeImportLink => "Link:",
        Text::CodeImportMapTitle => "Attach the codes to logins",
        Text::CodeImportMapMessage => {
            "wong proposes a login when the code's issuer and account point to one. Check every line; a code left on Skip is not saved, and one marked \"choose\" needs your pick."
        }
        Text::CodeImportSkip => "Skip",
        Text::CodeImportChoose => "choose",
        Text::CodeImportHasCode => "its login has a code",
        Text::CodeImportBatch => "QR code {index} of {count}",
        Text::CodeImportSkipped => {
            "{count} entries are not supported (HOTP, MD5, a short secret…) and were skipped."
        }
        Text::CodeImportDoneTitle => "Verification codes imported",
        Text::CodeImportDone => "{count} codes were saved.",
        Text::CodeImportLeftOut => {
            "{count} were left out: the login already has a code or was chosen twice."
        }
        Text::CodeImportBroken => {
            "This is not a Google Authenticator export link, or it is damaged."
        }
        Text::CodeImportTooMany => {
            "This export holds more codes than wong reads at once ({limit})."
        }
        Text::CodeImportNoLogins => "There are no saved logins to attach codes to yet.",
        Text::CodeImportNothing => "This export holds no code wong supports.",
        Text::CodeAddContinue => "Continue",
        Text::PasswordReasonCodeCopyAfterFill => "copy verification codes after filling a password",
        Text::CodeImportShortKey => "short key: {bits} bits, under the 128 recommended",
        Text::CodeProblemTooLarge => {
            "The picture is too large to read: at most 8192 by 8192 pixels and 40 MB."
        }
        Text::CodeConfirmFromTab => {
            "Read from the tab on {host}. The picture also shows frames that other sites embed in that page."
        }
        Text::CodeConfirmTabElsewhere => {
            "Warning: the tab shows {host}, not {login_host}, the site of this login. Save it only if you are sure the code belongs to this login."
        }
        Text::CodeConfirmIssuerElsewhere => {
            "Warning: the issuer \"{issuer}\" does not name {login_host}. Check that the code belongs to this login."
        }
        Text::SettingsCodesOrphans => "{count} codes belong to no saved login",
        Text::SettingsCodesOrphansSubtitle => {
            "Their login was deleted outside this version of wong; they are never used"
        }
        Text::CodeOrphansTitle => "Remove the codes that belong to no login?",
        Text::CodeOrphansNote => {
            "Their secrets are deleted from the Keychain. Make sure you can still sign in to those sites another way."
        }
        Text::CodeNotCopiedTitle => "Code not copied",
        Text::CodeNotCopiedDetail => {
            "The password is filled; copy the code from the field's menu or Settings when you need it"
        }
    }
}
