//! The welcome window (project decision 42), like Zen's first-run tour:
//! shown once at the first launch, and again from wong > Welcome to wong….
//!
//! Three short cards (decision 50): what wong is and where tabs go (the
//! choice applies at once); bringing bookmarks over and making wong the
//! default browser; and three shortcuts worth knowing. Nothing is
//! required: every card but the last has Skip, and closing the window ends
//! the tour.
//!
//! It is drawn in the redesign's tokens and controls (decision 65, ADR
//! 0040, ADR 0043): each page leads with a ramp gradient tile, the tab
//! layout is a pair of choice tiles as in Settings > Tabs, the other
//! pages' content sits in grouped cards, and the commands are filled
//! buttons.

use std::cell::{Cell, OnceCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSButton, NSStackView, NSUserInterfaceLayoutOrientation, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use crate::localization::{Text, text};
use crate::model::option_preview::Preview;
use crate::services::settings::{self, TabLayout};
use crate::ui::browser_window::BrowserWindowController;
use crate::ui::design::buttons::{ButtonStyle, filled_button};
use crate::ui::design::choice_tiles::{TileOption, tile_row};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::grouped::{self, Row};
use crate::ui::design::shape::{Corners, Fill, ShapeView};
use crate::ui::design::{icon_tiles, palette, radius, space, type_size};

const WINDOW_WIDTH: f64 = 520.0;
const WINDOW_HEIGHT: f64 = 460.0;
/// How wide a page's content (text, tiles, cards) may run: the window
/// less its side padding.
const CONTENT_WIDTH: f64 = WINDOW_WIDTH - 2.0 * space::HUGE;
/// How wide a paragraph may run: a little narrower than the cards, so
/// centred text keeps short lines.
const TEXT_WIDTH: f64 = CONTENT_WIDTH - 2.0 * space::LARGE;
/// The tile that leads each page: larger than a sidebar tile, as the
/// dialog's is.
const HERO_TILE_SIZE: f64 = 52.0;
const HERO_TILE_RADIUS: f64 = 12.0;
const HERO_SYMBOL_SIZE: f64 = 24.0;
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

        /// A layout tile; its tag is 0 for the sidebar, 1 for the top.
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
        // The redesign's window ground, as in the Settings window.
        window.setBackgroundColor(Some(&palette::WINDOW.color()));
        let _ = this.ivars().window.set(window);
        this
    }

    /// Builds the current page into the window. The title is set here
    /// too, so it follows a language changed since the window was made.
    fn show_page(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        window.setTitle(&NSString::from_str(text(Text::WelcomeWindowTitle)));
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
            top: space::HUGE + space::MEDIUM,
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
        let position = controls::label(
            &text(Text::WelcomePageOf)
                .replace("{page}", &(page + 1).to_string())
                .replace("{count}", &PAGES.to_string()),
            type_size::BODY,
            Weight::Regular,
            mtm,
        );
        position.setTextColor(Some(&palette::TEXT_SECONDARY.color()));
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
        // Return moves on (`button`).
        let next = button(next_title, sel!(welcomeNext:), self, mtm);
        row.addArrangedSubview(&next);
        row.widthAnchor()
            .constraintEqualToConstant(CONTENT_WIDTH)
            .setActive(true);
        Retained::into_super(row)
    }
}

/// The first card: what wong is, and the tab layout choice under it.
/// The choice is the same pair of choice tiles as in Settings > Tabs
/// (`design::choice_tiles`): a miniature of the window on a warm
/// wallpaper, the chosen one ringed in the accent.
fn welcome_and_layout_page(target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSView> {
    // The tile's position is the button's tag `welcomeChooseLayout:`
    // reads: the sidebar first, as in Settings.
    let layouts = [
        (
            TabLayout::Sidebar,
            Preview::TabsInSidebar,
            Text::WelcomeSidebar,
        ),
        (TabLayout::Top, Preview::TabsOnTop, Text::WelcomeTop),
    ];
    let current = settings::tab_layout();
    let chosen = layouts
        .iter()
        .position(|(layout, _, _)| *layout == current)
        .unwrap_or(0);
    let options = layouts.map(|(_, preview, name)| TileOption {
        preview,
        name: text(name),
    });
    let tiles = tile_row(
        &options,
        chosen,
        text(Text::WelcomeLayoutTitle),
        sel!(welcomeChooseLayout:),
        target,
        CONTENT_WIDTH - 2.0 * space::LARGE,
        mtm,
    );
    let question = controls::label(
        text(Text::WelcomeLayoutTitle),
        type_size::BODY,
        Weight::Bold,
        mtm,
    );
    question.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    let note = grouped::wrapping_label(
        text(Text::WelcomeLayoutBody),
        type_size::FOOTNOTE,
        Weight::Regular,
        palette::TEXT_SECONDARY,
        TEXT_WIDTH,
        mtm,
    );
    page(
        Some(("hand.wave.fill", 0)),
        Text::WelcomeTitle,
        Text::WelcomeIntro,
        vec![
            Retained::into_super(Retained::into_super(question)),
            tiles,
            Retained::into_super(Retained::into_super(note)),
        ],
        mtm,
    )
}

/// The second card: a grouped card with a row for the bookmarks and one
/// for the default browser, each with its command at the far end.
fn bring_over_page(target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSView> {
    let (import, _) = filled_button(
        text(Text::WelcomeImportBookmarks),
        ButtonStyle::Secondary,
        sel!(welcomeImportBookmarks:),
        target,
        mtm,
    );
    let bookmarks = Row::new(text(Text::WelcomeBookmarksRow))
        .with_leading(icon_tiles::grey_circle("book.fill", mtm))
        .with_trailing(import);
    let state = crate::services::default_browser::current_state();
    let default_row =
        Row::new(text(Text::WelcomeDefaultRow)).with_leading(icon_tiles::grey_circle("globe", mtm));
    let default_row = if state.can_make_default() {
        let (make_default, _) = filled_button(
            text(Text::SettingsMakeDefault),
            ButtonStyle::Primary,
            sel!(welcomeMakeDefault:),
            target,
            mtm,
        );
        default_row.with_trailing(make_default)
    } else {
        default_row.with_subtitle(text(match state {
            crate::services::default_browser::DefaultBrowserState::IsDefault => {
                Text::SettingsIsDefault
            }
            _ => Text::SettingsDefaultNotInstalled,
        }))
    };
    let card = grouped::card(
        vec![
            bookmarks.build(CONTENT_WIDTH, mtm),
            default_row.build(CONTENT_WIDTH, mtm),
        ],
        CONTENT_WIDTH,
        mtm,
    );
    page(
        Some(("square.and.arrow.down", 5)),
        Text::WelcomeBringTitle,
        Text::WelcomeBringBody,
        vec![card],
        mtm,
    )
}

/// The last card: three tips in a grouped card, each after a grey
/// circle with its symbol.
fn tips_page(mtm: MainThreadMarker) -> Retained<NSView> {
    let rows = [
        ("command", Text::WelcomeTipCommands),
        ("arrow.uturn.backward", Text::WelcomeTipSwitch),
        ("eye.fill", Text::WelcomeTipGlance),
    ]
    .into_iter()
    .map(|(symbol, tip)| {
        let line = NSStackView::new(mtm);
        line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        line.setSpacing(space::MEDIUM);
        line.addArrangedSubview(&icon_tiles::grey_circle(symbol, mtm));
        let words = grouped::wrapping_label(
            text(tip),
            type_size::BODY,
            Weight::Regular,
            palette::TEXT_PRIMARY,
            CONTENT_WIDTH - 2.0 * space::CARD_INSET - icon_tiles::CIRCLE_SIZE - space::MEDIUM,
            mtm,
        );
        line.addArrangedSubview(&words);
        grouped::content_row(&line, CONTENT_WIDTH, space::CARD_INSET, mtm)
    })
    .collect();
    page(
        Some(("lightbulb.fill", 11)),
        Text::WelcomeTipsTitle,
        Text::WelcomeTipsBody,
        vec![grouped::card(rows, CONTENT_WIDTH, mtm)],
        mtm,
    )
}

/// A page: its tile (a symbol and the ramp step it stands on, so the
/// three pages walk the ramp from orchid to gold), title, text and extra
/// views, centred.
fn page(
    tile: Option<(&str, usize)>,
    title: Text,
    body: Text,
    extras: Vec<Retained<NSView>>,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(objc2_app_kit::NSLayoutAttribute::CenterX);
    stack.setSpacing(space::SMALL);
    if let Some((symbol, step)) = tile {
        let hero = hero_tile(symbol, step, mtm);
        stack.addArrangedSubview(&hero);
        stack.setCustomSpacing_afterView(space::LARGE, &hero);
    }
    let heading = controls::label(text(title), type_size::LARGE_TITLE, Weight::Bold, mtm);
    heading.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    stack.addArrangedSubview(&heading);
    let paragraph = grouped::wrapping_label(
        text(body),
        type_size::BODY,
        Weight::Regular,
        palette::TEXT_SECONDARY,
        TEXT_WIDTH,
        mtm,
    );
    paragraph.setAlignment(objc2_app_kit::NSTextAlignment::Center);
    stack.addArrangedSubview(&paragraph);
    if !extras.is_empty() {
        stack.setCustomSpacing_afterView(space::EXTRA_LARGE, &paragraph);
    }
    for extra in extras {
        stack.addArrangedSubview(&extra);
    }
    Retained::into_super(stack)
}

/// A large tile in ramp step `step`'s gradient with a white `symbol`.
/// Decoration only: the title says what the page is about.
fn hero_tile(symbol: &str, step: usize, mtm: MainThreadMarker) -> Retained<NSView> {
    let colours = palette::RAMP[step.min(palette::RAMP.len() - 1)];
    let tile = ShapeView::new(
        Fill::Gradient {
            top: colours.top,
            bottom: colours.bottom,
        },
        Corners::Radius(HERO_TILE_RADIUS.min(radius::capsule(HERO_TILE_SIZE))),
        mtm,
    );
    let image = controls::tinted_symbol_image(
        symbol,
        HERO_SYMBOL_SIZE,
        Weight::Semibold,
        &palette::ON_TILE.color(),
    );
    let glyph = objc2_app_kit::NSImageView::imageViewWithImage(&image, mtm);
    glyph.setTranslatesAutoresizingMaskIntoConstraints(false);
    tile.addSubview(&glyph);
    use objc2_app_kit::NSAccessibility;
    tile.setAccessibilityElement(false);
    glyph.setAccessibilityElement(false);
    for constraint in [
        tile.widthAnchor().constraintEqualToConstant(HERO_TILE_SIZE),
        tile.heightAnchor()
            .constraintEqualToConstant(HERO_TILE_SIZE),
        glyph
            .centerXAnchor()
            .constraintEqualToAnchor(&tile.centerXAnchor()),
        glyph
            .centerYAnchor()
            .constraintEqualToAnchor(&tile.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(tile)
}

/// One of the window's commands as the redesign's filled button
/// (`design::buttons`). The one that moves on (Next, Get Started) is
/// the primary one and answers Return; Skip answers Esc.
fn button(
    title: Text,
    action: objc2::runtime::Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let moves_on = action == sel!(welcomeNext:);
    let style = if moves_on {
        ButtonStyle::Primary
    } else {
        ButtonStyle::Secondary
    };
    let (surface, button) = filled_button(text(title), style, action, target, mtm);
    if moves_on {
        button.setKeyEquivalent(&NSString::from_str("\r"));
    }
    // Esc ends the tour like Skip does. A key equivalent of its own,
    // never matched against the word "Cancel", so it works in Turkish.
    if action == sel!(welcomeSkip:) {
        button.setKeyEquivalent(&NSString::from_str("\u{1b}"));
    }
    surface
}
