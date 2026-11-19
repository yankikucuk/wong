//! Converts Adblock Plus filter lists (EasyList, EasyPrivacy and the
//! other bundled lists, ADR 0050) into WebKit content blocker rules. Each
//! blocking category is converted on its own.
//!
//! WebKit's format is JSON: each rule has a `trigger` (a URL regular
//! expression plus conditions) and an `action` (`block`,
//! `css-display-none`, `ignore-previous-rules`). Its regular expressions are
//! a small subset (no alternation `|`, no `{n}` counts), and an exception
//! (`ignore-previous-rules`) only cancels rules that come *before* it in the
//! *same* list. The converter therefore emits blocks first and exceptions
//! last, in each output list.
//!
//! Pages and pop-ups. An Adblock Plus filter without a type option covers
//! what pages load (scripts, images, frames, …) but neither the page
//! itself nor a pop-up window; those need `$document` or `$popup`. A
//! WebKit trigger without `resource-type` covers every type. Written out
//! one to one, each of the roughly 87,000 plain `||host^` filters also
//! stopped main-frame navigation, so a link that only passes through a
//! listed host (a search ad, an affiliate link) ended on the error page
//! (ADR 0035, F25). The network list is therefore laid out in this
//! order, which uses that `ignore-previous-rules` reaches backwards only:
//!
//! 1. ordinary blocks (what pages load),
//! 2. ordinary exceptions,
//! 3. two rules that lift everything above for main-frame documents and
//!    for pop-ups ([`page_load_exemptions`]),
//! 4. blocks that name `$document` or `$popup`,
//! 5. exceptions that name `$popup`,
//! 6. sites where blocking is off altogether (`@@||site^$document`),
//!    from this category's own lists, never naming a public suffix
//!    ([`whole_site_exception_site`]).
//!
//! A WebKit list holds at most [`WEBKIT_RULE_LIMIT`] rules. The output is
//! kept as runs of acting rules and of exceptions ([`LayeredRules`]), so
//! a category that is too long for one list is split into several, each
//! with every exception, or refused as a whole; it is never cut (ADR
//! 0050, "The rule limit").
//!
//! Only syntax that maps exactly is converted. Anything else (regex filters,
//! scriptlets, `$redirect`, `$csp`, procedural cosmetics such as
//! `:-abp-has`) is skipped: a skipped rule lets an ad through, while a
//! wrongly converted one can break a site.
//!
//! Memory. The two default categories become about 115,000 rules. Kept as a tree
//! of JSON values they took about 250 MB (1.2 million small allocations)
//! for as long as WebKit compiled, and left the allocator's pages dirty
//! afterwards. Each rule is therefore written into its list's text the
//! moment it is made ([`RuleList`]): the text of all rules is a few
//! megabytes in a handful of buffers, and nothing else outlives the
//! conversion (ADR 0034, "Memory while the blocking rules compile").
//!
//! Pure Rust, no AppKit: unit tested below and over the bundled lists.

use std::collections::BTreeMap;

use serde_json::{Value, json};

/// Bump when the conversion output changes, so compiled lists cached by
/// WebKit from an older converter are rebuilt.
///
/// 2: plain filters no longer block pages and pop-ups; `$document` and
/// `$popup` blocks are converted (ADR 0035, F25).
/// 3: one set of lists per category, long lists split instead of cut,
/// malformed selectors and suffix-wide or `domain=` whole-site
/// exceptions skipped (ADR 0050).
pub const CONVERTER_VERSION: u32 = 3;

/// WebKit refuses lists with more rules than this.
pub const WEBKIT_RULE_LIMIT: usize = 150_000;

/// Generic element hiding selectors are combined into one rule per this
/// many selectors, which keeps the rule count and compile time down.
const SELECTORS_PER_RULE: usize = 100;

/// Matches the `^` separator of Adblock Plus: any character that cannot be
/// part of a host name or path word.
const SEPARATOR_CLASS: &str = "[^a-zA-Z0-9_.%-]";

/// Start of a URL up to and including an optional subdomain prefix, for
/// `||example.com` (domain anchor).
const DOMAIN_ANCHOR_PREFIX: &str = "^[^:]+://+([^/:]*\\.)?";

/// The WebKit resource types a filter without a type option stands for;
/// negated types such as `$~script` are the rest of this set. `popup` is
/// not part of it (Adblock Plus needs `$popup` for that). `document` is,
/// for frames inside a page; the page's own document is taken out by
/// [`page_load_exemptions`].
const PLAIN_FILTER_RESOURCE_TYPES: [&str; 11] = [
    "document",
    "image",
    "style-sheet",
    "script",
    "font",
    "raw",
    "svg-document",
    "media",
    "ping",
    "fetch",
    "websocket",
];

/// The separators of the extended element hiding syntaxes (snippets,
/// procedural and CSS-injecting filters, AdGuard's procedural CSS
/// injection `#$?#` and HTML filtering `$$`, and their exceptions). WebKit
/// has nothing like them, so every such line is skipped. Read as network
/// filters, AdGuard Turkish's `#$?#` lines became block rules for
/// addresses containing the filter's text (found by a test, ADR 0050).
const EXTENDED_COSMETIC_MARKERS: [&str; 9] = [
    "#?#", "#$#", "#%#", "#@$#", "#@?#", "#$?#", "#@$?#", "$$", "$@$",
];

/// Selector features WebKit does not understand (or that only exist in
/// extended ad blocker syntax). One invalid selector would invalidate a
/// whole combined rule, so such selectors are skipped.
const UNSUPPORTED_SELECTOR_MARKERS: [&str; 12] = [
    ":-abp-",
    ":has-text(",
    ":contains(",
    ":xpath(",
    ":upward(",
    ":remove(",
    ":style(",
    ":matches-css",
    ":min-text-length(",
    ":watch-attr(",
    ":matches-path(",
    ":others(",
];

/// Roughly how many bytes of rule text one byte of filter list becomes.
/// EasyPrivacy (1.5 MB) becomes 7 MB of network rules; the buffer for
/// those is sized once from this, so it does not grow (and copy itself)
/// while the lists are read. A test keeps the estimate above what every
/// bundled category needs.
const RULE_TEXT_BYTES_PER_LIST_BYTE: usize = 5;

/// One WebKit rule list as JSON text. A rule is serialised when it is
/// added and its value dropped at once, so a list of a hundred thousand
/// rules is one buffer rather than a tree of values.
///
/// Nothing is ever left out here: how many rules may go into one WebKit
/// list is decided once the whole category is converted
/// ([`LayeredRules::into_webkit_lists`]), so a long list is split or
/// refused as a whole and never cut at its end, where its exceptions are
/// (ADR 0050).
#[derive(Debug)]
pub struct RuleList {
    /// The opening bracket and the rules, separated by commas. The
    /// closing bracket is added when the text is handed out.
    text: Vec<u8>,
    /// Where each rule starts in `text`, so a run of rules can be copied
    /// into another list without reading them back as values.
    starts: Vec<usize>,
}

impl Default for RuleList {
    fn default() -> RuleList {
        RuleList::with_capacity(0)
    }
}

impl RuleList {
    /// An empty list with room for `bytes` of rule text.
    fn with_capacity(bytes: usize) -> RuleList {
        // Room for the two brackets as well, so handing the text out
        // never makes the buffer grow.
        let mut text = Vec::with_capacity(bytes + 2);
        text.push(b'[');
        RuleList {
            text,
            starts: Vec::new(),
        }
    }

    /// A list of `rules`, in order.
    fn from_values(rules: impl IntoIterator<Item = Value>) -> RuleList {
        let mut list = RuleList::default();
        for rule in rules {
            list.push(&rule);
        }
        list
    }

    /// Adds `rule` at the end.
    fn push(&mut self, rule: &Value) {
        if !self.starts.is_empty() {
            self.text.push(b',');
        }
        self.starts.push(self.text.len());
        // Writing into a vector cannot fail, and a value built by `json!`
        // always serialises.
        serde_json::to_writer(&mut self.text, rule).expect("a JSON value serialises");
    }

    /// Moves the rules of `other` to the end of this list.
    fn append(&mut self, other: RuleList) {
        self.copy_rules(&other, 0..other.len());
    }

    /// Copies the rules at `range` of `other` (positions, not bytes) to
    /// the end of this list.
    fn copy_rules(&mut self, other: &RuleList, range: std::ops::Range<usize>) {
        if range.is_empty() {
            return;
        }
        let first_byte = other.starts[range.start];
        // A rule ends where the comma before the next one is, or where
        // the text ends.
        let end_byte = other
            .starts
            .get(range.end)
            .map_or(other.text.len(), |next| next - 1);
        if !self.starts.is_empty() {
            self.text.push(b',');
        }
        let base = self.text.len();
        self.starts.extend(
            other.starts[range]
                .iter()
                .map(|start| start - first_byte + base),
        );
        self.text
            .extend_from_slice(&other.text[first_byte..end_byte]);
    }

    /// How many rules the list holds.
    pub fn len(&self) -> usize {
        self.starts.len()
    }

    /// Whether the list holds no rule.
    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    /// How many bytes the list's JSON text has.
    #[cfg(test)]
    pub fn text_bytes(&self) -> usize {
        self.text.len() + 1
    }

    /// The list as the JSON array WebKit compiles. The buffer itself is
    /// handed out; the rules are not copied.
    pub fn into_json(self) -> String {
        let mut text = self.text;
        text.push(b']');
        // `serde_json` writes UTF-8 only.
        String::from_utf8(text).expect("serialised JSON is UTF-8")
    }

    /// The rules as values again, for code that reads single rules (the
    /// unit tests).
    #[cfg(test)]
    pub fn rules(&self) -> Vec<Value> {
        let mut array = self.text.clone();
        array.push(b']');
        serde_json::from_slice(&array).unwrap_or_default()
    }
}

/// The most WebKit lists one kind of one category may be split into
/// before wong refuses the category instead. Four lists hold up to
/// 600,000 rules, four times the largest list measured in the research
/// for decision 87; every bundled category needs one.
pub const MAXIMUM_PARTS: usize = 4;

/// One kind of rules (network or element hiding) of a category, in the
/// order WebKit applies them, kept as runs ("layers") of rules that act
/// (`block`, `css-display-none`) and runs of exceptions
/// (`ignore-previous-rules`).
///
/// The runs matter when the rules do not fit one WebKit list. An
/// exception only cancels rules before it *in its own list*, so a split
/// that put the exceptions in one part would leave the other parts
/// blocking what the exceptions allow. [`Self::into_webkit_lists`]
/// therefore shares out only the acting rules and gives every part every
/// exception, at the same place relative to the acting rules as in the
/// whole list. A load is blocked by the parts together exactly when the
/// whole list would block it: in both, it is blocked when some matching
/// acting rule has no matching exception after it, and each acting rule
/// has the same exceptions after it in its part as in the whole list.
#[derive(Debug, Default)]
pub struct LayeredRules {
    layers: Vec<Layer>,
}

/// A run of rules of one sort.
#[derive(Debug)]
struct Layer {
    /// The rules are exceptions (`ignore-previous-rules`).
    exceptions: bool,
    rules: RuleList,
}

/// A category's rules of one kind do not fit [`MAXIMUM_PARTS`] WebKit
/// lists, or its exceptions alone fill a list. The category is refused
/// rather than cut (ADR 0050).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyRules {
    /// Every rule of the kind.
    pub rules: usize,
    /// The exceptions among them, which every part would have to repeat.
    pub exceptions: usize,
}

impl std::fmt::Display for TooManyRules {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} rules ({} of them exceptions) do not fit {MAXIMUM_PARTS} lists of {WEBKIT_RULE_LIMIT}",
            self.rules, self.exceptions
        )
    }
}

impl LayeredRules {
    /// Adds `rules` after everything else, joining the last run when it
    /// is of the same sort. Empty runs are dropped.
    fn push(&mut self, exceptions: bool, rules: RuleList) {
        if rules.is_empty() {
            return;
        }
        match self.layers.last_mut() {
            Some(last) if last.exceptions == exceptions => last.rules.append(rules),
            _ => self.layers.push(Layer { exceptions, rules }),
        }
    }

    /// Whether there is no rule at all (tests).
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Every rule, exceptions included.
    pub fn len(&self) -> usize {
        self.layers.iter().map(|layer| layer.rules.len()).sum()
    }

    /// The exceptions (`ignore-previous-rules`).
    pub fn exception_count(&self) -> usize {
        self.layers
            .iter()
            .filter(|layer| layer.exceptions)
            .map(|layer| layer.rules.len())
            .sum()
    }

    /// The rules that block or hide.
    pub fn acting_count(&self) -> usize {
        self.len() - self.exception_count()
    }

    /// How many bytes of JSON text the rules have together.
    #[cfg(test)]
    pub fn text_bytes(&self) -> usize {
        self.layers
            .iter()
            .map(|layer| layer.rules.text_bytes())
            .sum()
    }

    /// The rules as JSON arrays for WebKit, each at most `limit` rules
    /// (WebKit's own limit is [`WEBKIT_RULE_LIMIT`]; tests pass smaller
    /// ones).
    ///
    /// - Nothing that blocks or hides: no list at all (exceptions alone
    ///   would cancel nothing).
    /// - Everything fits: one list, the rules in order.
    /// - Too many: the acting rules are shared out in order and every
    ///   part repeats every exception (see the type's documentation),
    ///   so no rule is ever dropped.
    /// - More than [`MAXIMUM_PARTS`] parts, or exceptions that leave no
    ///   room: [`TooManyRules`].
    pub fn into_webkit_lists(self, limit: usize) -> Result<Vec<String>, TooManyRules> {
        let acting = self.acting_count();
        let exceptions = self.exception_count();
        if acting == 0 {
            return Ok(Vec::new());
        }
        if acting + exceptions <= limit {
            return Ok(vec![self.into_one_list().into_json()]);
        }
        let too_many = TooManyRules {
            rules: acting + exceptions,
            exceptions,
        };
        let room = limit.checked_sub(exceptions).filter(|room| *room > 0);
        let Some(room) = room else {
            return Err(too_many);
        };
        let parts = acting.div_ceil(room);
        if parts > MAXIMUM_PARTS {
            return Err(too_many);
        }
        Ok((0..parts)
            .map(|part| {
                let share = part * room..((part + 1) * room).min(acting);
                self.part(share).into_json()
            })
            .collect())
    }

    /// All rules in one list, reusing the first run's buffer (the
    /// largest, sized for the whole list when it was made).
    fn into_one_list(self) -> RuleList {
        let mut layers = self.layers.into_iter();
        let mut list = layers.next().map(|layer| layer.rules).unwrap_or_default();
        for layer in layers {
            list.append(layer.rules);
        }
        list
    }

    /// One part of a split: the acting rules at positions `share` (counted
    /// over every acting run in order) and every exception.
    fn part(&self, share: std::ops::Range<usize>) -> RuleList {
        let mut list = RuleList::default();
        let mut acting_before = 0;
        for layer in &self.layers {
            if layer.exceptions {
                list.copy_rules(&layer.rules, 0..layer.rules.len());
                continue;
            }
            let layer_range = acting_before..acting_before + layer.rules.len();
            acting_before = layer_range.end;
            let start = share.start.max(layer_range.start);
            let end = share.end.min(layer_range.end);
            if start < end {
                list.copy_rules(
                    &layer.rules,
                    start - layer_range.start..end - layer_range.start,
                );
            }
        }
        list
    }

    /// Every rule in order, as values (unit tests).
    #[cfg(test)]
    pub fn rules(&self) -> Vec<Value> {
        self.layers
            .iter()
            .flat_map(|layer| layer.rules.rules())
            .collect()
    }
}

/// The converted rules of one category, split by kind because a WebKit
/// list holds either sort well: network requests and element hiding.
#[derive(Debug, Default)]
pub struct ConvertedRules {
    pub network: LayeredRules,
    pub cosmetic: LayeredRules,
    /// Filter lines that were understood but could not be expressed.
    pub skipped: usize,
}

/// Collects rules while reading the lists, in an order-independent way.
#[derive(Default)]
struct Collector {
    /// Blocks and exceptions for what pages load. The blocks are nine
    /// tenths of all rules and come first in the network list, so their
    /// buffer is the one the finished list is built in.
    network_blocks: RuleList,
    network_exceptions: RuleList,
    /// Blocks and exceptions that name the page's document or pop-ups;
    /// they come after [`page_load_exemptions`] in the list.
    page_blocks: RuleList,
    page_exceptions: RuleList,
    /// Sites where all blocking is off (`@@||site^$document`). Applied at
    /// the end of both lists.
    document_exceptions: Vec<String>,
    /// Sites where element hiding is off (`$elemhide`, `$generichide`).
    element_hiding_exceptions: Vec<String>,
    generic_selectors: Vec<String>,
    /// Selector -> sites where that generic selector must not apply
    /// (`site#@#selector`).
    generic_selector_exceptions: BTreeMap<String, Vec<String>>,
    /// Domain condition -> selectors hidden only there.
    site_selectors: BTreeMap<DomainCondition, Vec<String>>,
    skipped: usize,
}

/// `if-domain` or `unless-domain` values (already in WebKit form,
/// `*example.com`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DomainCondition {
    Only(Vec<String>),
    Except(Vec<String>),
}

/// Converts the given filter lists (their full text) into WebKit rules.
pub fn convert(lists: &[&str]) -> ConvertedRules {
    let list_bytes: usize = lists.iter().map(|list| list.len()).sum();
    let mut collector = Collector {
        network_blocks: RuleList::with_capacity(list_bytes * RULE_TEXT_BYTES_PER_LIST_BYTE),
        ..Collector::default()
    };
    for list in lists {
        for line in list.lines() {
            collector.add_line(line.trim());
        }
    }
    collector.finish()
}

/// The sites `list` turns blocking or element hiding off for as a whole
/// (`@@||site^$document`, `$elemhide`, `$generichide`) and that the
/// converter accepts ([`whole_site_exception_site`]), lowercase, sorted,
/// each once. The updater counts them to refuse a copy that suddenly
/// adds many (ADR 0050, security review H1).
pub fn whole_site_exceptions(list: &str) -> Vec<String> {
    let mut sites: Vec<String> = list
        .lines()
        .map(str::trim)
        .filter_map(|line| {
            let rule = line
                .strip_prefix("@@")
                .filter(|rule| rule.starts_with("||"))?;
            let (pattern, options) = split_options(rule);
            let options = parse_options(options)?;
            if !(options.document || options.element_hiding) {
                return None;
            }
            whole_site_exception_site(pattern, &options)
        })
        .collect();
    sites.sort();
    sites.dedup();
    sites
}

/// The site a whole-site exception (`@@||site^$document` or
/// `$elemhide`) names, if the converter takes it. Such an exception turns
/// a category off on the site and every site under it, so one naming a
/// public suffix would turn it off for a whole country. Refused:
///
/// - patterns that are not a plain `||site^`;
/// - exceptions limited with `domain=`, which WebKit cannot express for
///   a whole-site exception (they used to be taken without the limit);
/// - sites that are or look like a public suffix
///   ([`could_be_public_suffix`]).
fn whole_site_exception_site(pattern: &str, options: &Options) -> Option<String> {
    if options.domains.is_some() {
        return None;
    }
    let site = plain_site_pattern(pattern)?;
    (!could_be_public_suffix(&site)).then_some(site)
}

/// Whether `site` is, or looks like, a public suffix: a single label
/// (`com`, `tr`), or two labels where the first has two or three
/// letters and the last is a two-letter country code (`com.tr`, `co.uk`,
/// `ne.jp`). wong carries no public suffix list (decision 80/4A rules one
/// out for the password manager, and one list for both areas would tie
/// them together); this shape covers the second-level suffixes that
/// matter, and errs towards keeping blocking on (`bbc.co`, a real site,
/// loses its whole-site exception).
fn could_be_public_suffix(site: &str) -> bool {
    let labels: Vec<&str> = site.split('.').collect();
    match labels.as_slice() {
        [_] => true,
        [first, last] => (2..=3).contains(&first.len()) && last.len() == 2,
        _ => false,
    }
}

impl Collector {
    fn add_line(&mut self, line: &str) {
        if line.is_empty() || line.starts_with('!') || line.starts_with('[') {
            return;
        }
        let added = if is_cosmetic(line) {
            self.add_cosmetic(line)
        } else {
            self.add_network(line)
        };
        if !added {
            self.skipped += 1;
        }
    }

    // MARK: Element hiding

    fn add_cosmetic(&mut self, line: &str) -> bool {
        if EXTENDED_COSMETIC_MARKERS
            .iter()
            .any(|marker| line.contains(marker))
        {
            return false;
        }
        if let Some((domains, selector)) = line.split_once("#@#") {
            return self.add_cosmetic_exception(domains, selector);
        }
        let Some((domains, selector)) = line.split_once("##") else {
            return false;
        };
        if !is_supported_selector(selector) {
            return false;
        }
        if domains.is_empty() {
            self.generic_selectors.push(selector.to_string());
            return true;
        }
        let Some(condition) = parse_domain_list(domains, ',') else {
            return false;
        };
        self.site_selectors
            .entry(condition)
            .or_default()
            .push(selector.to_string());
        true
    }

    fn add_cosmetic_exception(&mut self, domains: &str, selector: &str) -> bool {
        // Only "site#@#selector" with plain sites maps to WebKit.
        let Some(DomainCondition::Only(sites)) = parse_domain_list(domains, ',') else {
            return false;
        };
        self.generic_selector_exceptions
            .entry(selector.to_string())
            .or_default()
            .extend(sites);
        true
    }

    // MARK: Network requests

    fn add_network(&mut self, line: &str) -> bool {
        let (is_exception, rule) = match line.strip_prefix("@@") {
            Some(rest) => (true, rest),
            None => (false, line),
        };
        let (pattern, options) = split_options(rule);
        let Some(options) = parse_options(options) else {
            return false;
        };

        if is_exception && (options.document || options.element_hiding) {
            // Page-level exceptions only map for "||site^" patterns, and
            // only for sites that are not a public suffix.
            let Some(site) = whole_site_exception_site(pattern, &options) else {
                return false;
            };
            if options.document {
                self.document_exceptions.push(site.clone());
            }
            self.element_hiding_exceptions.push(site);
            return true;
        }
        if options.element_hiding {
            return false;
        }

        let Some(url_filter) = pattern_to_url_filter(pattern) else {
            return false;
        };
        let action = if is_exception {
            "ignore-previous-rules"
        } else {
            "block"
        };
        let rule = |trigger: Value| json!({ "trigger": trigger, "action": { "type": action } });
        let (ordinary, page) = if is_exception {
            (&mut self.network_exceptions, &mut self.page_exceptions)
        } else {
            (&mut self.network_blocks, &mut self.page_blocks)
        };
        for trigger in options.ordinary_triggers(&url_filter) {
            ordinary.push(&rule(trigger));
        }
        for trigger in options.page_triggers(&url_filter) {
            page.push(&rule(trigger));
        }
        true
    }

    // MARK: Output

    fn finish(self) -> ConvertedRules {
        // The order is explained in the module documentation.
        let mut network = LayeredRules::default();
        let has_ordinary_blocks = !self.network_blocks.is_empty();
        network.push(false, self.network_blocks);
        network.push(true, self.network_exceptions);
        if has_ordinary_blocks {
            network.push(true, RuleList::from_values(page_load_exemptions()));
        }
        network.push(false, self.page_blocks);
        network.push(true, self.page_exceptions);
        network.push(
            true,
            RuleList::from_values(page_exceptions(&self.document_exceptions)),
        );

        // The selectors are the bulk of the element hiding list's text.
        let selector_bytes = |selectors: &[String]| -> usize {
            selectors.iter().map(|selector| selector.len() + 2).sum()
        };
        let mut hiding = RuleList::with_capacity(
            selector_bytes(&self.generic_selectors)
                + self
                    .site_selectors
                    .values()
                    .map(|selectors| selector_bytes(selectors))
                    .sum::<usize>(),
        );
        let mut batched = Vec::new();
        for selector in self.generic_selectors {
            match self.generic_selector_exceptions.get(&selector) {
                Some(sites) => hiding.push(&hide_rule(
                    &[selector],
                    Some(&DomainCondition::Except(sites.clone())),
                )),
                None => batched.push(selector),
            }
        }
        for chunk in batched.chunks(SELECTORS_PER_RULE) {
            hiding.push(&hide_rule(chunk, None));
        }
        drop(batched);
        for (condition, selectors) in &self.site_selectors {
            for chunk in selectors.chunks(SELECTORS_PER_RULE) {
                hiding.push(&hide_rule(chunk, Some(condition)));
            }
        }
        let mut cosmetic = LayeredRules::default();
        cosmetic.push(false, hiding);
        cosmetic.push(
            true,
            RuleList::from_values(page_exceptions(&self.element_hiding_exceptions)),
        );

        ConvertedRules {
            network,
            cosmetic,
            skipped: self.skipped,
        }
    }
}

/// Whether `line` is an element hiding filter (of any syntax) rather
/// than a network filter. The extended exceptions `#@$#` and `#@?#`
/// contain none of the other markers, so they are listed too: read as
/// network filters they became block rules for addresses containing the
/// filter's text.
fn is_cosmetic(line: &str) -> bool {
    line.contains("##")
        || line.contains("#@#")
        || EXTENDED_COSMETIC_MARKERS
            .iter()
            .any(|marker| line.contains(marker))
}

fn is_supported_selector(selector: &str) -> bool {
    !selector.is_empty()
        && selector.is_ascii()
        && !selector.starts_with("+js")
        // `##^…`: HTML filtering, not a selector.
        && !selector.starts_with('^')
        && !UNSUPPORTED_SELECTOR_MARKERS
            .iter()
            .any(|marker| selector.contains(marker))
        && is_well_formed_selector(selector)
}

/// Whether `selector` is at least shaped like CSS: brackets, parentheses
/// and quotes closed, no braces or semicolons outside quotes, and no
/// combinator or comma left hanging at its end.
///
/// WebKit compiles a hiding rule whose selector list it cannot parse,
/// and then hides nothing with that rule: one broken selector cost every
/// other selector batched with it (measured 2026-11-19 with a test copy
/// of EasyList Cookie, ADR 0050). This is no CSS parser; it keeps out
/// the broken shapes a list can bring, and a braces check also keeps a
/// selector from closing wong's own `display: none` rule.
fn is_well_formed_selector(selector: &str) -> bool {
    let mut open: Vec<char> = Vec::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for character in selector.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if let Some(closing) = quote {
            if character == closing {
                quote = None;
            }
            continue;
        }
        match character {
            '"' | '\'' => quote = Some(character),
            '[' | '(' => open.push(character),
            ']' if open.pop() != Some('[') => return false,
            ')' if open.pop() != Some('(') => return false,
            '{' | '}' | ';' => return false,
            _ => {}
        }
    }
    let dangling = selector.trim_end().ends_with([',', '>', '+', '~']);
    open.is_empty() && quote.is_none() && !escaped && !dangling
}

fn hide_rule(selectors: &[String], condition: Option<&DomainCondition>) -> Value {
    let mut trigger = json!({ "url-filter": ".*" });
    if let Some(condition) = condition {
        write_domain_condition(&mut trigger, condition);
    }
    json!({
        "trigger": trigger,
        "action": { "type": "css-display-none", "selector": selectors.join(", ") },
    })
}

/// The two rules that keep ordinary filters away from the page itself
/// and from pop-up windows: everything before them in the list is lifted
/// for the main frame's document and for pop-ups. Blocks that name
/// `$document` or `$popup` come after them and still apply.
fn page_load_exemptions() -> [Value; 2] {
    let lift = |trigger: Value| json!({ "trigger": trigger, "action": { "type": "ignore-previous-rules" } });
    [
        lift(json!({
            "url-filter": ".*",
            "resource-type": ["document"],
            "load-context": ["top-frame"],
        })),
        lift(json!({ "url-filter": ".*", "resource-type": ["popup"] })),
    ]
}

/// "Everything off on these sites" rules; must come last in a list. Sites
/// are batched because WebKit allows long `if-domain` arrays.
fn page_exceptions(sites: &[String]) -> Vec<Value> {
    let mut unique: Vec<String> = sites.iter().map(|site| format!("*{site}")).collect();
    unique.sort();
    unique.dedup();
    unique
        .chunks(500)
        .map(|chunk| {
            json!({
                "trigger": { "url-filter": ".*", "if-domain": chunk },
                "action": { "type": "ignore-previous-rules" },
            })
        })
        .collect()
}

fn write_domain_condition(trigger: &mut Value, condition: &DomainCondition) {
    match condition {
        DomainCondition::Only(domains) => trigger["if-domain"] = json!(domains),
        DomainCondition::Except(domains) => trigger["unless-domain"] = json!(domains),
    }
}

/// Parses `a.com,~b.com` (cosmetic, separator `,`) or `a.com|~b.com`
/// (`$domain=`, separator `|`). WebKit cannot mix included and excluded
/// sites in one rule, so mixed lists return `None`.
fn parse_domain_list(list: &str, separator: char) -> Option<DomainCondition> {
    let mut included = Vec::new();
    let mut excluded = Vec::new();
    for entry in list
        .split(separator)
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
    {
        let (target, domain) = match entry.strip_prefix('~') {
            Some(domain) => (&mut excluded, domain),
            None => (&mut included, entry),
        };
        if !is_plain_domain(domain) {
            return None;
        }
        target.push(format!("*{}", domain.to_ascii_lowercase()));
    }
    match (included.is_empty(), excluded.is_empty()) {
        (false, true) => Some(DomainCondition::Only(included)),
        (true, false) => Some(DomainCondition::Except(excluded)),
        _ => None,
    }
}

/// ASCII host names only (WebKit wants punycode; wildcard entries such as
/// `example.*` have no WebKit equivalent).
fn is_plain_domain(domain: &str) -> bool {
    !domain.is_empty()
        && domain.contains('.')
        && domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// `||example.com^` -> `example.com`.
fn plain_site_pattern(pattern: &str) -> Option<String> {
    let site = pattern.strip_prefix("||")?.trim_end_matches('^');
    is_plain_domain(site).then(|| site.to_ascii_lowercase())
}

/// Splits `pattern$options`. A `$` starts options only when an option name
/// follows (`$script`, `$domain=...`, `$~image`); a `$` inside a URL pattern
/// is followed by something else.
fn split_options(rule: &str) -> (&str, &str) {
    let Some(index) = rule.rfind('$') else {
        return (rule, "");
    };
    let after = &rule[index + 1..];
    let name: String = after
        .trim_start_matches('~')
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let next = after.trim_start_matches('~')[name.len()..].chars().next();
    let starts_with_option = !name.is_empty() && matches!(next, None | Some(',') | Some('='));
    if starts_with_option {
        (&rule[..index], after)
    } else {
        (rule, "")
    }
}

/// The parts of `$options` WebKit can express.
#[derive(Default)]
struct Options {
    /// `third-party` or `first-party`.
    load_type: Option<&'static str>,
    /// The named types of what a page loads (never `document` or
    /// `popup`, which have their own fields). Empty with all three other
    /// type fields unset: a plain filter, for everything a page loads.
    resource_types: Vec<&'static str>,
    /// `$subdocument`: frames inside a page.
    subdocument: bool,
    /// `$popup`: pop-up windows.
    popup: bool,
    domains: Option<DomainCondition>,
    case_sensitive: bool,
    /// `$document`: the page itself (as a block), or everything off on a
    /// site (as an exception).
    document: bool,
    /// `$elemhide` / `$generichide`: exception for element hiding.
    element_hiding: bool,
}

impl Options {
    /// The triggers for what pages load: one for the named types (or
    /// one without types for a plain filter) and one for frames. Empty
    /// when the filter names only the document or pop-ups.
    fn ordinary_triggers(&self, url_filter: &str) -> Vec<Value> {
        let names_a_type =
            !self.resource_types.is_empty() || self.subdocument || self.popup || self.document;
        let mut triggers = Vec::new();
        if !names_a_type {
            triggers.push(self.trigger(url_filter, &[], None));
        }
        if !self.resource_types.is_empty() {
            triggers.push(self.trigger(url_filter, &self.resource_types, None));
        }
        if self.subdocument {
            triggers.push(self.trigger(url_filter, &["document"], Some("child-frame")));
        }
        triggers
    }

    /// The triggers for the page's own document (`$document`) and for
    /// pop-ups (`$popup`).
    fn page_triggers(&self, url_filter: &str) -> Vec<Value> {
        let mut triggers = Vec::new();
        if self.document {
            triggers.push(self.trigger(url_filter, &["document"], Some("top-frame")));
        }
        if self.popup {
            triggers.push(self.trigger(url_filter, &["popup"], None));
        }
        triggers
    }

    /// One trigger with this filter's conditions, limited to
    /// `resource_types` (every type when empty) and to `load_context`.
    fn trigger(
        &self,
        url_filter: &str,
        resource_types: &[&str],
        load_context: Option<&str>,
    ) -> Value {
        let mut trigger = json!({ "url-filter": url_filter });
        if let Some(load_type) = self.load_type {
            trigger["load-type"] = json!([load_type]);
        }
        if !resource_types.is_empty() {
            trigger["resource-type"] = json!(resource_types);
        }
        if let Some(load_context) = load_context {
            trigger["load-context"] = json!([load_context]);
        }
        if let Some(domains) = &self.domains {
            write_domain_condition(&mut trigger, domains);
        }
        if self.case_sensitive {
            trigger["url-filter-is-case-sensitive"] = json!(true);
        }
        trigger
    }
}

/// Returns `None` when any option cannot be expressed, so the whole filter
/// is skipped rather than applied too broadly.
fn parse_options(options: &str) -> Option<Options> {
    let mut parsed = Options::default();
    let mut included_types = Vec::new();
    let mut excluded_types = Vec::new();

    for option in options.split(',').filter(|option| !option.is_empty()) {
        let (negated, name) = match option.strip_prefix('~') {
            Some(name) => (true, name),
            None => (false, option),
        };
        if let Some(list) = name.strip_prefix("domain=") {
            if negated {
                return None;
            }
            parsed.domains = Some(parse_domain_list(list, '|')?);
            continue;
        }
        match name {
            "third-party" | "3p" => {
                parsed.load_type = Some(if negated {
                    "first-party"
                } else {
                    "third-party"
                })
            }
            "first-party" | "1p" => {
                parsed.load_type = Some(if negated {
                    "third-party"
                } else {
                    "first-party"
                })
            }
            "match-case" => parsed.case_sensitive = true,
            // WebKit has no priority levels; exceptions are ordered last.
            "important" => {}
            "document" | "doc" if !negated => parsed.document = true,
            "elemhide" | "ehide" | "generichide" | "ghide" if !negated => {
                parsed.element_hiding = true
            }
            "subdocument" | "frame" => {
                if negated {
                    excluded_types.push("document");
                } else {
                    parsed.subdocument = true;
                }
            }
            // A plain filter never covers pop-ups, so `~popup` adds
            // nothing.
            "popup" => parsed.popup |= !negated,
            _ => {
                let resource_type = webkit_resource_type(name)?;
                if negated {
                    excluded_types.push(resource_type);
                } else {
                    included_types.push(resource_type);
                }
            }
        }
    }

    if !excluded_types.is_empty() {
        if !included_types.is_empty() || parsed.subdocument {
            return None;
        }
        included_types = PLAIN_FILTER_RESOURCE_TYPES
            .into_iter()
            .filter(|resource_type| !excluded_types.contains(resource_type))
            .collect();
    }
    included_types.sort_unstable();
    included_types.dedup();
    parsed.resource_types = included_types;
    Some(parsed)
}

fn webkit_resource_type(option: &str) -> Option<&'static str> {
    Some(match option {
        "script" => "script",
        "image" => "image",
        "stylesheet" | "css" => "style-sheet",
        "font" => "font",
        "media" => "media",
        "xmlhttprequest" | "xhr" => "fetch",
        "websocket" => "websocket",
        "ping" | "beacon" => "ping",
        "other" | "object" => "raw",
        _ => return None,
    })
}

/// Turns an Adblock Plus URL pattern into a WebKit `url-filter` expression.
///
/// - `||` anchors at the host, including any subdomain.
/// - `|` anchors at the start or end of the URL.
/// - `^` matches a separator character or the end of the URL.
/// - `*` matches anything.
pub fn pattern_to_url_filter(pattern: &str) -> Option<String> {
    if pattern.len() > 1 && pattern.starts_with('/') && pattern.ends_with('/') {
        return None; // A regular expression filter.
    }
    if !pattern.is_ascii() {
        return None;
    }

    let mut filter = String::new();
    let mut body = pattern;
    if let Some(rest) = body.strip_prefix("||") {
        filter.push_str(DOMAIN_ANCHOR_PREFIX);
        body = rest;
    } else if let Some(rest) = body.strip_prefix('|') {
        filter.push('^');
        body = rest;
    } else {
        body = body.trim_start_matches('*');
    }
    let anchored_end = body.ends_with('|');
    body = body.trim_end_matches('|');
    if !anchored_end {
        body = body.trim_end_matches('*');
    }

    // Filters with almost no literal text would match nearly every URL.
    let literal_length = body.chars().filter(|c| !matches!(c, '*' | '^')).count();
    if literal_length < 3 {
        return None;
    }

    let last_index = body.len() - 1;
    for (index, character) in body.char_indices() {
        match character {
            '*' => filter.push_str(".*"),
            '^' if index == last_index => {
                filter.push('(');
                filter.push_str(SEPARATOR_CLASS);
                filter.push_str(".*)?$");
            }
            '^' => filter.push_str(SEPARATOR_CLASS),
            '.' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '\\' | '$' | '|' => {
                filter.push('\\');
                filter.push(character);
            }
            _ => filter.push(character),
        }
    }
    // A final `^` already wrote its own end anchor. Checking the filter's
    // last character instead would take an escaped `\$` for that anchor.
    if anchored_end && !body.ends_with('^') {
        filter.push('$');
    }
    Some(filter)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::content_blocking::catalog::{self, Category};

    #[test]
    fn domain_anchor_matches_host_and_subdomains() {
        assert_eq!(
            pattern_to_url_filter("||ads.example.com^").unwrap(),
            "^[^:]+://+([^/:]*\\.)?ads\\.example\\.com([^a-zA-Z0-9_.%-].*)?$"
        );
    }

    #[test]
    fn wildcards_separators_and_anchors() {
        assert_eq!(
            pattern_to_url_filter("/banner/*/img^x").unwrap(),
            "/banner/.*/img[^a-zA-Z0-9_.%-]x"
        );
        assert_eq!(
            pattern_to_url_filter("|https://track.").unwrap(),
            "^https://track\\."
        );
        assert_eq!(pattern_to_url_filter("swf|").unwrap(), "swf$");
        assert_eq!(pattern_to_url_filter("*/ads.js*").unwrap(), "/ads\\.js");
        assert_eq!(
            pattern_to_url_filter("||ads.com^|").unwrap(),
            "^[^:]+://+([^/:]*\\.)?ads\\.com([^a-zA-Z0-9_.%-].*)?$"
        );
        // An escaped dollar sign before the end anchor is literal text.
        assert_eq!(pattern_to_url_filter("/pay$|").unwrap(), "/pay\\$$");
    }

    #[test]
    fn unexpressible_patterns_are_rejected() {
        assert_eq!(pattern_to_url_filter("/ad[sv]\\.js/"), None);
        assert_eq!(pattern_to_url_filter("||ü.com^"), None);
        assert_eq!(pattern_to_url_filter("*a*"), None);
    }

    #[test]
    fn options_map_to_trigger_fields() {
        let rules = convert(&["||tracker.net^$third-party,script,domain=a.com|b.org"]);
        assert_eq!(
            rules.network.rules()[0],
            json!({
                "trigger": {
                    "url-filter": "^[^:]+://+([^/:]*\\.)?tracker\\.net([^a-zA-Z0-9_.%-].*)?$",
                    "load-type": ["third-party"],
                    "resource-type": ["script"],
                    "if-domain": ["*a.com", "*b.org"],
                },
                "action": { "type": "block" },
            })
        );
    }

    #[test]
    fn negated_types_become_the_complement() {
        let rules = convert(&["||cdn.ads.io^$~image"]);
        let network = rules.network.rules();
        let types = network[0]["trigger"]["resource-type"].as_array().unwrap();
        assert!(!types.contains(&json!("image")));
        assert!(types.contains(&json!("script")));
    }

    #[test]
    fn unsupported_options_skip_the_filter() {
        let rules = convert(&[
            "||ads.com^$redirect=noop.js",
            "||ads.com^$csp=script-src 'none'",
            "||x.com^$domain=a.com|~b.a.com",
        ]);
        assert!(rules.network.is_empty());
        assert_eq!(rules.skipped, 3);
    }

    #[test]
    fn exceptions_come_after_blocks() {
        let rules = convert(&["@@||good.com/ads.js", "||ads.com^"]);
        assert_eq!(rules.network.rules()[0]["action"]["type"], "block");
        assert_eq!(
            rules.network.rules()[1]["action"]["type"],
            "ignore-previous-rules"
        );
    }

    #[test]
    fn document_exceptions_apply_to_both_lists() {
        let rules = convert(&["##.ad", "||ads.com^", "@@||bank.com^$document"]);
        let network = rules.network.rules();
        let cosmetic = rules.cosmetic.rules();
        for rule in [network.last().unwrap(), cosmetic.last().unwrap()] {
            assert_eq!(rule["action"]["type"], "ignore-previous-rules");
            assert_eq!(rule["trigger"]["if-domain"], json!(["*bank.com"]));
        }
    }

    #[test]
    fn element_hiding_is_batched_and_site_specific() {
        let rules = convert(&[
            "##.ad-banner",
            "##.sponsored",
            "news.com,blog.org##.promo",
            "~shop.com##.side-ad",
        ]);
        assert_eq!(
            rules.cosmetic.rules()[0]["action"]["selector"],
            ".ad-banner, .sponsored"
        );
        assert_eq!(
            rules.cosmetic.rules()[1]["trigger"]["if-domain"],
            json!(["*news.com", "*blog.org"])
        );
        assert_eq!(
            rules.cosmetic.rules()[2]["trigger"]["unless-domain"],
            json!(["*shop.com"])
        );
    }

    #[test]
    fn generic_hiding_exceptions_become_unless_domain() {
        let rules = convert(&["##.ad-box", "example.com#@#.ad-box"]);
        assert_eq!(rules.cosmetic.len(), 1);
        assert_eq!(
            rules.cosmetic.rules()[0]["trigger"]["unless-domain"],
            json!(["*example.com"])
        );
    }

    #[test]
    fn extended_syntax_is_skipped() {
        let rules = convert(&[
            "example.com##div:-abp-has(.ad)",
            "example.com#?#div:has-text(Sponsored)",
            "example.com##+js(abort-on-property-read, ads)",
            "example.com#@$#.banner { color: red; }",
            "example.com#@?#div:has-text(Sponsored)",
            "example.com#$?#.ad-banner { remove: true; }",
            "example.com$$script[tag-content=\"ads\"]",
            "example.com##^script[src]",
            "/^https?:\\/\\/ad/",
            "! comment",
            "[Adblock Plus 2.0]",
        ]);
        assert!(rules.network.is_empty() && rules.cosmetic.is_empty());
        assert_eq!(rules.skipped, 9);
    }

    /// The texts of a bundled category, in the order they are read.
    fn bundled(category: Category) -> Vec<&'static str> {
        category.lists().iter().map(|list| list.bundled).collect()
    }

    /// The categories made of filter lists; "YouTube ads" brings its own
    /// WebKit rules and is not converted (ADR 0051).
    fn converted_categories() -> impl Iterator<Item = Category> {
        Category::ALL
            .into_iter()
            .filter(|category| !category.lists().is_empty())
    }

    /// Every bundled category converts to one WebKit list per kind (at
    /// most), with valid filters. A refresh of the lists that needs a
    /// split is not wrong, but should be noticed: it costs compile time.
    #[test]
    fn every_bundled_category_fits_one_list_per_kind() {
        for category in converted_categories() {
            let rules = convert(&bundled(category));
            assert!(
                rules.network.acting_count() + rules.cosmetic.acting_count() > 200,
                "{category:?}: {} network, {} element hiding rules",
                rules.network.len(),
                rules.cosmetic.len()
            );
            for rule in rules.network.rules().iter().chain(&rules.cosmetic.rules()) {
                let filter = rule["trigger"]["url-filter"].as_str().unwrap();
                assert!(
                    filter.is_ascii() && !filter.contains('{'),
                    "bad filter {filter}"
                );
            }
            for kind in [rules.network, rules.cosmetic] {
                let lists = kind.into_webkit_lists(WEBKIT_RULE_LIMIT).unwrap();
                assert!(lists.len() <= 1, "{category:?}");
            }
        }
        let ads = convert(&bundled(Category::Ads));
        assert!(ads.network.len() > 20_000 && ads.cosmetic.len() > 1_000);
    }

    /// What kind of load a test asks about: WebKit's resource type and
    /// whether the main frame or a frame inside the page loads it.
    #[derive(Clone, Copy)]
    struct Load {
        resource_type: &'static str,
        load_context: &'static str,
    }

    const PAGE: Load = Load {
        resource_type: "document",
        load_context: "top-frame",
    };
    const FRAME: Load = Load {
        resource_type: "document",
        load_context: "child-frame",
    };
    const SCRIPT: Load = Load {
        resource_type: "script",
        load_context: "top-frame",
    };
    const IMAGE: Load = Load {
        resource_type: "image",
        load_context: "child-frame",
    };
    const POPUP: Load = Load {
        resource_type: "popup",
        load_context: "top-frame",
    };

    /// Applies `rules` the way WebKit applies one list to a load whose
    /// address matches the Adblock Plus `pattern` (and the catch-all
    /// `.*`): in order, a matching `block` blocks, a matching
    /// `ignore-previous-rules` cancels what came before. Rules limited
    /// to sites or to first or third parties are left out; the filters
    /// tested here have none.
    fn is_blocked(rules: &[Value], pattern: &str, load: Load) -> bool {
        let filter = pattern_to_url_filter(pattern).unwrap();
        let mut blocked = false;
        for rule in rules {
            let trigger = &rule["trigger"];
            let address_matches = trigger["url-filter"] == filter || trigger["url-filter"] == ".*";
            let lists = |key: &str, value: &str| {
                trigger[key]
                    .as_array()
                    .is_none_or(|values| values.contains(&json!(value)))
            };
            let unconditional = ["if-domain", "unless-domain", "load-type"]
                .iter()
                .all(|key| trigger[*key].is_null());
            if address_matches
                && unconditional
                && lists("resource-type", load.resource_type)
                && lists("load-context", load.load_context)
            {
                blocked = rule["action"]["type"] == "block";
            }
        }
        blocked
    }

    fn bundled_network_rules() -> Vec<Value> {
        // The filters the tests below rely on are really in the lists.
        for filter in [
            "||ad.doubleclick.net^",
            "||jdoqocy.com^",
            "||redirectingat.com^",
            "||redirectingat.com^$document",
            "||content-loader.com^$document,popup",
        ] {
            assert!(
                catalog::list("easylist")
                    .unwrap()
                    .bundled
                    .lines()
                    .any(|line| line == filter),
                "{filter} left the bundled list; pick another example"
            );
        }
        convert(&bundled(Category::Ads)).network.rules()
    }

    #[test]
    fn plain_host_filters_do_not_block_the_page_itself() {
        let rules = bundled_network_rules();
        // A link that passes through a listed host opens (search ads,
        // affiliate links) …
        for host in ["||ad.doubleclick.net^", "||jdoqocy.com^"] {
            assert!(!is_blocked(&rules, host, PAGE), "{host} as a page");
            assert!(!is_blocked(&rules, host, POPUP), "{host} as a pop-up");
            // … while everything a page loads from it stays blocked,
            // frames included.
            for load in [SCRIPT, IMAGE, FRAME] {
                assert!(is_blocked(&rules, host, load), "{host} inside a page");
            }
        }
    }

    #[test]
    fn filters_that_name_the_document_or_pop_ups_block_them() {
        let rules = bundled_network_rules();
        // The list carries `||redirectingat.com^$document` next to the
        // plain filter: here the page itself is meant.
        assert!(is_blocked(&rules, "||redirectingat.com^", PAGE));
        assert!(is_blocked(&rules, "||redirectingat.com^", SCRIPT));
        assert!(is_blocked(&rules, "||content-loader.com^", PAGE));
        assert!(is_blocked(&rules, "||content-loader.com^", POPUP));
    }

    #[test]
    fn negated_types_leave_pages_and_pop_ups_alone() {
        let rules = convert(&["||cdn.ads.io^$~image"]).network.rules();
        assert!(is_blocked(&rules, "||cdn.ads.io^", SCRIPT));
        assert!(is_blocked(&rules, "||cdn.ads.io^", FRAME));
        assert!(!is_blocked(&rules, "||cdn.ads.io^", IMAGE));
        assert!(!is_blocked(&rules, "||cdn.ads.io^", PAGE));
        assert!(!is_blocked(&rules, "||cdn.ads.io^", POPUP));
    }

    #[test]
    fn frame_filters_block_frames_only() {
        let rules = convert(&["/earn.php?z=$popup,subdocument", "||frames.io^$subdocument"])
            .network
            .rules();
        assert!(is_blocked(&rules, "/earn.php?z=", FRAME));
        assert!(is_blocked(&rules, "/earn.php?z=", POPUP));
        assert!(!is_blocked(&rules, "/earn.php?z=", PAGE));
        assert!(!is_blocked(&rules, "/earn.php?z=", SCRIPT));
        assert!(is_blocked(&rules, "||frames.io^", FRAME));
        assert!(!is_blocked(&rules, "||frames.io^", PAGE));
    }

    #[test]
    fn ordinary_exceptions_do_not_lift_page_blocks() {
        let rules = convert(&[
            "||ads.com^",
            "||ads.com^$document",
            "||ads.com^$popup",
            "@@||ads.com^",
            "||pop.com^$popup",
            "@@||pop.com^$popup",
        ])
        .network
        .rules();
        // `@@||ads.com^` allows what pages load from there; it does not
        // name the document or pop-ups, so those stay blocked.
        assert!(!is_blocked(&rules, "||ads.com^", SCRIPT));
        assert!(is_blocked(&rules, "||ads.com^", PAGE));
        assert!(is_blocked(&rules, "||ads.com^", POPUP));
        // An exception that names pop-ups lifts the pop-up block.
        assert!(!is_blocked(&rules, "||pop.com^", POPUP));
    }

    #[test]
    fn a_rule_list_is_the_json_array_of_its_rules() {
        let mut list = RuleList::default();
        assert_eq!(RuleList::default().into_json(), "[]");
        list.push(&json!({ "a": 1 }));
        list.push(&json!({ "b": [2, 3] }));
        let mut more = RuleList::default();
        more.push(&json!({ "c": "d" }));
        list.append(more);
        list.append(RuleList::default());
        assert_eq!(list.len(), 3);
        assert_eq!(
            list.rules(),
            vec![
                json!({ "a": 1 }),
                json!({ "b": [2, 3] }),
                json!({ "c": "d" })
            ]
        );
        assert_eq!(
            list.text_bytes(),
            r#"[{"a":1},{"b":[2,3]},{"c":"d"}]"#.len()
        );
        assert_eq!(list.into_json(), r#"[{"a":1},{"b":[2,3]},{"c":"d"}]"#);
    }

    /// A list longer than the limit used to be cut at its end, where its
    /// exceptions are. Now nothing is dropped: the blocks are shared out
    /// and every part ends with every exception, as the whole list did.
    #[test]
    fn long_lists_are_split_with_every_exception_in_each_part() {
        let mut filters: Vec<String> = (0..25)
            .map(|index| format!("||ads{index}.example^"))
            .collect();
        filters.push("@@||ads3.example^".into());
        filters.push("@@||ads20.example^".into());
        let lines: Vec<&str> = filters.iter().map(String::as_str).collect();
        let rules = convert(&lines).network;
        let whole = rules.rules();
        let exceptions = rules.exception_count();
        assert_eq!(rules.acting_count(), 25);

        let parts = rules.into_webkit_lists(12).unwrap();
        let parts: Vec<Vec<Value>> = parts
            .iter()
            .map(|json| serde_json::from_str(json).unwrap())
            .collect();
        // 12 - 4 exceptions (2 filters, 2 page exemptions) = 8 blocks a
        // part, so 25 blocks take four parts.
        assert_eq!(exceptions, 4);
        assert_eq!(parts.len(), 4);
        let mut blocks = 0;
        for part in &parts {
            assert!(part.len() <= 12);
            let lifts: Vec<&Value> = part
                .iter()
                .filter(|rule| rule["action"]["type"] == "ignore-previous-rules")
                .collect();
            assert_eq!(lifts.len(), exceptions, "every part has every exception");
            // The exceptions come after the part's blocks.
            let first_lift = part
                .iter()
                .position(|rule| rule["action"]["type"] == "ignore-previous-rules")
                .unwrap();
            assert!(
                part[first_lift..]
                    .iter()
                    .all(|rule| rule["action"]["type"] == "ignore-previous-rules")
            );
            blocks += part.len() - lifts.len();
        }
        assert_eq!(blocks, 25, "no block is dropped");
        // The parts together block exactly what the whole list blocks.
        for host in [
            "||ads0.example^",
            "||ads3.example^",
            "||ads20.example^",
            "||ads24.example^",
        ] {
            for load in [SCRIPT, IMAGE, FRAME, PAGE, POPUP] {
                let by_parts = parts.iter().any(|part| is_blocked(part, host, load));
                assert_eq!(by_parts, is_blocked(&whole, host, load), "{host}");
            }
        }
        for exception in ["||ads3.example^", "||ads20.example^"] {
            assert!(!is_blocked(&whole, exception, SCRIPT));
            assert!(
                !parts.iter().any(|part| is_blocked(part, exception, SCRIPT)),
                "{exception} is allowed by every part"
            );
        }
    }

    /// The same with page blocks after the page exemptions, whose order
    /// matters: a part must keep the exemptions before them.
    #[test]
    fn split_parts_keep_page_blocks_after_the_exemptions() {
        let mut filters: Vec<String> = (0..9)
            .map(|index| format!("||ads{index}.example^"))
            .collect();
        filters.push("||ads8.example^$document".into());
        filters.push("@@||ads1.example^$popup".into());
        let lines: Vec<&str> = filters.iter().map(String::as_str).collect();
        let rules = convert(&lines).network;
        let whole = rules.rules();
        let parts: Vec<Vec<Value>> = rules
            .into_webkit_lists(6)
            .unwrap()
            .iter()
            .map(|json| serde_json::from_str(json).unwrap())
            .collect();
        assert!(parts.len() > 1);
        for index in 0..9 {
            let host = format!("||ads{index}.example^");
            for load in [SCRIPT, PAGE, POPUP] {
                let by_parts = parts.iter().any(|part| is_blocked(part, &host, load));
                assert_eq!(by_parts, is_blocked(&whole, &host, load), "{host}");
            }
        }
        assert!(
            parts
                .iter()
                .any(|part| is_blocked(part, "||ads8.example^", PAGE))
        );
    }

    #[test]
    fn a_kind_that_cannot_be_split_is_refused_not_cut() {
        let mut filters: Vec<String> = (0..10)
            .map(|index| format!("||ads{index}.example^"))
            .collect();
        filters.extend((0..5).map(|index| format!("@@||ads{index}.example/ok^")));
        let lines: Vec<&str> = filters.iter().map(String::as_str).collect();
        // Five exceptions and two page exemptions leave no room in 7.
        let refused = convert(&lines).network.into_webkit_lists(7);
        assert_eq!(
            refused,
            Err(TooManyRules {
                rules: 17,
                exceptions: 7
            })
        );
        // Room for one block a part would need more than MAXIMUM_PARTS.
        assert!(convert(&lines).network.into_webkit_lists(8).is_err());
        // Enough room: one list, nothing changed.
        let one = convert(&lines).network.into_webkit_lists(17).unwrap();
        assert_eq!(one.len(), 1);
    }

    /// A broken selector would make WebKit drop its whole batch of
    /// selectors, so it is skipped and the others stay.
    #[test]
    fn broken_selectors_are_skipped_and_spare_their_batch() {
        for broken in [
            "div[[",
            "a:not(",
            ".a { color: red; }",
            "div]",
            "a)",
            "[title=\"x]",
            ".a >",
            ".a,",
        ] {
            assert!(!is_well_formed_selector(broken), "{broken}");
        }
        for fine in [
            "#cookie-banner",
            "div[style*=\"color: red;\"]",
            "a[href^='https://ads.example/'] > img",
            "div:not(.x):has(> .ad)",
            ".a\\]b",
        ] {
            assert!(is_well_formed_selector(fine), "{fine}");
        }
        let rules = convert(&["##div[[", "##.ad", "##.banner"]);
        assert_eq!(rules.skipped, 1);
        assert_eq!(
            rules.cosmetic.rules()[0]["action"]["selector"],
            ".ad, .banner"
        );
    }

    /// Exceptions alone cancel nothing, so they make no list.
    #[test]
    fn a_kind_without_blocking_rules_makes_no_list() {
        let rules = convert(&["@@||ok.example^$document", "||ads.example^"]);
        assert_eq!(rules.cosmetic.acting_count(), 0);
        assert!(
            rules
                .cosmetic
                .into_webkit_lists(WEBKIT_RULE_LIMIT)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            rules
                .network
                .into_webkit_lists(WEBKIT_RULE_LIMIT)
                .unwrap()
                .len(),
            1
        );
    }

    /// A whole-site exception goes into both kinds of its own category's
    /// lists, and nowhere else: `convert` sees only the category's lists.
    #[test]
    fn whole_site_exceptions_reach_both_kinds_of_their_category() {
        let rules = convert(&["##.ad", "||ads.example^", "@@||bank.example^$document"]);
        for kind in [rules.network.rules(), rules.cosmetic.rules()] {
            let last = kind.last().unwrap();
            assert_eq!(last["action"]["type"], "ignore-previous-rules");
            assert_eq!(last["trigger"]["if-domain"], json!(["*bank.example"]));
        }
    }

    /// Security review H1: a list must not turn blocking off for a whole
    /// country, or for a site only on some pages it cannot name.
    #[test]
    fn whole_site_exceptions_never_name_a_public_suffix_or_a_domain_limit() {
        for refused in [
            "@@||com.tr^$document",
            "@@||co.uk^$document",
            "@@||tr^$document",
            "@@||com^$elemhide",
            "@@||ne.jp^$generichide",
            "@@||bank.example^$document,domain=other.example",
        ] {
            let rules = convert(&["||ads.example^", "##.ad", refused]);
            assert_eq!(rules.skipped, 1, "{refused}");
            for kind in [rules.network.rules(), rules.cosmetic.rules()] {
                assert!(
                    kind.iter()
                        .all(|rule| rule["trigger"]["if-domain"].is_null()),
                    "{refused}"
                );
            }
        }
        assert!(could_be_public_suffix("com.tr"));
        assert!(could_be_public_suffix("org"));
        assert!(!could_be_public_suffix("cnn.com"));
        assert!(!could_be_public_suffix("hurriyet.com.tr"));
        assert!(!could_be_public_suffix("bank.example"));
    }

    #[test]
    fn whole_site_exceptions_of_a_list_are_counted_as_the_converter_takes_them() {
        let list = "! Title: x\n@@||bank.example^$document\n@@||shop.example^$elemhide\n@@||x.example/ads^$document\n@@||Bank.example^$document,third-party\n@@||com.tr^$document\n@@||a.example^$document,domain=b.example\n@@||plain.example^";
        assert_eq!(
            whole_site_exceptions(list),
            vec!["bank.example".to_string(), "shop.example".to_string()]
        );
    }

    #[test]
    fn rules_are_copied_between_lists_whole() {
        let mut source = RuleList::default();
        for index in 0..5 {
            source.push(&json!({ "n": index }));
        }
        let mut target = RuleList::default();
        target.push(&json!("first"));
        target.copy_rules(&source, 1..3);
        target.copy_rules(&source, 4..5);
        target.copy_rules(&source, 2..2);
        assert_eq!(
            target.rules(),
            vec![
                json!("first"),
                json!({ "n": 1 }),
                json!({ "n": 2 }),
                json!({ "n": 4 })
            ]
        );
        let mut more = RuleList::default();
        more.copy_rules(&target, 1..4);
        assert_eq!(more.len(), 3);
        assert_eq!(more.into_json(), r#"[{"n":1},{"n":2},{"n":4}]"#);
    }

    /// The buffer the network rules are written into is sized once, from
    /// the lists' length: it must not have to grow, which would copy
    /// megabytes and leave the old buffer behind for a moment. The text
    /// is also plain ASCII, which the system's string type keeps at one
    /// byte a character.
    #[test]
    fn the_bundled_lists_fit_the_buffer_sized_for_them() {
        for category in converted_categories() {
            let lists = bundled(category);
            let list_bytes: usize = lists.iter().map(|list| list.len()).sum();
            let rules = convert(&lists);
            assert!(
                rules.network.text_bytes() <= list_bytes * RULE_TEXT_BYTES_PER_LIST_BYTE,
                "{category:?}: network rule text: {} bytes from {list_bytes} bytes of lists",
                rules.network.text_bytes()
            );
            for kind in [rules.network, rules.cosmetic] {
                for json in kind.into_webkit_lists(WEBKIT_RULE_LIMIT).unwrap() {
                    assert!(json.is_ascii(), "{category:?}");
                }
            }
        }
    }
}
