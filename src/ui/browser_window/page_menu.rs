//! The context menu of a web page (project decision 57, ADR 0036 "Page
//! context menu").
//!
//! WebKit builds the menu and shows it; an app's one public way in is
//! `NSView`'s `willOpenMenu:withEvent:`, which a web view gets like any
//! view. So every tab's web view is a [`PageWebView`], a `WKWebView`
//! subclass that hands the menu to its window before it opens. The
//! window rebuilds it from what `model::page_menu` decides: wong's own
//! items first, then what is kept of WebKit's.
//!
//! WebKit does not say what was under the pointer. `assets/page_menu.js`
//! does: it runs in every frame in wong's own content world and reports
//! the link, picture and selection of each right click. The report and
//! WebKit's request for the menu come from the page's process in that
//! order, so the report is there when the menu opens. When it is not (a
//! PDF, a page whose process is busy), wong adds nothing and only takes
//! out what would act outside it.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use objc2_app_kit::{NSEvent, NSMenu, NSResponder};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKUserScript,
    WKUserScriptInjectionTime,
};

use super::*;
use crate::model::https_only::HttpVerdict;
use crate::model::page_menu::{self, Click, Command, Entry, PageState, WebKitItem};

/// The script that reports what was under the pointer.
const PAGE_MENU_SCRIPT: &str = include_str!("assets/page_menu.js");

/// Name of the message channel the script posts to.
const MESSAGE_HANDLER_NAME: &str = "wongPageMenu";

/// wong's own content world for the script, out of the page's reach.
const CONTENT_WORLD_NAME: &str = "wong-page-menu";

/// How old a report may be when the menu opens. The report arrives right
/// before WebKit's request for the menu; an older one belongs to an
/// earlier click whose menu the page showed itself.
const REPORT_LIFETIME: Duration = Duration::from_secs(2);

thread_local! {
    /// The last report of each web view (by page key) and when it came.
    /// Taken out when that web view's menu opens.
    static REPORTS: RefCell<HashMap<usize, (Instant, Click)>> = RefCell::new(HashMap::new());

    /// The one message handler every tab's configuration shares; the
    /// user content controllers hold it, this keeps it for the next tab.
    static MESSAGES: OnceCell<Retained<PageMenuMessages>> = const { OnceCell::new() };
}

define_class!(
    /// The web view of a tab: a `WKWebView` that lets its window change
    /// the context menu before it opens.
    // SAFETY: WKWebView allows subclassing; the class adds no state and
    // has no Drop impl.
    #[unsafe(super(WKWebView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongPageWebView"]
    pub struct PageWebView;

    impl PageWebView {
        /// AppKit calls this for the menu WebKit is about to show.
        #[unsafe(method(willOpenMenu:withEvent:))]
        fn will_open_menu(&self, menu: &NSMenu, event: Option<&NSEvent>) {
            let _: () = unsafe { msg_send![super(self), willOpenMenu: menu, withEvent: event] };
            // AppKit passes no event for a menu popped up by code: that is
            // not the page's context menu, and it stays as it is.
            let Some(event) = event else {
                return;
            };
            let location = self.convertPoint_fromView(event.locationInWindow(), None);
            BrowserWindowController::prepare_page_menu(self, menu, location);
        }
    }
);

impl PageWebView {
    /// A web view for a tab, as `WKWebView::initWithFrame_configuration`
    /// makes one.
    pub fn for_tab(
        frame: NSRect,
        configuration: &WKWebViewConfiguration,
        mtm: MainThreadMarker,
    ) -> Retained<WKWebView> {
        let web_view: Retained<PageWebView> = unsafe {
            msg_send![
                PageWebView::alloc(mtm),
                initWithFrame: frame,
                configuration: configuration
            ]
        };
        Retained::into_super(web_view)
    }
}

define_class!(
    /// Receives every tab's reports of what was right-clicked. One
    /// instance for the whole app; it keeps no window alive.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongPageMenuMessages"]
    struct PageMenuMessages;

    unsafe impl NSObjectProtocol for PageMenuMessages {}

    unsafe impl WKScriptMessageHandler for PageMenuMessages {
        /// Keeps the report for the web view it came from, until its
        /// menu opens (`take_report`).
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive_message(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            let body = unsafe { message.body() };
            let click = body
                .downcast_ref::<NSString>()
                .and_then(|json| Click::parse(&json.to_string()));
            if let (Some(click), Some(web_view)) = (click, unsafe { message.webView() }) {
                REPORTS.with_borrow_mut(|reports| {
                    reports.insert(page_key(&web_view), (Instant::now(), click));
                });
            }
        }
    }
);

/// Adds the script and its message channel to a new tab's configuration.
pub fn install(configuration: &WKWebViewConfiguration, mtm: MainThreadMarker) {
    let handler = MESSAGES.with(|cell| {
        cell.get_or_init(|| unsafe { msg_send![PageMenuMessages::alloc(mtm), init] })
            .clone()
    });
    let world =
        unsafe { WKContentWorld::worldWithName(&NSString::from_str(CONTENT_WORLD_NAME), mtm) };
    let script = unsafe {
        WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(mtm),
            &NSString::from_str(PAGE_MENU_SCRIPT),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
            &world,
        )
    };
    unsafe {
        let content = configuration.userContentController();
        content.addUserScript(&script);
        content.addScriptMessageHandler_contentWorld_name(
            ProtocolObject::from_ref(&*handler),
            &world,
            &NSString::from_str(MESSAGE_HANDLER_NAME),
        );
    }
}

/// Forgets what `web_view` reported; call when its tab closes.
pub fn forget(web_view: &WKWebView) {
    REPORTS.with_borrow_mut(|reports| {
        reports.remove(&page_key(web_view));
    });
}

/// The report for the menu `web_view` opens now, if a fresh one is there.
/// A report is used for one menu only.
fn take_report(web_view: &WKWebView) -> Option<Click> {
    let (arrived, click) =
        REPORTS.with_borrow_mut(|reports| reports.remove(&page_key(web_view)))?;
    (arrived.elapsed() <= REPORT_LIFETIME).then_some(click)
}

/// The click a page menu was opened for, kept while its items can be
/// chosen: the tab it happened in and what was under the pointer.
///
/// The tab is held weakly: the click stays until the next page menu
/// opens, and a strong reference kept a closed tab's web view (and its
/// page's memory) alive until then.
#[derive(Clone)]
pub struct MenuClick {
    web_view: objc2::rc::Weak<WKWebView>,
    click: Click,
    /// Where the pointer was, in the web view's coordinates: where the
    /// share picker points.
    location: NSPoint,
}

impl BrowserWindowController {
    /// Rebuilds the context menu WebKit is about to show for `web_view`,
    /// in the window that holds it; `location` is where the pointer is
    /// in the web view. A web view no window holds keeps WebKit's menu.
    fn prepare_page_menu(web_view: &WKWebView, menu: &NSMenu, location: NSPoint) {
        let owner = OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| controller.holds_web_view(web_view))
                .cloned()
        });
        if let Some(controller) = owner {
            controller.rebuild_page_menu(web_view, menu, location);
        }
    }

    /// What the menu needs to know about the tab `web_view`.
    fn page_menu_state(&self, web_view: &WKWebView) -> PageState {
        PageState {
            is_web_page: web_page_url(web_view).is_some(),
            can_go_back: unsafe { web_view.canGoBack() },
            can_go_forward: unsafe { web_view.canGoForward() },
            is_private: self.is_private(),
            can_view_source: self.can_view_source(web_view),
            is_inspectable: unsafe { web_view.isInspectable() },
        }
    }

    /// Puts wong's items into `menu` and takes out what
    /// `model::page_menu` does not keep of WebKit's.
    fn rebuild_page_menu(&self, web_view: &WKWebView, menu: &NSMenu, location: NSPoint) {
        let click = take_report(web_view);
        let webkit_items: Vec<Retained<NSMenuItem>> = menu.itemArray().iter().collect();
        let described: Vec<WebKitItem> = webkit_items
            .iter()
            .map(|item| WebKitItem {
                identifier: item.identifier().map(|identifier| identifier.to_string()),
                is_separator: item.isSeparatorItem(),
            })
            .collect();
        let entries =
            page_menu::menu_entries(click.as_ref(), self.page_menu_state(web_view), &described);
        // The commands act on this click until the next menu opens.
        *self.ivars().page_menu_click.borrow_mut() = Some(MenuClick {
            web_view: objc2::rc::Weak::new(web_view),
            click: click.unwrap_or_default(),
            location,
        });

        menu.removeAllItems();
        menu.setAutoenablesItems(false);
        let mtm = self.mtm();
        for entry in entries {
            match entry {
                Entry::Separator => menu.addItem(&NSMenuItem::separatorItem(mtm)),
                Entry::Own { command, .. } => {
                    let item = folder_views::menu_item(
                        &page_menu_title(command),
                        sel!(pageMenuCommand:),
                        "",
                        command.code(),
                        self,
                        mtm,
                    );
                    // Set here as well as answered on validation: WebKit's
                    // menu does not ask its items' targets, so Back and
                    // Forward showed as available when they were not.
                    item.setEnabled(self.page_menu_item_is_enabled(&item));
                    menu.addItem(&item);
                }
                Entry::WebKit { position, renamed } => {
                    let Some(item) = webkit_items.get(position) else {
                        continue;
                    };
                    if let Some(command) = renamed {
                        item.setTitle(&NSString::from_str(&page_menu_title(command)));
                    }
                    menu.addItem(item);
                }
            }
        }
    }

    /// Whether the page menu's own `item` can be chosen now: Back and
    /// Forward follow the clicked tab's history.
    pub(super) fn page_menu_item_is_enabled(&self, item: &NSMenuItem) -> bool {
        let web_view = self
            .ivars()
            .page_menu_click
            .borrow()
            .as_ref()
            .and_then(|click| click.web_view.load());
        let Some(web_view) = web_view else {
            return false;
        };
        match Command::from_code(item.tag()) {
            Some(Command::Back) => unsafe { web_view.canGoBack() },
            Some(Command::Forward) => unsafe { web_view.canGoForward() },
            Some(_) => true,
            None => false,
        }
    }

    /// An item of the page menu was chosen; its tag names the command.
    pub(super) fn perform_page_menu_command(&self, item: &NSMenuItem) {
        let Some(command) = Command::from_code(item.tag()) else {
            return;
        };
        let Some(MenuClick {
            web_view,
            click,
            location,
        }) = self.ivars().page_menu_click.borrow().clone()
        else {
            return;
        };
        // The tab may have closed while the menu was open.
        let Some(web_view) = web_view.load().filter(|tab| self.holds_web_view(tab)) else {
            return;
        };
        match command {
            Command::OpenLinkInNewTab => self.open_from_page_menu(click.web_link(), true),
            Command::OpenLinkInBackgroundTab => self.open_from_page_menu(click.web_link(), false),
            Command::OpenLinkInPrivateWindow => self.open_privately(click.web_link()),
            Command::DownloadLinkedFile => {
                self.download_from_page_menu(&web_view, click.web_link())
            }
            Command::BookmarkLink => self.bookmark_link(&click),
            Command::CopyLink => {
                if let Some(link) = &click.link {
                    copy_to_clipboard(link);
                }
            }
            Command::OpenImageInNewTab => self.open_from_page_menu(click.web_image(), true),
            Command::SaveImage => self.download_from_page_menu(&web_view, click.web_image()),
            Command::SearchSelection => {
                let plan = settings::search_engines().default_search(&click.selection);
                self.open_from_page_menu(Some(&plan.url), true);
            }
            Command::Back => unsafe {
                web_view.goBack();
            },
            Command::Forward => unsafe {
                web_view.goForward();
            },
            Command::Reload => self.reload_tab(&web_view),
            Command::BookmarkPage => self.bookmark_page(&web_view),
            Command::SaveScreenshot => {
                if let Some(window) = self.ivars().window.get() {
                    printing::save_screenshot(
                        &web_view,
                        window,
                        &tab_title(&web_view),
                        false,
                        self.mtm(),
                    );
                }
            }
            Command::Share => {
                // The link under the pointer, or else the page.
                let item = match click.web_link() {
                    Some(link) => crate::model::page_share::link_item(link),
                    None => self.shared_page(&web_view),
                };
                if let Some(item) = item {
                    self.show_share_picker(&item, &web_view, location);
                }
            }
            Command::ViewSource => self.view_page_source(&web_view),
            // WebKit's own items, carried out by WebKit.
            Command::Copy | Command::CopyImage => {}
        }
    }

    /// Opens `address` in a new tab right after the selected one, shown
    /// at once (`select`) or left in the background. The address came
    /// from a page, so it is loaded as a link is: the https-only rule and
    /// the blocking rules apply, and one of wong's own pages cannot open.
    fn open_from_page_menu(&self, address: Option<&str>, select: bool) {
        let Some(url) =
            address.and_then(|address| NSURL::URLWithString(&NSString::from_str(address)))
        else {
            return;
        };
        let tab = self.make_tab(None);
        load_url(&tab, &url);
        self.ivars()
            .tabs
            .borrow_mut()
            .insert_after_selected(tab.clone(), select);
        self.report_tab_opened(&tab);
        if select {
            self.show_selected_tab();
        } else {
            self.schedule_refresh();
        }
    }

    /// "Open Link in Private Window": a new private window from a
    /// standard one. In a private window the link opens as a new tab of
    /// that window, in its own private store: a second private window
    /// would not share the first one's session, and the link may need it.
    fn open_privately(&self, link: Option<&str>) {
        let Some(link) = link else {
            return;
        };
        if self.is_private() {
            self.open_from_page_menu(Some(link), true);
        } else {
            Self::open(BrowsingMode::Private, &[link.to_string()], self.mtm());
        }
    }

    /// "Download Linked File" and "Save Image…": saves `address` to the
    /// downloads folder, after the question every download of a site
    /// gets (`ask_before_download`). An address the https-only rule
    /// refuses is opened in a new tab instead, which explains the refusal
    /// and offers "Open Anyway"; nothing is fetched from it here.
    fn download_from_page_menu(&self, web_view: &WKWebView, address: Option<&str>) {
        let Some(url) =
            address.and_then(|address| NSURL::URLWithString(&NSString::from_str(address)))
        else {
            return;
        };
        if self.http_verdict(web_view, &url) == HttpVerdict::Refuse {
            self.open_from_page_menu(address, true);
            return;
        }
        let controller = self.retain();
        let source = web_view.retain();
        let file = url.clone();
        self.ask_before_download(web_view, Some(&url), move |allowed| {
            if allowed {
                controller.start_download(&source, &file);
            }
        });
    }

    /// Starts downloading `file` with the cookies and the data store of
    /// `web_view`, and lists it with this window's downloads.
    fn start_download(&self, web_view: &WKWebView, file: &NSURL) {
        let controller = self.retain();
        let page = unsafe { web_view.URL() };
        let source = web_view.retain();
        let started = block2::RcBlock::new(move |download: ptr::NonNull<WKDownload>| {
            // SAFETY: WebKit passes the download it just started.
            let download = unsafe { download.as_ref() };
            downloads::attach(
                download,
                &source,
                page.clone(),
                controller.download_list(),
                controller.mtm(),
            );
            controller.animate_download_start();
        });
        unsafe {
            web_view.startDownloadUsingRequest_completionHandler(
                &NSURLRequest::requestWithURL(file),
                &started,
            );
        }
    }

    /// "Bookmark Link…": the Add Bookmark sheet for the link, named
    /// after the link's words, or its address when it has none.
    fn bookmark_link(&self, click: &Click) {
        let (Some(window), Some(link)) = (self.ivars().window.get(), click.web_link()) else {
            return;
        };
        let name = if click.link_text.is_empty() {
            address_input::display_form(link)
        } else {
            click.link_text.clone()
        };
        library_dialogs::show_add_bookmark_sheet(window, &name, link, self.mtm());
    }

    /// The Add Bookmark sheet for the page `web_view` shows, when it is
    /// a website.
    pub(super) fn bookmark_page(&self, web_view: &WKWebView) {
        let (Some(window), Some(url)) = (self.ivars().window.get(), web_page_url(web_view)) else {
            return;
        };
        library_dialogs::show_add_bookmark_sheet(window, &tab_title(web_view), &url, self.mtm());
    }

    /// Loads the page of `web_view` again. An error page is retried by
    /// loading the address that failed.
    pub(super) fn reload_tab(&self, web_view: &WKWebView) {
        let failed = self
            .ivars()
            .error_pages
            .borrow()
            .original(page_key(web_view));
        match failed {
            Some(address) => load_url(web_view, &address),
            None => unsafe {
                web_view.reload();
            },
        }
    }
}

/// The words of `command`'s menu item, with the default search engine's
/// name where they mention it.
fn page_menu_title(command: Command) -> String {
    let title = text(command.title());
    if command == Command::SearchSelection {
        let engine = settings::search_engines().default_search("").engine_name;
        title.replace("{engine}", &engine)
    } else {
        title.to_string()
    }
}
