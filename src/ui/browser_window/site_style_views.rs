//! Per-site looks in the window (project decision 39; model in
//! `site_styles`): putting the style sheets into pages, and the Boost
//! editor.
//!
//! Every tab's configuration gets a document-start script, in wong's own
//! content world so pages cannot reach it, carrying every site's CSS as it
//! was when the tab opened; it styles pages before they first draw. WebKit
//! has no public way to replace one world's user scripts, so the current
//! CSS is also applied when a page commits and finishes loading, and as
//! soon as a Boost or Zap changes to the open pages of that site (every
//! open page after an import or a change in Settings). A tab older than
//! a change can show the old look for a moment while a page loads.
//!
//! Zap (View > Zap Elements…) runs `assets/zap.js` with
//! `callAsyncJavaScript`: the page highlights what is under the pointer and
//! answers with a selector for the clicked element, which is saved and
//! hidden; picking goes on until Esc. View > Show Hidden Elements brings the
//! site's zapped elements back.
//!
//! The Boost editor is a panel of the shared kind (`design::panel`,
//! decision 55): font, brightness, contrast, saturation, inverted colours
//! and the user's own CSS.
//! Changes apply as they are made and are saved for the site. Private
//! windows offer no editor, so they never store which sites were visited,
//! and no saved look is applied in them (decision 53f): the style element
//! is something a site can read, and a private window should not carry a
//! mark from the user's normal browsing.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSControlSize, NSControlStateValueOff, NSFocusRingType, NSFont,
    NSPopUpButton, NSSlider, NSTextField, NSTitlePosition, NSView,
};
use objc2_foundation::{MainThreadMarker, NSSize, NSString};
use objc2_web_kit::{
    WKContentWorld, WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};

use super::floating_panel::PanelKind;
use super::workspace_tabs::WaitingTabs;
use super::{BrowserWindowController, BrowsingMode, OPEN_WINDOWS, site_of};
use crate::localization::{Text, text};
use crate::model::site_styles::{ADJUSTMENT_RANGE, Boost, BoostFont, SiteStyles};
use crate::services::settings;
use crate::ui::design::colors::Surfaces;
use crate::ui::design::panel::{self, Panel, RowContent};
use crate::ui::design::{palette, space, transient, type_size};

/// wong's own content world for the style and Zap scripts.
const CONTENT_WORLD_NAME: &str = "wong-site-styles";
/// The element picker (see its header).
const ZAP_SCRIPT: &str = include_str!("assets/zap.js");
/// Height of the field for the user's own CSS: four lines.
const CSS_FIELD_HEIGHT: f64 = 64.0;

/// Slider tags: which adjustment a slider changes.
const BRIGHTNESS_TAG: isize = 0;
const CONTRAST_TAG: isize = 1;
const SATURATION_TAG: isize = 2;

/// The content world the site styles and Zap run in.
fn content_world(mtm: MainThreadMarker) -> Retained<WKContentWorld> {
    unsafe { WKContentWorld::worldWithName(&NSString::from_str(CONTENT_WORLD_NAME), mtm) }
}

/// The document-start script carrying every site's sheet as `styles`
/// holds them now.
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
fn applies_in(mode: BrowsingMode) -> bool {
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
    restyle_pages(None, mtm);
}

/// The Boost or Zaps of `site` changed: its open pages in every window
/// are restyled. Other sites' sheets did not change, so their pages are
/// left alone; a Boost slider reports many times a second, and each
/// report used to run a script in every tab of every window.
fn site_style_changed(site: &str, mtm: MainThreadMarker) {
    restyle_pages(Some(site), mtm);
}

/// Restyles the open pages of standard windows: all of them, or only
/// those of `only_site`.
fn restyle_pages(only_site: Option<&str>, mtm: MainThreadMarker) {
    let styles = settings::site_styles();
    let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
    for controller in windows {
        if !applies_in(controller.ivars().mode) {
            continue;
        }
        for web_view in controller.every_web_view() {
            let wanted = only_site.is_none_or(|site| site_of(&web_view).as_deref() == Some(site));
            if wanted {
                restyle(&web_view, &styles, mtm);
            }
        }
    }
}

/// Applies the current sheet of `web_view`'s site to its page.
fn restyle(web_view: &WKWebView, styles: &SiteStyles, mtm: MainThreadMarker) {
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

    /// View > Boost Site…: opens the editor for the shown page's site, or
    /// closes it when it is open. The close comes first: the selected tab
    /// may have moved on to a page without a site (a wong:// page, an empty
    /// tab) while the panel stayed open, and the command must still close it.
    pub(super) fn show_boost_editor(&self) {
        if self.open_panel_kind() == Some(PanelKind::Boost) {
            self.dismiss_panel();
            return;
        }
        if self.ivars().mode == BrowsingMode::Private {
            return;
        }
        let Some(site) = self
            .selected_web_view()
            .and_then(|web_view| site_of(&web_view))
        else {
            return;
        };
        let boost = settings::site_styles().get(&site).boost;
        let panel = Panel::new(self.mtm());
        let icon = self
            .selected_web_view()
            .and_then(|web_view| unsafe { web_view.URL() })
            .and_then(|url| url.host())
            .and_then(|host| self.site_icon(&host.to_string()));
        fill_boost_editor(
            &panel,
            &site,
            icon.as_deref(),
            &boost,
            &palette::ACCENT.color(),
            self,
            self.mtm(),
        );
        self.present_panel(PanelKind::Boost, panel);
        // After presenting: closing the panel that was open forgets the
        // site it edited.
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
        site_style_changed(&site, self.mtm());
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
        site_style_changed(&site, self.mtm());
    }

    /// The editor's font menu; `index` is the chosen item's position in
    /// `BoostFont::ALL`.
    pub(super) fn boost_font_changed(&self, index: isize) {
        let font = usize::try_from(index)
            .ok()
            .and_then(|index| BoostFont::ALL.get(index).copied())
            .unwrap_or_default();
        self.update_boost(|boost| boost.font = font);
    }

    /// A brightness, contrast or saturation slider moved; `tag` says
    /// which, and `value` is kept within the model's range.
    pub(super) fn boost_slider_changed(&self, tag: isize, value: i32) {
        let value = value.clamp(-ADJUSTMENT_RANGE, ADJUSTMENT_RANGE);
        self.update_boost(|boost| match tag {
            BRIGHTNESS_TAG => boost.brightness = value,
            CONTRAST_TAG => boost.contrast = value,
            SATURATION_TAG => boost.saturation = value,
            _ => {}
        });
    }

    /// The editor's inverted-colours switch.
    pub(super) fn boost_invert_toggled(&self, invert: bool) {
        self.update_boost(|boost| boost.invert = invert);
    }

    /// The editor's CSS field was committed.
    pub(super) fn boost_css_changed(&self, css: String) {
        self.update_boost(|boost| boost.css = css);
    }

    /// The editor's Reset: the site's Boost goes (its Zaps stay) and the
    /// editor's controls go back to their neutral values.
    pub(super) fn reset_boost(&self) {
        self.update_boost(|boost| *boost = Boost::default());
        if let Some(open) = self.ivars().open_panel.borrow().as_ref()
            && open.kind == PanelKind::Boost
        {
            reset_view(open.panel.view());
        }
    }
}

/// Asks the page in `web_view` for one element to hide; on an answer the
/// selector is saved for the page's site, the page restyled, and the next
/// pick starts. Esc (no answer) ends picking.
fn pick_zap(web_view: &WKWebView, mtm: MainThreadMarker) {
    let message: Retained<AnyObject> = Retained::into_super(Retained::into_super(
        NSString::from_str(text(Text::ZapHint)),
    ));
    // The outline and the hint are drawn with the colour tokens of the
    // window the page is in (a private window's for a private page).
    let surfaces = Surfaces::for_window(!unsafe {
        web_view.configuration().websiteDataStore().isPersistent()
    });
    let theme: Retained<AnyObject> = Retained::into_super(Retained::into_super(
        NSString::from_str(&super::page_theme::json_text(surfaces)),
    ));
    let arguments = objc2_foundation::NSDictionary::<NSString, AnyObject>::from_retained_objects(
        &[
            &*NSString::from_str("message"),
            &*NSString::from_str(super::page_theme::ARGUMENT),
        ],
        &[message, theme],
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
            site_style_changed(&site, mtm);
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

/// Puts the editor's blocks for `boost` of `site` into `panel`: the
/// header, the adjustments as one group, the field for the user's own
/// CSS, Reset and Export, and a note on where the Boost applies.
fn fill_boost_editor(
    panel: &Panel,
    site: &str,
    icon: Option<&objc2_app_kit::NSImage>,
    boost: &Boost,
    accent: &objc2_app_kit::NSColor,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    panel.add(&panel::header(
        icon,
        &text(Text::BoostTitle).replace("{site}", site),
        None,
        None,
        mtm,
    ));

    let font = NSPopUpButton::new(mtm);
    font.setControlSize(NSControlSize::Small);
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
    let mut adjustments = vec![control_row(Text::BoostFont, &font, mtm)];
    for (tag, label, value) in [
        (BRIGHTNESS_TAG, Text::BoostBrightness, boost.brightness),
        (CONTRAST_TAG, Text::BoostContrast, boost.contrast),
        (SATURATION_TAG, Text::BoostSaturation, boost.saturation),
    ] {
        let slider = panel::slider(
            f64::from(value),
            f64::from(-ADJUSTMENT_RANGE),
            f64::from(ADJUSTMENT_RANGE),
            accent,
            sel!(boostSliderChanged:),
            target,
            mtm,
        );
        slider.setTag(tag);
        adjustments.push(control_row(label, &slider, mtm));
    }
    let invert = panel::switch(
        boost.invert,
        accent,
        text(Text::BoostInvert),
        sel!(boostInvertToggled:),
        target,
        mtm,
    );
    adjustments.push(control_row(Text::BoostInvert, &invert, mtm));
    panel.add(&panel::group(&adjustments, mtm));

    panel.add(&panel::caption(text(Text::BoostCss), mtm));
    panel.add(&css_field(&boost.css, target, mtm));

    let actions = [
        (Text::BoostReset, sel!(resetBoost:)),
        (Text::ShareExportBoost, sel!(exportBoost:)),
    ]
    .map(|(title, action)| {
        panel::action_row(
            &RowContent {
                title: text(title),
                ..RowContent::default()
            },
            action,
            target,
            mtm,
        )
        .0
    });
    panel.add(&panel::group(&actions, mtm));
    panel.add(&panel::hint(text(Text::BoostNote), mtm));
}

/// A row of the adjustments group: a name and its control.
fn control_row(name: Text, control: &NSView, mtm: MainThreadMarker) -> Retained<NSView> {
    panel::row(
        &RowContent {
            title: text(name),
            trailing: Some(control),
            ..RowContent::default()
        },
        mtm,
    )
}

/// The field for the user's own CSS: several lines in the monospaced
/// font in a well in the card step, as round as the groups.
fn css_field(css: &str, target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSView> {
    let field = NSTextField::textFieldWithString(&NSString::from_str(css), mtm);
    field.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
        type_size::CAPTION,
        unsafe { objc2_app_kit::NSFontWeightRegular },
    )));
    field.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    field.setUsesSingleLineMode(false);
    if let Some(cell) = field.cell() {
        cell.setWraps(true);
        cell.setScrollable(false);
    }
    // The surface behind the field is its background and its outline.
    field.setBordered(false);
    field.setDrawsBackground(false);
    field.setFocusRingType(NSFocusRingType::None);
    field.setPlaceholderString(Some(&NSString::from_str("p { line-height: 1.6 }")));
    unsafe {
        field.setTarget(Some(target));
        field.setAction(Some(sel!(boostCssChanged:)));
    }
    field.setTranslatesAutoresizingMaskIntoConstraints(false);

    let surface = NSBox::new(mtm);
    surface.setBoxType(NSBoxType::Custom);
    surface.setTitlePosition(NSTitlePosition::NoTitle);
    surface.setContentViewMargins(NSSize::new(0.0, 0.0));
    surface.setCornerRadius(transient::CARD_RADIUS);
    surface.setBorderWidth(0.0);
    surface.setFillColor(&palette::CARD.color());
    surface.addSubview(&field);
    for constraint in [
        surface
            .heightAnchor()
            .constraintEqualToConstant(CSS_FIELD_HEIGHT),
        field
            .topAnchor()
            .constraintEqualToAnchor_constant(&surface.topAnchor(), space::SMALL),
        field
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&surface.bottomAnchor(), -space::SMALL),
        field
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&surface.leadingAnchor(), space::SMALL),
        field
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&surface.trailingAnchor(), -space::SMALL),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(surface)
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
