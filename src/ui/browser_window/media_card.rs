//! The media card (project decision 39), like Zen's media controller: when
//! a tab other than the one on screen plays sound, a small card at the
//! bottom of the sidebar shows it with play/pause.
//!
//! - The card follows the most recent such tab. Pausing from the card
//!   keeps the card (to resume later); showing that tab, closing it, or
//!   the card's × (which also pauses) removes it.
//! - Play and pause go through the tab-audio script (`tab_audio`), in
//!   every frame of the tab that reported, out of the page's reach; resume
//!   only restarts what the card paused.

use std::ptr;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSButton, NSLineBreakMode, NSStackView, NSTextAlignment,
    NSUserInterfaceLayoutOrientation, NSView,
};

use super::tab_views::SITE_ICON_SIZE;
use objc2_foundation::{NSEdgeInsets, NSSize, NSString};
use objc2_web_kit::WKWebView;

use super::tab_audio::{self, AudioIndicator};
use super::{BrowserWindowController, page_key};
use crate::localization::{Text, text};
use crate::ui::design::controls::Weight;
use crate::ui::design::{self, colors, radius, space, type_size};

/// The tab the card shows.
pub struct MediaSession {
    web_view: Retained<WKWebView>,
    /// Paused from the card (so the card stays and offers play).
    paused_by_card: bool,
}

impl BrowserWindowController {
    /// Works out which tab the card shows and redraws it in `slot`.
    pub(super) fn refresh_media_card(&self, slot: &NSStackView) {
        let session = self.current_media_session();
        for old in slot.arrangedSubviews().iter() {
            slot.removeArrangedSubview(&old);
            old.removeFromSuperview();
        }
        if let Some((web_view, playing)) = session {
            let card = self.media_card(&web_view, playing);
            slot.addArrangedSubview(&card);
            card.widthAnchor()
                .constraintEqualToAnchor(&slot.widthAnchor())
                .setActive(true);
        }
    }

    /// The card's tab and whether it plays, keeping the current one while
    /// it still qualifies, else the first hidden tab playing sound.
    fn current_media_session(&self) -> Option<(Retained<WKWebView>, bool)> {
        let ivars = self.ivars();
        let shown = self.shown_web_views();
        let is_shown = |web_view: &WKWebView| shown.iter().any(|view| ptr::eq(&**view, web_view));
        let playing = |web_view: &WKWebView| {
            ivars.tab_audio.borrow().indicator(page_key(web_view)) == AudioIndicator::Playing
        };
        let tabs: Vec<Retained<WKWebView>> = ivars.tabs.borrow().iter().cloned().collect();
        let mut media = ivars.media.borrow_mut();
        let kept = media.take().filter(|session| {
            tabs.iter().any(|tab| ptr::eq(&**tab, &*session.web_view))
                && !is_shown(&session.web_view)
                && (session.paused_by_card || playing(&session.web_view))
        });
        let session = kept.or_else(|| {
            tabs.iter()
                .find(|tab| playing(tab) && !is_shown(tab))
                .map(|tab| MediaSession {
                    web_view: tab.clone(),
                    paused_by_card: false,
                })
        })?;
        let is_playing = playing(&session.web_view);
        let result = (session.web_view.clone(), is_playing);
        *media = Some(MediaSession {
            paused_by_card: session.paused_by_card && !is_playing,
            ..session
        });
        Some(result)
    }

    /// The card's play/pause button.
    pub(super) fn toggle_media_from_card(&self) {
        let Some((web_view, playing)) = self.current_media_session() else {
            return;
        };
        self.run_media_call(
            &web_view,
            if playing {
                "wongPauseMedia()"
            } else {
                "wongResumeMedia()"
            },
        );
        if let Some(session) = self.ivars().media.borrow_mut().as_mut() {
            session.paused_by_card = playing;
        }
        self.schedule_refresh();
    }

    /// The card's ×: pauses and removes the card.
    pub(super) fn close_media_card(&self) {
        let session = self.ivars().media.borrow_mut().take();
        if let Some(session) = session {
            self.run_media_call(&session.web_view, "wongPauseMedia()");
        }
        self.schedule_refresh();
    }

    /// The card's title: shows the tab.
    pub(super) fn show_media_tab(&self) {
        let web_view = self
            .ivars()
            .media
            .borrow()
            .as_ref()
            .map(|session| session.web_view.clone());
        let index = web_view.and_then(|web_view| {
            self.ivars()
                .tabs
                .borrow()
                .position(|tab| ptr::eq(&**tab, &*web_view))
        });
        if let Some(index) = index {
            self.ivars().tabs.borrow_mut().select(index);
            self.show_selected_tab();
        }
    }

    /// Calls `call` in every frame of `web_view` that reported, in the
    /// tab-audio script's world.
    fn run_media_call(&self, web_view: &WKWebView, call: &str) {
        let frames = self.ivars().tab_audio.borrow().frames(page_key(web_view));
        let world = tab_audio::content_world(self.mtm());
        let call = NSString::from_str(&format!("globalThis.{call}"));
        for frame in frames {
            unsafe {
                web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                    &call,
                    Some(&frame),
                    &world,
                    None,
                );
            }
        }
    }

    /// The card for `web_view`: its icon and title (a click shows the
    /// tab), play or pause as `playing` says, and ×.
    fn media_card(&self, web_view: &WKWebView, playing: bool) -> Retained<NSView> {
        let mtm = self.mtm();
        let title = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(&self.display_title(web_view)),
                Some(self),
                Some(sel!(showMediaTab:)),
                mtm,
            )
        };
        title.setBordered(false);
        title.setAlignment(NSTextAlignment::Left);
        title.setFont(Some(&design::controls::font(
            type_size::BODY,
            Weight::Regular,
        )));
        title.setContentTintColor(Some(&colors::TEXT_PRIMARY.color()));
        if let Some(cell) = title.cell() {
            cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        }
        title.setToolTip(Some(&NSString::from_str(text(Text::MediaShowTab))));
        // The title takes the free width, so the buttons sit at the edge.
        title.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        title.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        let host = self
            .page_url(web_view)
            .and_then(|url| url.host())
            .map(|host| host.to_string());
        if let Some(icon) = host.as_deref().and_then(|host| self.site_icon(host)) {
            icon.setSize(NSSize::new(SITE_ICON_SIZE, SITE_ICON_SIZE));
            title.setImage(Some(&icon));
            title.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
        }
        let (symbol, label) = if playing {
            ("pause.fill", Text::MediaPause)
        } else {
            ("play.fill", Text::MediaPlay)
        };
        let play_pause = design::controls::icon_button(
            symbol,
            text(label),
            sel!(toggleMediaFromCard:),
            self,
            mtm,
        );
        let close = design::controls::icon_button(
            "xmark",
            text(Text::MediaClose),
            sel!(closeMediaCard:),
            self,
            mtm,
        );
        // Quiet controls beside the site's icon, the only colour here.
        for button in [&play_pause, &close] {
            button.setContentTintColor(Some(&colors::TEXT_SECONDARY.color()));
        }
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::HAIRLINE);
        row.setEdgeInsets(NSEdgeInsets {
            top: space::EXTRA_SMALL,
            left: space::SMALL,
            bottom: space::EXTRA_SMALL,
            right: space::EXTRA_SMALL,
        });
        row.addArrangedSubview(&title);
        row.addArrangedSubview(&play_pause);
        row.addArrangedSubview(&close);
        let card = NSBox::new(mtm);
        card.setBoxType(NSBoxType::Custom);
        card.setBorderWidth(0.0);
        // A row of the sidebar that stays: the rows' corner and the
        // field fill, as a tile of the pinned grid.
        card.setCornerRadius(radius::ROW);
        card.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
        card.setContentViewMargins(NSSize::new(0.0, 0.0));
        card.setFillColor(&colors::FIELD.color());
        card.setContentView(Some(&row));
        card.setTranslatesAutoresizingMaskIntoConstraints(false);
        card.setAccessibilityLabel(Some(&NSString::from_str(text(Text::MediaCardLabel))));
        Retained::into_super(card)
    }
}
