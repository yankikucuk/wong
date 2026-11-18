//! What an extension's toolbar button shows: the icon, badge, title and
//! enabled state of its action (`browser_action`, `page_action` or MV3
//! `action`), and the menu its right click opens (ADR 0044).
//!
//! WebKit keeps one `WKWebExtensionAction` per extension plus one per tab
//! that an extension changed (`setBadgeText({tabId})`, `pageAction.show`).
//! It tells the controller delegate when any of them changes
//! (`didUpdateAction`); the window then reads the action for its selected
//! tab (`actionForTab:`) and puts it on the button with [`apply`]. The
//! window does the same when its selected tab changes, so per-tab actions
//! follow the tab.
//!
//! The pure parts (how the badge text is cut down, what the tooltip says)
//! are unit tested here.

use std::cell::OnceCell;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSButton, NSImage, NSLayoutConstraint, NSMenu, NSMenuDelegate,
    NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{MainThreadMarker, NSCopying, NSString};

use crate::ui::design::controls::{self, Weight};
use crate::ui::design::palette;
use crate::ui::design::shape::{Corners, Fill, ShapeView};
use crate::ui::design::{space, symbol_size};

/// The most characters a badge shows. Chrome's badge "can fit about four
/// characters"; longer text is cut rather than squeezed.
pub const BADGE_MAX_CHARACTERS: usize = 4;

/// Identifies the badge view inside a toolbar button, so the next update
/// replaces it instead of adding a second one.
const BADGE_IDENTIFIER: &str = "wong.extension.badge";

/// Height of the badge capsule; its width follows the text.
const BADGE_HEIGHT: f64 = 12.0;

/// How far the badge sits outside the button's top trailing corner, so it
/// covers as little of the icon as possible.
const BADGE_OVERHANG: f64 = 4.0;

/// An action as the toolbar shows it, read from WebKit for one tab.
pub struct ActionState {
    /// The action's icon at the toolbar size, when it has one.
    pub icon: Option<Retained<NSImage>>,
    /// The action's title (`setTitle`, `default_title`), possibly empty.
    pub label: String,
    /// The badge text WebKit holds (`setBadgeText`), possibly empty.
    pub badge: String,
    /// Disabled actions (a hidden `page_action`, `disable()`) do nothing
    /// when clicked.
    pub enabled: bool,
}

/// The text the badge capsule shows for `raw`, or `None` for no badge.
/// Control characters and surrounding blanks are dropped and at most
/// [`BADGE_MAX_CHARACTERS`] characters remain.
pub fn badge_display(raw: &str) -> Option<String> {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(BADGE_MAX_CHARACTERS).collect())
}

/// The button's tooltip and spoken label: the action's title, or the
/// extension's name when the action has none.
pub fn button_label(action_label: &str, extension_name: &str) -> String {
    let label = action_label.trim();
    if label.is_empty() {
        extension_name.to_string()
    } else {
        label.to_string()
    }
}

/// Puts `state` on `button`: icon (keeping `fallback` when the action has
/// none), tooltip and accessibility label, enabled state and badge.
pub fn apply(
    button: &NSButton,
    state: &ActionState,
    extension_name: &str,
    fallback: &NSImage,
    mtm: MainThreadMarker,
) {
    let icon = state.icon.as_deref().unwrap_or(fallback);
    button.setImage(Some(icon));
    let label = NSString::from_str(&button_label(&state.label, extension_name));
    button.setToolTip(Some(&label));
    objc2_app_kit::NSAccessibility::setAccessibilityLabel(button, Some(&label));
    button.setEnabled(state.enabled);
    let badge = badge_display(&state.badge);
    // The badge is read out as the button's value ("3 unread").
    let value = badge.as_deref().map(NSString::from_str);
    unsafe {
        let _: () = msg_send![button, setAccessibilityValue: value.as_deref()];
    }
    set_badge(button, badge.as_deref(), mtm);
}

/// Replaces the button's badge with one showing `text`, or removes it.
fn set_badge(button: &NSButton, text: Option<&str>, mtm: MainThreadMarker) {
    let identifier = NSString::from_str(BADGE_IDENTIFIER);
    for view in button.subviews().iter() {
        if view
            .identifier()
            .is_some_and(|existing| existing.isEqualToString(&identifier))
        {
            view.removeFromSuperview();
        }
    }
    let Some(text) = text else {
        return;
    };
    let badge = make_badge(text, mtm);
    badge.setIdentifier(Some(&identifier));
    button.addSubview(&badge);
    NSLayoutConstraint::activateConstraints(&objc2_foundation::NSArray::from_retained_slice(&[
        badge
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&button.trailingAnchor(), BADGE_OVERHANG),
        badge
            .topAnchor()
            .constraintEqualToAnchor_constant(&button.topAnchor(), -BADGE_OVERHANG),
    ]));
}

/// A capsule in the accent colour with `text` on it, in the palette's
/// on-accent colour (the badge colour an extension asks for is not
/// exposed by WebKit, and wong keeps to its own palette anyway).
fn make_badge(text: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let capsule = ShapeView::new(Fill::Solid(palette::ACCENT), Corners::Capsule, mtm);
    let words = controls::label(text, symbol_size::EXTRA_SMALL, Weight::Bold, mtm);
    words.setTextColor(Some(&palette::ON_ACCENT.color()));
    words.setTranslatesAutoresizingMaskIntoConstraints(false);
    capsule.addSubview(&words);
    NSLayoutConstraint::activateConstraints(&objc2_foundation::NSArray::from_retained_slice(&[
        capsule
            .heightAnchor()
            .constraintEqualToConstant(BADGE_HEIGHT),
        capsule
            .widthAnchor()
            .constraintGreaterThanOrEqualToConstant(BADGE_HEIGHT),
        words
            .leadingAnchor()
            .constraintGreaterThanOrEqualToAnchor_constant(
                &capsule.leadingAnchor(),
                space::HAIRLINE,
            ),
        words
            .trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(
                &capsule.trailingAnchor(),
                -space::HAIRLINE,
            ),
        words
            .centerXAnchor()
            .constraintEqualToAnchor(&capsule.centerXAnchor()),
        words
            .centerYAnchor()
            .constraintEqualToAnchor(&capsule.centerYAnchor()),
    ]));
    Retained::into_super(capsule)
}

// MARK: The button's menu

thread_local! {
    /// The one delegate every extension button's menu shares (menus keep
    /// their delegate weakly).
    static MENU_DELEGATE: OnceCell<Retained<ActionMenuDelegate>> = const { OnceCell::new() };
}

/// A menu for extension `id`'s toolbar button. It is filled each time it
/// opens with the items the extension added for its button
/// (`contextMenus.create({contexts: ["browser_action"]})`), through
/// `menuItemsForTab:` of the window's selected tab.
pub fn make_button_menu(id: &str, mtm: MainThreadMarker) -> Retained<NSMenu> {
    // The title is never shown for a context menu; it names the extension
    // the menu belongs to when it is about to open.
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(id));
    MENU_DELEGATE.with(|cell| {
        let delegate = cell.get_or_init(|| ActionMenuDelegate::new(mtm));
        menu.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(&**delegate)));
    });
    menu
}

define_class!(
    /// Fills an extension button's menu just before it opens.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongExtensionActionMenuDelegate"]
    struct ActionMenuDelegate;

    unsafe impl NSObjectProtocol for ActionMenuDelegate {}

    unsafe impl NSMenuDelegate for ActionMenuDelegate {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            menu.removeAllItems();
            let id = menu.title().to_string();
            for item in super::menu_items_for_button(&id, menu) {
                // A copy keeps WebKit's target and action, and an item
                // can only belong to one menu.
                menu.addItem(&item.copy());
            }
        }
    }
);

impl ActionMenuDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_or_blank_badge_shows_nothing() {
        assert_eq!(badge_display(""), None);
        assert_eq!(badge_display("   "), None);
        assert_eq!(badge_display("\n\t"), None);
    }

    #[test]
    fn a_badge_keeps_at_most_four_characters() {
        assert_eq!(badge_display("42").as_deref(), Some("42"));
        assert_eq!(badge_display("9999+").as_deref(), Some("9999"));
        assert_eq!(badge_display(" new ").as_deref(), Some("new"));
        // Characters, not bytes: no panic on multi-byte text.
        assert_eq!(badge_display("çğüşöı").as_deref(), Some("çğüş"));
    }

    #[test]
    fn control_characters_never_reach_the_badge() {
        assert_eq!(badge_display("1\u{7}2").as_deref(), Some("12"));
    }

    #[test]
    fn the_label_falls_back_to_the_extension_name() {
        assert_eq!(button_label("", "Bitwarden"), "Bitwarden");
        assert_eq!(button_label("  ", "Bitwarden"), "Bitwarden");
        assert_eq!(button_label("Vault (3)", "Bitwarden"), "Vault (3)");
    }
}
