//! Per-site looks in the window (project decision 39; model in
//! `site_styles`): putting the style sheets into pages, and the Boost
//! editor.
//!
//! Every tab's configuration gets a document-start script, in wong's own
//! content world so pages cannot reach it, carrying every site's CSS as it
//! was when the tab opened; it styles pages before they first draw. WebKit
//! has no public way to replace one world's user scripts, so the current
//! CSS is also applied when a page commits and finishes loading, and to
//! every open page as soon as a Boost or Zap changes. A tab older than a
//! change can show the old look for a moment while a page loads.
//!
//! Zap (View > Zap Elements…) runs `assets/zap.js` with
//! `callAsyncJavaScript`: the page highlights what is under the pointer and
//! answers with a selector for the clicked element, which is saved and
//! hidden; picking goes on until Esc. View > Show Hidden Elements brings the
//! site's zapped elements back.
//!
//! The Boost editor is a popover at the top right of the page: font,
//! brightness, contrast, saturation, inverted colours and the user's own
//! CSS.
//! Changes apply as they are made and are saved for the site. Private
//! windows offer no editor, so they never store which sites were visited,
//! and no saved look is applied in them (decision 53f): the style element
//! is something a site can read, and a private window should not carry a
//! mark from the user's normal browsing.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSButton, NSControlStateValueOff, NSControlStateValueOn, NSFont, NSPopUpButton, NSPopover,
    NSPopoverBehavior, NSSlider, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation,
    NSView, NSViewController,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSRect, NSString};
use objc2_web_kit::{
    WKContentWorld, WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};

use super::workspace_tabs::WaitingTabs;
use super::{BrowserWindowController, BrowsingMode, OPEN_WINDOWS, site_of};
use crate::localization::{Text, text};
use crate::model::site_styles::{ADJUSTMENT_RANGE, Boost, BoostFont, SiteStyles};
use crate::services::settings;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{space, type_size};

const CONTENT_WORLD_NAME: &str = "wong-site-styles";
const ZAP_SCRIPT: &str = include_str!("assets/zap.js");
const EDITOR_WIDTH: f64 = 300.0;

/// Slider tags: which adjustment a slider changes.
const BRIGHTNESS_TAG: isize = 0;
const CONTRAST_TAG: isize = 1;
const SATURATION_TAG: isize = 2;

fn content_world(mtm: MainThreadMarker) -> Retained<WKContentWorld> {
    unsafe { WKContentWorld::worldWithName(&NSString::from_str(CONTENT_WORLD_NAME), mtm) }
}

fn user_script(styles: &SiteStyles, mtm: MainThreadMarker) -> Retained<WKUserScript> {
    unsafe {
        WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(mtm),
            &NSString::from_str(&styles.script()),
            WKUserScriptInjectionTime::AtDocumentStart,
            true,
            &content_world(mtm),
        )
    }
}

/// Whether windows of `mode` show Boosts and Zaps: standard ones only.
pub fn applies_in(mode: BrowsingMode) -> bool {
    mode == BrowsingMode::Standard
}

/// Adds the site-style script to a new tab's configuration; private
/// windows' tabs get none.
pub fn install(configuration: &WKWebViewConfiguration, mode: BrowsingMode, mtm: MainThreadMarker) {
    if !applies_in(mode) {
        return;
    }
    let controller = unsafe { configuration.userContentController() };
    unsafe { controller.addUserScript(&user_script(&settings::site_styles(), mtm)) };
}

/// Boosts or Zaps changed: every open page of every window is restyled.
pub fn styles_changed(mtm: MainThreadMarker) {
    let styles = settings::site_styles();
    let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
    for controller in windows {
        if !applies_in(controller.ivars().mode) {
            continue;
        }
        for web_view in controller.every_web_view() {
            restyle(&web_view, &styles, mtm);
        }
    }
}

/// Applies the current sheet of `web_view`'s site to its page.
pub fn restyle(web_view: &WKWebView, styles: &SiteStyles, mtm: MainThreadMarker) {
    let css = site_of(web_view)
        .map(|site| styles.get(&site).css())
        .unwrap_or_default();
    let call = crate::model::site_styles::apply_call(&css);
    unsafe {
        web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(&call),
            None,
            &content_world(mtm),
            None,
        );
    }
}

impl BrowserWindowController {
    /// Applies the saved look of the page's site, in standard windows.
    pub(super) fn restyle_page(&self, web_view: &WKWebView) {
        if applies_in(self.ivars().mode) {
            restyle(web_view, &settings::site_styles(), self.mtm());
        }
    }

    /// Every web view of the window: shown tabs and open waiting ones.
    pub(super) fn every_web_view(&self) -> Vec<Retained<WKWebView>> {
        let mut views: Vec<Retained<WKWebView>> =
            self.ivars().tabs.borrow().iter().cloned().collect();
        for workspace in self.ivars().waiting_workspaces.borrow().iter() {
            if let WaitingTabs::Open(tabs) = &workspace.tabs {
                views.extend(tabs.iter().cloned());
            }
        }
        views
    }

    /// View > Boost Site…: opens the editor for the shown page's site.
    pub(super) fn show_boost_editor(&self) {
        if self.ivars().mode == BrowsingMode::Private {
            return;
        }
        let Some(site) = self
            .selected_web_view()
            .and_then(|web_view| site_of(&web_view))
        else {
            return;
        };
        let Some(container) = self.ivars().page_container.get() else {
            return;
        };
        let boost = settings::site_styles().get(&site).boost;
        let mtm = self.mtm();
        let view_controller = NSViewController::new(mtm);
        view_controller.setView(&boost_editor(&site, &boost, self, mtm));
        let popover = NSPopover::new(mtm);
        popover.setBehavior(NSPopoverBehavior::Transient);
        popover.setContentViewController(Some(&view_controller));
        let bounds = container.bounds();
        let top = if container.isFlipped() {
            12.0
        } else {
            bounds.size.height - 12.0
        };
        let anchor = NSRect::new(
            objc2_foundation::NSPoint::new(bounds.size.width - EDITOR_WIDTH / 2.0 - 16.0, top),
            objc2_foundation::NSSize::new(1.0, 1.0),
        );
        popover.showRelativeToRect_ofView_preferredEdge(
            anchor,
            container,
            objc2_foundation::NSRectEdge::MinY,
        );
        *self.ivars().boost_site.borrow_mut() = Some(site);
    }

    /// View > Zap Elements…: picks elements to hide on the shown page,
    /// one click at a time, until Esc.
    pub(super) fn start_zapping(&self) {
        if self.ivars().mode == BrowsingMode::Private {
            return;
        }
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        if site_of(&web_view).is_some() {
            pick_zap(&web_view, self.mtm());
        }
    }

    /// View > Show Hidden Elements: forgets the shown site's Zaps.
    pub(super) fn clear_zaps(&self) {
        let Some(site) = self
            .selected_web_view()
            .and_then(|web_view| site_of(&web_view))
        else {
            return;
        };
        let mut styles = settings::site_styles();
        let mut style = styles.get(&site);
        style.zaps.clear();
        styles.set(&site, style);
        settings::set_site_styles(&styles);
        styles_changed(self.mtm());
    }

    /// Whether the shown site has zapped elements.
    pub(super) fn has_zaps(&self) -> bool {
        self.selected_web_view()
            .and_then(|web_view| site_of(&web_view))
            .is_some_and(|site| !settings::site_styles().get(&site).zaps.is_empty())
    }

    /// Changes the edited site's Boost with `change` and applies it.
    fn update_boost(&self, change: impl FnOnce(&mut Boost)) {
        let Some(site) = self.ivars().boost_site.borrow().clone() else {
            return;
        };
        let mut styles = settings::site_styles();
        let mut style = styles.get(&site);
        change(&mut style.boost);
        styles.set(&site, style);
        settings::set_site_styles(&styles);
        styles_changed(self.mtm());
    }

    pub(super) fn boost_font_changed(&self, index: isize) {
        let font = usize::try_from(index)
            .ok()
            .and_then(|index| BoostFont::ALL.get(index).copied())
            .unwrap_or_default();
        self.update_boost(|boost| boost.font = font);
    }

    pub(super) fn boost_slider_changed(&self, tag: isize, value: i32) {
        let value = value.clamp(-ADJUSTMENT_RANGE, ADJUSTMENT_RANGE);
        self.update_boost(|boost| match tag {
            BRIGHTNESS_TAG => boost.brightness = value,
            CONTRAST_TAG => boost.contrast = value,
            SATURATION_TAG => boost.saturation = value,
            _ => {}
        });
    }

    pub(super) fn boost_invert_toggled(&self, invert: bool) {
        self.update_boost(|boost| boost.invert = invert);
    }

    pub(super) fn boost_css_changed(&self, css: String) {
        self.update_boost(|boost| boost.css = css);
    }

    /// The editor's Reset: the site's Boost goes (its Zaps stay) and the
    /// editor's controls go back to their neutral values.
    pub(super) fn reset_boost(&self, editor: &NSView) {
        self.update_boost(|boost| *boost = Boost::default());
        reset_view(editor);
    }
}

/// Asks the page in `web_view` for one element to hide; on an answer the
/// selector is saved for the page's site, the page restyled, and the next
/// pick starts. Esc (no answer) ends picking.
fn pick_zap(web_view: &WKWebView, mtm: MainThreadMarker) {
    let message: Retained<AnyObject> = Retained::into_super(Retained::into_super(
        NSString::from_str(text(Text::ZapHint)),
    ));
    let key = NSString::from_str("message");
    let arguments = objc2_foundation::NSDictionary::<NSString, AnyObject>::from_retained_objects(
        &[&*key],
        &[message],
    );
    let target = web_view.retain();
    let handler = block2::RcBlock::new(
        move |result: *mut AnyObject, _error: *mut objc2_foundation::NSError| {
            // SAFETY: WebKit passes the resolved value or null, on the main
            // thread.
            let Some(result) = (unsafe { result.as_ref() }) else {
                return;
            };
            let Some(selector) = result
                .downcast_ref::<NSString>()
                .map(|value| value.to_string())
            else {
                return;
            };
            let Some(site) = site_of(&target) else {
                return;
            };
            let mut styles = settings::site_styles();
            styles.add_zap(&site, &selector);
            settings::set_site_styles(&styles);
            styles_changed(mtm);
            pick_zap(&target, mtm);
        },
    );
    unsafe {
        web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(ZAP_SCRIPT),
            Some(&arguments),
            None,
            &content_world(mtm),
            Some(&handler),
        );
    }
}

/// The editor's controls for `boost` of `site`.
fn boost_editor(
    site: &str,
    boost: &Boost,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    stack.setSpacing(space::MEDIUM);
    stack.setEdgeInsets(NSEdgeInsets {
        top: space::LARGE,
        left: space::LARGE,
        bottom: space::LARGE,
        right: space::LARGE,
    });
    let title = NSTextField::labelWithString(
        &NSString::from_str(&text(Text::BoostTitle).replace("{site}", site)),
        mtm,
    );
    title.setFont(Some(&NSFont::boldSystemFontOfSize(13.0)));
    stack.addArrangedSubview(&title);

    let font = NSPopUpButton::new(mtm);
    for (choice, label) in BoostFont::ALL.iter().zip([
        Text::BoostFontPage,
        Text::BoostFontSystem,
        Text::BoostFontSerif,
        Text::BoostFontMonospaced,
    ]) {
        font.addItemWithTitle(&NSString::from_str(text(label)));
        if *choice == boost.font {
            font.selectItemAtIndex(font.numberOfItems() - 1);
        }
    }
    unsafe {
        font.setTarget(Some(target));
        font.setAction(Some(sel!(boostFontChanged:)));
    }
    stack.addArrangedSubview(&labelled(Text::BoostFont, &font, mtm));

    for (tag, label, value) in [
        (BRIGHTNESS_TAG, Text::BoostBrightness, boost.brightness),
        (CONTRAST_TAG, Text::BoostContrast, boost.contrast),
        (SATURATION_TAG, Text::BoostSaturation, boost.saturation),
    ] {
        let slider = unsafe {
            NSSlider::sliderWithValue_minValue_maxValue_target_action(
                f64::from(value),
                f64::from(-ADJUSTMENT_RANGE),
                f64::from(ADJUSTMENT_RANGE),
                Some(target),
                Some(sel!(boostSliderChanged:)),
                mtm,
            )
        };
        slider.setTag(tag);
        slider.setContinuous(true);
        slider.setNumberOfTickMarks(3);
        slider
            .widthAnchor()
            .constraintEqualToConstant(170.0)
            .setActive(true);
        stack.addArrangedSubview(&labelled(label, &slider, mtm));
    }

    let invert = unsafe {
        NSButton::checkboxWithTitle_target_action(
            &NSString::from_str(text(Text::BoostInvert)),
            Some(target),
            Some(sel!(boostInvertToggled:)),
            mtm,
        )
    };
    invert.setState(if boost.invert {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
    stack.addArrangedSubview(&invert);

    let css_label = NSTextField::labelWithString(&NSString::from_str(text(Text::BoostCss)), mtm);
    stack.addArrangedSubview(&css_label);
    let css = NSTextField::textFieldWithString(&NSString::from_str(&boost.css), mtm);
    css.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
        11.0,
        unsafe { objc2_app_kit::NSFontWeightRegular },
    )));
    css.setUsesSingleLineMode(false);
    if let Some(cell) = css.cell() {
        cell.setWraps(true);
        cell.setScrollable(false);
    }
    css.setPlaceholderString(Some(&NSString::from_str("p { line-height: 1.6 }")));
    unsafe {
        css.setTarget(Some(target));
        css.setAction(Some(sel!(boostCssChanged:)));
    }
    css.widthAnchor()
        .constraintEqualToConstant(EDITOR_WIDTH - 32.0)
        .setActive(true);
    css.heightAnchor()
        .constraintEqualToConstant(64.0)
        .setActive(true);
    stack.addArrangedSubview(&css);
    let note =
        NSTextField::wrappingLabelWithString(&NSString::from_str(text(Text::BoostNote)), mtm);
    note.setFont(Some(&controls::font(type_size::CAPTION, Weight::Regular)));
    note.setTextColor(Some(&objc2_app_kit::NSColor::secondaryLabelColor()));
    note.setPreferredMaxLayoutWidth(EDITOR_WIDTH - 32.0);
    stack.addArrangedSubview(&note);

    let reset = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(text(Text::BoostReset)),
            Some(target),
            Some(sel!(resetBoost:)),
            mtm,
        )
    };
    let export = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(text(Text::ShareExportBoost)),
            Some(target),
            Some(sel!(exportBoost:)),
            mtm,
        )
    };
    let buttons = NSStackView::new(mtm);
    buttons.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    buttons.addArrangedSubview(&reset);
    buttons.addArrangedSubview(&export);
    stack.addArrangedSubview(&buttons);
    stack
        .widthAnchor()
        .constraintEqualToConstant(EDITOR_WIDTH)
        .setActive(true);
    Retained::into_super(stack)
}

/// A row: label on the left, control on the right.
fn labelled(label: Text, control: &NSView, mtm: MainThreadMarker) -> Retained<NSView> {
    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(space::SMALL);
    let name = NSTextField::labelWithString(&NSString::from_str(text(label)), mtm);
    name.widthAnchor()
        .constraintEqualToConstant(82.0)
        .setActive(true);
    row.addArrangedSubview(&name);
    row.addArrangedSubview(control);
    Retained::into_super(row)
}

/// Puts `view` and every control inside it back to "no Boost".
fn reset_view(view: &NSView) {
    if let Some(slider) = view.downcast_ref::<NSSlider>() {
        slider.setDoubleValue(0.0);
    } else if let Some(popup) = view.downcast_ref::<NSPopUpButton>() {
        popup.selectItemAtIndex(0);
    } else if let Some(field) = view.downcast_ref::<NSTextField>() {
        if field.isEditable() {
            field.setStringValue(&NSString::new());
        }
    } else if let Some(button) = view.downcast_ref::<NSButton>()
        && button.action() == Some(sel!(boostInvertToggled:))
    {
        button.setState(NSControlStateValueOff);
    }
    for child in view.subviews().iter() {
        reset_view(&child);
    }
}
