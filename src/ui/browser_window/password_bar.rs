//! The "Save password?" bar (project decision 80, 5A; ADR 0048, "Save or
//! update"): a transient surface at the top of the page card, in the
//! redesign's components (ADR 0042), that does not block the page.
//!
//! ```text
//! ╭──────────────────────────────────────────────────────────────────╮
//! │ (key)  Save password for example.com?           (Never) [Save] ✕ │
//! │        alice · kept in the Keychain on this Mac                  │
//! │        (o ) Auto-fill on this site                               │
//! ╰──────────────────────────────────────────────────────────────────╯
//! ```
//!
//! The bar only shows and hides; what it offers and what its buttons do
//! is decided by the window (`password_fill`). Its buttons send
//! `savePassword:`, `neverSavePassword:` and `dismissPasswordBar:`. The
//! option "Auto-fill on this site" (phase 2, decision 80 3A) shows only
//! when a new login is offered, is off each time the bar appears, and is
//! read by the window when Save is pressed.
//!
//! The same bar carries a short note with only its close button (phase 3,
//! ADR 0049): "Code copied" after a password fill copied the login's
//! verification code, or "Code not copied" when the one authentication
//! asked for the code was refused ([`PasswordBar::show_note`]).

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::sel;
use objc2_app_kit::{
    NSAccessibility, NSButton, NSImageView, NSLayoutAttribute, NSLayoutYAxisAnchor, NSStackView,
    NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSString};

use crate::localization::{Text, text};
use crate::ui::design::buttons::{self, ButtonStyle};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::dialog;
use crate::ui::design::transient::{self, Tone, TransientSurface};
use crate::ui::design::{palette, radius, space, symbol_size, type_size};

/// The bar's corners: those of the Settings sidebar, a little less than a
/// panel's, as the bar is one line of controls high.
const BAR_RADIUS: f64 = radius::FLOATING_SIDEBAR;
/// From the bar's edge to its content.
const BAR_INSET: f64 = space::MEDIUM;
/// The height of the auto-fill option's line: the switch with room above
/// and below it.
const OPTION_ROW_HEIGHT: f64 = 22.0;
/// The widest the bar grows; a long host name is cut in the middle.
const MAXIMUM_WIDTH: f64 = 640.0;

/// The bar and the controls whose words change.
pub struct PasswordBar {
    root: Retained<TransientSurface>,
    title: Retained<NSTextField>,
    detail: Retained<NSTextField>,
    confirm: Retained<NSButton>,
    never: Retained<NSButton>,
    /// The two answer buttons' surfaces, hidden for a note.
    answers: [Retained<NSView>; 2],
    close: Retained<NSButton>,
    /// "Auto-fill on this site", with its row (hidden for an update).
    auto_fill_row: Retained<NSView>,
    auto_fill: Retained<NSButton>,
}

impl PasswordBar {
    /// Builds the hidden bar; its buttons send their actions to `target`.
    pub fn new(target: &AnyObject, mtm: MainThreadMarker) -> PasswordBar {
        let icon = NSImageView::imageViewWithImage(
            &controls::symbol_image("key.fill", symbol_size::LARGE, Weight::Medium, None),
            mtm,
        );
        icon.setContentTintColor(Some(&palette::TEXT_SECONDARY.color()));

        let title = transient::label("", type_size::BODY, Weight::Semibold, Tone::Primary, mtm);
        title.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
        let detail = transient::label(
            "",
            type_size::CALLOUT,
            Weight::Regular,
            Tone::Secondary,
            mtm,
        );
        detail.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
        let words = NSStackView::new(mtm);
        words.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        words.setAlignment(NSLayoutAttribute::Leading);
        words.setSpacing(space::HAIRLINE);
        words.addArrangedSubview(&title);
        words.addArrangedSubview(&detail);
        let (auto_fill_row, auto_fill) =
            dialog::switch_row(text(Text::PasswordBarAutoFill), false, mtm);
        words.addArrangedSubview(&auto_fill_row);
        words.setCustomSpacing_afterView(space::SMALL, &detail);
        // The option's row is a stack of its own whose height the outer
        // stack does not learn from its parts: it is given the switch's
        // line height, so the bar makes room for it.
        auto_fill_row
            .heightAnchor()
            .constraintGreaterThanOrEqualToConstant(OPTION_ROW_HEIGHT)
            .setActive(true);
        // Three lines with the option: the bar grows to hold them rather
        // than squeezing them against its edges.
        words.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            objc2_app_kit::NSLayoutConstraintOrientation::Vertical,
        );

        let (never_capsule, never) = transient::capsule_button(
            text(Text::PasswordBarNever),
            None,
            sel!(neverSavePassword:),
            target,
            mtm,
        );
        let (confirm_fill, confirm) = buttons::filled_button(
            text(Text::DialogSave),
            ButtonStyle::Primary,
            sel!(savePassword:),
            target,
            mtm,
        );
        let close = controls::symbol_button(
            "xmark",
            symbol_size::SMALL,
            text(Text::PasswordBarNotNow),
            sel!(dismissPasswordBar:),
            target,
            mtm,
        );
        close.setContentTintColor(Some(&palette::TEXT_SECONDARY.color()));

        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setAlignment(NSLayoutAttribute::CenterY);
        row.setSpacing(space::SMALL);
        row.setEdgeInsets(NSEdgeInsets {
            top: BAR_INSET,
            left: BAR_INSET,
            bottom: BAR_INSET,
            right: BAR_INSET,
        });
        for view in [
            &*icon as &NSView,
            &words,
            &never_capsule,
            &confirm_fill,
            &close,
        ] {
            row.addArrangedSubview(view);
        }
        row.setCustomSpacing_afterView(space::MEDIUM, &words);
        row.setTranslatesAutoresizingMaskIntoConstraints(false);

        let root = TransientSurface::new(BAR_RADIUS, true, mtm);
        root.addSubview(&row);
        for constraint in transient::fill(&row, &root) {
            constraint.setActive(true);
        }
        root.widthAnchor()
            .constraintLessThanOrEqualToConstant(MAXIMUM_WIDTH)
            .setActive(true);
        // VoiceOver reads the bar as one group named by its question.
        root.setAccessibilityElement(true);
        root.setAccessibilityRole(Some(unsafe { objc2_app_kit::NSAccessibilityGroupRole }));
        root.setHidden(true);
        PasswordBar {
            root,
            title,
            detail,
            confirm,
            never,
            answers: [never_capsule, confirm_fill],
            close,
            auto_fill_row,
            auto_fill,
        }
    }

    /// Adds the bar to `container`, `offset` below `top`, centred.
    pub fn place(&self, container: &NSView, top: &NSLayoutYAxisAnchor, offset: f64) {
        container.addSubview(&self.root);
        for constraint in [
            self.root
                .topAnchor()
                .constraintEqualToAnchor_constant(top, offset),
            self.root
                .centerXAnchor()
                .constraintEqualToAnchor(&container.centerXAnchor()),
            self.root
                .leadingAnchor()
                .constraintGreaterThanOrEqualToAnchor_constant(&container.leadingAnchor(), offset),
        ] {
            constraint.setActive(true);
        }
    }

    /// Shows the bar asking `question`, with `detail` under it and
    /// `confirm` (Save or Update) as its primary button; `offer_auto_fill`
    /// shows the auto-fill option, switched off.
    pub fn show(&self, question: &str, detail: &str, confirm: Text, offer_auto_fill: bool) {
        for answer in &self.answers {
            answer.setHidden(false);
        }
        self.auto_fill_row.setHidden(!offer_auto_fill);
        self.auto_fill
            .setState(objc2_app_kit::NSControlStateValueOff);
        let option = NSString::from_str(text(Text::PasswordBarAutoFill));
        self.auto_fill.setAccessibilityLabel(Some(&option));
        if let Some(label) = self
            .auto_fill_row
            .subviews()
            .iter()
            .find_map(|view| view.downcast::<NSTextField>().ok())
        {
            label.setStringValue(&option);
        }
        self.title.setStringValue(&NSString::from_str(question));
        self.detail.setStringValue(&NSString::from_str(detail));
        // Titles and spoken labels follow the language and the offer.
        for (button, title) in [
            (&self.confirm, text(confirm)),
            (&self.never, text(Text::PasswordBarNever)),
        ] {
            let title = NSString::from_str(title);
            button.setTitle(&title);
            button.setAccessibilityLabel(Some(&title));
        }
        let not_now = NSString::from_str(text(Text::PasswordBarNotNow));
        self.close.setToolTip(Some(&not_now));
        self.close.setAccessibilityLabel(Some(&not_now));
        self.root
            .setAccessibilityLabel(Some(&NSString::from_str(question)));
        self.root.setHidden(false);
    }

    /// Shows a note: `title` with `detail` under it and the close button
    /// only. The window hides it again after a few seconds.
    pub fn show_note(&self, title: &str, detail: &str) {
        for answer in &self.answers {
            answer.setHidden(true);
        }
        self.auto_fill_row.setHidden(true);
        self.title.setStringValue(&NSString::from_str(title));
        self.detail.setStringValue(&NSString::from_str(detail));
        let close = NSString::from_str(text(Text::SettingsPasswordHide));
        self.close.setToolTip(Some(&close));
        self.close.setAccessibilityLabel(Some(&close));
        self.root
            .setAccessibilityLabel(Some(&NSString::from_str(title)));
        self.root.setHidden(false);
    }

    /// Whether the bar shows a note rather than a question.
    pub fn shows_note(&self) -> bool {
        !self.root.isHidden() && self.answers.iter().all(|answer| answer.isHidden())
    }

    /// Hides the bar, whatever it shows.
    pub fn hide(&self) {
        self.root.setHidden(true);
    }

    /// Whether the auto-fill option is shown and on.
    pub fn auto_fill_chosen(&self) -> bool {
        !self.auto_fill_row.isHidden()
            && self.auto_fill.state() == objc2_app_kit::NSControlStateValueOn
    }
}
