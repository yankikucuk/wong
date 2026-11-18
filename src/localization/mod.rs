//! User interface strings in every supported language.
//!
//! Each language lives in its own file with one exhaustive `match` over
//! [`Text`]. Adding a key without translating it in every language is a
//! compile error, and adding a language means one new file plus one
//! [`Language`] variant (decision 11 in the project rules).
//!
//! The active language is chosen at launch from the user's preference
//! (`settings::language_preference`) and can be switched while running; UI
//! code always calls [`text`] instead of storing strings.

mod english;
mod icon_names;
mod turkish;

pub use icon_names::icon_name;

use std::cell::Cell;

/// A language wong's interface is available in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Turkish,
}

impl Language {
    /// Every supported language, in the order the Language menu lists them.
    pub const ALL: [Language; 2] = [Language::English, Language::Turkish];

    /// BCP 47 code stored in the settings.
    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Turkish => "tr",
        }
    }

    /// The language's own name, shown in the Language menu regardless of the
    /// active language so people can always find theirs.
    pub fn native_name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Turkish => "Türkçe",
        }
    }

    pub fn from_code(code: &str) -> Option<Language> {
        Language::ALL
            .into_iter()
            .find(|language| language.code() == code)
    }

    /// Picks the first supported language from the system's ordered list of
    /// preferred languages (`tr-TR`, `en-GB`, ...), falling back to English.
    pub fn from_system_preferences<'a>(preferred: impl IntoIterator<Item = &'a str>) -> Language {
        preferred
            .into_iter()
            .find_map(|tag| {
                let primary = tag.split(['-', '_']).next().unwrap_or(tag);
                Language::from_code(&primary.to_ascii_lowercase())
            })
            .unwrap_or(Language::English)
    }
}

/// Every string the interface shows. Variants are named after where the text
/// appears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    // Application menu
    MenuAbout,
    MenuLanguage,
    MenuLanguageSystem,
    MenuHide,
    MenuHideOthers,
    MenuShowAll,
    MenuQuit,
    // File menu
    MenuFile,
    MenuNewTab,
    MenuNewWindow,
    MenuNewPrivateWindow,
    MenuOpenLocation,
    MenuOpenFile,
    MenuCloseOtherTabs,
    MenuUseSelectionForFind,
    MenuReloadFromOrigin,
    MenuStartPage,
    MenuCommands,
    MenuSplitWithPreviousTab,
    MenuNextPane,
    MenuPreviousPane,
    MenuSearchTabs,
    MenuMoveTabLeft,
    MenuMoveTabRight,
    MenuClearTabs,
    SidebarClear,
    SidebarClearTip,
    SidebarWorkspaces,
    MenuLinkHints,
    MenuFocusNextArea,
    MenuFocusPreviousArea,
    MenuCloseTab,
    MenuReopenClosedTab,
    MenuCloseWindow,
    // Edit menu
    MenuEdit,
    MenuUndo,
    MenuRedo,
    MenuCut,
    MenuCopy,
    MenuPaste,
    MenuSelectAll,
    // View menu
    MenuView,
    MenuReloadPage,
    MenuTabsOnTop,
    MenuTabsInSidebar,
    MenuToggleSidebar,
    MenuEnterFullScreen,
    // History menu
    MenuHistory,
    MenuBack,
    MenuForward,
    // Window menu
    MenuWindow,
    MenuMinimize,
    MenuZoom,
    MenuNextTab,
    MenuPreviousTab,
    // Toolbar and window
    ToolbarBack,
    ToolbarForward,
    ToolbarReload,
    ToolbarAddress,
    ToolbarNewTab,
    AddressPlaceholder,
    PrivateWindowTitleSuffix,
    /// The small label that marks a private window, in the sidebar's
    /// header or the toolbar.
    PrivateWindowLabel,
    // Protection (tracker and ad blocking)
    ToolbarProtection,
    ProtectionOn,
    ProtectionOffForSite,
    ProtectionStarting,
    ProtectionUnavailable,
    /// Contains `{site}`.
    ProtectionTurnOffForSite,
    /// Contains `{site}`.
    ProtectionTurnOnForSite,
    ProtectionNoSite,
    ProtectionStartingTitle,
    ProtectionOffEverywhere,
    ProtectionTurnOnEverywhere,
    SettingsBlockTrackers,
    SettingsProtectionNote,
    ProtectionStartingDetail,
    // History and bookmarks menus and dialogs
    MenuShowAllHistory,
    MenuClearHistory,
    MenuRecentlyVisited,
    MenuBookmarks,
    MenuAddBookmark,
    MenuShowBookmarks,
    MenuImportBookmarks,
    MenuExportBookmarks,
    ImportedFolderName,
    ImportDoneTitle,
    ImportDoneDetail,
    ImportNothingTitle,
    ImportNothingDetail,
    ExportFileName,
    MenuBookmarksEmpty,
    AddBookmarkTitle,
    AddBookmarkName,
    AddBookmarkFolder,
    AddBookmarkTopLevel,
    DialogAdd,
    DialogCancel,
    DialogClear,
    ClearHistoryTitle,
    ClearHistoryMessage,
    ClearHistoryLastHour,
    ClearHistoryToday,
    ClearHistoryTodayAndYesterday,
    ClearHistoryAll,
    // History and bookmarks pages
    HistoryPageTitle,
    HistoryPageSearch,
    HistoryPageEmpty,
    HistoryPageNoResults,
    HistoryPageToday,
    HistoryPageYesterday,
    BookmarksPageTitle,
    BookmarksPageEmpty,
    BookmarksPageNewFolder,
    BookmarksPageUntitledFolder,
    BookmarksPageRename,
    BookmarksPageDeleteFolderConfirm,
    PageDelete,
    // Reader and downloads
    ToolbarReader,
    MenuShowReader,
    MenuHideReader,
    ToolbarDownloads,
    DownloadPreparing,
    DownloadFailed,
    DownloadCancel,
    DownloadsShowFolder,
    DownloadsClear,
    // Settings window
    MenuSettings,
    SettingsGeneral,
    SettingsPrivacy,
    SettingsTabsTop,
    SettingsTabsSidebar,
    SettingsLanguage,
    SettingsSearchEngine,
    SettingsSearchEngines,
    SettingsAddSearchEngine,
    SettingsSearchEnginesNote,
    SearchEngineNewTitle,
    SearchEngineNewNote,
    SearchEngineName,
    SearchEngineAddress,
    SearchEngineAddressExample,
    SearchEngineProblemName,
    SearchEngineProblemNameTaken,
    SearchEngineProblemHttps,
    SearchEngineProblemAddress,
    SearchEngineProblemNoPlaceholder,
    SearchEngineProblemManyPlaceholders,
    SearchEngineProblemPlaceholderInHost,
    SettingsBlockAutoplay,
    SettingsAutoplayNote,
    SettingsDensity,
    SettingsDensityAiry,
    SettingsDensityCompact,
    SettingsDensityNote,
    SettingsHideSidebar,
    SettingsControlTab,
    SettingsControlTabRecent,
    SettingsControlTabOrder,
    SettingsHideSidebarFully,
    SettingsHideSidebarToRail,
    SettingsFormatJson,
    SettingsFormatJsonNote,
    JsonFormatted,
    JsonRaw,
    JsonFilter,
    /// The filter field's placeholder, naming its shortcut.
    JsonFilterHint,
    /// Sizes of a JSON document's top level; `{count}` is the number.
    JsonOneKey,
    JsonKeys,
    JsonOneItem,
    JsonItems,
    JsonCopiedPath,
    JsonInvalid,
    SettingsHistory,
    RetentionOneDay,
    RetentionOneWeek,
    RetentionThirtyDays,
    RetentionOneYear,
    RetentionForever,
    SettingsHistoryNote,
    SettingsProtectionOff,
    SettingsNoSites,
    SettingsTurnProtectionOn,
    SettingsWebsiteData,
    SettingsClearWebsiteData,
    SettingsClearWebsiteDataNote,
    ClearWebsiteDataTitle,
    DialogRemove,
    // JavaScript dialogs
    DialogOK,
    /// Contains `{site}`.
    PageDialogFrom,
    // Error pages and loading
    ErrorOfflineTitle,
    ErrorOfflineDetail,
    ErrorHostTitle,
    ErrorHostDetail,
    ErrorTimeoutTitle,
    ErrorTimeoutDetail,
    ErrorSecureTitle,
    ErrorSecureDetail,
    /// A plain http site the packaged app refuses (decision 54).
    ErrorHttpOnlyTitle,
    ErrorHttpOnlyDetail,
    ErrorOpenAnyway,
    ErrorShowCertificate,
    CertificateShow,
    CertificateChain,
    CertificateName,
    CertificateOrganization,
    CertificateIssuer,
    CertificateValidFrom,
    CertificateValidUntil,
    CertificateFingerprint,
    CertificateUnnamed,
    CertificateNotStated,
    CertificateHint,
    CertificateProblemExpired,
    CertificateProblemNotYetValid,
    CertificateProblemWrongHost,
    CertificateProblemSelfSigned,
    CertificateProblemUntrustedIssuer,
    CertificateProblemUnverified,
    /// A secure connection failed before any certificate arrived, because
    /// what answered was not a secure connection (a network filter, an
    /// outdated server).
    CertificateMissingNotSecureAnswer,
    /// A secure connection failed before any certificate arrived.
    CertificateMissingEndedEarly,
    ErrorOpenAnywayNote,
    ErrorBlockedTitle,
    ErrorBlockedDetail,
    /// How to open a blocked page anyway, a row on its error page.
    ErrorBlockedTip,
    ErrorGenericTitle,
    ErrorGenericDetail,
    ErrorRetry,
    /// A page whose web content process ended (ADR 0035).
    ErrorStoppedTitle,
    ErrorStoppedDetail,
    ErrorReload,
    SuggestSearchFor,
    SuggestGoTo,
    SuggestSearchSiteFor,
    SuggestOpenShortcutSite,
    SuggestSwitchToTab,
    SuggestOpenTabs,
    SuggestPages,
    SuggestCommands,
    SuggestHintSelect,
    SuggestHintOpen,
    SuggestHintNewTab,
    SuggestHintClose,
    ErrorFileTitle,
    ErrorTipConnection,
    ErrorTipVpn,
    ErrorTipLater,
    ErrorTipOtherSites,
    ErrorFileDetail,
    ErrorOpenInDefaultApp,
    MenuStop,
    // Find in page
    MenuFind,
    MenuFindNext,
    MenuFindPrevious,
    FindPlaceholder,
    FindDone,
    /// The counter when nothing matches.
    FindNoMatches,
    /// The counter when WebKit found a match the page script cannot count.
    FindMatchFound,
    /// What VoiceOver reads for "3 / 12" ({current}, {total}).
    FindMatchOf,
    /// "1 match" ({count}).
    FindOneMatch,
    /// "12 matches" ({count}).
    FindMatches,
    /// The find bar's case-sensitive option.
    FindMatchCase,
    // Page zoom
    MenuZoomIn,
    MenuZoomOut,
    MenuActualSize,
    // Printing
    MenuPrint,
    MenuExportPDF,
    // Site permissions
    PermissionCamera,
    PermissionMicrophone,
    PermissionCameraAndMicrophone,
    PermissionLocation,
    /// Stands in for the site name when a local file asks.
    PermissionThisPage,
    /// Asked the first time a site starts a download (decision 53b).
    PermissionDownloads,
    SettingsDownloadsName,
    SiteDownloads,
    SettingsLocation,
    SettingsLocationDeny,
    SettingsLocationAsk,
    SettingsLocationName,
    PanelChoose,
    PermissionAllow,
    PermissionDeny,
    PermissionRemember,
    SettingsSitePermissions,
    SettingsCamera,
    SettingsMicrophone,
    SettingsAllowed,
    SettingsDenied,
    SettingsForget,
    SettingsSitePermissionsNote,
    // New tab page
    // Site login (HTTP authentication)
    AuthTitle,
    AuthRealm,
    AuthRetry,
    AuthInsecure,
    AuthUser,
    AuthPassword,
    AuthLogIn,
    // Insecure page indicator
    SecurityNotSecure,
    SecurityTitle,
    SecurityDetail,
    SecurityPasswordDetail,
    // Web extensions
    ExtensionInstallTitle,
    ExtensionInstallPermissions,
    ExtensionInstallSites,
    ExtensionInstallNone,
    ExtensionAdd,
    ExtensionLoadFailed,
    ExtensionPermissionRequest,
    SettingsAddExtension,
    SettingsNoExtensions,
    SettingsRemove,
    SettingsExtensionOptions,
    SettingsExtensionsNote,
    /// The per-extension switch of the service-worker-as-page workaround
    /// (ADR 0047).
    SettingsExtensionBackgroundAsPage,
    /// Under an extension whose background runs as a page.
    SettingsExtensionBackgroundAsPageNote,
    /// Under the switch while it is off.
    SettingsExtensionBackgroundAsPageOff,
    /// Under an extension the scan kept on its service worker;
    /// `{features}` lists what it uses.
    SettingsExtensionBackgroundKept,
    // Tabs
    NewTabTitle,
    CloseTab,
    SettingsDefaultBrowser,
    SettingsMakeDefault,
    SettingsIsDefault,
    /// Contains `{name}`.
    SettingsDefaultIsOther,
    SettingsDefaultNoneSet,
    SettingsDefaultNotInstalled,
    SettingsDefaultNote,
    ClearHistoryLastWeek,
    ClearDataHistory,
    ClearDataCookies,
    ClearDataCache,
    ClearDataDownloads,
    MenuPinTab,
    MenuRenameTab,
    MenuSleepTab,
    StartFavourites,
    StartEmptyTitle,
    StartEmptyBody,
    /// The new tab page's heading over recently visited sites (sentence
    /// case; the History menu has its own title).
    StartRecentlyVisited,
    StartPrivateBody,
    StartCustomise,
    /// The tooltip over the new tab page's search shortcut hints
    /// (`!w !yt …`), before the list.
    StartSearchShortcuts,
    MenuFocusMode,
    MenuWelcome,
    WelcomeWindowTitle,
    WelcomePageOf,
    WelcomeBack,
    WelcomeNext,
    WelcomeDone,
    WelcomeTitle,
    WelcomeIntro,
    WelcomeLayoutTitle,
    WelcomeLayoutBody,
    WelcomeSidebar,
    WelcomeTop,
    WelcomeBringTitle,
    WelcomeBringBody,
    WelcomeImportBookmarks,
    WelcomeBookmarksRow,
    WelcomeDefaultRow,
    WelcomeTipsTitle,
    WelcomeTipsBody,
    WelcomeTipCommands,
    WelcomeTipSwitch,
    WelcomeTipGlance,
    WelcomeSkip,
    MenuImportShared,
    MenuExportWorkspace,
    MenuExportSplitView,
    ShareExportFolder,
    ShareExportBoost,
    ShareSplitViewName,
    ShareFailed,
    ShareTooNew,
    ShareUnreadable,
    ShareNotInPrivate,
    ShareImportWorkspace,
    ShareImportFolder,
    ShareImportSplit,
    ShareImportBoost,
    ShareImportNote,
    ShareImport,
    MenuSiteInformation,
    SitePopUps,
    SiteAutoplay,
    SiteJavaScript,
    SiteAsInSettings,
    SiteSwitchedOn,
    SiteSwitchedOff,
    PermissionPopUp,
    SettingsMinimumFontSize,
    SettingsMinimumFontOff,
    SettingsMinimumFontPoints,
    SettingsMinimumFontNote,
    SettingsSiteSettings,
    SettingsSiteSettingsNote,
    SiteSecure,
    SiteNotSecure,
    SiteBlockTrackers,
    SiteCamera,
    SiteMicrophone,
    SiteLocation,
    SiteAllowed,
    SiteZoom,
    SiteZoomValue,
    SiteTrackers,
    SiteOtherCookies,
    SiteCameraAndMicrophone,
    SiteBlocked,
    SiteNotBlocked,
    SiteAsks,
    SiteBoost,
    SiteBrokenHint,
    SiteResetZoom,
    SiteRemoveData,
    SiteRemoveDataTitle,
    SiteRemoveDataNote,
    MenuShowLibrary,
    LibraryDownloads,
    LibraryHistory,
    LibraryBookmarks,
    LibraryBackToTabs,
    LibrarySearchHistory,
    LibraryNoDownloads,
    LibraryNoHistory,
    LibraryNoBookmarks,
    LibraryFinished,
    MenuWorkspaceTheme,
    ThemeTitle,
    ThemeColorCount,
    ThemeStrength,
    ThemeNone,
    MenuAddToEssentials,
    MenuRemoveFromEssentials,
    MenuGoToPinnedHome,
    GitHubRevoke,
    SettingsGitHub,
    GitHubNotConfigured,
    GitHubSignIn,
    GitHubFailed,
    GitHubEnterCode,
    GitHubCopyAndOpen,
    GitHubSignedInAs,
    GitHubChooseRepositories,
    GitHubSignOut,
    GitHubNote,
    SettingsPaneShortcuts,
    SettingsShortcutRecording,
    SettingsShortcutChange,
    SettingsShortcutReset,
    SettingsShortcutResetAll,
    SettingsShortcutSearch,
    SettingsShortcutFilterAll,
    SettingsShortcutFilterChanged,
    SettingsShortcutFilterUnassigned,
    SettingsShortcutApplyPreset,
    SettingsShortcutPresetWong,
    SettingsShortcutPresetConfirm,
    SettingsShortcutExport,
    SettingsShortcutImport,
    SettingsShortcutImportFailed,
    SettingsShortcutConflict,
    SettingsShortcutAddExtra,
    SettingsShortcutRemoveExtra,
    SettingsShortcutNoMatch,
    MenuHelp,
    MenuKeyboardShortcuts,
    /// Help > Show Crash Logs and the note after a crash (temporary,
    /// `services::crash_journal`).
    MenuShowCrashLogs,
    CrashNoticeTitle,
    CrashNoticeMessage,
    CrashNoticeShow,
    CrashNoticeLater,
    SettingsShortcutsNote,
    MenuZapElements,
    MenuShowZappedElements,
    ZapHint,
    MenuBoostSite,
    BoostTitle,
    BoostFont,
    BoostFontPage,
    BoostFontSystem,
    BoostFontSerif,
    BoostFontMonospaced,
    BoostBrightness,
    BoostContrast,
    BoostSaturation,
    BoostInvert,
    BoostCss,
    BoostNote,
    BoostReset,
    SettingsSiteLooks,
    SettingsBoosted,
    SettingsZappedCount,
    SettingsSiteLooksNote,
    SettingsTabLayout,
    SettingsCookieJars,
    SettingsInstalledExtensions,
    SettingsPaneTabs,
    SettingsPaneWebsites,
    SettingsPaneContainers,
    SettingsPaneExtensions,
    MenuNewLiveFolder,
    LiveFolderNewTitle,
    LiveFolderNewMessage,
    LiveFolderKind,
    LiveFolderAddress,
    LiveFolderFeed,
    LiveFolderGitHubIssues,
    LiveFolderGitHubPullRequests,
    LiveFolderAddressPlaceholder,
    LiveFolderNamePlaceholder,
    LiveFolderAddressInvalid,
    LiveFolderLabel,
    LiveFolderRefresh,
    LiveFolderRemove,
    LiveFolderLoading,
    LiveFolderFailed,
    LiveFolderEmpty,
    SettingsLiveFolders,
    SettingsLiveFoldersNote,
    FolderAddTo,
    FolderNew,
    FolderNewWithTabs,
    FolderRemoveTab,
    FolderRename,
    FolderRemove,
    FolderCloseTabs,
    FolderCollapsed,
    FolderExpanded,
    FolderDefaultName,
    FolderNameTitle,
    MenuSplitTabs,
    MenuCloseTabs,
    MenuRouteSite,
    RouteAnywhere,
    SettingsSiteRoutes,
    SettingsSiteRoutesNote,
    MediaPlay,
    MediaPause,
    MediaClose,
    MediaShowTab,
    MediaCardLabel,
    SettingsSleepTabs,
    SleepNever,
    SleepAfter15,
    SleepAfter30,
    SleepAfter60,
    SleepAfter120,
    SettingsSleepTabsNote,
    // Page tools (decision 39)
    MenuCopyAddress,
    MenuCopyAddressMarkdown,
    MenuScreenshot,
    MenuScreenshotWholePage,
    // Workspaces (decision 37)
    WorkspaceDefaultName,
    MenuNewWorkspace,
    MenuEditWorkspace,
    MenuDeleteWorkspace,
    MenuNextWorkspace,
    MenuPreviousWorkspace,
    MenuMoveToWorkspace,
    MenuOpenInSplitView,
    MenuCloseSplitView,
    GlanceClose,
    GlanceOpenAsTab,
    // Containers (decision 38)
    ContainerPersonal,
    ContainerWork,
    ContainerBanking,
    ContainerShopping,
    WorkspaceContainer,
    ContainerNone,
    SettingsContainersNote,
    SettingsAddContainer,
    SettingsEditContainer,
    // Proxies per container (decision 60a)
    SettingsProxyButton,
    SettingsSharedStore,
    SettingsProxiesNote,
    ProxyDialogTitle,
    ProxyDialogNote,
    ProxyType,
    ProxyTypeNone,
    ProxyTypeHttpConnect,
    ProxyTypeSocks5,
    ProxyServer,
    ProxyPort,
    ProxyUsername,
    ProxyPassword,
    ProxyExcluded,
    ProxyServerExample,
    ProxyPortExample,
    ProxyOptional,
    ProxyExcludedExample,
    /// The proxy dialog's switch: use the proxy only for `.i2p` and `.ygg`.
    ProxyOnlyOverlay,
    /// Its label in the form's label column.
    ProxyOnlyOverlayLabel,
    ProxyProblemHostMissing,
    ProxyProblemHostMalformed,
    ProxyProblemPort,
    ProxyProblemUsername,
    ProxyProblemPassword,
    ProxyProblemPasswordWithoutUsername,
    ProxyProblemExcludedDomain,
    ProxyProblemKeychain,
    DialogSave,
    ProxyRestartTitle,
    ProxyRestartMessage,
    ProxyRestartNow,
    ProxyRestartLater,
    ContainerNewTitle,
    ContainerEditTitle,
    ContainerColor,
    ContainerDeleteMessage,
    ColorNone,
    ColorBlue,
    ColorTurquoise,
    ColorGreen,
    ColorYellow,
    ColorOrange,
    ColorRed,
    ColorPink,
    ColorPurple,
    WorkspaceNewTitle,
    WorkspaceEditTitle,
    WorkspaceName,
    WorkspaceIcon,
    WorkspaceCreate,
    WorkspaceSave,
    WorkspaceDeleteTitle,
    WorkspaceDeleteMessage,
    WorkspaceDelete,
    MenuUnpinTab,
    MenuMuteTab,
    MenuUnmuteTab,
    TabPlayingSound,
    TabMuted,
    // The page context menu (decision 57)
    PageMenuOpenLinkInNewTab,
    PageMenuOpenLinkInBackgroundTab,
    PageMenuOpenLinkInPrivateWindow,
    PageMenuDownloadLinkedFile,
    PageMenuBookmarkLink,
    PageMenuCopyLink,
    PageMenuOpenImageInNewTab,
    PageMenuSaveImage,
    PageMenuCopyImage,
    PageMenuSearchWith,
    PageMenuBookmarkPage,
    // Camera and microphone in use (decision 57)
    TabCameraInUse,
    TabMicrophoneInUse,
    TabCameraAndMicrophoneInUse,
    MenuStopCamera,
    MenuStopMicrophone,
    MenuStopCameraAndMicrophone,
    // Share (decision 57)
    MenuShare,
    // Developer tools and View Source (decision 57)
    MenuViewPageSource,
    SourcePageTitle,
    SourcePageLabel,
    SourcePageLines,
    SourcePageCut,
    SourcePageGone,
    SettingsDeveloper,
    SettingsDeveloperSwitch,
    SettingsDeveloperNote,
    // Downloads: pause, resume and where files go (decision 57).
    DownloadPause,
    DownloadResume,
    DownloadPaused,
    DownloadCannotResume,
    DownloadSavedToStandardFolder,
    SettingsDownloads,
    SettingsDownloadsSaveTo,
    SettingsDownloadsChoose,
    SettingsDownloadsUseStandard,
    SettingsDownloadsAsk,
    SettingsDownloadsNote,
    QuitDownloadsOne,
    QuitDownloadsMany,
    QuitDownloadsDetail,
    QuitDownloadsQuit,
    // Downloads: the short note of a fallback (decision 57).
    DownloadInStandardFolder,
    // Moving tabs between windows and tab previews (decision 57).
    MenuMoveTabToNewWindow,
    TabMenuMoveToNewWindow,
    SettingsTabPreviewsSwitch,
    SettingsTabPreviewsNote,
    // Search shortcuts (decision 60d) and the private-window proxy (61a).
    SettingsPaneSearch,
    SettingsAddSearchShortcut,
    SettingsRestoreSearchShortcuts,
    SettingsSearchShortcutsNote,
    SettingsSearchShortcutsEmpty,
    SettingsSearchShortcutOn,
    SettingsSearchShortcutOff,
    SettingsSearchShortcutCannotTurnOn,
    SearchShortcutNewTitle,
    SearchShortcutEditTitle,
    SearchShortcutDialogNote,
    SearchShortcutTriggerExample,
    SearchShortcutTrigger,
    SearchShortcutScope,
    SearchShortcutScopeList,
    SearchShortcutScopeAll,
    SearchShortcutScopeChosen,
    SearchShortcutProblemName,
    SearchShortcutProblemTrigger,
    SearchShortcutProblemTriggerTaken,
    SearchShortcutProblemNoContainer,
    SearchShortcutDeleteTitle,
    SearchShortcutDeleteBuiltInNote,
    SearchShortcutDeleteOwnNote,
    SearchShortcutRestoreTitle,
    SearchShortcutRestoreNote,
    SearchShortcutRestore,
    SearchShortcutExportFailed,
    SearchShortcutImportUnreadable,
    SearchShortcutImportNotAFile,
    SearchShortcutImportNewer,
    SearchShortcutImportTitle,
    SearchShortcutImportSummary,
    SearchShortcutImportSkipped,
    SearchShortcutImportMore,
    SearchShortcutImportSwitchedOff,
    SearchShortcutImportConfirm,
    SearchShortcutEntryMalformed,
    SearchShortcutEntryNoContainer,
    SearchShortcutEntryTooMany,
    SearchShortcutEntryNumber,
    SearchShortcutScopeEverywhere,
    SearchShortcutScopeShared,
    SearchShortcutScopeNowhere,
    SettingsPrivateWindowProxy,
    SettingsPrivateWindowProxyNone,
    SettingsPrivateWindowProxyNote,
    SettingsGroupBrowsing,
    SettingsGroupPrivacy,
    SettingsGroupCustomisation,
    SettingsBack,
    SettingsForward,
    SettingsNewTabPage,
    SettingsNewTabClock,
    SettingsNewTabClockNote,
    SettingsNewTabSearch,
    SettingsNewTabFavourites,
    SettingsNewTabFavouritesNote,
    SettingsNewTabRecent,
    SettingsNewTabRecentNote,
    SettingsNewTabSearchNote,
    SettingsSectionBehaviour,
    SettingsNoSearchEngines,
    GitHubNotSignedIn,
    SettingsNoLiveFolders,
    SettingsPrivateWindowProxyTitle,
    SettingsSearchShortcutsTitle,
    SettingsShortcutCommands,
    SettingsShortcutPreset,
    SettingsShortcutFilter,
    SettingsShortcutRecord,
    SettingsShortcutClear,
}

thread_local! {
    /// The interface language. UI runs on the main thread only.
    static ACTIVE_LANGUAGE: Cell<Language> = const { Cell::new(Language::English) };
}

/// Sets the language later calls to [`text`] use.
pub fn set_active_language(language: Language) {
    ACTIVE_LANGUAGE.set(language);
}

pub fn active_language() -> Language {
    ACTIVE_LANGUAGE.get()
}

/// The string for `key` in the active language.
pub fn text(key: Text) -> &'static str {
    text_in(active_language(), key)
}

/// The string for `key` in a specific language.
pub fn text_in(language: Language, key: Text) -> &'static str {
    match language {
        Language::English => english::text(key),
        Language::Turkish => turkish::text(key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_preferences_pick_the_first_supported_language() {
        assert_eq!(
            Language::from_system_preferences(["tr-TR", "en-US"]),
            Language::Turkish
        );
        assert_eq!(
            Language::from_system_preferences(["de-DE", "en-GB"]),
            Language::English
        );
        assert_eq!(
            Language::from_system_preferences(["de-DE", "tr_TR"]),
            Language::Turkish
        );
        assert_eq!(Language::from_system_preferences(["ja"]), Language::English);
        assert_eq!(Language::from_system_preferences([]), Language::English);
    }

    #[test]
    fn codes_round_trip() {
        for language in Language::ALL {
            assert_eq!(Language::from_code(language.code()), Some(language));
        }
        assert_eq!(Language::from_code("xx"), None);
    }

    #[test]
    fn languages_differ_where_expected() {
        assert_eq!(text_in(Language::English, Text::NewTabTitle), "New Tab");
        assert_eq!(text_in(Language::Turkish, Text::NewTabTitle), "Yeni Sekme");
    }
}
