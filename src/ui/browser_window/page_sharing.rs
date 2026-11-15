//! Share (project decision 57, ADR 0036): File > Share… and the Share…
//! item of a page's context menu hand the page's address, or a link's,
//! to the macOS share picker.
//!
//! The picker and every service in it are the system's. What wong
//! decides is what is handed over (`model::page_share`): a web address,
//! and the page's title as the subject in a standard window only.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use objc2::AnyThread;
use objc2_app_kit::{
    NSPreviewRepresentingActivityItem, NSSharingService, NSSharingServicePicker,
    NSSharingServicePickerDelegate,
};
use objc2_foundation::NSRectEdge;

use super::*;
use crate::model::page_share::{self, SharedItem};

/// The picture beside the heading when wong has no icon of the site.
const HEADING_SYMBOL: &str = "globe";

/// How large the spot is that the picker points at, in points.
const ANCHOR_SIZE: f64 = 2.0;

/// The subject the chosen service gets.
pub struct SharePickerDelegateIvars {
    subject: Option<String>,
}

define_class!(
    /// Gives the service the user picks its subject line (the page's
    /// title), where one goes along.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongSharePickerDelegate"]
    #[ivars = SharePickerDelegateIvars]
    pub struct SharePickerDelegate;

    unsafe impl NSObjectProtocol for SharePickerDelegate {}

    unsafe impl NSSharingServicePickerDelegate for SharePickerDelegate {
        /// A service was picked (`None`: the picker was closed).
        #[unsafe(method(sharingServicePicker:didChooseSharingService:))]
        fn did_choose_service(
            &self,
            _picker: &NSSharingServicePicker,
            service: Option<&NSSharingService>,
        ) {
            if let (Some(service), Some(subject)) = (service, &self.ivars().subject) {
                service.setSubject(Some(&NSString::from_str(subject)));
            }
        }
    }
);

/// A share picker on screen and its delegate, which the picker does not
/// keep alive itself.
pub struct OpenSharePicker {
    _picker: Retained<NSSharingServicePicker>,
    _delegate: Retained<SharePickerDelegate>,
}

impl BrowserWindowController {
    /// What Share hands over for the page `web_view` shows, if it can
    /// be shared.
    pub(super) fn shared_page(&self, web_view: &WKWebView) -> Option<SharedItem> {
        page_share::page_item(
            web_page_url(web_view).as_deref(),
            &tab_title(web_view),
            self.is_private(),
        )
    }

    /// File > Share…: the picker for the selected tab's page, pointing
    /// at the top of the page.
    pub(super) fn share_selected_page(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let Some(item) = self.shared_page(&web_view) else {
            return;
        };
        let bounds = web_view.bounds();
        let top = if web_view.isFlipped() {
            bounds.origin.y
        } else {
            bounds.origin.y + bounds.size.height - ANCHOR_SIZE
        };
        let top_middle = NSPoint::new(bounds.origin.x + bounds.size.width / 2.0, top);
        self.show_share_picker(&item, &web_view, top_middle);
    }

    /// Shows the macOS share picker for `item`, pointing at `spot` of
    /// `view`.
    pub(super) fn show_share_picker(&self, item: &SharedItem, view: &NSView, spot: NSPoint) {
        let Some(address) = NSURL::URLWithString(&NSString::from_str(&item.address)) else {
            return;
        };
        // The address with a heading and a picture of wong's own. Given
        // the bare address, the picker loads the page a second time to
        // find a title and an icon: a request outside wong's tabs,
        // without its blocking rules, and from a private window too.
        let icon = address
            .host()
            .and_then(|host| self.site_icon(&host.to_string()))
            .unwrap_or_else(|| {
                controls::symbol_image(
                    HEADING_SYMBOL,
                    symbol_size::EXTRA_LARGE,
                    Weight::Regular,
                    None,
                )
            });
        // SAFETY: the item is an NSURL, which can be shared.
        let described = unsafe {
            NSPreviewRepresentingActivityItem::initWithItem_title_image_icon(
                NSPreviewRepresentingActivityItem::alloc(),
                &address,
                Some(&NSString::from_str(&item.heading)),
                None,
                Some(&icon),
            )
        };
        let shared: Retained<AnyObject> = Retained::into_super(Retained::into_super(described));
        let items = NSArray::from_retained_slice(&[shared]);
        // SAFETY: the one item describes an NSURL, which the picker accepts.
        let picker = unsafe {
            NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), &items)
        };
        let delegate = SharePickerDelegate::alloc(self.mtm()).set_ivars(SharePickerDelegateIvars {
            subject: item.subject.clone(),
        });
        let delegate: Retained<SharePickerDelegate> = unsafe { msg_send![super(delegate), init] };
        picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        let anchor = NSRect::new(spot, NSSize::new(ANCHOR_SIZE, ANCHOR_SIZE));
        picker.showRelativeToRect_ofView_preferredEdge(anchor, view, NSRectEdge::MinY);
        // Kept until the next picker replaces it: the picker holds its
        // delegate weakly.
        *self.ivars().share_picker.borrow_mut() = Some(OpenSharePicker {
            _picker: picker,
            _delegate: delegate,
        });
    }
}
