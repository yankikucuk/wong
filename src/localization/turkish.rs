//! Turkish interface strings. Follows the wording of Turkish macOS menus
//! (for example "Geri Al", "Tümünü Seç", "wong'dan Çık").

use super::Text;

pub fn text(key: Text) -> &'static str {
    match key {
        Text::MenuAbout => "wong Hakkında",
        Text::MenuLanguage => "Dil",
        Text::MenuLanguageSystem => "Sistem Dilini Kullan",
        Text::MenuHide => "wong'u Gizle",
        Text::MenuHideOthers => "Diğerlerini Gizle",
        Text::MenuShowAll => "Tümünü Göster",
        Text::MenuQuit => "wong'dan Çık",

        Text::MenuFile => "Dosya",
        Text::MenuNewTab => "Yeni Sekme",
        Text::MenuNewWindow => "Yeni Pencere",
        Text::MenuNewPrivateWindow => "Yeni Gizli Pencere",
        Text::MenuOpenLocation => "Konum Aç…",
        Text::MenuCloseTab => "Sekmeyi Kapat",
        Text::MenuCloseWindow => "Pencereyi Kapat",

        Text::MenuEdit => "Düzen",
        Text::MenuUndo => "Geri Al",
        Text::MenuRedo => "Yinele",
        Text::MenuCut => "Kes",
        Text::MenuCopy => "Kopyala",
        Text::MenuPaste => "Yapıştır",
        Text::MenuSelectAll => "Tümünü Seç",

        Text::MenuView => "Görüntü",
        Text::MenuReloadPage => "Sayfayı Yeniden Yükle",
        Text::MenuTabsOnTop => "Sekmeler Üstte",
        Text::MenuTabsInSidebar => "Sekmeler Kenar Çubuğunda",
        Text::MenuToggleSidebar => "Kenar Çubuğunu Göster veya Gizle",
        Text::MenuEnterFullScreen => "Tam Ekrana Geç",

        Text::MenuHistory => "Geçmiş",
        Text::MenuBack => "Geri",
        Text::MenuForward => "İleri",

        Text::MenuWindow => "Pencere",
        Text::MenuMinimize => "Küçült",
        Text::MenuZoom => "Büyüt",
        Text::MenuNextTab => "Sonraki Sekmeyi Göster",
        Text::MenuPreviousTab => "Önceki Sekmeyi Göster",

        Text::ToolbarBack => "Geri",
        Text::ToolbarForward => "İleri",
        Text::ToolbarReload => "Yeniden Yükle",
        Text::ToolbarAddress => "Adres",
        Text::ToolbarNewTab => "Yeni Sekme",
        Text::AddressPlaceholder => "Ara veya adres gir",
        Text::AddressPlaceholderPrivate => "Gizli · Ara veya adres gir",
        Text::PrivateWindowTitleSuffix => "Gizli",

        Text::ToolbarProtection => "Koruma",
        Text::ProtectionOn => "İzleyiciler ve reklamlar engelleniyor",
        Text::ProtectionOffForSite => "Bu sitede koruma kapalı",
        Text::ProtectionStarting => "Koruma başlatılıyor…",
        Text::ProtectionUnavailable => "Koruma başlatılamadı",
        Text::ProtectionTurnOffForSite => "{site} için Kapat",
        Text::ProtectionTurnOnForSite => "{site} için Aç",
        Text::ProtectionNoSite => "Korumayı yönetmek için bir sayfa aç",

        Text::MenuShowAllHistory => "Tüm Geçmişi Göster",
        Text::MenuClearHistory => "Geçmişi Temizle…",
        Text::MenuRecentlyVisited => "Son Ziyaret Edilenler",
        Text::MenuBookmarks => "Yer İmleri",
        Text::MenuAddBookmark => "Yer İmi Ekle…",
        Text::MenuShowBookmarks => "Tüm Yer İmlerini Göster",
        Text::MenuBookmarksEmpty => "Yer İmi Yok",
        Text::AddBookmarkTitle => "Yer İmi Ekle",
        Text::AddBookmarkName => "Ad",
        Text::AddBookmarkFolder => "Klasör",
        Text::AddBookmarkTopLevel => "Yer İmleri",
        Text::DialogAdd => "Ekle",
        Text::DialogCancel => "Vazgeç",
        Text::DialogClear => "Temizle",
        Text::ClearHistoryTitle => "Geçmişi Temizle",
        Text::ClearHistoryMessage => "Seçilen geçmiş bu Mac'ten silinir. Yer imleri korunur.",
        Text::ClearHistoryLastHour => "Son Bir Saat",
        Text::ClearHistoryToday => "Bugün",
        Text::ClearHistoryTodayAndYesterday => "Bugün ve Dün",
        Text::ClearHistoryAll => "Tüm Geçmiş",
        Text::HistoryPageTitle => "Geçmiş",
        Text::HistoryPageSearch => "Geçmişte ara",
        Text::HistoryPageEmpty => {
            "Ziyaret ettiğin sayfalar burada görünür. Gizli pencereler asla kaydedilmez."
        }
        Text::HistoryPageNoResults => "Eşleşen sayfa yok",
        Text::HistoryPageToday => "Bugün",
        Text::HistoryPageYesterday => "Dün",
        Text::BookmarksPageTitle => "Yer İmleri",
        Text::BookmarksPageEmpty => "⌘D ile yer imi ekleyebilirsin.",
        Text::BookmarksPageNewFolder => "Yeni Klasör",
        Text::BookmarksPageUntitledFolder => "Adsız Klasör",
        Text::BookmarksPageRename => "Yeniden Adlandır",
        Text::BookmarksPageDeleteFolderConfirm => "Bu klasör ve içindeki her şey silinsin mi?",
        Text::PageDelete => "Sil",

        Text::NewTabTitle => "Yeni Sekme",
        Text::CloseTab => "Sekmeyi Kapat",
    }
}
