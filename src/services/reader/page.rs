//! Builds the reader page from an extracted article. Pure Rust, tested.

use serde::Deserialize;

const READER_CSS: &str = include_str!("reader.css");

/// What Readability extracted (only the fields wong shows).
#[derive(Debug, Default, Deserialize)]
pub struct Article {
    /// The article's headline, shown escaped as the page title and `h1`.
    #[serde(default)]
    pub title: Option<String>,
    /// The author line, shown escaped under the site name.
    #[serde(default)]
    pub byline: Option<String>,
    /// The publication's name, shown escaped above the headline.
    #[serde(default, rename = "siteName")]
    pub site_name: Option<String>,
    /// Cleaned article HTML, placed as it is: the page's security policy,
    /// not escaping, keeps its markup harmless.
    #[serde(default)]
    pub content: Option<String>,
    /// The page's language tag; dropped unless it looks like one.
    #[serde(default)]
    pub lang: Option<String>,
    /// The text direction; anything but `rtl` reads as `ltr`.
    #[serde(default)]
    pub dir: Option<String>,
}

/// A complete HTML document for `article`.
///
/// The page allows nothing but its own style and the article's https
/// images, video and fonts (`default-src 'none'`): Readability keeps
/// markup such as `onclick` attributes and forms, and the reader page runs
/// with the site's origin, so no script may run and no form may send.
pub fn render(article: &Article) -> String {
    let title = article.title.as_deref().unwrap_or_default();
    let meta_line: Vec<&str> = [article.site_name.as_deref(), article.byline.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let language = article
        .lang
        .as_deref()
        .filter(|lang| is_language_tag(lang))
        .unwrap_or("");
    let direction = match article.dir.as_deref() {
        Some("rtl") => "rtl",
        _ => "ltr",
    };

    format!(
        r#"<!doctype html>
<html lang="{language}" dir="{direction}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src https: data:; media-src https:; font-src https: data:; base-uri 'self'; form-action 'none'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>{page_style}</style>
<style>{READER_CSS}</style>
</head>
<body class="wong-page reader">
<article>
<header>
{meta}
<h1>{title}</h1>
</header>
{content}
</article>
</body>
</html>"#,
        page_style = crate::services::internal_pages::page_style_sheet(),
        title = escape_html(title),
        meta = if meta_line.is_empty() {
            String::new()
        } else {
            format!(
                r#"<p class="meta">{}</p>"#,
                escape_html(&meta_line.join(" · "))
            )
        },
        content = article.content.as_deref().unwrap_or_default(),
    )
}

/// Escapes text for element content and attribute values.
fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// `tr`, `en-GB`: letters, digits and hyphens only, so the value is safe
/// inside the `lang` attribute.
fn is_language_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.len() <= 35 && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn article_parts_are_placed_and_escaped() {
        let article = Article {
            title: Some("Kediler & <köpekler>".into()),
            byline: Some("Ayşe".into()),
            site_name: Some("Haber".into()),
            content: Some("<p>Metin</p>".into()),
            lang: Some("tr".into()),
            dir: None,
        };
        let html = render(&article);
        assert!(html.contains("<h1>Kediler &amp; &lt;köpekler&gt;</h1>"));
        assert!(html.contains(r#"<p class="meta">Haber · Ayşe</p>"#));
        assert!(html.contains("<p>Metin</p>"));
        assert!(html.contains(r#"lang="tr""#));
    }

    /// The reader carries the shared page sheet for its defaults, then its
    /// own sheet, which draws only with `--reader-…` properties so that a
    /// reader setting overriding them always wins over the page design.
    #[test]
    fn the_reader_takes_its_defaults_from_the_shared_sheet() {
        let html = render(&Article::default());
        let shared = html
            .find(crate::services::internal_pages::page_style_sheet())
            .expect("the shared sheet is inline");
        let own = html.find(READER_CSS).expect("the reader sheet is inline");
        assert!(shared < own, "the reader's own sheet comes last");
        assert!(html.contains(r#"<body class="wong-page reader">"#));
        for (property, token) in [
            ("--reader-paper", "--page"),
            ("--reader-ink", "--text"),
            ("--reader-ink-soft", "--text-secondary"),
            ("--reader-rule", "--separator"),
            ("--reader-block", "--card"),
            ("--reader-link", "--accent"),
        ] {
            assert!(
                READER_CSS.contains(&format!("{property}: var({token});")),
                "{property}"
            );
        }
        // Below the defaults, rules use the reader's properties only.
        let rules = READER_CSS
            .split_once("--reader-measure")
            .map(|(_, rules)| rules)
            .expect("defaults come first");
        for token in ["var(--page)", "var(--text)", "var(--card)", "var(--accent)"] {
            assert!(!rules.contains(token), "a rule uses {token} directly");
        }
    }

    #[test]
    fn scripts_and_forms_are_forbidden() {
        let html = render(&Article::default());
        assert!(html.contains("default-src 'none'"));
        assert!(
            !html.contains("script-src"),
            "scripts fall under default-src"
        );
        assert!(html.contains("form-action 'none'"));
    }

    #[test]
    fn hostile_language_values_are_dropped() {
        let article = Article {
            lang: Some(r#"en" onload="x"#.into()),
            dir: Some("sideways".into()),
            ..Article::default()
        };
        let html = render(&article);
        assert!(html.contains(r#"<html lang="" dir="ltr">"#));
    }

    #[test]
    fn readability_json_parses() {
        let json = r#"{"title":"T","byline":null,"siteName":"S","content":"<p>x</p>","lang":"en","dir":null}"#;
        let article: Article = serde_json::from_str(json).unwrap();
        assert_eq!(article.site_name.as_deref(), Some("S"));
        assert_eq!(article.byline, None);
    }
}
