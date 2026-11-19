//! Find in page (⌘F): a capsule floating at the top right of the page,
//! like Safari's. It is one of the transient surfaces (decisions 65/3A,
//! 66 and 67(d), ADR 0042 "Find bar"):
//!
//! ```text
//! ╭──────────────────────────────────────────────────────────────────────╮
//! │ ╭ 🔍 domain          ⓧ  3 / 12 ╮  (Aa)  (⌃ ⇧↩) (⌄ ↩)  (Done esc)      │
//! ╰──────────────────────────────────────────────────────────────────────╯
//! ```
//!
//! - a well in the card step holding a quiet magnifier, the field and the
//!   live counter in rounded numerals ("3 / 12", "No matches" in the
//!   palette's danger colour);
//! - "Aa": the case-sensitive option, filled in the accent while it is on
//!   (WebKit's `WKFindConfiguration.caseSensitive`);
//! - previous and next capsules with the keys that do the same in the
//!   field (⇧↩ and ↩; ⇧⌘G and ⌘G in the menu), dimmed when nothing
//!   matches;
//! - "Done esc".
//!
//! The search runs while typing. WebKit highlights, selects and scrolls to
//! each match (`findString`) and says only whether there was one; a script
//! in wong's own content world (`assets/find_matches.js`) then counts the
//! matches and finds the selected one among them
//! (`model::find_matches`).
//!
//! The bar fades in while sliding down a few points, and back out; with
//! Reduce Motion it only fades.
//!
//! The window controller owns the bar, forwards keys from its search field
//! and decides when to search; this module builds the views and runs the
//! searches.

use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{Message, sel};
use objc2_app_kit::{
    NSAccessibility, NSAnimatablePropertyContainer, NSAnimationContext, NSBox, NSBoxType, NSButton,
    NSButtonType, NSControlStateValueOff, NSControlStateValueOn, NSFocusRingType, NSImageView,
    NSLayoutAttribute, NSLayoutConstraint, NSLayoutConstraintOrientation, NSLayoutYAxisAnchor,
    NSSearchField, NSStackView, NSTextField, NSTitlePosition, NSUserInterfaceLayoutOrientation,
    NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSError, NSSize, NSString};
use objc2_web_kit::{WKContentWorld, WKFindConfiguration, WKFindResult, WKWebView};

use super::motion;
use crate::localization::{Text, active_language, text};
use crate::model::find_matches::MatchCount;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::shape::{Corners, Fill, ShapeView};
use crate::ui::design::transient::{self, TransientSurface};
use crate::ui::design::{colors, palette, radius, space, symbol_size, type_size};

/// The script that counts the matches (see its header).
const COUNT_SCRIPT: &str = include_str!("assets/find_matches.js");
/// wong's content world for the count, so the page cannot see or change
/// the script's state.
const CONTENT_WORLD_NAME: &str = "wong-find";

/// The well around the field: wide enough for a few words and "3 / 128".
const WELL_WIDTH: f64 = 280.0;
/// The well's height: a little taller than the capsules beside it, as
/// the field is what the bar is for.
const WELL_HEIGHT: f64 = 30.0;
/// From the bar's edge to the well: the bar stays a capsule concentric
/// with the well.
const BAR_INSET: f64 = 7.0;
/// The bar is a capsule: half its height.
const BAR_RADIUS: f64 = (WELL_HEIGHT + 2.0 * BAR_INSET) / 2.0;
/// Between the bar's groups (the well, the option, the arrows, Done).
const GROUP_GAP: f64 = space::SMALL;
/// Between the previous and next capsules, which belong together.
const PAIR_GAP: f64 = space::EXTRA_SMALL;
/// The counter: rounded numerals a step below the field's text.
const COUNTER_SIZE: f64 = type_size::CALLOUT;
/// How far the bar travels while it appears, and how long it takes.
const SLIDE_DISTANCE: f64 = 8.0;
/// How long the bar takes to appear.
const APPEAR_SECONDS: f64 = 0.2;
/// How long it takes to go: leaving is quicker than arriving.
const DISAPPEAR_SECONDS: f64 = 0.14;
/// With Reduce Motion the bar only fades, a little faster.
const FADE_ONLY_SECONDS: f64 = 0.12;

/// What the search callbacks need after `search` returned: the views the
/// answer changes and the bar's current state.
struct Shared {
    counter: Retained<NSTextField>,
    arrows: [(Retained<NSView>, Retained<NSButton>); 2],
    field: Retained<NSSearchField>,
    count: Cell<MatchCount>,
    /// Whether the bar is open; it may still be fading out when not.
    shown: Cell<bool>,
    /// Bumped by every search, so an answer to an older one (typing
    /// faster than the page answers) is dropped.
    generation: Cell<u64>,
}

impl Shared {
    /// Shows `count` in the counter and enables the arrows to match.
    fn show_count(&self, count: MatchCount) {
        self.count.set(count);
        let language = active_language();
        self.counter
            .setStringValue(&NSString::from_str(&count.counter_text(language)));
        self.counter
            .setAccessibilityLabel(Some(&NSString::from_str(&count.spoken_text(language))));
        let tone = if count.is_no_matches() {
            palette::DANGER
        } else {
            palette::TEXT_SECONDARY
        };
        self.counter.setTextColor(Some(&tone.color()));
        let enabled = count.arrows_enabled(!self.field.stringValue().is_empty());
        for (capsule, button) in &self.arrows {
            button.setEnabled(enabled);
            capsule.setAlphaValue(if enabled {
                1.0
            } else {
                colors::UNAVAILABLE_OPACITY
            });
        }
    }
}

/// The bar and the controls the controller talks to.
pub struct FindBar {
    pub root: Retained<TransientSurface>,
    pub field: Retained<NSSearchField>,
    shared: Rc<Shared>,
    case_capsule: Retained<ShapeView>,
    case_button: Retained<NSButton>,
    done: Retained<NSButton>,
    /// The bar's top edge, moved while it slides in and out.
    top: OnceCell<Retained<NSLayoutConstraint>>,
    /// Where the bar rests below the top of the page.
    rest_offset: Cell<f64>,
    case_sensitive: Cell<bool>,
}

impl FindBar {
    /// Builds the hidden bar on its surface. Its buttons send
    /// `findPrevious:`, `findNext:`, `toggleFindMatchCase:` and
    /// `hideFindBar:` to `target`.
    pub fn new(target: &AnyObject, mtm: MainThreadMarker) -> FindBar {
        let field = fields_search_field(mtm);
        let counter = controls::label("", COUNTER_SIZE, Weight::Semibold, mtm);
        counter.setFont(Some(&controls::rounded_font(
            COUNTER_SIZE,
            Weight::Semibold,
        )));
        counter.setTextColor(Some(&palette::TEXT_SECONDARY.color()));
        let well = well(&field, &counter, mtm);

        let (case_capsule, case_button) = case_toggle(target, mtm);
        let previous = arrow_capsule(
            "chevron.up",
            "⇧↩",
            text(Text::MenuFindPrevious),
            sel!(findPrevious:),
            target,
            mtm,
        );
        let next = arrow_capsule(
            "chevron.down",
            "↩",
            text(Text::MenuFindNext),
            sel!(findNext:),
            target,
            mtm,
        );
        let (done_chip, done) =
            transient::capsule_button("", Some("esc"), sel!(hideFindBar:), target, mtm);

        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setAlignment(NSLayoutAttribute::CenterY);
        row.setSpacing(GROUP_GAP);
        row.setEdgeInsets(NSEdgeInsets {
            top: BAR_INSET,
            left: BAR_INSET,
            bottom: BAR_INSET,
            right: BAR_INSET,
        });
        for view in [&*well, &case_capsule, &previous.0, &next.0, &done_chip] {
            row.addArrangedSubview(view);
        }
        row.setCustomSpacing_afterView(PAIR_GAP, &previous.0);
        row.setTranslatesAutoresizingMaskIntoConstraints(false);

        let root = TransientSurface::new(BAR_RADIUS, true, mtm);
        root.addSubview(&row);
        for constraint in transient::fill(&row, &root) {
            constraint.setActive(true);
        }
        root.setHidden(true);

        let shared = Rc::new(Shared {
            counter,
            arrows: [previous, next],
            field: field.clone(),
            count: Cell::new(MatchCount::Empty),
            shown: Cell::new(false),
            generation: Cell::new(0),
        });
        let bar = FindBar {
            root,
            field,
            shared,
            case_capsule: case_capsule.clone(),
            case_button,
            done,
            top: OnceCell::new(),
            rest_offset: Cell::new(0.0),
            case_sensitive: Cell::new(false),
        };
        bar.show_case_option();
        bar.update_texts();
        bar
    }

    /// Adds the bar to `container`, `offset` points below `top` and
    /// `margin` from the container's trailing edge.
    pub fn place(&self, container: &NSView, top: &NSLayoutYAxisAnchor, offset: f64, margin: f64) {
        container.addSubview(&self.root);
        let top_constraint = self
            .root
            .topAnchor()
            .constraintEqualToAnchor_constant(top, offset);
        top_constraint.setActive(true);
        self.root
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&container.trailingAnchor(), -margin)
            .setActive(true);
        self.rest_offset.set(offset);
        let _ = self.top.set(top_constraint);
    }

    /// Whether the bar is open (a bar fading out is not).
    pub fn is_visible(&self) -> bool {
        self.shared.shown.get()
    }

    /// Opens the bar, sliding it into place.
    pub fn show(&self) {
        self.update_texts();
        if self.shared.shown.replace(true) {
            return;
        }
        let was_hidden = self.root.isHidden();
        self.root.setHidden(false);
        if was_hidden {
            self.root.setAlphaValue(0.0);
            if motion::allowed() {
                self.set_offset(self.rest_offset.get() - SLIDE_DISTANCE);
            }
        }
        self.animate(true);
    }

    /// Closes the bar, fading it out, and clears the counter.
    pub fn hide(&self) {
        if !self.shared.shown.replace(false) {
            return;
        }
        self.shared.generation.set(self.shared.generation.get() + 1);
        self.animate(false);
    }

    /// Runs the appearing (`appearing`) or disappearing animation; the
    /// bar is hidden at the end of the latter unless it was opened again
    /// meanwhile.
    fn animate(&self, appearing: bool) {
        let seconds = match (motion::allowed(), appearing) {
            (false, _) => FADE_ONLY_SECONDS,
            (true, true) => APPEAR_SECONDS,
            (true, false) => DISAPPEAR_SECONDS,
        };
        let target_offset = if appearing || !motion::allowed() {
            self.rest_offset.get()
        } else {
            self.rest_offset.get() - SLIDE_DISTANCE
        };
        let root = self.root.clone();
        let top = self.top.get().cloned();
        let changes = RcBlock::new(move |context: std::ptr::NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes the current animation context.
            let context = unsafe { context.as_ref() };
            context.setDuration(seconds);
            context.setAllowsImplicitAnimation(true);
            // SAFETY: an animator proxy answers its object's own methods
            // (AppKit's documented pattern).
            let view: Retained<NSView> = unsafe { Retained::cast_unchecked(root.animator()) };
            view.setAlphaValue(if appearing { 1.0 } else { 0.0 });
            if let Some(top) = &top {
                let constraint: Retained<NSLayoutConstraint> =
                    unsafe { Retained::cast_unchecked(top.animator()) };
                constraint.setConstant(target_offset);
            }
        });
        let shared = self.shared.clone();
        let root = self.root.clone();
        let top = self.top.get().cloned();
        let rest = self.rest_offset.get();
        let finished = RcBlock::new(move || {
            // Opened again while fading out: keep it.
            if appearing || shared.shown.get() {
                return;
            }
            root.setHidden(true);
            if let Some(top) = &top {
                top.setConstant(rest);
            }
            shared.show_count(MatchCount::Empty);
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&finished));
    }

    /// Moves the bar's top edge to `offset` at once, without animation:
    /// where the slide-in starts.
    fn set_offset(&self, offset: f64) {
        if let Some(top) = self.top.get() {
            top.setConstant(offset);
            if let Some(container) = unsafe { self.root.superview() } {
                container.layoutSubtreeIfNeeded();
            }
        }
    }

    /// The text in the bar's field.
    pub fn query(&self) -> String {
        self.field.stringValue().to_string()
    }

    /// Turns the case-sensitive option on or off; the caller searches
    /// again.
    pub fn toggle_case_sensitive(&self) {
        self.case_sensitive.set(!self.case_sensitive.get());
        self.show_case_option();
    }

    /// Fills the "Aa" capsule in the accent while the option is on.
    fn show_case_option(&self) {
        let on = self.case_sensitive.get();
        self.case_capsule.set_fill(Fill::Solid(if on {
            palette::ACCENT
        } else {
            palette::CONTROL
        }));
        self.case_button.setState(if on {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        let tint = if on {
            palette::ON_ACCENT
        } else {
            palette::TEXT_SECONDARY
        };
        self.case_button.setContentTintColor(Some(&tint.color()));
    }

    /// Localized placeholder, titles, tooltips and the counter.
    pub fn update_texts(&self) {
        self.field
            .setPlaceholderString(Some(&NSString::from_str(text(Text::FindPlaceholder))));
        self.done
            .setTitle(&NSString::from_str(text(Text::FindDone)));
        set_label(&self.case_button, text(Text::FindMatchCase));
        let [(_, previous), (_, next)] = &self.shared.arrows;
        set_label(previous, text(Text::MenuFindPrevious));
        set_label(next, text(Text::MenuFindNext));
        self.shared.show_count(self.shared.count.get());
    }

    /// Searches `web_view` for the bar's text, forwards or backwards, then
    /// counts the matches and shows which one is selected.
    pub fn search(&self, web_view: &WKWebView, backwards: bool, mtm: MainThreadMarker) {
        let shared = self.shared.clone();
        let generation = shared.generation.get() + 1;
        shared.generation.set(generation);
        let query = self.query();
        if query.is_empty() {
            shared.show_count(MatchCount::Empty);
            return;
        }
        let case_sensitive = self.case_sensitive.get();
        let configuration = unsafe { WKFindConfiguration::new(mtm) };
        unsafe {
            configuration.setBackwards(backwards);
            configuration.setWraps(true);
            configuration.setCaseSensitive(case_sensitive);
        }
        let searched = NSString::from_str(&query);
        let page = web_view.retain();
        let completion = RcBlock::new(move |result: std::ptr::NonNull<WKFindResult>| {
            if shared.generation.get() != generation {
                return;
            }
            // SAFETY: WebKit passes a valid result object.
            if unsafe { result.as_ref().matchFound() } {
                count_matches(&page, &query, case_sensitive, &shared, generation);
            } else {
                shared.show_count(MatchCount::NoMatches);
            }
        });
        unsafe {
            web_view.findString_withConfiguration_completionHandler(
                &searched,
                Some(&configuration),
                &completion,
            );
        }
    }
}

/// Runs the count script on `web_view` after WebKit found a match, and
/// shows its answer unless a newer search started meanwhile.
fn count_matches(
    web_view: &WKWebView,
    query: &str,
    case_sensitive: bool,
    shared: &Rc<Shared>,
    generation: u64,
) {
    let shared = shared.clone();
    let completion = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
        if shared.generation.get() != generation {
            return;
        }
        // SAFETY: WebKit passes a valid object or null.
        let answer = unsafe { result.as_ref() }
            .and_then(|object| object.downcast_ref::<NSString>())
            .map(|json| json.to_string());
        shared.show_count(MatchCount::from_answers(true, answer.as_deref()));
    });
    let keys = [
        NSString::from_str("query"),
        NSString::from_str("caseSensitive"),
    ];
    let query = NSString::from_str(query);
    let case_sensitive = objc2_foundation::NSNumber::new_bool(case_sensitive);
    let values: [&AnyObject; 2] = [query.as_ref(), case_sensitive.as_ref()];
    let arguments = objc2_foundation::NSDictionary::from_slices(&[&*keys[0], &*keys[1]], &values);
    let mtm = MainThreadMarker::from(web_view);
    let world =
        unsafe { WKContentWorld::worldWithName(&NSString::from_str(CONTENT_WORLD_NAME), mtm) };
    unsafe {
        web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(COUNT_SCRIPT),
            Some(&arguments),
            None,
            &world,
            Some(&completion),
        );
    }
}

/// The search field: the design system's (accent caret and focus
/// outline), searching only when the controller asks.
fn fields_search_field(mtm: MainThreadMarker) -> Retained<NSSearchField> {
    // The palette's accent, as in Settings: workspace colours stay in the
    // sidebar and the address field (decision 65/2A).
    let field = crate::ui::design::fields::search_field(&palette::ACCENT.color(), mtm);
    field.setSendsSearchStringImmediately(false);
    field.setSendsWholeSearchString(true);
    field.setBezeled(false);
    field.setBordered(false);
    field.setDrawsBackground(false);
    field.setFocusRingType(NSFocusRingType::None);
    field.setFont(Some(&controls::font(type_size::BODY, Weight::Regular)));
    field.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    field.setTranslatesAutoresizingMaskIntoConstraints(false);
    field
}

/// The well: a capsule in the card step holding the magnifier, the field
/// and the counter. It is an `NSBox` and the field's direct parent, so the
/// design system's fields outline it in the accent while the field is
/// edited (`design::fields`).
fn well(field: &NSSearchField, counter: &NSTextField, mtm: MainThreadMarker) -> Retained<NSView> {
    let well = NSBox::new(mtm);
    well.setBoxType(NSBoxType::Custom);
    well.setTitlePosition(NSTitlePosition::NoTitle);
    well.setContentViewMargins(NSSize::new(0.0, 0.0));
    well.setCornerRadius(radius::capsule(WELL_HEIGHT));
    well.setBorderWidth(0.0);
    well.setFillColor(&palette::CARD.color());
    well.setTranslatesAutoresizingMaskIntoConstraints(false);

    let magnifier = NSImageView::imageViewWithImage(
        &controls::symbol_image(
            "magnifyingglass",
            symbol_size::SMALL,
            Weight::Semibold,
            None,
        ),
        mtm,
    );
    magnifier.setContentTintColor(Some(&palette::TEXT_SECONDARY.color()));
    magnifier.setTranslatesAutoresizingMaskIntoConstraints(false);
    counter.setTranslatesAutoresizingMaskIntoConstraints(false);
    // The counter keeps its words; the field gives way.
    counter.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    counter.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    field.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );

    well.addSubview(&magnifier);
    well.addSubview(field);
    well.addSubview(counter);
    for constraint in [
        well.heightAnchor().constraintEqualToConstant(WELL_HEIGHT),
        well.widthAnchor().constraintEqualToConstant(WELL_WIDTH),
        magnifier
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&well.leadingAnchor(), space::MEDIUM - 1.0),
        magnifier
            .centerYAnchor()
            .constraintEqualToAnchor(&well.centerYAnchor()),
        field
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&magnifier.trailingAnchor(), space::TIGHT),
        field
            .centerYAnchor()
            .constraintEqualToAnchor(&well.centerYAnchor()),
        counter
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&field.trailingAnchor(), space::SMALL),
        counter
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&well.trailingAnchor(), -space::MEDIUM),
        counter
            .centerYAnchor()
            .constraintEqualToAnchor(&well.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(well)
}

/// The "Aa" capsule: a push-on/push-off button over the whole capsule,
/// sending `toggleFindMatchCase:` to `target`.
fn case_toggle(
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<ShapeView>, Retained<NSButton>) {
    let capsule = ShapeView::new(Fill::Solid(palette::CONTROL), Corners::Capsule, mtm);
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str("Aa"),
            Some(target),
            Some(sel!(toggleFindMatchCase:)),
            mtm,
        )
    };
    button.setButtonType(NSButtonType::PushOnPushOff);
    button.setBordered(false);
    button.setFont(Some(&controls::rounded_font(
        type_size::CALLOUT,
        Weight::Semibold,
    )));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    capsule.addSubview(&button);
    for constraint in transient::fill(&button, &capsule).into_iter().chain([
        capsule
            .heightAnchor()
            .constraintEqualToConstant(transient::CAPSULE_HEIGHT),
        capsule
            .widthAnchor()
            .constraintEqualToConstant(transient::CAPSULE_HEIGHT + space::SMALL),
    ]) {
        constraint.setActive(true);
    }
    (capsule, button)
}

/// A capsule with a chevron and the key that does the same ("⌄ ↩"). A
/// clear button over the whole capsule takes the click and carries the
/// spoken label and tooltip.
fn arrow_capsule(
    symbol: &str,
    keys: &str,
    label: &str,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    let capsule = ShapeView::new(Fill::Solid(palette::CONTROL), Corners::Capsule, mtm);
    let glyph = NSImageView::imageViewWithImage(
        &controls::symbol_image(symbol, symbol_size::SMALL, Weight::Semibold, None),
        mtm,
    );
    glyph.setContentTintColor(Some(&palette::TEXT_PRIMARY.color()));
    let cap = transient::keycap(keys, mtm);
    // The button says what the capsule does; the keycap need not be read
    // on its own.
    cap.setAccessibilityElement(false);
    let content = NSStackView::new(mtm);
    content.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    content.setAlignment(NSLayoutAttribute::CenterY);
    content.setSpacing(space::TIGHT);
    content.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: space::MEDIUM - 2.0,
        bottom: 0.0,
        right: space::EXTRA_SMALL,
    });
    content.addArrangedSubview(&glyph);
    content.addArrangedSubview(&cap);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    capsule.addSubview(&content);

    let button = unsafe {
        NSButton::buttonWithTitle_target_action(&NSString::new(), Some(target), Some(action), mtm)
    };
    button.setBordered(false);
    button.setTransparent(true);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    set_label(&button, label);
    capsule.addSubview(&button);

    for constraint in transient::fill(&content, &capsule)
        .into_iter()
        .chain(transient::fill(&button, &capsule))
        .chain([capsule
            .heightAnchor()
            .constraintEqualToConstant(transient::CAPSULE_HEIGHT)])
    {
        constraint.setActive(true);
    }
    capsule.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    (Retained::into_super(capsule), button)
}

/// Gives `button` `label` as its tooltip and spoken label.
fn set_label(button: &NSButton, label: &str) {
    let label = NSString::from_str(label);
    button.setToolTip(Some(&label));
    button.setAccessibilityLabel(Some(&label));
}

// The capsules beside the well are lower than it, so the field leads.
const _: () = assert!(transient::CAPSULE_HEIGHT < WELL_HEIGHT);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_count_script_reads_the_arguments_it_is_given() {
        assert!(COUNT_SCRIPT.contains("query"));
        assert!(COUNT_SCRIPT.contains("caseSensitive"));
        assert!(COUNT_SCRIPT.contains("return JSON.stringify"));
    }
}
