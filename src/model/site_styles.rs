//! Per-site looks (project decision 39): Boosts and Zaps, like Zen's.
//!
//! - A **Boost** changes how one site looks: its font, brightness,
//!   contrast and saturation, inverted colours, and the user's own
//!   CSS.
//! - A **Zap** hides page elements the user picked, by CSS selector.
//!
//! Both end up as one style sheet per site. This module holds the stored
//! model, turns it into CSS and builds the scripts that put the CSS into
//! pages (`browser_window::site_style_views` runs them). Pure and tested.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Slider range for brightness, contrast and saturation, in percent away
/// from the page's own look.
pub const ADJUSTMENT_RANGE: i32 = 50;
/// Most zapped elements kept per site.
pub const MAXIMUM_ZAPS: usize = 100;

/// The font a Boost puts on a site.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoostFont {
    /// The site's own fonts.
    #[default]
    Page,
    /// The system font (San Francisco).
    System,
    /// The system serif (New York).
    Serif,
    /// The system monospaced font (SF Mono).
    Monospaced,
}

impl BoostFont {
    /// Every font a Boost can put on a site.
    pub const ALL: [BoostFont; 4] = [
        BoostFont::Page,
        BoostFont::System,
        BoostFont::Serif,
        BoostFont::Monospaced,
    ];

    fn family(self) -> Option<&'static str> {
        match self {
            BoostFont::Page => None,
            BoostFont::System => Some("system-ui, -apple-system, sans-serif"),
            BoostFont::Serif => Some("ui-serif, \"New York\", Georgia, serif"),
            BoostFont::Monospaced => Some("ui-monospace, \"SF Mono\", Menlo, monospace"),
        }
    }
}

/// One site's Boost. All zero / default is "no Boost".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Boost {
    /// The font put on the page's text.
    pub font: BoostFont,
    /// -50…50: percent brighter (positive) or darker.
    pub brightness: i32,
    /// -50…50: percent more (positive) or less contrast.
    pub contrast: i32,
    /// -50…50: percent more (positive) or less colour.
    pub saturation: i32,
    /// Inverts the page's colours (a light page turns dark and a dark one
    /// light); pictures and video are turned back so they keep theirs.
    pub invert: bool,
    /// The user's own CSS, added last.
    pub css: String,
}

impl Boost {
    /// Whether it leaves the site's look as it is.
    pub fn is_empty(&self) -> bool {
        *self == Boost::default()
    }
}

/// Everything stored for one site.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SiteStyle {
    /// How the site looks.
    pub boost: Boost,
    /// CSS selectors of zapped elements.
    pub zaps: Vec<String>,
}

impl SiteStyle {
    /// Whether there is nothing to store or apply for the site.
    pub fn is_empty(&self) -> bool {
        self.boost.is_empty() && self.zaps.is_empty()
    }

    /// The style sheet for this site (empty when there is nothing to do).
    pub fn css(&self) -> String {
        let mut sheet = String::new();
        let boost = &self.boost;
        let mut filters = Vec::new();
        if boost.invert {
            filters.push("invert(1) hue-rotate(180deg)".to_string());
        }
        for (name, value) in [
            ("brightness", boost.brightness),
            ("contrast", boost.contrast),
            ("saturate", boost.saturation),
        ] {
            let value = value.clamp(-ADJUSTMENT_RANGE, ADJUSTMENT_RANGE);
            if value != 0 {
                filters.push(format!("{name}({}%)", 100 + value));
            }
        }
        if !filters.is_empty() {
            sheet.push_str(&format!(
                "html {{ filter: {} !important; }}\n",
                filters.join(" ")
            ));
        }
        if boost.invert {
            // Undo the inversion for media so photos keep their colours.
            sheet.push_str(
                "img, video, picture, canvas, iframe, [style*=\"background-image\"] \
                 { filter: invert(1) hue-rotate(180deg) !important; }\n",
            );
        }
        if let Some(family) = boost.font.family() {
            // Icon fonts are usually on <i> or [class*=icon]; they keep theirs.
            sheet.push_str(&format!(
                "body, body *:not(i):not([class*=\"icon\"]):not([class*=\"Icon\"]) \
                 {{ font-family: {family} !important; }}\n"
            ));
        }
        for selector in self
            .zaps
            .iter()
            .filter(|selector| is_safe_selector(selector))
        {
            sheet.push_str(&format!("{selector} {{ display: none !important; }}\n"));
        }
        if !boost.css.trim().is_empty() {
            sheet.push_str(boost.css.trim());
            sheet.push('\n');
        }
        sheet
    }
}

/// A zap selector must not be able to close its rule and start another.
pub fn is_safe_selector(selector: &str) -> bool {
    let selector = selector.trim();
    !selector.is_empty() && !selector.contains(['{', '}', ';', '<']) && selector.len() <= 500
}

/// Every site's style, keyed by site (`content_blocking::site_key`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteStyles {
    /// By site; [`SiteStyles::set`] keeps no empty style.
    pub sites: BTreeMap<String, SiteStyle>,
}

impl SiteStyles {
    /// The stored styles; nothing stored, or anything unreadable, is none.
    pub fn from_json(json: Option<&str>) -> SiteStyles {
        json.and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default()
    }

    /// The styles as stored in the settings.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The style of `site`; the page's own look when it has none.
    pub fn get(&self, site: &str) -> SiteStyle {
        self.sites.get(site).cloned().unwrap_or_default()
    }

    /// Stores `style` for `site`; an empty style removes the site.
    pub fn set(&mut self, site: &str, style: SiteStyle) {
        if style.is_empty() {
            self.sites.remove(site);
        } else {
            self.sites.insert(site.to_string(), style);
        }
    }

    /// Adds a zap for `site` (ignoring unsafe or repeated selectors).
    pub fn add_zap(&mut self, site: &str, selector: &str) {
        let selector = selector.trim();
        if !is_safe_selector(selector) {
            return;
        }
        let mut style = self.get(site);
        if !style.zaps.iter().any(|zap| zap == selector) && style.zaps.len() < MAXIMUM_ZAPS {
            style.zaps.push(selector.to_string());
        }
        self.set(site, style);
    }

    /// The script that styles pages: it carries every site's CSS, picks
    /// the one for the page's site and keeps a `<style>` element with it.
    /// It also defines `wongApplySiteStyle(css)` so open pages can be
    /// updated without a reload.
    pub fn script(&self) -> String {
        let sheets: BTreeMap<&String, String> = self
            .sites
            .iter()
            .map(|(site, style)| (site, style.css()))
            .filter(|(_, css)| !css.is_empty())
            .collect();
        let json = serde_json::to_string(&sheets).unwrap_or_else(|_| "{}".to_string());
        format!("(() => {{\n{APPLY_FUNCTION}const sheets = {json};\n{SCRIPT_BODY}")
    }
}

/// A call that sets the page's site sheet to `css` (empty removes it), for
/// pages already open or just navigated: it carries its own `apply`, so it
/// does not depend on the document-start script having run.
pub fn apply_call(css: &str) -> String {
    let literal = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".to_string());
    format!("(() => {{\n{APPLY_FUNCTION}apply({literal});\n}})();\n")
}

/// Keeps one `<style id="wong-site-style">` holding `css`.
const APPLY_FUNCTION: &str = r#"const apply = (css) => {
  let element = document.getElementById("wong-site-style");
  if (!css) {
    if (element) element.remove();
    return;
  }
  if (!element) {
    element = document.createElement("style");
    element.id = "wong-site-style";
  }
  element.textContent = css;
  // Last in the document so it wins over the page's own rules; re-added
  // if the page replaces <head>.
  (document.head || document.documentElement).appendChild(element);
};
"#;

/// The rest of the document-start script, after `sheets`.
const SCRIPT_BODY: &str = r#"const site = location.hostname.toLowerCase().replace(/\.$/, "").replace(/^www\./, "");
apply(sheets[site] || "");
if (sheets[site]) {
  document.addEventListener("DOMContentLoaded", () => apply(sheets[site]), { once: true });
}
})();
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_style_has_no_css() {
        assert_eq!(SiteStyle::default().css(), "");
        assert!(SiteStyle::default().is_empty());
    }

    #[test]
    fn boosts_become_filters_and_fonts() {
        let style = SiteStyle {
            boost: Boost {
                font: BoostFont::Serif,
                brightness: 20,
                contrast: -10,
                saturation: 999,
                invert: false,
                css: "  p { margin: 0 }  ".into(),
            },
            zaps: Vec::new(),
        };
        let css = style.css();
        assert!(css.contains("filter: brightness(120%) contrast(90%) saturate(150%) !important"));
        assert!(css.contains("ui-serif"));
        assert!(css.ends_with("p { margin: 0 }\n"));
    }

    #[test]
    fn inverting_turns_the_page_but_not_pictures() {
        let style = SiteStyle {
            boost: Boost {
                invert: true,
                ..Boost::default()
            },
            zaps: Vec::new(),
        };
        let css = style.css();
        assert!(css.starts_with("html { filter: invert(1) hue-rotate(180deg) !important; }"));
        assert!(css.contains("img, video"));
    }

    #[test]
    fn zaps_hide_elements_and_unsafe_selectors_are_refused() {
        let mut styles = SiteStyles::default();
        styles.add_zap("news.example", "#cookie-banner");
        styles.add_zap("news.example", "#cookie-banner");
        styles.add_zap("news.example", "div } body { display: none");
        let style = styles.get("news.example");
        assert_eq!(style.zaps, vec!["#cookie-banner".to_string()]);
        assert_eq!(
            style.css(),
            "#cookie-banner { display: none !important; }\n"
        );
    }

    #[test]
    fn empty_styles_are_removed_and_the_list_round_trips() {
        let mut styles = SiteStyles::default();
        let mut style = SiteStyle::default();
        style.boost.invert = true;
        styles.set("a.example", style);
        let json = styles.to_json();
        assert_eq!(SiteStyles::from_json(Some(&json)), styles);
        styles.set("a.example", SiteStyle::default());
        assert!(styles.sites.is_empty());
        assert_eq!(
            SiteStyles::from_json(Some("nonsense")),
            SiteStyles::default()
        );
    }

    #[test]
    fn the_script_carries_only_sites_with_css() {
        let mut styles = SiteStyles::default();
        styles.add_zap("b.example", ".ad");
        let script = styles.script();
        assert!(
            script
                .contains(r#"const sheets = {"b.example":".ad { display: none !important; }\n"};"#)
        );
        assert!(script.starts_with("(() => {\nconst apply"));
    }

    #[test]
    fn apply_calls_quote_the_css() {
        let call = apply_call("a::after { content: \"}\" }");
        assert!(call.contains(r#"apply("a::after { content: \"}\" }");"#));
    }
}
