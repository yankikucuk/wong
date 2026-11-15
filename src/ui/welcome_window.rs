//! The welcome window (project decision 42), like Zen's first-run tour:
//! shown once at the first launch, and again from wong > Welcome to wong….
//!
//! Three short cards (decision 50): what wong is and where tabs go (the
//! choice applies at once); bringing bookmarks over and making wong the
//! default browser; and three shortcuts worth knowing. Nothing is
//! required: every card but the last has Skip, and closing the window ends
//! the tour.

use std::cell::{Cell, OnceCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSButton, NSColor, NSImage, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use crate::localization::{Text, text};
use crate::services::settings::{self, TabLayout};
use crate::ui::browser_window::BrowserWindowController;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{space, symbol_size, type_size};

const WINDOW_WIDTH: f64 = 520.0;
const WINDOW_HEIGHT: f64 = 420.0;
const PAGES: usize = 3;

/// The window and the page shown.
pub struct WelcomeState {
    window: OnceCell<Retained<NSWindow>>,
    page: Cell<usize>,
}

define_class!(
    /// Owns the welcome window and receives its buttons' actions.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongWelcomeController"]
    #[ivars = WelcomeState]
    pub struct WelcomeController;

    unsafe impl NSObjectProtocol for WelcomeController {}

    impl WelcomeController {
        #[unsafe(method(welcomeNext:))]
        fn next(&self, _sender: Option<&AnyObject>) {
            let page = self.ivars().page.get();
            if page + 1 >= PAGES {
                if let Some(window) = self.ivars().window.get() {
                    window.close();
                }
            } else {
                self.ivars().page.set(page + 1);
                self.show_page();
            }
        }

        /// Skip: ends the tour now (decision 50).
        #[unsafe(method(welcomeSkip:))]
        fn skip(&self, _sender: Option<&AnyObject>) {
            if let Some(window) = self.ivars().window.get() {
                window.close();
            }
        }

        #[unsafe(method(welcomeBack:))]
        fn back(&self, _sender: Option<&AnyObject>) {
            let page = self.ivars().page.get();
            self.ivars().page.set(page.saturating_sub(1));
            self.show_page();
        }

        /// A layout card; its tag is 0 for the sidebar, 1 for the top.
        #[unsafe(method(welcomeChooseLayout:))]
        fn choose_layout(&self, sender: &NSButton) {
            let layout = if sender.tag() == 0 {
                TabLayout::Sidebar
            } else {
                TabLayout::Top
            };
            settings::set_tab_layout(layout);
            BrowserWindowController::apply_settings_to_all_windows();
            crate::ui::settings_window::refresh_if_created();
            self.show_page();
        }

        #[unsafe(method(welcomeImportBookmarks:))]
        fn import_bookmarks(&self, _sender: Option<&AnyObject>) {
            crate::ui::dialogs::library_dialogs::run_import_bookmarks(self.mtm());
        }

        #[unsafe(method(welcomeMakeDefault:))]
        fn make_default(&self, _sender: Option<&AnyObject>) {
            crate::services::default_browser::make_default(refresh);
        }
    }
);

thread_local! {
    static CONTROLLER: OnceCell<Retained<WelcomeController>> = const { OnceCell::new() };
}

/// Shows the welcome window from its first page.
pub fn show(mtm: MainThreadMarker) {
    let controller =
        CONTROLLER.with(|cell| cell.get_or_init(|| WelcomeController::new(mtm)).clone());
    controller.ivars().page.set(0);
    controller.show_page();
    if let Some(window) = controller.ivars().window.get() {
        window.center();
        window.makeKeyAndOrderFront(None);
    }
    settings::set_welcome_shown();
}

/// Shows it at the first launch only.
pub fn show_once(mtm: MainThreadMarker) {
    if !settings::welcome_shown() {
        show(mtm);
    }
}

/// Redraws the shown page (after the default browser changed).
fn refresh() {
    CONTROLLER.with(|cell| {
        if let Some(controller) = cell.get() {
            controller.show_page();
        }
    });
}

impl WelcomeController {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(WelcomeState {
            window: OnceCell::new(),
            page: Cell::new(0),
        });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(WINDOW_WIDTH, WINDOW_HEIGHT),
                ),
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::FullSizeContentView,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitlebarAppearsTransparent(true);
        window.setTitle(&NSString::from_str(text(Text::WelcomeWindowTitle)));
        let _ = this.ivars().window.set(window);
        this
    }

    fn show_page(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let mtm = self.mtm();
        let page = self.ivars().page.get();
        let body = match page {
            0 => welcome_and_layout_page(self, mtm),
            1 => bring_over_page(self, mtm),
            _ => tips_page(mtm),
        };
        let content = NSStackView::new(mtm);
        content.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        content.setAlignment(objc2_app_kit::NSLayoutAttribute::CenterX);
        content.setSpacing(space::LARGE);
        content.setEdgeInsets(NSEdgeInsets {
            top: space::HUGE + space::LARGE,
            left: space::HUGE,
            bottom: space::EXTRA_LARGE,
            right: space::HUGE,
        });
        content.addArrangedSubview(&body);
        let spacer = NSView::new(mtm);
        spacer.setContentHuggingPriority_forOrientation(
            1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Vertical,
        );
        content.addArrangedSubview(&spacer);
        content.addArrangedSubview(&self.navigation(page, mtm));
        window.setContentView(Some(&content));
        window.setContentSize(NSSize::new(WINDOW_WIDTH, WINDOW_HEIGHT));
    }

    /// "2 of 3", Skip, Back and Next (Get Started on the last page).
    fn navigation(&self, page: usize, mtm: MainThreadMarker) -> Retained<NSView> {
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        let position = NSTextField::labelWithString(
            &NSString::from_str(
                &text(Text::WelcomePageOf)
                    .replace("{page}", &(page + 1).to_string())
                    .replace("{count}", &PAGES.to_string()),
            ),
            mtm,
        );
        position.setTextColor(Some(&NSColor::secondaryLabelColor()));
        row.addArrangedSubview(&position);
        let spacer = NSView::new(mtm);
        spacer.setContentHuggingPriority_forOrientation(
            1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        row.addArrangedSubview(&spacer);
        if page + 1 < PAGES {
            row.addArrangedSubview(&button(Text::WelcomeSkip, sel!(welcomeSkip:), self, mtm));
        }
        if page > 0 {
            row.addArrangedSubview(&button(Text::WelcomeBack, sel!(welcomeBack:), self, mtm));
        }
        let next_title = if page + 1 >= PAGES {
            Text::WelcomeDone
        } else {
            Text::WelcomeNext
        };
        let next = button(next_title, sel!(welcomeNext:), self, mtm);
        if let Some(next) = next.downcast_ref::<NSButton>() {
            // Return moves on.
            next.setKeyEquivalent(&NSString::from_str("\r"));
        }
        row.addArrangedSubview(&next);
        row.widthAnchor()
            .constraintEqualToConstant(WINDOW_WIDTH - 72.0)
            .setActive(true);
        Retained::into_super(row)
    }
}

/// The first card: what wong is, and the tab layout choice under it.
fn welcome_and_layout_page(target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSView> {
    let current = settings::tab_layout();
    let cards = NSStackView::new(mtm);
    cards.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    cards.setSpacing(space::LARGE);
    for (tag, layout, symbol_name, label) in [
        (0, TabLayout::Sidebar, "sidebar.left", Text::WelcomeSidebar),
        (
            1,
            TabLayout::Top,
            "rectangle.topthird.inset.filled",
            Text::WelcomeTop,
        ),
    ] {
        let card = unsafe {
            NSButton::buttonWithTitle_image_target_action(
                &NSString::from_str(text(label)),
                &welcome_symbol(symbol_name, symbol_size::ILLUSTRATION),
                Some(target),
                Some(sel!(welcomeChooseLayout:)),
                mtm,
            )
        };
        card.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageAbove);
        card.setTag(tag);
        card.setBezelStyle(objc2_app_kit::NSBezelStyle::FlexiblePush);
        if current == layout {
            // The layout in use is tinted with the accent colour.
            card.setBezelColor(Some(&NSColor::controlAccentColor()));
        }
        card.widthAnchor()
            .constraintEqualToConstant(170.0)
            .setActive(true);
        card.heightAnchor()
            .constraintEqualToConstant(120.0)
            .setActive(true);
        cards.addArrangedSubview(&card);
    }
    let question = controls::label(
        text(Text::WelcomeLayoutTitle),
        type_size::BODY,
        Weight::Semibold,
        mtm,
    );
    let note = controls::secondary_label(text(Text::WelcomeLayoutBody), type_size::CALLOUT, mtm);
    page(
        Some(welcome_symbol("hand.wave", symbol_size::ILLUSTRATION)),
        Text::WelcomeTitle,
        Text::WelcomeIntro,
        vec![
            Retained::into_super(Retained::into_super(question)),
            Retained::into_super(cards),
            Retained::into_super(Retained::into_super(note)),
        ],
        mtm,
    )
}

fn bring_over_page(target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSView> {
    let mut extras = vec![button(
        Text::WelcomeImportBookmarks,
        sel!(welcomeImportBookmarks:),
        target,
        mtm,
    )];
    let state = crate::services::default_browser::current_state();
    if state.can_make_default() {
        extras.push(button(
            Text::SettingsMakeDefault,
            sel!(welcomeMakeDefault:),
            target,
            mtm,
        ));
    } else {
        let note = NSTextField::wrappingLabelWithString(
            &NSString::from_str(text(match state {
                crate::services::default_browser::DefaultBrowserState::IsDefault => {
                    Text::SettingsIsDefault
                }
                _ => Text::SettingsDefaultNotInstalled,
            })),
            mtm,
        );
        note.setTextColor(Some(&NSColor::secondaryLabelColor()));
        note.setAlignment(objc2_app_kit::NSTextAlignment::Center);
        note.setPreferredMaxLayoutWidth(WINDOW_WIDTH - 120.0);
        extras.push(Retained::into_super(Retained::into_super(note)));
    }
    page(
        Some(welcome_symbol(
            "square.and.arrow.down",
            symbol_size::ILLUSTRATION,
        )),
        Text::WelcomeBringTitle,
        Text::WelcomeBringBody,
        extras,
        mtm,
    )
}

fn tips_page(mtm: MainThreadMarker) -> Retained<NSView> {
    let tips = NSStackView::new(mtm);
    tips.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    tips.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    tips.setSpacing(space::MEDIUM);
    for (symbol_name, tip) in [
        ("command", Text::WelcomeTipCommands),
        ("arrow.uturn.backward.square", Text::WelcomeTipSwitch),
        ("eye", Text::WelcomeTipGlance),
    ] {
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        let icon = objc2_app_kit::NSImageView::imageViewWithImage(
            &welcome_symbol(symbol_name, symbol_size::EXTRA_LARGE),
            mtm,
        );
        icon.setContentTintColor(Some(&NSColor::controlAccentColor()));
        icon.widthAnchor()
            .constraintEqualToConstant(26.0)
            .setActive(true);
        row.addArrangedSubview(&icon);
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text(tip)), mtm);
        label.setPreferredMaxLayoutWidth(WINDOW_WIDTH - 140.0);
        row.addArrangedSubview(&label);
        tips.addArrangedSubview(&row);
    }
    page(
        None,
        Text::WelcomeTipsTitle,
        Text::WelcomeTipsBody,
        vec![Retained::into_super(tips)],
        mtm,
    )
}

/// A page: optional picture, title, text and extra views, centred.
fn page(
    picture: Option<Retained<NSImage>>,
    title: Text,
    body: Text,
    extras: Vec<Retained<NSView>>,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(objc2_app_kit::NSLayoutAttribute::CenterX);
    stack.setSpacing(space::MEDIUM);
    if let Some(picture) = picture {
        let view = objc2_app_kit::NSImageView::imageViewWithImage(&picture, mtm);
        view.setContentTintColor(Some(&NSColor::controlAccentColor()));
        stack.addArrangedSubview(&view);
    }
    let heading = controls::label(text(title), type_size::LARGE_TITLE, Weight::Bold, mtm);
    stack.addArrangedSubview(&heading);
    let paragraph = NSTextField::wrappingLabelWithString(&NSString::from_str(text(body)), mtm);
    paragraph.setAlignment(objc2_app_kit::NSTextAlignment::Center);
    paragraph.setTextColor(Some(&NSColor::secondaryLabelColor()));
    paragraph.setPreferredMaxLayoutWidth(WINDOW_WIDTH - 100.0);
    stack.addArrangedSubview(&paragraph);
    for extra in extras {
        stack.addArrangedSubview(&extra);
    }
    Retained::into_super(stack)
}

fn button(
    title: Text,
    action: objc2::runtime::Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(text(title)),
            Some(target),
            Some(action),
            mtm,
        )
    };
    // Esc ends the tour like Skip does.
    if action == sel!(welcomeSkip:) {
        button.setKeyEquivalent(&NSString::from_str("\u{1b}"));
    }
    Retained::into_super(Retained::into_super(button))
}

/// A decorative symbol: the text next to it says what it shows.
fn welcome_symbol(name: &str, point_size: f64) -> Retained<NSImage> {
    controls::symbol_image(name, point_size, Weight::Regular, None)
}
