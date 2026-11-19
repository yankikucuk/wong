//! Turkish interface strings. Follows the wording of Turkish macOS menus
//! (for example "Geri Al", "Tümünü Seç", "wong'dan Çık").

use super::Text;

/// The Turkish string for `key`; the exhaustive `match` makes a missing
/// string a compile error.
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
        Text::MenuOpenFile => "Dosya Aç…",
        Text::MenuCloseOtherTabs => "Diğer Sekmeleri Kapat",
        Text::MenuUseSelectionForFind => "Seçimi Bulmak İçin Kullan",
        Text::MenuReloadFromOrigin => "Önbelleksiz Yenile",
        Text::MenuStartPage => "Başlangıç Sayfası",
        Text::MenuCommands => "Komutlar…",
        Text::MenuSplitWithPreviousTab => "Önceki Sekmeyle Böl",
        Text::MenuNextPane => "Sonraki Bölme",
        Text::MenuPreviousPane => "Önceki Bölme",
        Text::MenuSearchTabs => "Sekmelerde Ara…",
        Text::MenuMoveTabLeft => "Sekmeyi Sola Taşı",
        Text::MenuMoveTabRight => "Sekmeyi Sağa Taşı",
        Text::MenuClearTabs => "Sekmeleri Temizle",
        Text::SidebarClear => "Temizle",
        Text::SidebarClearTip => {
            "Bu çalışma alanının sabitlenmemiş sekmelerini kapatır. Kapatılan Sekmeyi Yeniden Aç geri getirir."
        }
        Text::SidebarWorkspaces => "Çalışma Alanları",
        Text::MenuLinkHints => "Klavyeyle Tıkla",
        Text::MenuFocusNextArea => "Odağı Sonraki Alana Taşı",
        Text::MenuFocusPreviousArea => "Odağı Önceki Alana Taşı",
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
        Text::PrivateWindowTitleSuffix => "Gizli",
        Text::PrivateWindowLabel => "Gizli",

        Text::ToolbarProtection => "Koruma",
        Text::ProtectionOn => "İçerik engelleme açık",
        Text::ProtectionPartlyUnavailable => {
            "İçerik engelleme açık; bazı kategoriler kullanılamadı"
        }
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
        Text::ClearHistoryMessage => {
            "İşaretlediklerin, seçilen süre için bu Mac'ten silinir. Yer imleri korunur."
        }
        Text::ClearHistoryLastHour => "Son Bir Saat",
        Text::ClearHistoryToday => "Bugün",
        Text::ClearHistoryTodayAndYesterday => "Bugün ve Dün",
        Text::ClearHistoryAll => "Tüm Zamanlar",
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

        Text::ToolbarReader => "Okuma Modu",
        Text::MenuShowReader => "Okuma Modunu Göster",
        Text::MenuHideReader => "Okuma Modunu Gizle",
        Text::ToolbarDownloads => "İndirmeler",
        Text::DownloadPreparing => "Hazırlanıyor…",
        Text::DownloadFailed => "Başarısız",
        Text::DownloadCancel => "İndirmeyi Durdur",
        Text::DownloadsShowFolder => "İndirilenler klasörünü göster",
        Text::DownloadsClear => "Listeyi temizle",

        Text::MenuSettings => "Ayarlar…",
        Text::SettingsGeneral => "Genel",
        Text::SettingsPrivacy => "Gizlilik",
        Text::SettingsTabsTop => "Üstte",
        Text::SettingsTabsSidebar => "Kenar çubuğunda",
        Text::SettingsLanguage => "Dil:",
        Text::SettingsHistory => "Geçmişi sakla:",
        Text::RetentionOneDay => "Bir gün",
        Text::RetentionOneWeek => "Bir hafta",
        Text::RetentionThirtyDays => "30 gün",
        Text::RetentionOneYear => "Bir yıl",
        Text::RetentionForever => "Süresiz",
        Text::SettingsHistoryNote => "Gizli pencereler asla kaydedilmez.",
        Text::SettingsProtectionOff => "Koruma kapalı:",
        Text::SettingsNoSites => "Site yok",
        Text::SettingsTurnProtectionOn => "Aç",
        Text::SettingsWebsiteData => "Web sitesi verileri:",
        Text::SettingsClearWebsiteData => "Tüm Web Sitesi Verilerini Sil…",
        Text::SettingsClearWebsiteDataNote => {
            "Çerezler, önbellek ve site depolaması. Web sitelerindeki oturumların kapanır."
        }
        Text::ClearWebsiteDataTitle => "Tüm web sitesi verileri silinsin mi?",
        Text::DialogRemove => "Sil",

        Text::DialogOK => "Tamam",
        Text::PageDialogFrom => "{site} sayfasından",

        Text::ProtectionStartingTitle => "Koruma hazırlanıyor",
        Text::ProtectionStartingDetail => {
            "Sayfa, engelleme hazır olur olmaz açılacak. Bu bir güncellemeden sonra ya da bir kategori ilk kez kullanıldığında bir kez olur."
        }

        Text::ProtectionOffEverywhere => "İçerik engelleme kapalı",
        Text::ProtectionTurnOnEverywhere => "Korumayı Aç",
        Text::SettingsBlockTrackers => "İstenmeyen içeriği engelle",
        Text::SettingsProtectionNote => {
            "Aşağıdaki bütün kategorilerin anahtarı. Kapalıyken sayfalar engelleme olmadan yüklenir ve hiçbir şey hazırlanmaz."
        }

        Text::SettingsBlockingSection => "İçerik engelleme",
        Text::SettingsBlockingCategoriesNote => {
            "Bir kategoriyi açıp kapatmak hemen geçerli olur. İlk kez kullanılan önce hazırlanır; sayfalar onu bekler."
        }
        Text::CategoryAds => "Reklamlar",
        Text::CategoryAdsNote => "Reklamlar ve reklam sunucuları (EasyList).",
        Text::CategoryTrackers => "İzleyiciler",
        Text::CategoryTrackersNote => {
            "Seni siteler arasında izleyen betikler ve pikseller (EasyPrivacy)."
        }
        Text::CategoryCookieNotices => "Çerez bildirimleri",
        Text::CategoryCookieNoticesNote => {
            "Çerez bildirimlerini cevaplamadan gizler; birkaç site o zaman kaymayı durdurur (EasyList Cookie)."
        }
        Text::CategorySocialWidgets => "Sosyal medya düğmeleri",
        Text::CategorySocialWidgetsNote => {
            "Paylaş düğmeleri ve gömülü sosyal medya akışları (Fanboy Social)."
        }
        Text::CategoryAnnoyances => "Rahatsız edici öğeler",
        Text::CategoryAnnoyancesNote => {
            "Bülten pencereleri, bildirim istekleri, sohbet kutuları ve benzerleri (EasyList)."
        }
        Text::CategoryTurkish => "Türkçe siteler",
        Text::CategoryTurkishNote => "Türkçe sitelerdeki reklamlar (AdGuard Turkish).",
        Text::CategoryYouTubeAds => "YouTube reklamları",
        Text::CategoryYouTubeAdsNote => {
            "youtube.com'daki video reklamları, reklam kartları ve reklam istekleri (wong'un kendi kuralları ve betiği)."
        }
        Text::SettingsYouTubeAdsNote => {
            "YouTube reklamları sunma biçimini sık sık değiştirir; videolar oynamazsa bunu kapat. Yalnızca youtube.com'da çalışır."
        }
        Text::ListYouTubeAdsName => "YouTube reklam kuralları ve betiği",
        Text::ListUpdatedWithWong => {
            "wong için yazıldı · Listeleri Güncelle ile değil, wong ile güncellenir"
        }
        Text::CategoryPreparing => "Hazırlanıyor…",
        Text::CategoryUpdating => "Güncelleniyor…",
        Text::CategoryUnavailable => "Kullanılamadı: {reason}",
        Text::ProtectionPreparingCategory => "“{category}” hazırlanıyor",
        Text::SettingsFilterLists => "Filtre listeleri",
        Text::SettingsUpdateLists => "Listeleri Güncelle",
        Text::SettingsUpdateAllLists => "Tüm Listeleri Güncelle",
        Text::SettingsUseBundledLists => "Uygulamayla Gelen Listeleri Kullan",
        Text::SettingsListsChecking => "Listeler denetleniyor…",
        Text::SettingsListsLastCheck => "Son denetim: {date}",
        Text::SettingsListsNeverChecked => {
            "Hiç denetlenmedi; wong ile gelen listeler kullanılıyor."
        }
        Text::SettingsUpdateListsNothingInUse => {
            "Listeleri Güncelle kapalı: açık tek kategori olan YouTube reklamlarının indirilecek listesi yok."
        }
        Text::SettingsListsPrivacyNote => {
            "Her listenin sunucusu IP adresini ve saati görür, ağın sunucuların adlarını görür, indirdiğin listeler de hangi kategorileri kullandığını gösterir; sen düğmeye basmadıkça hiçbir şey indirilmez."
        }
        Text::SettingsListsLicenceNote => {
            "AdGuard Turkish GPL-3.0 lisanslıdır; lisans metni wong ile birlikte Contents/Resources/FilterLists içinde gelir."
        }
        Text::SettingsListHomepage => "Ana Sayfa",
        Text::ListVersion => "sürüm {version}",
        Text::ListModified => "değişiklik {date}",
        Text::ListBundled => "wong ile gelen {date}",
        Text::ListUpdatedCopy => "güncellenmiş kopya kullanılıyor",
        Text::ListResultUpdated => "Güncellendi",
        Text::ListResultUpToDate => "Güncel",
        Text::ListResultNotKept => "wong kapanana kadar güncel, ama kaydedilemedi: {reason}",
        Text::ListResultRefused => "Önceki kopya kullanılıyor: {reason}",
        Text::RefusalNoAnswer => "sunucu cevap vermedi",
        Text::RefusalStatus => "sunucu {status} ile cevap verdi",
        Text::RefusalTooLarge => "{size} sınırından büyük",
        Text::RefusalNotTextFile => "metin dosyası değil",
        Text::RefusalWrongHeader => "başlığı bu listeye ait değil",
        Text::RefusalFilterCount => "yaklaşık {bundled} yerine {found} filtre",
        Text::RefusalTooManyRules => "{rules} kural WebKit listelerine sığmıyor",
        Text::RefusalWholeSiteExceptions => {
            "sitelerin tamamında engellemeyi kapatan {count} yeni istisna ekliyor"
        }
        Text::RefusalCompile => "WebKit derleyemedi ({message})",
        Text::SiteBlockingCategories => "Engellenenler",

        Text::ErrorOfflineTitle => "İnternete bağlı değilsin",
        Text::ErrorOfflineDetail => "Wi-Fi'ı ya da ağ bağlantını kontrol edip tekrar dene.",
        Text::ErrorHostTitle => "Bu site bulunamadı",
        Text::ErrorHostDetail => {
            "{site} adına yanıt veren bir sunucu yok; adreste yazım hatası olup olmadığına bak."
        }
        Text::ErrorTimeoutTitle => "Site çok uzun süre yanıt vermedi",
        Text::ErrorTimeoutDetail => "{site} yoğun ya da çalışmıyor olabilir; birazdan tekrar dene.",
        Text::ErrorSecureTitle => "Güvenli bağlantı kurulamadı",
        Text::ErrorSecureDetail => {
            "wong {site} sitesinin kimliğini doğrulayamadığı için sayfayı açmadı."
        }
        Text::ErrorHttpOnlyTitle => "Bu sitenin güvenli bağlantısı yok",
        Text::ErrorHttpOnlyDetail => {
            "{site} düz http ile istendi; bu bağlantıda ağdaki başkaları gördüklerini ve gönderdiklerini okuyup değiştirebileceği için wong siteye hiçbir şey göndermedi."
        }
        Text::ErrorOpenAnyway => "Yine de Aç",
        Text::ErrorShowCertificate => "Sertifikayı Göster",
        Text::CertificateShow => "Sertifikayı Göster…",
        Text::CertificateChain => "Sertifikalar",
        Text::CertificateName => "Ad",
        Text::CertificateOrganization => "Kuruluş",
        Text::CertificateIssuer => "Veren",
        Text::CertificateValidFrom => "Geçerlilik başlangıcı",
        Text::CertificateValidUntil => "Geçerlilik bitişi",
        Text::CertificateFingerprint => "SHA-256 parmak izi",
        Text::CertificateUnnamed => "Adsız sertifika",
        Text::CertificateNotStated => "Belirtilmemiş",
        Text::CertificateHint => {
            "Sunucunun gönderdiği budur. macOS'in güvenmediği bir sertifika buradan kabul edilemez."
        }
        Text::CertificateProblemExpired => "Sitenin sertifikasının süresi {date} tarihinde doldu.",
        Text::CertificateProblemNotYetValid => {
            "Sitenin sertifikası {date} tarihinden önce geçerli değil. Bu Mac'in tarih ve saatini kontrol et."
        }
        Text::CertificateProblemWrongHost => {
            "Sertifika başka siteler için düzenlenmiş, {site} için değil."
        }
        Text::CertificateProblemSelfSigned => {
            "Site sertifikasını kendisi düzenlemiş; bu Mac'in güvendiği bir kurum ona kefil değil."
        }
        Text::CertificateProblemUntrustedIssuer => {
            "Sertifikayı veren kurum bu Mac'in güvendiği kurumlardan değil."
        }
        Text::CertificateProblemUnverified => "macOS sitenin sertifikasını doğrulayamadı.",
        Text::CertificateMissingNotSecureAnswer => {
            "Hiç sertifika gelmedi: güvenli bağlantı kurmadan bir şey yanıt verdi; bu ağdaki bir filtre ya da eski bir protokol kullanan bir sunucu olabilir."
        }
        Text::CertificateMissingEndedEarly => {
            "Hiç sertifika gelmedi: bağlantı, sunucu sertifikasını göndermeden kapandı."
        }
        Text::ErrorOpenAnywayNote => {
            "Yine de Aç, {site} sitesinin wong kapanana kadar şifrelemesiz açılmasına izin verir; gizli pencerede ise o pencere kapanana kadar."
        }
        Text::ErrorBlockedTitle => "Koruma bu sayfayı engelledi",
        Text::ErrorBlockedDetail => "{site}, wong'un engellediği izleyici ve reklam listelerinde.",
        Text::ErrorBlockedTip => "Yine de açmak için geldiğin sitede korumayı kapat.",
        Text::ErrorGenericTitle => "Bu sayfa açılamadı",
        Text::ErrorGenericDetail => "{site} açılırken bir sorun oluştu.",
        Text::ErrorFileTitle => "wong bu dosyayı gösteremiyor",
        Text::ErrorFileDetail => {
            "{site}, wong'un gösteremediği ya da oynatamadığı bir biçimde, ama macOS'in bu dosya için kullandığı uygulama onu açabilir."
        }
        Text::ErrorOpenInDefaultApp => "Varsayılan Uygulamada Aç",
        Text::SuggestSearchFor => "“{query}” için ara",
        Text::SuggestGoTo => "{site} adresine git",
        Text::SuggestSearchSiteFor => "{name} içinde “{query}” ara",
        Text::SuggestOpenShortcutSite => "{name} sitesini aç",
        Text::SuggestSwitchToTab => "Sekmeye geç",
        Text::SuggestOpenTabs => "Açık sekmeler",
        Text::SuggestPages => "Yer imleri ve geçmiş",
        Text::SuggestCommands => "Komutlar",
        Text::SuggestHintSelect => "seç",
        Text::SuggestHintOpen => "aç",
        Text::SuggestHintNewTab => "yeni sekme",
        Text::SuggestHintClose => "kapat",
        Text::ErrorTipConnection => "Wi-Fi'nin ya da kablonun bağlı olduğunu denetle.",
        Text::ErrorTipVpn => "Açık bir VPN ya da proxy varsa kapatmayı dene.",
        Text::ErrorTipLater => "Biraz sonra yeniden dene.",
        Text::ErrorTipOtherSites => "Başka sitelerin açılıp açılmadığına bak.",
        Text::ErrorRetry => "Tekrar Dene",
        Text::ErrorStoppedTitle => "Bu sayfa çalışmayı durdurdu",
        Text::ErrorStoppedDetail => {
            "{site} sayfası bir sorunla karşılaştı ve durduruldu; diğer sekmelerin etkilenmedi."
        }
        Text::ErrorReload => "Yeniden Yükle",
        Text::MenuStop => "Durdur",

        Text::MenuFind => "Bul…",
        Text::MenuFindNext => "Sonrakini Bul",
        Text::MenuFindPrevious => "Öncekini Bul",
        Text::FindPlaceholder => "Sayfada bul",
        Text::FindDone => "Bitti",
        Text::FindNoMatches => "Eşleşme yok",
        Text::FindMatchFound => "Bulundu",
        Text::FindMatchOf => "{total} eşleşmeden {current}.",
        Text::FindOneMatch => "{count} eşleşme",
        Text::FindMatches => "{count} eşleşme",
        Text::FindMatchCase => "Büyük/Küçük Harfe Duyarlı",

        Text::MenuZoomIn => "Yakınlaştır",
        Text::MenuZoomOut => "Uzaklaştır",
        Text::MenuActualSize => "Gerçek Boyut",

        Text::MenuPrint => "Yazdır…",
        Text::MenuExportPDF => "PDF Olarak Dışa Aktar…",

        Text::MenuReopenClosedTab => "Kapatılan Sekmeyi Yeniden Aç",

        Text::PermissionCamera => "{site} kameranı kullanmak istiyor.",
        Text::PermissionMicrophone => "{site} mikrofonunu kullanmak istiyor.",
        Text::PermissionCameraAndMicrophone => "{site} kameranı ve mikrofonunu kullanmak istiyor.",
        Text::PermissionAllow => "İzin Ver",
        Text::PermissionDeny => "İzin Verme",
        Text::PermissionRemember => "Bu site için kararımı hatırla",
        Text::SettingsSitePermissions => "Site izinleri:",
        Text::SettingsCamera => "Kamera",
        Text::SettingsMicrophone => "Mikrofon",
        Text::SettingsAllowed => "izin verildi",
        Text::SettingsDenied => "izin verilmedi",
        Text::SettingsForget => "Unut",
        Text::SettingsSitePermissionsNote => {
            "Hatırlamayı seçmediğin sürece siteler her seferinde sorar."
        }

        Text::PermissionLocation => "{site} konumunu kullanmak istiyor.",
        Text::PermissionThisPage => "Bu sayfa",
        Text::PermissionDownloads => "{site} dosya indirebilsin mi?",
        Text::SettingsDownloadsName => "İndirmeler",
        Text::SiteDownloads => "İndirmeler",
        Text::SettingsLocation => "Konum:",
        Text::SettingsLocationDeny => "Her zaman reddet",
        Text::SettingsLocationAsk => "Sor",
        Text::SettingsLocationName => "Konum",
        Text::PanelChoose => "Seç",

        Text::AuthTitle => "{site} sitesine giriş yap",
        Text::AuthRealm => "Site diyor ki: “{realm}”",
        Text::AuthRetry => "Kullanıcı adı ya da şifre kabul edilmedi. Tekrar dene.",
        Text::AuthInsecure => "Bu bağlantı güvenli değil: şifre şifrelenmeden gönderilir.",
        Text::AuthUser => "Kullanıcı adı",
        Text::AuthPassword => "Şifre",
        Text::AuthLogIn => "Giriş Yap",

        Text::SecurityNotSecure => "Güvenli Değil",
        Text::SecurityTitle => "{site} ile bağlantın güvenli değil",
        Text::SecurityDetail => {
            "Bu sayfaya gönderdiğin her şey, örneğin şifreler ya da kart bilgileri, ağdaki başkaları tarafından okunabilir."
        }
        Text::SecurityPasswordDetail => "Bu sayfada şifre alanı var. Buraya şifre girme.",

        Text::SettingsSearchEngine => "Arama motoru:",
        Text::SettingsSearchEngines => "Arama motorların:",
        Text::SettingsAddSearchEngine => "Arama Motoru Ekle…",
        Text::SettingsSearchEnginesNote => {
            "Eklediğin motor varsayılan arama motoru olabilir. Bir sitede, sözcüklerinin önüne ya da arkasına yazılan !w gibi bir kısayolla aramak için Ayarlar > Arama'da bir arama kısayolu ekle. wong bir motora yalnızca onunla arama yaptığında bağlanır."
        }
        Text::SearchEngineNewTitle => "Arama motoru ekle",
        Text::SearchEngineNewNote => {
            "Adres https:// ile başlamalı ve sözcüklerinin geleceği yerde bir kez %s içermeli."
        }
        Text::SearchEngineName => "Ad:",
        Text::SearchEngineAddress => "Adres:",
        Text::SearchEngineAddressExample => "https://example.com/search?q=%s",
        Text::SearchEngineProblemName => "Motora en çok 40 karakterlik bir ad ver.",
        Text::SearchEngineProblemNameTaken => "Bu adı başka bir arama motoru kullanıyor.",
        Text::SearchEngineProblemHttps => {
            "Adres https:// ile başlamalı. Güvenli bağlantısı olmayan motorlar eklenemez."
        }
        Text::SearchEngineProblemAddress => {
            "Adreste https:// ardından bir site olmalı; boşluk ya da kullanıcı adı içeremez."
        }
        Text::SearchEngineProblemNoPlaceholder => {
            "Adres, aradığın sözcüklerin geleceği yerde %s içermeli."
        }
        Text::SearchEngineProblemManyPlaceholders => {
            "Adres %s ifadesini yalnızca bir kez içerebilir."
        }
        Text::SearchEngineProblemPlaceholderInHost => {
            "%s site adından sonra gelmeli; böylece sözcüklerin siteyi seçemez."
        }

        Text::SettingsBlockAutoplay => "Sesli videoları kendiliğinden başlatma",
        Text::SettingsAutoplayNote => {
            "Yeni sekmelerde, açık sekmelerde ise bir sonraki sayfadan itibaren geçerli olur. Sessiz önizlemeler oynamaya devam eder. Tek bir site Görüntü > Site Bilgisi… içinden ayrı tutulabilir."
        }
        Text::SettingsDensity => "Yoğunluk:",
        Text::SettingsDensityAiry => "Ferah",
        Text::SettingsHideSidebar => "Kenar çubuğunu gizleyince:",
        Text::SettingsControlTab => "⌃Tab:",
        Text::SettingsControlTabRecent => "Son kullanılan sekmeler",
        Text::SettingsControlTabOrder => "Sekme sırasıyla",
        Text::SettingsHideSidebarFully => "Tamamen gizlensin",
        Text::SettingsHideSidebarToRail => "Simge şeridi kalsın",
        Text::SettingsDensityCompact => "Kompakt",
        Text::SettingsDensityNote => {
            "Kompakt, ekrana daha çok sekme sığdırır. Açık pencereler yeniden açılınca tamamen değişir."
        }
        Text::SettingsFormatJson => "JSON'u düzenli göster",
        Text::SettingsFormatJsonNote => {
            "Sitelerden ve dosyalardan gelen JSON okunur bir ağaç olarak gösterilir. Ham, özgün metni gösterir."
        }
        Text::JsonFormatted => "Biçimli",
        Text::JsonRaw => "Ham",
        Text::JsonFilter => "Süz",
        Text::JsonFilterHint => "Süzmek için ⌘F",
        Text::JsonOneKey => "{count} anahtar",
        Text::JsonKeys => "{count} anahtar",
        Text::JsonOneItem => "{count} öge",
        Text::JsonItems => "{count} öge",
        Text::JsonCopiedPath => "Yol kopyalandı",
        Text::JsonInvalid => "Bu JSON'da bir hata var:",

        Text::MenuImportBookmarks => "Yer İmlerini İçe Aktar…",
        Text::MenuExportBookmarks => "Yer İmlerini Dışa Aktar…",
        Text::ImportedFolderName => "İçe Aktarılan Yer İmleri",
        Text::ImportDoneTitle => "{count} yer imi içe aktarıldı",
        Text::ImportDoneDetail => "“{folder}” klasöründeler.",
        Text::ImportNothingTitle => "Yer imi bulunamadı",
        Text::ImportNothingDetail => {
            "Safari, Chrome ya da Firefox'tan dışa aktarılmış bir yer imi dosyası (HTML) seç."
        }
        Text::ExportFileName => "wong Yer İmleri.html",

        Text::ExtensionInstallTitle => "“{name}” eklensin mi?",
        Text::ExtensionInstallPermissions => "İstediği izinler: {permissions}",
        Text::ExtensionInstallSites => "Okuyup değiştirebileceği siteler: {sites}",
        Text::ExtensionInstallNone => "Hiçbir izin istemiyor.",
        Text::ExtensionAdd => "Ekle",
        Text::ExtensionLoadFailed => "Bu eklenti yüklenemedi",
        Text::ExtensionPermissionRequest => "“{name}” ek erişim istiyor: {items}",
        Text::SettingsAddExtension => "Eklenti Ekle…",
        Text::SettingsNoExtensions => "Eklenti yok",
        Text::SettingsRemove => "Kaldır",
        Text::SettingsExtensionOptions => "Seçenekler…",
        Text::SettingsExtensionsNote => {
            "manifest.json içeren bir klasör ya da .zip (Chrome veya Firefox eklentisi). Eklentiler gizli pencerelerde hiç çalışmaz."
        }
        Text::SettingsExtensionBackgroundAsPage => "Arka plan sayfa olarak",
        Text::SettingsExtensionBackgroundAsPageNote => {
            "Arka plan sayfa olarak çalışıyor (WebKit geçici çözümü)"
        }
        Text::SettingsExtensionBackgroundAsPageOff => {
            "Kapalı: arka plan service worker olarak çalışır; orada bir WebSocket eklentiyi durdurur."
        }
        Text::SettingsExtensionBackgroundKept => {
            "Arka plan service worker olarak kalıyor: {features} kullanıyor"
        }

        Text::NewTabTitle => "Yeni Sekme",
        Text::CloseTab => "Sekmeyi Kapat",
        Text::MenuPinTab => "Sekmeyi Sabitle",
        Text::MenuRenameTab => "Sekmeyi Yeniden Adlandır",
        Text::MenuSleepTab => "Sekmeyi Uyut",
        Text::StartFavourites => "Favoriler",
        Text::StartEmptyTitle => "Bu sayfayı kendine göre yap",
        Text::StartEmptyBody => {
            "En sık girdiğin siteleri yer imlerine ekle (⌘D); burada favori olarak görünürler. Özelleştir ile son ziyaret ettiğin siteleri de ekleyebilirsin."
        }
        Text::StartRecentlyVisited => "Son ziyaret edilenler",
        Text::StartCustomise => "Özelleştir",
        Text::StartSearchShortcuts => "Arama kısayolları",
        Text::StartPrivateBody => {
            "Burada açtığın sayfalar geçmişe eklenmez; çerezleri ve site verileri pencere kapanınca unutulur."
        }
        Text::MenuFocusMode => "Odak Modu",
        Text::MenuWelcome => "wong'a Hoş Geldin…",
        Text::WelcomeWindowTitle => "Hoş Geldin",
        Text::WelcomePageOf => "{page} / {count}",
        Text::WelcomeBack => "Geri",
        Text::WelcomeNext => "İleri",
        Text::WelcomeDone => "Başlayalım",
        Text::WelcomeTitle => "wong'a hoş geldin",
        Text::WelcomeIntro => {
            "Kendi hâlinde, sakin ve hızlı bir tarayıcı: telemetri yok, izleyiciler ve reklamlar engelli, sen istemedikçe Mac'inden hiçbir şey çıkmaz. Birkaç seçimden sonra hazırsın."
        }
        Text::WelcomeLayoutTitle => "Sekmeler nerede dursun?",
        Text::WelcomeLayoutBody => "Bunu istediğin zaman Ayarlar > Sekmeler'den değiştirebilirsin.",
        Text::WelcomeSidebar => "Kenar çubuğunda",
        Text::WelcomeTop => "Üstte",
        Text::WelcomeBringTitle => "Eşyalarını getir",
        Text::WelcomeBringBody => {
            "Başka bir tarayıcıdan HTML dosyası olarak dışa aktardığın yer imlerini içe aktar ve bağlantıları wong'un açmasını sağla."
        }
        Text::WelcomeImportBookmarks => "Yer İmlerini İçe Aktar…",
        Text::WelcomeBookmarksRow => "Başka bir tarayıcıdaki yer imleri",
        Text::WelcomeDefaultRow => "Varsayılan tarayıcı",
        Text::WelcomeTipsTitle => "Bilmekte fayda var",
        Text::WelcomeTipsBody => "wong'u sana ait kılan birkaç şey.",
        Text::WelcomeTipCommands => {
            "⌘T ya da ⌘L adres çubuğunu açar: bir adres, arama ya da komut yaz."
        }
        Text::WelcomeTipSwitch => "⌃Tab az önce bulunduğun sekmeye döner.",
        Text::WelcomeTipGlance => "Bir bağlantıya ⌥ ile tıklayınca sayfadan ayrılmadan önizlenir.",
        Text::WelcomeSkip => "Atla",
        Text::MenuImportShared => "İçe Aktar…",
        Text::MenuExportWorkspace => "Çalışma Alanını Dışa Aktar…",
        Text::MenuExportSplitView => "Bölünmüş Görünümü Dışa Aktar…",
        Text::ShareExportFolder => "Klasörü Dışa Aktar…",
        Text::ShareExportBoost => "Dışa Aktar…",
        Text::ShareSplitViewName => "Bölünmüş Görünüm",
        Text::ShareFailed => "Dosya kaydedilemedi.",
        Text::ShareTooNew => "Bu dosya daha yeni bir wong'dan geliyor.",
        Text::ShareUnreadable => "Bu bir wong paylaşım dosyası değil.",
        Text::ShareNotInPrivate => {
            "Çalışma alanları ve Boost'lar yalnızca normal bir pencerede içe aktarılabilir."
        }
        Text::ShareImportWorkspace => {
            "“{name}” çalışma alanı {count} sekmesiyle içe aktarılsın mı?"
        }
        Text::ShareImportFolder => "“{name}” klasörü {count} sekmesiyle içe aktarılsın mı?",
        Text::ShareImportSplit => "{count} sekmelik bölünmüş görünüm açılsın mı?",
        Text::ShareImportBoost => "{name} için Boost uygulansın mı ({count} gizli öğe)?",
        Text::ShareImportNote => {
            "Yalnızca web adresleri, adlar ve görünümler aktarılır. Sayfalar yeni sekmelerde açılır."
        }
        Text::ShareImport => "İçe Aktar",
        Text::MenuSiteInformation => "Site Bilgisi…",
        Text::SitePopUps => "Açılır pencereler",
        Text::SiteAutoplay => "Sesli otomatik oynatma",
        Text::SiteJavaScript => "JavaScript",
        Text::SiteAsInSettings => "Ayarlardaki gibi",
        Text::SiteSwitchedOn => "Açık",
        Text::SiteSwitchedOff => "Kapalı",
        Text::PermissionPopUp => "{site} açılır pencere açabilsin mi?",
        Text::SettingsMinimumFontSize => "En küçük yazı boyutu:",
        Text::SettingsMinimumFontOff => "Kapalı",
        Text::SettingsMinimumFontPoints => "{points} punto",
        Text::SettingsMinimumFontNote => {
            "Web sayfaları yazıyı bundan küçük göstermez. Açık sekmeler hemen uyar."
        }
        Text::SettingsSiteSettings => "Site ayarları:",
        Text::SettingsSiteSettingsNote => {
            "Açılır pencereler, otomatik oynatma, JavaScript ve yakınlaştırma site bazında Görüntü > Site Bilgisi… içinden ayarlanır. Gizli pencereler kendi ayarlarını kapanana kadar tutar."
        }
        Text::SiteSecure => "Güvenli bağlantı",
        Text::SiteNotSecure => "Bağlantı güvenli değil",
        Text::SiteBlockTrackers => "Bu sitede içerik engelle",
        Text::SiteCamera => "Kamera",
        Text::SiteMicrophone => "Mikrofon",
        Text::SiteLocation => "Konum",
        Text::SiteAllowed => "İzin verildi",
        Text::SiteZoom => "Yakınlaştırma",
        Text::SiteZoomValue => "%{percent}",
        Text::SiteTrackers => "İzleyiciler ve reklamlar",
        Text::SiteOtherCookies => "Diğer sitelerin çerezleri",
        Text::SiteCameraAndMicrophone => "Kamera ve mikrofon",
        Text::SiteBlocked => "Engellendi",
        Text::SiteNotBlocked => "Engellenmiyor",
        Text::SiteAsks => "Her seferinde sor",
        Text::SiteBoost => "Bu siteyi güçlendir…",
        Text::SiteBrokenHint => "Site bozuk mu görünüyor? Bu site için anahtarı kapat.",
        Text::SiteResetZoom => "Sıfırla",
        Text::SiteRemoveData => "Çerezleri ve verileri kaldır…",
        Text::SiteRemoveDataTitle => "{site} sitesinin çerezleri ve verileri kaldırılsın mı?",
        Text::SiteRemoveDataNote => {
            "Bu çalışma alanının çerez kutusunda bu siteden çıkış yapılmış olur. Sayfa yeniden yüklenir."
        }
        Text::MenuShowLibrary => "Kitaplığı Göster",
        Text::LibraryDownloads => "İndirmeler",
        Text::LibraryHistory => "Geçmiş",
        Text::LibraryBookmarks => "Yer İmleri",
        Text::LibraryBackToTabs => "Sekmelere Dön",
        Text::LibrarySearchHistory => "Geçmişte ara",
        Text::LibraryNoDownloads => "Bu oturumda indirme yok.",
        Text::LibraryNoHistory => "Bir şey bulunamadı.",
        Text::LibraryNoBookmarks => "Henüz yer imi yok.",
        Text::LibraryFinished => "Bitti — Finder'da göstermek için tıkla",
        Text::MenuWorkspaceTheme => "Çalışma Alanı Teması…",
        Text::ThemeTitle => "Tema: {name}",
        Text::ThemeColorCount => "Renkler",
        Text::ThemeStrength => "Yoğunluk",
        Text::ThemeNone => "Tema yok",
        Text::MenuAddToEssentials => "Essentials'a Ekle",
        Text::MenuRemoveFromEssentials => "Essentials'tan Çıkar",
        Text::MenuGoToPinnedHome => "Sabitlenen Sayfaya Dön",
        Text::GitHubRevoke => "GitHub'da İptal Et…",
        Text::SettingsGitHub => "GitHub:",
        Text::GitHubNotConfigured => "GitHub girişi bu sürümde henüz kurulmadı.",
        Text::GitHubSignIn => "GitHub'a Giriş Yap…",
        Text::GitHubFailed => "Giriş tamamlanmadı (reddedildi, süresi doldu ya da bağlantı yok).",
        Text::GitHubEnterCode => {
            "wong'un issue ve pull request'lerini okuyabilmesi için bu kodu GitHub'a gir:"
        }
        Text::GitHubCopyAndOpen => "Kodu Kopyala ve GitHub'ı Aç",
        Text::GitHubSignedInAs => "{login} olarak giriş yapıldı.",
        Text::GitHubChooseRepositories => "Depoları Seç…",
        Text::GitHubSignOut => "Çıkış Yap",
        Text::GitHubNote => {
            "Canlı klasörlerin özel depoları da göstermesini sağlar. wong yalnızca seçtiğin depolarda issue, pull request ve depo adlarını okuyabilir. Jeton Anahtar Zinciri'nde kalır ve yalnızca api.github.com'a gider. İptal etmek için GitHub'da Settings > Applications'ı kullan."
        }
        Text::SettingsPaneShortcuts => "Kısayollar",
        Text::SettingsShortcutRecording => "Kısayola bas…",
        Text::SettingsShortcutChange => "Kısayolu değiştir",
        Text::SettingsShortcutReset => "Varsayılan kısayola dön",
        Text::SettingsShortcutResetAll => "Tüm Kısayolları Sıfırla",
        Text::SettingsShortcutSearch => "Komut ya da tuş ara",
        Text::SettingsShortcutFilterAll => "Tüm komutlar",
        Text::SettingsShortcutFilterChanged => "Değişmiş",
        Text::SettingsShortcutFilterUnassigned => "Kısayolu olmayan",
        Text::SettingsShortcutApplyPreset => "Uygula",
        Text::SettingsShortcutPresetWong => "wong (Safari)",
        Text::SettingsShortcutPresetConfirm => "Kısayolların {preset} setiyle değiştirilsin mi?",
        Text::SettingsShortcutExport => "Dışa Aktar…",
        Text::SettingsShortcutImport => "İçe Aktar…",
        Text::SettingsShortcutImportFailed => "Bu dosya bir wong kısayol dosyası değil.",
        Text::SettingsShortcutConflict => {
            "{shortcut}, {command} komutunda kullanılıyor. Buraya taşımak için yeniden bas, vazgeçmek için Esc."
        }
        Text::SettingsShortcutAddExtra => "Başka bir kısayol ekle",
        Text::SettingsShortcutRemoveExtra => "{shortcut} kısayolunu kaldır",
        Text::SettingsShortcutNoMatch => "Eşleşen komut yok.",
        Text::MenuHelp => "Yardım",
        Text::MenuKeyboardShortcuts => "Klavye Kısayolları",
        Text::MenuShowCrashLogs => "Çökme Günlüklerini Göster",
        Text::CrashNoticeTitle => "wong beklenmedik biçimde kapandı",
        Text::CrashNoticeMessage => {
            "Bu Mac'e bir çökme günlüğü kaydedildi. wong'un ne yaptığını ve açık siteleri yalnızca adlarıyla listeler. Hiçbir yere bir şey gönderilmedi."
        }
        Text::CrashNoticeShow => "Çökme Günlüğünü Göster",
        Text::CrashNoticeLater => "Şimdi Değil",
        Text::SettingsShortcutsNote => {
            "Bir kısayola tıklayıp yeni tuşlara bas (⌘ ya da ⌃ ile, veya bir F tuşu). Sil tuşu kısayolu kaldırır, Esc vazgeçer. Değişen komutlar kalın yazılır."
        }
        Text::MenuZapElements => "Öğeleri Gizle…",
        Text::MenuShowZappedElements => "Gizlenen Öğeleri Göster",
        Text::ZapHint => "Bu sitede gizlemek için bir şeye tıkla. Bitirmek için Esc.",
        Text::MenuBoostSite => "Siteyi Güçlendir…",
        Text::BoostTitle => "{site} için Boost",
        Text::BoostFont => "Yazı tipi",
        Text::BoostFontPage => "Sitenin kendi",
        Text::BoostFontSystem => "Sistem",
        Text::BoostFontSerif => "Serif",
        Text::BoostFontMonospaced => "Eş aralıklı",
        Text::BoostBrightness => "Parlaklık",
        Text::BoostContrast => "Kontrast",
        Text::BoostSaturation => "Doygunluk",
        Text::BoostInvert => "Renkleri ters çevir",
        Text::BoostCss => "Kendi CSS'in",
        Text::BoostNote => {
            "Bu sitede her pencerede geçerli olur ve kaydedilir. CSS, alandan çıkınca uygulanır."
        }
        Text::BoostReset => "Sıfırla",
        Text::SettingsSiteLooks => "Site görünümleri:",
        Text::SettingsBoosted => "Boost",
        Text::SettingsZappedCount => "{count} gizli",
        Text::SettingsSiteLooksNote => {
            "Bir sitenin görünümünü Görüntü > Siteyi Güçlendir… ile değiştir ya da bazı bölümlerini Görüntü > Öğeleri Gizle… ile gizle."
        }
        Text::SettingsTabLayout => "Düzen:",
        Text::SettingsCookieJars => "Çerez kutuları:",
        Text::SettingsInstalledExtensions => "Yüklü:",
        Text::SettingsPaneTabs => "Sekmeler",
        Text::SettingsPaneWebsites => "Web Siteleri",
        Text::SettingsPaneContainers => "Kapsayıcılar",
        Text::SettingsPaneExtensions => "Eklentiler",
        Text::MenuNewLiveFolder => "Yeni Canlı Klasör…",
        Text::LiveFolderNewTitle => "Yeni Canlı Klasör",
        Text::LiveFolderNewMessage => {
            "wong bu adresi her 30 dakikada bir kendisi, çerez göndermeden alır ve Ayarlar > Gizlilik'te listeler."
        }
        Text::LiveFolderKind => "Kaynak:",
        Text::LiveFolderAddress => "Adres:",
        Text::LiveFolderFeed => "Haber akışı (RSS veya Atom)",
        Text::LiveFolderGitHubIssues => "GitHub issue'ları",
        Text::LiveFolderGitHubPullRequests => "GitHub pull request'leri",
        Text::LiveFolderAddressPlaceholder => "https://example.com/feed ya da sahip/depo",
        Text::LiveFolderNamePlaceholder => "İsteğe bağlı",
        Text::LiveFolderAddressInvalid => {
            "Bu adres bu kaynak için uygun değil. Akışlar https adresi ister; GitHub için herkese açık bir deponun sahip/depo adı gerekir."
        }
        Text::LiveFolderLabel => "canlı klasör",
        Text::LiveFolderRefresh => "Yenile",
        Text::LiveFolderRemove => "Canlı Klasörü Kaldır",
        Text::LiveFolderLoading => "Yükleniyor…",
        Text::LiveFolderFailed => "Yüklenemedi",
        Text::LiveFolderEmpty => "Burada bir şey yok",
        Text::SettingsLiveFolders => "Canlı klasörler:",
        Text::SettingsLiveFoldersNote => {
            "wong kendi başına yalnızca bu adresleri alır: her 30 dakikada bir ve Yenile'de, çerez göndermeden; hiçbir şey saklanmaz. Canlı klasörleri Pencere > Yeni Canlı Klasör… ile ekle."
        }
        Text::FolderAddTo => "Klasöre Ekle",
        Text::FolderNew => "Yeni Klasör…",
        Text::FolderNewWithTabs => "{count} Sekmeyle Yeni Klasör",
        Text::FolderRemoveTab => "Klasörden Çıkar",
        Text::FolderRename => "Klasörü Yeniden Adlandır…",
        Text::FolderRemove => "Klasörü Kaldır",
        Text::FolderCloseTabs => "Klasördeki Sekmeleri Kapat",
        Text::FolderCollapsed => "kapalı",
        Text::FolderExpanded => "açık",
        Text::FolderDefaultName => "Yeni Klasör",
        Text::FolderNameTitle => "Klasör Adı",
        Text::MenuSplitTabs => "{count} Sekmeyi Böl",
        Text::MenuCloseTabs => "{count} Sekmeyi Kapat",
        Text::MenuRouteSite => "Bu Siteyi Hep Şurada Aç",
        Text::RouteAnywhere => "Herhangi Bir Alan",
        Text::SettingsSiteRoutes => "Site yönlendirme:",
        Text::SettingsSiteRoutesNote => {
            "Bu sitelerin adres çubuğundan ya da başka bir uygulamadan açılan sayfaları kendi alanlarına gider. Sekme menüsünden eklenir."
        }
        Text::MediaPlay => "Oynat",
        Text::MediaPause => "Duraklat",
        Text::MediaClose => "Durdur ve Kapat",
        Text::MediaShowTab => "Sekmeyi Göster",
        Text::MediaCardLabel => "Başka bir sekmede çalıyor",
        Text::SettingsSleepTabs => "Sekmeleri uyut:",
        Text::SleepNever => "Hiçbir zaman",
        Text::SleepAfter15 => "15 dakika sonra",
        Text::SleepAfter30 => "30 dakika sonra",
        Text::SleepAfter60 => "1 saat sonra",
        Text::SleepAfter120 => "2 saat sonra",
        Text::SettingsSleepTabsNote => {
            "Bakılmayan sekmeler belleği bırakır, seçilince yeniden yüklenir. Sabit sekmeler ve ses çalanlar uyanık kalır."
        }
        Text::MenuCopyAddress => "Adresi Kopyala",
        Text::MenuCopyAddressMarkdown => "Adresi Markdown Olarak Kopyala",
        Text::MenuScreenshot => "Ekran Görüntüsünü Kaydet…",
        Text::MenuScreenshotWholePage => "Tüm Sayfanın Görüntüsünü Kaydet…",
        Text::WorkspaceDefaultName => "Ana",
        Text::MenuNewWorkspace => "Yeni Çalışma Alanı…",
        Text::MenuEditWorkspace => "Çalışma Alanını Düzenle…",
        Text::MenuDeleteWorkspace => "Çalışma Alanını Sil…",
        Text::MenuNextWorkspace => "Sonraki Çalışma Alanı",
        Text::MenuPreviousWorkspace => "Önceki Çalışma Alanı",
        Text::MenuMoveToWorkspace => "Çalışma Alanına Taşı",
        Text::MenuOpenInSplitView => "Bölünmüş Görünümde Aç",
        Text::MenuCloseSplitView => "Bölünmüş Görünümü Kapat",
        Text::GlanceClose => "Önizlemeyi Kapat",
        Text::GlanceOpenAsTab => "Sekme Olarak Aç",
        Text::ContainerPersonal => "Kişisel",
        Text::ContainerWork => "İş",
        Text::ContainerBanking => "Banka",
        Text::ContainerShopping => "Alışveriş",
        Text::WorkspaceContainer => "Kapsayıcı:",
        Text::ContainerNone => "Yok (ortak çerezler)",
        Text::SettingsContainersNote => {
            "Her kapsayıcının çerezleri ve site verileri ayrıdır. Bir çalışma alanına Pencere > Çalışma Alanını Düzenle'den atanır."
        }
        Text::SettingsAddContainer => "Kapsayıcı Ekle…",
        Text::SettingsEditContainer => "Düzenle…",
        Text::SettingsProxyButton => "Proxy…",
        Text::SettingsSharedStore => "Kapsayıcı yok (ortak)",
        Text::SettingsProxiesNote => {
            "Bir proxy yalnızca kendi satırının trafiğini taşır. Proxy'ye ulaşılamazsa sayfalar açılmaz; wong proxy'yi atlayıp doğrudan bağlanmaz. Şifreler Anahtar Zinciri'nde saklanır."
        }
        Text::ProxyDialogTitle => "{name} için proxy",
        Text::ProxyDialogNote => {
            "Doğrudan bağlanmak için Yok'u seç. Hariç tutulan alan adlarındaki (virgülle ayrılır) siteler de doğrudan bağlanır. Proxy varken .i2p, .ygg ve Yggdrasil adreslerindeki http siteleri uyarısız açılır."
        }
        Text::ProxyType => "Tür:",
        Text::ProxyTypeNone => "Yok (doğrudan)",
        Text::ProxyTypeHttpConnect => "HTTP (CONNECT)",
        Text::ProxyTypeSocks5 => "SOCKS5",
        Text::ProxyServer => "Sunucu:",
        Text::ProxyPort => "Port:",
        Text::ProxyUsername => "Kullanıcı adı:",
        Text::ProxyPassword => "Şifre:",
        Text::ProxyExcluded => "Hariç:",
        Text::ProxyServerExample => "127.0.0.1 ya da proxy.example",
        Text::ProxyPortExample => "1080",
        Text::ProxyOptional => "İsteğe bağlı",
        Text::ProxyExcludedExample => "example.com, intranet.lan",
        Text::ProxyOnlyOverlay => "Sadece .i2p ve .ygg siteleri için",
        Text::ProxyOnlyOverlayLabel => "Kullanım:",
        Text::ProxyProblemHostMissing => "Proxy sunucusunun adını ya da IP adresini gir.",
        Text::ProxyProblemHostMalformed => {
            "Sunucu bir ana makine adı (harf, rakam, tire ve nokta) ya da IP adresi olmalı; şema ya da port olmadan."
        }
        Text::ProxyProblemPort => "Port 1 ile 65535 arasında bir tam sayı olmalı.",
        Text::ProxyProblemUsername => {
            "Kullanıcı adı en fazla 255 bayt olabilir ve satır sonu içeremez."
        }
        Text::ProxyProblemPassword => "Şifre en fazla 255 bayt olabilir ve satır sonu içeremez.",
        Text::ProxyProblemPasswordWithoutUsername => "Şifre için bir kullanıcı adı gerekir.",
        Text::ProxyProblemExcludedDomain => "“{domain}” bir alan adı ya da IP adresi değil.",
        Text::ProxyProblemKeychain => {
            "Şifre Anahtar Zinciri'ne kaydedilemedi; hiçbir şey değiştirilmedi."
        }
        Text::DialogSave => "Kaydet",
        Text::ProxyRestartTitle => "Değişikliği tamamlamak için wong yeniden başlatılsın mı?",
        Text::ProxyRestartMessage => {
            "“{name}” için yeni bağlantılar yeni ayarı hemen kullanır. Zaten açık olan bağlantılar kapanana dek eski yoldan sürebilir. Her bağlantının yeni ayarı kullanması için wong'u yeniden başlat; pencerelerin ve sekmelerin geri gelir."
        }
        Text::ProxyRestartNow => "wong'u Yeniden Başlat",
        Text::ProxyRestartLater => "Sonra",
        Text::ContainerNewTitle => "Yeni Kapsayıcı",
        Text::ContainerEditTitle => "Kapsayıcıyı Düzenle",
        Text::ContainerColor => "Renk:",
        Text::ContainerDeleteMessage => {
            "Çerezleri ve site verileri wong bir sonraki açılışta silinir. Onu kullanan çalışma alanları ortak çerezlere döner."
        }
        Text::ColorNone => "Yok",
        Text::ColorBlue => "Mavi",
        Text::ColorTurquoise => "Turkuaz",
        Text::ColorGreen => "Yeşil",
        Text::ColorYellow => "Sarı",
        Text::ColorOrange => "Turuncu",
        Text::ColorRed => "Kırmızı",
        Text::ColorPink => "Pembe",
        Text::ColorPurple => "Mor",
        Text::WorkspaceNewTitle => "Yeni Çalışma Alanı",
        Text::WorkspaceEditTitle => "Çalışma Alanını Düzenle",
        Text::WorkspaceName => "Ad:",
        Text::WorkspaceIcon => "Simge:",
        Text::WorkspaceCreate => "Oluştur",
        Text::WorkspaceSave => "Kaydet",
        Text::WorkspaceDeleteTitle => "“{name}” silinsin mi?",
        Text::WorkspaceDeleteMessage => "Sekmeleri tüm pencerelerde kapanır.",
        Text::WorkspaceDelete => "Sil",
        Text::MenuUnpinTab => "Sekmenin Sabitlemesini Kaldır",
        Text::MenuMuteTab => "Sekmenin Sesini Kapat",
        Text::MenuUnmuteTab => "Sekmenin Sesini Aç",
        Text::TabPlayingSound => "Bu sekmede ses çalıyor",
        Text::TabMuted => "Bu sekmenin sesi kapalı",
        Text::ClearHistoryLastWeek => "Son Bir Hafta",
        Text::ClearDataHistory => "Geçmiş",
        Text::ClearDataCookies => "Çerezler ve site verileri (sitelerden çıkış yapılır)",
        Text::ClearDataCache => "Önbellekteki dosyalar",
        Text::ClearDataDownloads => "İndirilenler listesi (dosyalar kalır)",
        Text::SettingsDefaultBrowser => "Varsayılan tarayıcı:",
        Text::SettingsMakeDefault => "wong'u Varsayılan Tarayıcı Yap",
        Text::SettingsIsDefault => "Varsayılan tarayıcın wong.",
        Text::SettingsDefaultIsOther => "Bağlantılar {name} ile açılıyor.",
        Text::SettingsDefaultNoneSet => "Web bağlantılarını açacak bir uygulama seçilmemiş.",
        Text::SettingsDefaultNotInstalled => {
            "Yalnızca yüklü wong.app varsayılan tarayıcı olabilir."
        }
        Text::SettingsDefaultNote => "macOS bu değişikliği onaylamanı ister.",

        Text::PageMenuOpenLinkInNewTab => "Bağlantıyı Yeni Sekmede Aç",
        Text::PageMenuOpenLinkInBackgroundTab => "Bağlantıyı Arka Planda Yeni Sekmede Aç",
        Text::PageMenuOpenLinkInPrivateWindow => "Bağlantıyı Gizli Pencerede Aç",
        Text::PageMenuDownloadLinkedFile => "Bağlantılı Dosyayı İndir",
        Text::PageMenuBookmarkLink => "Bağlantıyı Yer İmlerine Ekle…",
        Text::PageMenuCopyLink => "Bağlantıyı Kopyala",
        Text::PageMenuOpenImageInNewTab => "Görüntüyü Yeni Sekmede Aç",
        Text::PageMenuSaveImage => "Görüntüyü Kaydet…",
        Text::PageMenuCopyImage => "Görüntüyü Kopyala",
        Text::PageMenuSearchWith => "{engine} ile Ara",
        Text::PageMenuBookmarkPage => "Bu Sayfayı Yer İmlerine Ekle…",
        Text::TabCameraInUse => "Kamera kullanılıyor",
        Text::TabMicrophoneInUse => "Mikrofon kullanılıyor",
        Text::TabCameraAndMicrophoneInUse => "Kamera ve mikrofon kullanılıyor",
        Text::MenuStopCamera => "Kamerayı Durdur",
        Text::MenuStopMicrophone => "Mikrofonu Durdur",
        Text::MenuStopCameraAndMicrophone => "Kamerayı ve Mikrofonu Durdur",
        Text::MenuShare => "Paylaş…",
        Text::MenuViewPageSource => "Sayfa Kaynağını Göster",
        Text::SourcePageTitle => "{address} adresinin kaynağı",
        Text::SourcePageLabel => "Kaynak:",
        Text::SourcePageLines => "{count} satır",
        Text::SourcePageCut => "Sayfa çok uzun; yalnızca başı gösteriliyor.",
        Text::SourcePageGone => {
            "Bu sayfanın kaynağı artık burada değil. Sayfayı yeniden açıp Görüntü > Sayfa Kaynağını Göster'i seç."
        }
        Text::SettingsDeveloper => "Geliştirici:",
        Text::SettingsDeveloperSwitch => "Web Denetçisi sayfaları inceleyebilsin",
        Text::SettingsDeveloperNote => {
            "Varsayılan olarak kapalı. Açıkken Safari'nin Web Denetçisi wong'un sayfalarını açabilir (Safari'de: Geliştir menüsü, bu Mac, wong); bu Mac'teki diğer geliştirici araçları da açabilir: sayfayı okur, içinde betik çalıştırır, yüklediklerini ve sakladıklarını görürler. Gizli pencerelerdeki sayfalar hiçbir zaman incelenemez. wong'un kendi denetçi penceresi yoktur."
        }
        Text::DownloadPause => "İndirmeyi Duraklat",
        Text::DownloadResume => "İndirmeyi Sürdür",
        Text::DownloadPaused => "Duraklatıldı",
        Text::DownloadCannotResume => "Sürdürülemedi",
        Text::DownloadSavedToStandardFolder => {
            "İndirilenler'e kaydedildi: seçilen klasör kullanılamadı"
        }
        Text::SettingsDownloads => "İndirmeler:",
        Text::SettingsDownloadsSaveTo => "İndirilenleri şuraya kaydet: {folder}",
        Text::SettingsDownloadsChoose => "Seç…",
        Text::SettingsDownloadsUseStandard => "İndirilenler'i Kullan",
        Text::SettingsDownloadsAsk => "Her dosyanın nereye kaydedileceğini sor",
        Text::SettingsDownloadsNote => {
            "Dosya nereye kaydedilirse kaydedilsin güvenli adını korur, başka bir dosyanın yerini almaz ve ilk açılışından önce macOS tarafından denetlenir. Klasör yoksa oluşturulur; oluşturulamazsa dosya İndirilenler'e gider."
        }
        Text::QuitDownloadsOne => "Çıkılsın ve indirme durdurulsun mu?",
        Text::QuitDownloadsMany => "Çıkılsın ve {count} indirme durdurulsun mu?",
        Text::QuitDownloadsDetail => {
            "Süren ve duraklatılmış indirmeler wong kapandıktan sonra devam edemez. Bitmemiş dosyaları silinir."
        }
        Text::QuitDownloadsQuit => "Çık",
        Text::DownloadInStandardFolder => "İndirilenler'e kaydedildi",
        Text::MenuMoveTabToNewWindow => "Sekmeyi Yeni Pencereye Taşı",
        Text::TabMenuMoveToNewWindow => "Yeni Pencereye Taşı",
        Text::SettingsTabPreviewsSwitch => "Üzerine gelince sekme önizlemesi göster",
        Text::SettingsTabPreviewsNote => {
            "Sayfanın başlığını, sitesini ve bir görüntüsünü gösteren küçük bir kart. Görüntü kart açılınca alınır, kapanınca atılır; uyuyan sekme bunun için uyandırılmaz."
        }
        Text::SettingsPaneSearch => "Arama",
        Text::SettingsAddSearchShortcut => "Kısayol Ekle…",
        Text::SettingsRestoreSearchShortcuts => "Varsayılanları Geri Yükle…",
        Text::SettingsSearchShortcutsNote => {
            "Bir sitede aramak için kısayolu sözcüklerinin önüne ya da arkasına yaz: !w rust ya da rust !w. Tek başına yazılırsa siteyi açar. Bazı kapsayıcılarla sınırlı kısayollar, o kapsayıcıları kullanan çalışma alanlarında çalışır; gizli pencereler yalnızca tüm kapsayıcılar için olanları kullanır. wong bir siteye yalnızca orada arama yaptığında bağlanır."
        }
        Text::SettingsSearchShortcutsEmpty => {
            "Arama kısayolu yok. Bir tane ekle ya da hazır olanları geri yükle."
        }
        Text::SettingsSearchShortcutOn => "Açık: kapatmak için tıkla",
        Text::SettingsSearchShortcutOff => "Kapalı: açmak için tıkla",
        Text::SettingsSearchShortcutCannotTurnOn => "Bu kısayol açılamıyor",
        Text::SearchShortcutNewTitle => "Arama kısayolu ekle",
        Text::SearchShortcutEditTitle => "Arama kısayolunu düzenle",
        Text::SearchShortcutDialogNote => {
            "Kısayolu adres alanına ! işaretinden sonra yaz. Adres https:// ile başlamalı ve sözcüklerinin geleceği yerde bir kez %s içermeli."
        }
        Text::SearchShortcutTriggerExample => "örneğin !w",
        Text::SearchShortcutTrigger => "Kısayol:",
        Text::SearchShortcutScope => "Nerede:",
        Text::SearchShortcutScopeList => "Kapsayıcılar:",
        Text::SearchShortcutScopeAll => "Tüm kapsayıcılar",
        Text::SearchShortcutScopeChosen => "Yalnızca aşağıdakiler",
        Text::SearchShortcutProblemName => "Kısayola en çok 40 karakterlik bir ad ver.",
        Text::SearchShortcutProblemTrigger => {
            "Kısayol, ! işaretinden sonra yazılan, en çok 20 harf, rakam, tire, alt çizgi ya da noktadan oluşan tek bir sözcüktür."
        }
        Text::SearchShortcutProblemTriggerTaken => {
            "{trigger} bu kısayolun geçerli olduğu yerde “{name}” tarafından kullanılıyor. Başka bir kısayol seç ya da önce onu kapat."
        }
        Text::SearchShortcutProblemNoContainer => {
            "En az bir kapsayıcı seç ya da kısayolu tüm kapsayıcılarda kullan."
        }
        Text::SearchShortcutDeleteTitle => "“{name}” arama kısayolu silinsin mi?",
        Text::SearchShortcutDeleteBuiltInNote => {
            "Bu hazır bir kısayol: Varsayılanları Geri Yükle onu geri getirir."
        }
        Text::SearchShortcutDeleteOwnNote => "Bu geri alınamaz.",
        Text::SearchShortcutRestoreTitle => "Hazır arama kısayolları geri yüklensin mi?",
        Text::SearchShortcutRestoreNote => {
            "Düzenlediğin, kapattığın ya da sildiğin hazır kısayollar ilk hâllerine döner. Kendi kısayolların kalır; kısayolunu seninkilerden birinin kullandığı hazır kısayol kapalı olarak geri gelir."
        }
        Text::SearchShortcutRestore => "Geri Yükle",
        Text::SearchShortcutExportFailed => "Arama kısayolları bu dosyaya kaydedilemedi.",
        Text::SearchShortcutImportUnreadable => "Bu dosya okunamadı ya da 1 MB'tan büyük.",
        Text::SearchShortcutImportNotAFile => "Bu dosya bir wong arama kısayolları dosyası değil.",
        Text::SearchShortcutImportNewer => {
            "Bu dosya daha yeni bir wong ile yapılmış. İçe aktarmak için wong'u güncelle."
        }
        Text::SearchShortcutImportTitle => "Arama kısayolları içe aktarılsın mı?",
        Text::SearchShortcutImportSummary => {
            "“{file}” içinde kullanılabilir {count} kısayol var: {added} tanesi eklenir, {updated} tanesi zaten olan kısayollarını günceller (aynı kısayol ya da aynı sözcük). Diğer kısayolların olduğu gibi kalır."
        }
        Text::SearchShortcutImportSkipped => "{count} kayıt alınmıyor:",
        Text::SearchShortcutImportMore => "…ve {count} kayıt daha.",
        Text::SearchShortcutImportSwitchedOff => {
            "Aynı sözcüğü başka bir kısayol kullandığı için kapalı gelir: {names}."
        }
        Text::SearchShortcutImportConfirm => "İçe Aktar",
        Text::SearchShortcutEntryMalformed => "adı, kısayolu ya da adresi eksik",
        Text::SearchShortcutEntryNoContainer => "kapsayıcılarından hiçbiri burada yok",
        Text::SearchShortcutEntryTooMany => "500'den fazla kısayol olurdu",
        Text::SearchShortcutEntryNumber => "{number}. kayıt",
        Text::SearchShortcutScopeEverywhere => "Tüm kapsayıcılar",
        Text::SearchShortcutScopeShared => "Kapsayıcı yok",
        Text::SearchShortcutScopeNowhere => "Kapsayıcısı kalmadı: kullanılmıyor",
        Text::SettingsPrivateWindowProxy => "Gizli pencereler:",
        Text::SettingsPrivateWindowProxyNone => "Proxy yok",
        Text::SettingsPrivateWindowProxyNote => {
            "Gizli pencereler burada seçtiğin proxy'nin bir kopyasıyla, şifresi dahil açılır ve o değişince onu izler. Proxy yoksa eskisi gibi doğrudan bağlanırlar. Açık gizli pencereler bir değişiklikten önce kurdukları bağlantıları sürdürebilir."
        }
        Text::SettingsGroupBrowsing => "Gezinme",
        Text::SettingsGroupPrivacy => "Gizlilik ve Güvenlik",
        Text::SettingsGroupCustomisation => "Özelleştirme",
        Text::SettingsBack => "Geri",
        Text::SettingsForward => "İleri",
        Text::SettingsNewTabPage => "Yeni Sekme Sayfası",
        Text::SettingsNewTabClock => "Saat",
        Text::SettingsNewTabClockNote => {
            "Arama alanının üstünde büyük rakamlarla saat; Mac'inin kullandığı 24 saat ya da 12 saat biçiminde."
        }
        Text::SettingsNewTabSearch => "Arama",
        Text::SettingsNewTabFavourites => "Favoriler",
        Text::SettingsNewTabFavouritesNote => {
            "En üst düzeydeki yer imlerin, tek sıra kutucuk olarak."
        }
        Text::SettingsNewTabRecent => "Son ziyaret edilenler",
        Text::SettingsNewTabRecentNote => {
            "Geçmişinden her site için küçük bir etiket. Gizli pencerelerde hiçbir zaman gösterilmez."
        }
        Text::SettingsNewTabSearchNote => {
            "Arama alanı her zaman gösterilir. Yukarıdakilerin hepsi kapalıyken sayfada yalnızca o kalır."
        }
        Text::SettingsSectionBehaviour => "Davranış",
        Text::SettingsNoSearchEngines => "Eklenmiş arama motoru yok",
        Text::GitHubNotSignedIn => "Giriş yapılmadı",
        Text::SettingsNoLiveFolders => "Canlı klasör yok",
        Text::SettingsPrivateWindowProxyTitle => "Gizli pencerelerin proxy'si",
        Text::SettingsSearchShortcutsTitle => "Arama kısayolları",
        Text::SettingsShortcutCommands => "Komutlar",
        Text::SettingsShortcutPreset => "Hazır set",
        Text::SettingsShortcutFilter => "Göster",
        Text::SettingsShortcutRecord => "Kısayol Kaydet",
        Text::SettingsShortcutClear => "Kısayolu kaldır",
        Text::MenuFillPassword => "Şifreyi Doldur",
        Text::SettingsPanePasswords => "Şifreler",
        Text::PasswordBarSaveTitle => "{host} için şifre kaydedilsin mi?",
        Text::PasswordBarSaveDetail => "{username} · bu Mac'te, Anahtar Zinciri'nde",
        Text::PasswordBarUpdateTitle => "Şifre güncellensin mi?",
        Text::PasswordBarUpdateDetail => "{username} · {host} · kayıtlı şifre farklı",
        Text::PasswordBarUpdate => "Güncelle",
        Text::PasswordBarNever => "Asla",
        Text::PasswordBarNotNow => "Şimdi Değil",
        Text::PasswordNoUsername => "Kullanıcı adı yok",
        Text::PasswordSaveFailed => "Şifre kaydedilemedi",
        Text::PasswordSaveFailedNote => {
            "Anahtar Zinciri değişikliği kabul etmedi. Anahtar Zinciri Erişimi'nde giriş anahtar zincirinin kilidinin açık olduğuna bak."
        }
        Text::PasswordDeleteFailed => "Şifre silinemedi",
        Text::PasswordMenuManage => "Şifreleri Yönet…",
        Text::PasswordMenuNone => "{host} için kayıtlı şifre yok",
        Text::PasswordMenuNotHere => "Şifreler yalnızca güvenli (https) sayfalarda doldurulur",
        Text::PasswordReasonFill => "{host} için şifreni doldurmak",
        Text::PasswordReasonReveal => "kayıtlı bir şifreyi göstermek",
        Text::PasswordReasonCopy => "kayıtlı bir şifreyi kopyalamak",
        Text::PasswordReasonEdit => "kayıtlı bir şifreyi düzenlemek",
        Text::PasswordReasonImport => "şifreleri içe aktarmak",
        Text::PasswordAllContainers => "Tüm kapsayıcılar",
        Text::PasswordNoContainer => "Kapsayıcı yok",
        Text::PasswordContainerGone => "Silinmiş bir kapsayıcı",
        Text::PasswordSubdomainsTag => "ve alt alan adları",
        Text::PasswordLockEveryTime => "Her seferinde sor",
        Text::PasswordLockOneMinute => "1 dakika",
        Text::PasswordLockFiveMinutes => "5 dakika",
        Text::PasswordLockFifteenMinutes => "15 dakika",
        Text::PasswordLockOneHour => "1 saat",
        Text::SettingsPasswordsTitle => "Kayıtlı şifreler",
        Text::SettingsPasswordsImport => "Şifreleri İçe Aktar…",
        Text::SettingsPasswordsSearch => "Site ve kullanıcı adı ara",
        Text::SettingsPasswordsEmpty => "Henüz kayıtlı şifre yok",
        Text::SettingsPasswordsNoMatch => "Eşleşen kayıtlı şifre yok",
        Text::SettingsPasswordsUnreadable => {
            "wong'un Anahtar Zinciri'ndeki {count} kaydı okunamadı; olduğu gibi bırakıldı."
        }
        Text::SettingsPasswordsKeychainError => "Anahtar Zinciri okunamadı",
        Text::SettingsPasswordsNote => {
            "Şifreler bu Mac'teki Anahtar Zinciri'nde kalır, hiçbir sunucuya gitmez. wong giriş yapınca kaydetmeyi önerir, şifreyi yalnızca sen seçince (alanın menüsünden ya da ⌘\\ ile) ve yalnızca kaydedildiği güvenli sitenin birebir adresinde doldurur."
        }
        Text::SettingsPasswordShow => "Göster",
        Text::SettingsPasswordHide => "Gizle",
        Text::SettingsPasswordDelete => "Sil…",
        Text::SettingsPasswordsLockTitle => "Kilit",
        Text::SettingsPasswordsLock => "Kilit açık kalsın",
        Text::SettingsPasswordsLockSubtitle => "Touch ID ya da Mac şifrenden sonra",
        Text::SettingsPasswordsLockNote => {
            "Bir şifreyi göstermek, kopyalamak ya da doldurmak önce Touch ID veya Mac şifreni ister. Ekran kilitlenince, Mac uyuyunca, kullanıcı değiştirince ya da wong kapanınca kilit hemen geri gelir."
        }
        Text::SettingsPasswordsNeverTitle => "Hiç kaydedilmeyenler",
        Text::PasswordEditTitle => "{host} şifresini düzenle",
        Text::PasswordEditNote => "Değişiklikler Anahtar Zinciri'ne kaydedilir.",
        Text::PasswordEditUsername => "Kullanıcı adı:",
        Text::PasswordEditPassword => "Şifre:",
        Text::PasswordEditAllContainers => "Kapsayıcılar:",
        Text::PasswordEditAllContainersSwitch => "Her kapsayıcıda ve gizli pencerelerde öner",
        Text::PasswordEditSubdomains => "Alt alan adları:",
        Text::PasswordEditSubdomainsSwitch => "{host} altındaki sitelerde de öner",
        Text::PasswordEditEmpty => "Şifre boş olamaz.",
        Text::PasswordEditUsernameBad => {
            "Bu kullanıcı adı çok uzun ya da kullanıcı adında olamayacak karakterler içeriyor."
        }
        Text::PasswordDeleteTitle => "{host} için {username} şifresi silinsin mi?",
        Text::PasswordDeleteNote => "Anahtar Zinciri'nden silinir. Bu geri alınamaz.",
        Text::PasswordImportTitle => "Şifreleri içe aktar",
        Text::PasswordImportPanelMessage => {
            "Şifrelenmemiş bir dışa aktarma dosyası seç: Bitwarden (.json ya da .csv), Chrome, Firefox ya da Safari (.csv). wong onu bir kez okur, kopyalamaz."
        }
        Text::PasswordImportSummary => "{count} giriş içe aktarılabilir.",
        Text::PasswordImportSkippedNotLogin => {
            "{count} kayıt giriş değil (not, kart, kimlik) ve dışarıda bırakılır."
        }
        Text::PasswordImportSkippedNoHttps => {
            "{count} girişin güvenli (https) adresi yok ve dışarıda bırakılır."
        }
        Text::PasswordImportSkippedNoPassword => {
            "{count} girişin şifresi yok ve dışarıda bırakılır."
        }
        Text::PasswordImportSkippedRepeated => {
            "{count} kayıt dosyada iki kez geçiyor ve bir kez aktarılır."
        }
        Text::PasswordImportUnlockNote => {
            "wong onları kaydetmeden önce Touch ID veya Mac şifreni ister."
        }
        Text::PasswordImportInto => "Şuraya aktar:",
        Text::PasswordImportDoneTitle => "Dışa aktarma dosyasını sil",
        Text::PasswordImportDone => "{count} şifre içe aktarıldı.",
        Text::PasswordImportAlreadySaved => {
            "{count} tanesi zaten kayıtlıydı ve olduğu gibi bırakıldı."
        }
        Text::PasswordImportDifferent => {
            "{count} tanesi başka bir şifreyle kayıtlı ve değiştirilmedi."
        }
        Text::PasswordImportDeleteWarning => {
            "Dışa aktarma dosyası hâlâ bütün şifrelerini şifrelenmemiş olarak tutuyor. Şimdi sil ve Çöp Sepeti'ni boşalt."
        }
        Text::PasswordImportMoveToTrash => "Dosyayı Çöp Sepeti'ne Taşı",
        Text::PasswordImportKeepFile => "Dosyayı Sakla",
        Text::PasswordImportFailedTitle => "Dosya içe aktarılamıyor",
        Text::PasswordImportNothingTitle => "Aktarılacak bir şey yok",
        Text::PasswordImportNothing => {
            "Dışa aktarma dosyasında şifresi ve güvenli (https) adresi olan bir giriş yok."
        }
        Text::PasswordImportTooLarge => "Dosya bir şifre dışa aktarması olamayacak kadar büyük.",
        Text::PasswordImportUnreadable => "Dosya metin olarak okunamadı.",
        Text::PasswordImportEncrypted => {
            "Bu şifrelenmiş bir Bitwarden dışa aktarması; wong bunu okuyamaz. Bitwarden'de yeniden dışa aktar ve .json ya da .csv seç (şifrelenmiş olanı değil)."
        }
        Text::PasswordImportUnknownFormat => {
            "Bu dosya wong'un okuyabildiği bir dışa aktarma değil (Bitwarden, Chrome, Firefox ya da Safari)."
        }
        Text::PasswordImportBrokenCsv => "Dosyanın tırnakları {line}. satır civarında bozuk.",
        Text::SettingsPasswordsLockNow => "Şimdi Kilitle",
        Text::SettingsPasswordsUnlocked => "Şu an kilit açık",
        Text::SettingsPasswordsLocked => "Kilitli",
        Text::PasswordReasonDelete => "kayıtlı bir şifreyi silmek",
        Text::PasswordReasonLockTimeout => "kayıtlı şifrelerin kilidini daha uzun süre açık tutmak",
        Text::PasswordImportTooMany => {
            "Dışa aktarmada {limit} kayıttan fazlası var; wong bir seferde bu kadarını aktarmaz."
        }
        Text::PasswordImportSkippedBadUsername => {
            "{count} girişin kullanıcı adı çok uzun ya da kontrol karakteri içeriyor ve dışarıda bırakılır."
        }
        Text::SettingsPasswordDamaged => "bozuk: wong dışında değiştirilmiş, doldurulmaz",
        Text::PasswordBarAutoFill => "Bu sitede kendiliğinden doldur",
        Text::PasswordGeneratorUse => "Güçlü Şifreyi Kullan",
        Text::PasswordGeneratorStrength => "{password} · {bits} bit",
        Text::PasswordGeneratorShortened => {
            "Daha zayıf bir şifre: {count} karakter, 80 bitin altında"
        }
        Text::PasswordGeneratorRulesIgnored => {
            "Sitenin şifre kurallarının hepsi karşılanamadı: bu şifreyi kabul ettiğini kontrol et"
        }
        Text::PasswordGeneratorPrivate => "Gizli pencere: bu şifre kaydedilmeyecek",
        Text::PasswordGeneratorAnother => "Başka Bir Tane Üret",
        Text::PasswordGeneratorUnavailable => {
            "Bu sitenin şifre sınırları birbiriyle çelişiyor: şifreyi kendin yaz"
        }
        Text::PasswordGeneratorRefusedTitle => "Şifre doldurulmadı",
        Text::PasswordGeneratorRefused => {
            "Alanın kendi kuralları üretilen şifreyi kabul etmiyor. Şifreyi kendin yaz ya da üreticiyi Ayarlar > Şifreler'den değiştir."
        }
        Text::SettingsPasswordsGeneratorTitle => "Şifre Üretici",
        Text::SettingsPasswordsGeneratorLength => "Uzunluk",
        Text::SettingsPasswordsGeneratorLengthSubtitle => {
            "Harfler, rakamlar ve simgeler; gruplar arasındaki tireler buna eklenir"
        }
        Text::SettingsPasswordsGeneratorGroups => "Okunabilir gruplar",
        Text::SettingsPasswordsGeneratorGroupsSubtitle => {
            "Tirelerle birleşen altılı gruplar; 80 bite ulaştıkları 24 karakterden itibaren"
        }
        Text::SettingsPasswordsGeneratorSymbols => "Simgeler",
        Text::SettingsPasswordsGeneratorSymbolsSubtitle => "!#$%&*+.:=?@_~ ekler",
        Text::SettingsPasswordsGeneratorExample => "Örnek: {password} · {bits} bit",
        Text::SettingsPasswordsGeneratorNote => {
            "Yeni şifre alanları, tıkladığında menülerinde üretilmiş bir şifre önerir. Üretmek kilit açmayı gerektirmez: kayıtlı hiçbir şey göstermez. Sitelerin kendi sınırları (maxlength, passwordrules) önce gelir."
        }
        Text::SettingsPasswordsSecurityTitle => "Güvenlik",
        Text::SettingsPasswordsSecurityCheck => "Şifreleri Denetle",
        Text::SettingsPasswordsSecurityUnchecked => "Zayıf ve tekrar kullanılan şifreleri bul",
        Text::SettingsPasswordsSecurityCounts => {
            "{weak} zayıf · {reused} tekrar kullanılmış · {count} denetlendi"
        }
        Text::SettingsPasswordsSecurityFine => {
            "{count} şifre içinde zayıf ya da tekrar kullanılan yok"
        }
        Text::SettingsPasswordsSecurityFilter => "Yalnızca zayıf ve tekrar kullanılanları göster",
        Text::SettingsPasswordsSecurityNote => {
            "Yalnızca bu Mac'te, kilit açıldıktan sonra denetlenir: hiçbir yere bir şey gönderilmez, sonuç kilit kapanana kadar yalnızca bellekte tutulur. Kısa, tahmini kolay ya da en yaygın şifrelerden biri olan şifre zayıftır."
        }
        Text::PasswordTagWeak => "zayıf",
        Text::PasswordTagReused => "tekrar kullanılmış",
        Text::PasswordTagAutoFill => "kendiliğinden dolar",
        Text::PasswordReasonSecurity => "kayıtlı şifrelerini denetlemek",
        Text::PasswordReasonExport => "şifrelerini şifrelenmemiş bir dosyaya aktarmak",
        Text::SettingsPasswordsExport => "Şifreleri Dışa Aktar…",
        Text::PasswordExportTitle => "Şifreler şifrelenmemiş bir dosyaya aktarılsın mı?",
        Text::PasswordExportFormulaWarning => {
            "Bazı kullanıcı adları =, +, -, @ ya da sekme ile başlıyor: bir hesap tablosu bunları formül olarak çalıştırır. Dosya geri aktarılabilsin diye değiştirilmeden yazılırlar."
        }
        Text::PasswordExportWarning => {
            "Dosya şifrelenmemiştir: kayıtlı her şifreyi ve kodu olan girişlerin iki adımlı doğrulama gizli anahtarlarını düz metin olarak içerir; dosyayı okuyabilen her şey iki adıma birden ulaşır. Eşitlenen klasörlerin dışına kaydet, gereken yere aktar, sonra sil: o zamana kadar Spotlight içeriğini dizinleyebilir. Bir hesap tablosunda açma. Kilidi yeniden açman istenecek."
        }
        Text::PasswordExportConfirm => "Dışa Aktar…",
        Text::PasswordExportPanelMessage => {
            "Şifrelenmemiş dosyanın kaydedileceği yeri seç. iCloud'a ya da başka servislere eşitlenen klasörlerden kaçın."
        }
        Text::PasswordExportDoneTitle => "Şifreler dışa aktarıldı",
        Text::PasswordExportDone => {
            "{count} şifre {file} dosyasına yazıldı. Dosyayı yalnızca sen okuyabilirsin ve yedeklere girmez. İçe aktardıktan hemen sonra sil."
        }
        Text::PasswordExportLeftOut => "{count} bozuk ya da okunamayan kayıt dışarıda bırakıldı.",
        Text::PasswordExportFailedTitle => "Dosya yazılamadı",
        Text::PasswordExportFailed => "Hiçbir şey dışa aktarılmadı. Başka bir yer seç.",
        Text::PasswordEditAutoFill => "Kendiliğinden:",
        Text::PasswordEditAutoFillSwitch => "Sayfa açılınca doldur (kilit açıksa)",
        Text::PasswordMenuUnknownPlace => {
            "Bu sekmede şifreler kapalı: wong sekmenin hangi kapsayıcıya ait olduğunu bilemiyor"
        }
        Text::PasswordImportSkippedCode => {
            "{count} doğrulama kodu okunamadı ya da desteklenmiyor (HOTP, MD5, kısa bir gizli anahtar…); girişleri kodsuz içe alınır."
        }
        Text::PasswordImportCodes => "Bunların {count} tanesi doğrulama koduyla geliyor.",
        Text::PasswordImportShortCodes => {
            "{count} kodun gizli anahtarı 128 bitten kısa: çalışır ama önerilenden zayıftır."
        }
        Text::PasswordImportCodesLeftOut => {
            "{count} kod dışarıda bırakıldı: girişinin zaten bir kodu var ya da başka bir şifreyle kayıtlı."
        }
        Text::SettingsCodeTag => "kod",
        Text::SettingsCodeDamaged => "kod bozuk: wong dışında değiştirilmiş, kullanılmaz",
        Text::SettingsCodeAdd => "Kod Ekle…",
        Text::SettingsCodeRowTitle => "Doğrulama kodu",
        Text::SettingsCodeCopy => "Kodu Kopyala",
        Text::SettingsCodeReplace => "Değiştir…",
        Text::SettingsCodeDelete => "Kodu Sil…",
        Text::SettingsCodeSummary => "{period} sn'de bir {digits} hane · {algorithm}",
        Text::SettingsCodeSteam => "Steam Guard · 30 sn'de bir 5 karakter",
        Text::SettingsCodesTitle => "Doğrulama kodları",
        Text::SettingsCodeLock => "Doğrulama kodları",
        Text::SettingsCodeLockSubtitle => {
            "Kod doldurulmadan ya da kopyalanmadan önce Touch ID ya da Mac şifren"
        }
        Text::CodeLockEveryTime => "Her seferinde sor",
        Text::CodeLockSameAsPasswords => "Şifrelerle aynı",
        Text::SettingsCodeCopyAfterFill => "Şifre doldurulunca kodu kopyala",
        Text::SettingsCodeCopyAfterFillSubtitle => {
            "Gizli, yalnızca bu Mac'te, 60 saniye sonra silinir; gizli pencerelerde ve kendiliğinden doldurmada asla"
        }
        Text::SettingsCodesNote => {
            "Kodu şifresinin yanında tutmak, wong'un kilidini açan birinin ikisine birden ulaşması demek. \"Her seferinde sor\" her kod için ayrı bir Touch ID ister; şifreyi doldurduktan hemen sonraki kopyalama en fazla bir kez sorar, doldurma zaten sorduysa hiç sormaz. Kurtarma kodlarını başka bir yerde tut."
        }
        Text::SettingsCodesImport => "Kodları İçe Aktar…",
        Text::SettingsCodesUnreadable => "{count} kod kaydı okunamadı ve olduğu gibi bırakıldı.",
        Text::SettingsPasskeysNote => {
            "Passkey'ler, wong'un henüz sahip olmadığı bir Apple izni gerektirir."
        }
        Text::PasswordReasonCodeFill => "{host} için doğrulama kodunu doldurmak",
        Text::PasswordReasonCodeCopy => "bir doğrulama kodunu kopyalamak",
        Text::PasswordReasonCodeAdd => "bir doğrulama kodunu kaydetmek",
        Text::PasswordReasonCodeDelete => "bir doğrulama kodunu silmek",
        Text::PasswordReasonCodeLock => "doğrulama kodlarının kilidini şifrelerle birlikte açmak",
        Text::PasswordReasonCodeImport => "doğrulama kodlarını içe aktarmak",
        Text::CodeMenuFill => "{username} için doğrulama kodu",
        Text::CodeMenuSecondsLeft => "{host} · {seconds} sn kaldı",
        Text::CodeMenuShownSubtitle => "{username} · {host} · {seconds} sn kaldı",
        Text::CodeMenuAdd => "{username} için Kod Ekle…",
        Text::CodeMenuNone => "{host} için doğrulama kodu yok",
        Text::PasskeyMenuNote => "Bu alan passkey istiyor: wong henüz passkey kullanamıyor",
        Text::CodeCopiedTitle => "Kod kopyalandı",
        Text::CodeCopiedDetail => "Gizli, yalnızca bu Mac'te; 60 saniye içinde panodan silinir",
        Text::CodeAddTitle => "{host} üzerindeki {username} için doğrulama kodu ekle",
        Text::CodeAddMessage => {
            "Sitenin gösterdiği kurulum anahtarını yaz ya da otpauth:// bağlantısını yapıştır, veya sitenin QR kodunu bir resimden okut."
        }
        Text::CodeAddSource => "Kaynak:",
        Text::CodeAddSecret => "Anahtar:",
        Text::CodeSourceTyped => "Yazılan anahtar ya da bağlantı",
        Text::CodeSourceFile => "QR resim dosyası…",
        Text::CodeSourceClipboard => "Panodaki QR resmi",
        Text::CodeSourceTab => "Açık sekmedeki QR kodu",
        Text::CodeSourcePasted => "Yapıştırılan bağlantı",
        Text::CodeConfirmTitle => "Bu doğrulama kodu kaydedilsin mi?",
        Text::CodeConfirmDetail => {
            "Veren: {issuer}\nHesap: {account}\n{summary}\n{host} üzerindeki {username} için"
        }
        Text::CodeConfirmReplace => "Bu girişin zaten bir kodu var; yenisiyle değiştirilecek.",
        Text::CodeConfirmShort => {
            "Bu gizli anahtar {bits} bit, önerilen 128'in altında: çalışır ama daha zayıftır."
        }
        Text::CodeConfirmUnlockNote => "Kaydetmek için Touch ID ya da Mac şifren istenir.",
        Text::CodeUnknownName => "(yok)",
        Text::CodeFailedTitle => "Doğrulama kodu yok",
        Text::CodeProblemNoQr => "Resimde QR kodu bulunamadı.",
        Text::CodeProblemNoPicture => "Resim okunamadı: dosyada ya da panoda bir görüntü yok.",
        Text::CodeProblemNoTab => "Okunacak sekme yok: QR kodlu sayfayı normal bir pencerede aç.",
        Text::CodeProblemSeveral => {
            "Birden fazla doğrulama kodu bulundu. Yalnızca birini gösterip yeniden dene."
        }
        Text::CodeReasonHotp => "Sayaçlı kodlar (HOTP) desteklenmiyor.",
        Text::CodeReasonMigration => {
            "Bu bir Google Authenticator dışa aktarımı: Ayarlar > Şifreler'deki Kodları İçe Aktar… ile al."
        }
        Text::CodeReasonUnsupported => {
            "Yalnızca 1 ile 300 saniye arası süreli, 6 ila 8 haneli SHA-1, SHA-256 ve SHA-512 kodları ile Steam Guard kodları destekleniyor."
        }
        Text::CodeReasonShort => "Gizli anahtar 80 bitten kısa.",
        Text::CodeReasonBadSecret => {
            "Gizli anahtar geçerli bir Base32 değil (A'dan Z'ye harfler ve 2'den 7'ye rakamlar)."
        }
        Text::CodeReasonForm => "Bu ne bir otpauth:// bağlantısı ne de bir gizli anahtar.",
        Text::CodeSaveFailed => "Kod kaydedilemedi",
        Text::CodeDeleteTitle => {
            "{host} üzerindeki {username} girişinin doğrulama kodu silinsin mi?"
        }
        Text::CodeDeleteNote => {
            "Giriş kalır. Silmeden önce siteye başka bir doğrulayıcıyla ya da bir kurtarma koduyla girebildiğinden emin ol."
        }
        Text::CodeImportTitle => "Doğrulama kodlarını içe aktar",
        Text::CodeImportMessage => {
            "Google Authenticator'da Hesapları aktar > Hesapları dışa aktar'ı seç, sonra her QR kodunu burada tek tek okut: bir resminden ya da yapıştırılmış otpauth-migration:// bağlantısından."
        }
        Text::CodeImportLink => "Bağlantı:",
        Text::CodeImportMapTitle => "Kodları girişlere bağla",
        Text::CodeImportMapMessage => {
            "Kodun vereni ve hesabı bir girişi gösteriyorsa wong onu önerir. Her satırı kontrol et; Atla'da kalan kod kaydedilmez, \"seç\" yazan satırda seçim senin."
        }
        Text::CodeImportSkip => "Atla",
        Text::CodeImportChoose => "seç",
        Text::CodeImportHasCode => "girişinin kodu var",
        Text::CodeImportBatch => "{count} QR kodundan {index}.",
        Text::CodeImportSkipped => {
            "{count} kayıt desteklenmiyor (HOTP, MD5, kısa bir gizli anahtar…) ve atlandı."
        }
        Text::CodeImportDoneTitle => "Doğrulama kodları içe aktarıldı",
        Text::CodeImportDone => "{count} kod kaydedildi.",
        Text::CodeImportLeftOut => {
            "{count} tanesi dışarıda bırakıldı: girişin zaten bir kodu var ya da iki kez seçildi."
        }
        Text::CodeImportBroken => {
            "Bu bir Google Authenticator dışa aktarım bağlantısı değil ya da bozuk."
        }
        Text::CodeImportTooMany => {
            "Bu dışa aktarım, wong'un bir kerede okuduğundan fazla kod içeriyor ({limit})."
        }
        Text::CodeImportNoLogins => "Kodların bağlanacağı kayıtlı bir giriş henüz yok.",
        Text::CodeImportNothing => "Bu dışa aktarımda wong'un desteklediği bir kod yok.",
        Text::CodeAddContinue => "Devam",
        Text::PasswordReasonCodeCopyAfterFill => {
            "şifre doldurulunca doğrulama kodlarını kopyalamak"
        }
        Text::CodeImportShortKey => "kısa anahtar: {bits} bit, önerilen 128'in altında",
        Text::CodeProblemTooLarge => {
            "Resim okunamayacak kadar büyük: en fazla 8192 × 8192 piksel ve 40 MB."
        }
        Text::CodeConfirmFromTab => {
            "{host} sekmesinden okundu. Resim, o sayfaya başka sitelerin yerleştirdiği çerçeveleri de içerir."
        }
        Text::CodeConfirmTabElsewhere => {
            "Uyarı: sekme {host} gösteriyor; bu girişin sitesi ise {login_host}. Kodun bu girişe ait olduğundan eminsen kaydet."
        }
        Text::CodeConfirmIssuerElsewhere => {
            "Uyarı: veren \"{issuer}\", {login_host} sitesini adlandırmıyor. Kodun bu girişe ait olduğunu kontrol et."
        }
        Text::SettingsCodesOrphans => "{count} kod hiçbir kayıtlı girişe ait değil",
        Text::SettingsCodesOrphansSubtitle => {
            "Girişleri wong'un bu sürümü dışında silinmiş; hiç kullanılmazlar"
        }
        Text::CodeOrphansTitle => "Hiçbir girişe ait olmayan kodlar kaldırılsın mı?",
        Text::CodeOrphansNote => {
            "Gizli anahtarları Anahtar Zinciri'nden silinir. O sitelere başka bir yolla girebildiğinden emin ol."
        }
        Text::CodeNotCopiedTitle => "Kod kopyalanmadı",
        Text::CodeNotCopiedDetail => {
            "Şifre dolduruldu; kodu gerektiğinde alanın menüsünden ya da Ayarlar'dan kopyala"
        }
    }
}
