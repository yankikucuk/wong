//! Search shortcuts, also called bangs (project decision 60d, ADR 0039).
//!
//! Typing `!w rust` or `rust !w` in the address field searches Wikipedia
//! for "rust". A shortcut has a name, a trigger (`w`, typed with a `!`
//! in front), an https address with `%s` where the words go, a switch
//! that turns it off, and a scope: every container, or only the chosen
//! ones (with "No container (shared)" as one of the choices).
//!
//! - **Typing.** The trigger is matched as a whole word, without regard
//!   to case, first at the start of the text and then at its end
//!   ([`find_bang`]). A shortcut alone (`!w`) opens the site's front
//!   page (`search_engine::home_of`): no separate home address to keep,
//!   and the address is the one the user already trusts for the search.
//!   A `!word` that names no shortcut is left in the text and searched
//!   with the default engine, so DuckDuckGo's own bangs still work there.
//! - **Built-ins** have stable ids (`builtin.wikipedia`), so Restore
//!   Defaults can bring them back after they were edited or deleted. A
//!   deleted built-in is remembered as deleted rather than added back at
//!   the next launch. Wikipedia and Wiktionary follow the interface
//!   language (Turkish sites in Turkish, English ones otherwise) as long
//!   as their address was not edited.
//! - **One trigger, one shortcut.** No two shortcuts that are switched on
//!   and can apply in the same place share a trigger ([`clashes`]): the
//!   address field never has to guess. Where a clash cannot be refused
//!   (moving old keywords, Restore Defaults, an imported file), the
//!   user's own shortcut keeps the trigger and the other one is switched
//!   off, visibly, in Settings.
//! - **Scope.** The window's place decides ([`WindowScope`]): the
//!   container of its current workspace, the shared store for a
//!   workspace without one, and private windows on their own. Private
//!   windows see only the shortcuts for every container: they have no
//!   container, and a shortcut tied to one belongs to that identity.
//! - **Keywords of custom engines** (decision 57) were the earlier form
//!   of this. They move once into user shortcuts ([`SearchShortcuts::migrated`])
//!   with the same word as trigger, so `w rust` becomes `!w rust`.
//! - **Files.** Export and Import use a JSON file with a kind and a
//!   version ([`SearchShortcuts::export`], [`import`]); every entry of an
//!   imported file passes the same checks as one typed in Settings, and
//!   the ones that fail are skipped and reported.
//!
//! Pure Rust and tested; `services::settings` stores the set as JSON and
//! the window controller asks it which shortcuts apply where it is.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::localization::Language;
use crate::model::search_engine::{self, EngineProblem};

/// What a trigger is typed after in the address field.
pub const BANG: char = '!';

/// What a chosen scope lists for "No container (shared)": the store
/// workspaces without a container use.
pub const SHARED_SCOPE: &str = "shared";

/// The longest trigger, in characters.
pub const TRIGGER_LIMIT: usize = 20;

/// The most shortcuts a set may hold; an imported file with more is
/// cut there, so a hostile file cannot make Settings unusable.
pub const SHORTCUT_LIMIT: usize = 500;

/// Before every built-in shortcut's id.
const BUILT_IN_PREFIX: &str = "builtin.";

/// Before every id of a shortcut the user made.
const USER_PREFIX: &str = "user.";

/// The `kind` of an exported file.
pub const FILE_KIND: &str = "wong-search-shortcuts";

/// The version of the file format this build writes and the newest it
/// reads.
pub const FILE_VERSION: u32 = 1;

/// A built-in shortcut as it ships.
struct BuiltIn {
    id: &'static str,
    name: &'static str,
    trigger: &'static str,
    /// The address for every interface language but Turkish.
    english_url: &'static str,
    /// The address in a Turkish interface, for sites with a Turkish
    /// edition of their own.
    turkish_url: Option<&'static str>,
}

/// The shortcuts wong ships with, in the order Settings lists them.
/// Every address is https with `%s` in its query or path. Maps go to
/// OpenStreetMap rather than Apple Maps: it has no account or tracking
/// of its own and works fully in any browser, while Apple's web maps
/// hand searches to the Maps app on a Mac.
const BUILT_INS: [BuiltIn; 11] = [
    BuiltIn {
        id: "builtin.wikipedia",
        name: "Wikipedia",
        trigger: "w",
        english_url: "https://en.wikipedia.org/w/index.php?search=%s",
        turkish_url: Some("https://tr.wikipedia.org/w/index.php?search=%s"),
    },
    BuiltIn {
        id: "builtin.youtube",
        name: "YouTube",
        trigger: "yt",
        english_url: "https://www.youtube.com/results?search_query=%s",
        turkish_url: None,
    },
    BuiltIn {
        id: "builtin.duckduckgo",
        name: "DuckDuckGo",
        trigger: "ddg",
        english_url: "https://duckduckgo.com/?q=%s",
        turkish_url: None,
    },
    BuiltIn {
        id: "builtin.kagi",
        name: "Kagi",
        trigger: "k",
        english_url: "https://kagi.com/search?q=%s",
        turkish_url: None,
    },
    BuiltIn {
        id: "builtin.google",
        name: "Google",
        trigger: "g",
        english_url: "https://www.google.com/search?q=%s",
        turkish_url: None,
    },
    BuiltIn {
        id: "builtin.github",
        name: "GitHub",
        trigger: "gh",
        english_url: "https://github.com/search?q=%s",
        turkish_url: None,
    },
    BuiltIn {
        id: "builtin.maps",
        name: "OpenStreetMap",
        trigger: "maps",
        english_url: "https://www.openstreetmap.org/search?query=%s",
        turkish_url: None,
    },
    BuiltIn {
        id: "builtin.reddit",
        name: "Reddit",
        trigger: "r",
        english_url: "https://www.reddit.com/search/?q=%s",
        turkish_url: None,
    },
    BuiltIn {
        id: "builtin.stackoverflow",
        name: "Stack Overflow",
        trigger: "so",
        english_url: "https://stackoverflow.com/search?q=%s",
        turkish_url: None,
    },
    BuiltIn {
        id: "builtin.mdn",
        name: "MDN Web Docs",
        trigger: "mdn",
        english_url: "https://developer.mozilla.org/search?q=%s",
        turkish_url: None,
    },
    BuiltIn {
        id: "builtin.wiktionary",
        name: "Wiktionary",
        trigger: "wt",
        english_url: "https://en.wiktionary.org/w/index.php?search=%s",
        turkish_url: Some("https://tr.wiktionary.org/w/index.php?search=%s"),
    },
];

impl BuiltIn {
    /// The address for `language`.
    fn url(&self, language: Language) -> &'static str {
        match (language, self.turkish_url) {
            (Language::Turkish, Some(url)) => url,
            _ => self.english_url,
        }
    }

    /// Whether `url` is one of the addresses this built-in ships with,
    /// in any language: then it was not edited and may follow the
    /// interface language.
    fn is_stock_url(&self, url: &str) -> bool {
        url == self.english_url || self.turkish_url == Some(url)
    }

    /// The shortcut as it ships, for `language`: switched on, for every
    /// container.
    fn shortcut(&self, language: Language) -> SearchShortcut {
        SearchShortcut {
            id: self.id.to_string(),
            name: self.name.to_string(),
            trigger: self.trigger.to_string(),
            url: self.url(language).to_string(),
            enabled: true,
            containers: None,
        }
    }
}

/// The built-in with `id`, if there is one.
fn built_in(id: &str) -> Option<&'static BuiltIn> {
    BUILT_INS.iter().find(|built_in| built_in.id == id)
}

/// Removes the last `count` shortcuts of the user's own from `list`,
/// keeping every built-in and the order of the rest. Used to bring a set
/// back to [`SHORTCUT_LIMIT`] after built-ins were added back to it; the
/// limit is far above the number of built-ins, so there are always
/// enough of the user's own to remove.
fn drop_last_user_shortcuts(list: &mut Vec<SearchShortcut>, count: usize) {
    let mut left_to_drop = count;
    let mut index = list.len();
    while left_to_drop > 0 && index > 0 {
        index -= 1;
        if !list[index].is_built_in() {
            list.remove(index);
            left_to_drop -= 1;
        }
    }
}

/// One search shortcut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchShortcut {
    /// `builtin.<name>` for the ones wong ships, `user.<uuid>` for the
    /// user's own. Stable: Restore Defaults and imports go by it.
    pub id: String,
    /// How the shortcut is shown ("Search Wikipedia for …").
    pub name: String,
    /// What is typed after `!`, in lower case, without the `!`.
    pub trigger: String,
    /// An https address with one `%s` after its host
    /// (`search_engine::validated_address`).
    pub url: String,
    /// Off: kept in Settings but never used.
    #[serde(default = "switched_on")]
    pub enabled: bool,
    /// `None`: every container, the shared store and private windows.
    /// `Some`: only these container ids and [`SHARED_SCOPE`]; never
    /// private windows.
    #[serde(default)]
    pub containers: Option<Vec<String>>,
}

/// serde's default for [`SearchShortcut::enabled`].
fn switched_on() -> bool {
    true
}

impl SearchShortcut {
    /// Whether it is one wong ships (it can be restored to stock).
    pub fn is_built_in(&self) -> bool {
        self.id.starts_with(BUILT_IN_PREFIX)
    }

    /// Whether it applies in a window at `scope` (switched on or not).
    pub fn applies_in(&self, scope: &WindowScope) -> bool {
        let Some(chosen) = &self.containers else {
            return true;
        };
        match scope {
            WindowScope::Private => false,
            WindowScope::Shared => chosen.iter().any(|id| id == SHARED_SCOPE),
            WindowScope::Container(id) => {
                chosen.iter().any(|chosen| chosen.eq_ignore_ascii_case(id))
            }
        }
    }

    /// The results page for `query`, encoded as the search engines'
    /// queries are (`search_engine::percent_encode`).
    pub fn search_url(&self, query: &str) -> String {
        self.url.replacen(
            search_engine::PLACEHOLDER,
            &search_engine::percent_encode(query),
            1,
        )
    }

    /// The trigger as typed in the address field: `!w`.
    pub fn typed_trigger(&self) -> String {
        format!("{BANG}{}", self.trigger)
    }

    /// Whether it and `other` could ever be asked for in the same window:
    /// either is for every container, or their chosen scopes meet.
    fn scope_overlaps(&self, other: &SearchShortcut) -> bool {
        match (&self.containers, &other.containers) {
            (None, _) | (_, None) => true,
            (Some(mine), Some(theirs)) => mine
                .iter()
                .any(|id| theirs.iter().any(|other| other.eq_ignore_ascii_case(id))),
        }
    }
}

/// Where the text is typed: decides which shortcuts apply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowScope {
    /// A standard window whose current workspace has no container.
    Shared,
    /// A standard window whose current workspace uses this container.
    Container(String),
    /// A private window.
    Private,
}

/// A shortcut found in typed text, and the words to search for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundBang<'a> {
    /// The shortcut the bang names.
    pub shortcut: &'a SearchShortcut,
    /// The rest of the text, trimmed; empty when the shortcut was typed
    /// alone.
    pub query: &'a str,
}

/// The shortcut `text` names among `shortcuts` (the ones that apply
/// where it was typed), with the words around it. The first word is
/// tried, then the last; each must be `!` and a trigger, as a whole
/// word, in any case. `None` when neither names one.
pub fn find_bang<'a>(text: &'a str, shortcuts: &'a [SearchShortcut]) -> Option<FoundBang<'a>> {
    let text = text.trim();
    let (first, after_first) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    if let Some(shortcut) = shortcut_for_word(first, shortcuts) {
        return Some(FoundBang {
            shortcut,
            query: after_first.trim(),
        });
    }
    let (before_last, last) = text.rsplit_once(char::is_whitespace)?;
    let shortcut = shortcut_for_word(last, shortcuts)?;
    Some(FoundBang {
        shortcut,
        query: before_last.trim(),
    })
}

/// The shortcut `word` (`!w`) calls, if it is a bang and one is called so.
fn shortcut_for_word<'a>(
    word: &str,
    shortcuts: &'a [SearchShortcut],
) -> Option<&'a SearchShortcut> {
    let trigger = word.strip_prefix(BANG)?.to_lowercase();
    if trigger.is_empty() {
        return None;
    }
    shortcuts
        .iter()
        .find(|shortcut| shortcut.trigger == trigger)
}

/// Why a shortcut cannot be saved, or an imported entry was skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShortcutProblem {
    /// No name, a name over 40 characters or one with control characters.
    NameMissing,
    /// The trigger is empty, too long, or has a character other than
    /// letters, digits, `-`, `_` and `.`.
    TriggerMalformed,
    /// A shortcut that is on and can apply in the same place already
    /// uses the trigger; it is named.
    TriggerTaken(String),
    /// The address fails the search engines' address rules.
    Address(EngineProblem),
    /// "Only in these containers" with none of them chosen.
    NoContainerChosen,
}

/// A shortcut as typed in the Settings dialog, before checking.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutDraft {
    /// As typed; trimmed when checked.
    pub name: String,
    /// With or without the leading `!`.
    pub trigger: String,
    /// As typed; [`validated`] trims it and lower-cases its scheme.
    pub url: String,
    /// `None`: every container.
    pub containers: Option<Vec<String>>,
}

impl ShortcutDraft {
    /// The draft for editing `shortcut`.
    pub fn from_shortcut(shortcut: &SearchShortcut) -> ShortcutDraft {
        ShortcutDraft {
            name: shortcut.name.clone(),
            trigger: shortcut.typed_trigger(),
            url: shortcut.url.clone(),
            containers: shortcut.containers.clone(),
        }
    }
}

/// The trigger `typed` stands for, without its `!` and in lower case,
/// if it is a usable one: 1 to [`TRIGGER_LIMIT`] letters, digits, `-`,
/// `_` or `.` (letters of any script). The check runs before lower
/// casing, so a letter that lower-cases into two characters (Turkish
/// `İ`) is still judged as typed.
fn normalized_trigger(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let bare = typed.strip_prefix(BANG).unwrap_or(typed);
    let usable = !bare.is_empty()
        && bare.chars().count() <= TRIGGER_LIMIT
        && bare
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
    usable.then(|| bare.to_lowercase())
}

/// Checks `draft` for the shortcut `id` (the one being edited, or a new
/// one) against `others`, the rest of the set, and returns the shortcut.
/// It keeps `enabled`; a trigger is taken only by a shortcut that is on
/// and can apply in the same place, and only matters while this one is
/// on.
pub fn validated(
    draft: &ShortcutDraft,
    id: &str,
    enabled: bool,
    others: &[SearchShortcut],
) -> Result<SearchShortcut, ShortcutProblem> {
    let name = draft.name.trim();
    if !search_engine::is_usable_name(name) {
        return Err(ShortcutProblem::NameMissing);
    }
    let trigger = normalized_trigger(&draft.trigger).ok_or(ShortcutProblem::TriggerMalformed)?;
    let url = search_engine::validated_address(&draft.url).map_err(ShortcutProblem::Address)?;
    let containers = match &draft.containers {
        None => None,
        Some(chosen) => {
            let chosen = without_repeats(chosen);
            if chosen.is_empty() {
                return Err(ShortcutProblem::NoContainerChosen);
            }
            Some(chosen)
        }
    };
    let shortcut = SearchShortcut {
        id: id.to_string(),
        name: name.to_string(),
        trigger,
        url,
        enabled,
        containers,
    };
    if let Some(owner) = clashes(&shortcut, others) {
        return Err(ShortcutProblem::TriggerTaken(owner.name.clone()));
    }
    Ok(shortcut)
}

/// The first of `others` that would answer the same `!trigger` in the
/// same place as `shortcut`: both on, the same trigger, overlapping
/// scopes, and not the same shortcut. `None` when `shortcut` is off.
pub fn clashes<'a>(
    shortcut: &SearchShortcut,
    others: &'a [SearchShortcut],
) -> Option<&'a SearchShortcut> {
    if !shortcut.enabled {
        return None;
    }
    others.iter().find(|other| {
        other.id != shortcut.id
            && other.enabled
            && other.trigger == shortcut.trigger
            && other.scope_overlaps(shortcut)
    })
}

/// `ids` lower-cased, in their order, each once.
fn without_repeats(ids: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    ids.iter()
        .map(|id| id.trim().to_ascii_lowercase())
        .filter(|id| !id.is_empty() && seen.insert(id.clone()))
        .collect()
}

/// Whether `id` is a well-formed id of a shortcut the user made.
fn is_user_id(id: &str) -> bool {
    id.strip_prefix(USER_PREFIX)
        .is_some_and(crate::model::containers::is_uuid)
}

/// A new id for a shortcut the user makes, from a fresh UUID.
fn user_id(uuid: &str) -> String {
    format!("{USER_PREFIX}{}", uuid.to_ascii_lowercase())
}

/// Every search shortcut, in the order Settings lists them, and the
/// built-ins the user deleted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchShortcuts {
    /// Built-ins and the user's own, in the order Settings lists them.
    pub list: Vec<SearchShortcut>,
    /// Ids of built-ins the user deleted: they are not added back at the
    /// next launch, only by Restore Defaults.
    #[serde(default)]
    pub deleted_built_ins: Vec<String>,
}

impl SearchShortcuts {
    /// The set as it ships, for `language`.
    pub fn stock(language: Language) -> SearchShortcuts {
        SearchShortcuts {
            list: BUILT_INS
                .iter()
                .map(|built_in| built_in.shortcut(language))
                .collect(),
            deleted_built_ins: Vec::new(),
        }
    }

    /// The set stored as `json`, checked again ([`SearchShortcuts::settled`]);
    /// `None` when `json` is not a stored set, so the caller can tell a
    /// first run (migration) from an empty list.
    pub fn from_json(json: &str, language: Language) -> Option<SearchShortcuts> {
        let stored: SearchShortcuts = serde_json::from_str(json).ok()?;
        Some(stored.settled(language))
    }

    /// The set as JSON, for storing.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The set made on the first run after the update: the built-ins, and
    /// a shortcut of the user's for each custom engine that had a keyword
    /// (decision 60d), with that keyword as trigger (a leading `!` is
    /// dropped). A keyword that is not a usable trigger, or an engine
    /// address that no longer passes, makes no shortcut. When a moved
    /// keyword is a built-in's trigger, the user's shortcut keeps it and
    /// the built-in is switched off. `new_uuid` gives each one an id.
    pub fn migrated(
        keywords: &[search_engine::LegacyKeyword],
        language: Language,
        new_uuid: &mut dyn FnMut() -> String,
    ) -> SearchShortcuts {
        let mut set = SearchShortcuts::stock(language);
        for legacy in keywords {
            let draft = ShortcutDraft {
                name: legacy.engine_name.clone(),
                trigger: legacy.keyword.trim_start_matches(BANG).to_string(),
                url: legacy.address.clone(),
                containers: None,
            };
            // Checked without the others: clashes are settled below.
            if let Ok(shortcut) = validated(&draft, &user_id(&new_uuid()), true, &[]) {
                set.list.push(shortcut);
            }
        }
        set.settled(language)
    }

    /// The set made consistent: entries that fail the checks or repeat an
    /// id are dropped, container ids are lower-cased, built-ins neither
    /// listed nor deleted are added, unedited built-in addresses follow
    /// `language`, and clashing triggers are switched off
    /// ([`SearchShortcuts::switch_off_clashes`]).
    ///
    /// The result holds at most [`SHORTCUT_LIMIT`] shortcuts. Built-ins
    /// come first when room runs out: they are few and always restorable,
    /// so the user's own shortcuts at the end of the list make room for
    /// the built-ins added back ([`drop_last_user_shortcuts`]).
    fn settled(self, language: Language) -> SearchShortcuts {
        let mut seen = HashSet::new();
        let mut list: Vec<SearchShortcut> = Vec::new();
        for mut shortcut in self.list {
            let known_id = is_user_id(&shortcut.id) || built_in(&shortcut.id).is_some();
            if !known_id || seen.contains(&shortcut.id) || list.len() >= SHORTCUT_LIMIT {
                continue;
            }
            if let Some(stock) = built_in(&shortcut.id)
                && stock.is_stock_url(&shortcut.url)
            {
                shortcut.url = stock.url(language).to_string();
            }
            let draft = ShortcutDraft::from_shortcut(&shortcut);
            if let Ok(checked) = validated(&draft, &shortcut.id, shortcut.enabled, &[]) {
                seen.insert(checked.id.clone());
                list.push(checked);
            }
        }
        let deleted_built_ins: Vec<String> = self
            .deleted_built_ins
            .into_iter()
            .filter(|id| built_in(id).is_some() && !seen.contains(id))
            .collect();
        for stock in &BUILT_INS {
            let deleted = deleted_built_ins.iter().any(|id| id == stock.id);
            if !seen.contains(stock.id) && !deleted {
                list.push(stock.shortcut(language));
            }
        }
        let excess = list.len().saturating_sub(SHORTCUT_LIMIT);
        drop_last_user_shortcuts(&mut list, excess);
        let mut set = SearchShortcuts {
            list,
            deleted_built_ins,
        };
        set.switch_off_clashes();
        set
    }

    /// Switches off every shortcut whose trigger a shortcut before it in
    /// priority order already answers in an overlapping place. The user's
    /// own shortcuts come first, then the built-ins, each in list order.
    fn switch_off_clashes(&mut self) {
        let order: Vec<usize> = (0..self.list.len())
            .filter(|&index| !self.list[index].is_built_in())
            .chain((0..self.list.len()).filter(|&index| self.list[index].is_built_in()))
            .collect();
        let mut kept: Vec<SearchShortcut> = Vec::new();
        for index in order {
            if clashes(&self.list[index], &kept).is_some() {
                self.list[index].enabled = false;
            } else if self.list[index].enabled {
                kept.push(self.list[index].clone());
            }
        }
    }

    /// The shortcuts that are on and apply at `scope`, in list order:
    /// what the address field looks for in a window there.
    pub fn active_for(&self, scope: &WindowScope) -> Vec<SearchShortcut> {
        self.list
            .iter()
            .filter(|shortcut| shortcut.enabled && shortcut.applies_in(scope))
            .cloned()
            .collect()
    }

    /// The shortcut with `id`.
    pub fn get(&self, id: &str) -> Option<&SearchShortcut> {
        self.list.iter().find(|shortcut| shortcut.id == id)
    }

    /// Every shortcut but the one with `id`.
    fn others(&self, id: &str) -> Vec<SearchShortcut> {
        self.list
            .iter()
            .filter(|shortcut| shortcut.id != id)
            .cloned()
            .collect()
    }

    /// Adds a new shortcut of the user's, switched on, with id
    /// `user_id(uuid)`, after checking it.
    pub fn add(&mut self, draft: &ShortcutDraft, uuid: &str) -> Result<(), ShortcutProblem> {
        let id = user_id(uuid);
        let shortcut = validated(draft, &id, true, &self.list)?;
        self.list.push(shortcut);
        Ok(())
    }

    /// Replaces the shortcut with `id` by `draft`, after checking it; it
    /// stays on or off as it was. Built-ins can be edited too: Restore
    /// Defaults brings them back.
    pub fn edit(&mut self, id: &str, draft: &ShortcutDraft) -> Result<(), ShortcutProblem> {
        let Some(position) = self.list.iter().position(|shortcut| shortcut.id == id) else {
            return Ok(());
        };
        let enabled = self.list[position].enabled;
        let shortcut = validated(draft, id, enabled, &self.others(id))?;
        self.list[position] = shortcut;
        Ok(())
    }

    /// Switches the shortcut with `id` on or off. Switching on is refused
    /// with [`ShortcutProblem::TriggerTaken`] while another shortcut that
    /// is on answers its trigger in an overlapping place.
    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<(), ShortcutProblem> {
        let others = self.others(id);
        let Some(shortcut) = self.list.iter_mut().find(|shortcut| shortcut.id == id) else {
            return Ok(());
        };
        let mut candidate = shortcut.clone();
        candidate.enabled = enabled;
        if let Some(owner) = clashes(&candidate, &others) {
            return Err(ShortcutProblem::TriggerTaken(owner.name.clone()));
        }
        shortcut.enabled = enabled;
        Ok(())
    }

    /// Deletes the shortcut with `id`. A built-in is remembered as deleted,
    /// so it stays away until Restore Defaults.
    pub fn remove(&mut self, id: &str) {
        let before = self.list.len();
        self.list.retain(|shortcut| shortcut.id != id);
        let removed = self.list.len() < before;
        if removed
            && built_in(id).is_some()
            && !self.deleted_built_ins.iter().any(|gone| gone == id)
        {
            self.deleted_built_ins.push(id.to_string());
        }
    }

    /// Whether Restore Defaults would change anything: a built-in is
    /// deleted, edited, switched off or limited to some containers.
    pub fn differs_from_stock(&self, language: Language) -> bool {
        !self.deleted_built_ins.is_empty()
            || BUILT_INS
                .iter()
                .any(|stock| self.get(stock.id) != Some(&stock.shortcut(language)))
    }

    /// Restore Defaults: every built-in back as it ships (switched on,
    /// every container), deleted ones included, listed first in their
    /// shipping order; the user's own shortcuts kept after them, as they
    /// are. A built-in whose trigger one of the user's shortcuts uses
    /// comes back switched off.
    pub fn restore_defaults(&mut self, language: Language) {
        let own: Vec<SearchShortcut> = self
            .list
            .iter()
            .filter(|shortcut| !shortcut.is_built_in())
            .cloned()
            .collect();
        let mut restored = SearchShortcuts::stock(language);
        restored.list.extend(own);
        restored.switch_off_clashes();
        *self = restored;
    }

    /// The set as an export file (Settings > Search > Export…).
    pub fn export(&self) -> String {
        serde_json::to_string_pretty(&ShortcutsFile {
            kind: FILE_KIND.to_string(),
            version: FILE_VERSION,
            shortcuts: self
                .list
                .iter()
                .map(|shortcut| serde_json::to_value(shortcut).unwrap_or_default())
                .collect(),
            deleted_built_ins: self.deleted_built_ins.clone(),
        })
        .unwrap_or_default()
    }
}

/// The export file. Entries are read one by one, so one bad entry does
/// not spoil the rest.
#[derive(Serialize, Deserialize)]
struct ShortcutsFile {
    kind: String,
    version: u32,
    shortcuts: Vec<serde_json::Value>,
    #[serde(default)]
    deleted_built_ins: Vec<String>,
}

/// One entry of an imported file, every field optional so a missing one
/// is reported rather than spoiling the file.
#[derive(Deserialize)]
struct FileEntry {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    trigger: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    containers: Option<Vec<String>>,
}

/// Why a whole file was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileProblem {
    /// Not JSON, or not a search shortcuts file.
    NotShortcutsFile,
    /// A file from a newer wong, whose format this one does not know.
    NewerVersion,
}

/// Why one entry of an imported file was skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryProblem {
    /// A field is missing or of the wrong type.
    Malformed,
    /// The entry fails a check a typed shortcut would fail.
    Invalid(ShortcutProblem),
    /// The entry is limited to containers, none of which exist here.
    NoKnownContainer,
    /// The file has more than [`SHORTCUT_LIMIT`] entries.
    TooMany,
}

/// An entry that was not imported, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedEntry {
    /// Its name, when it has one (cut to 60 characters).
    pub name: Option<String>,
    /// Its place in the file, counted from 1.
    pub position: usize,
    /// Why it was left out.
    pub problem: EntryProblem,
}

/// What an import would make of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportOutcome {
    /// The current set with the file merged into it
    /// ([`merge_into`]): what is stored when the user agrees.
    pub shortcuts: SearchShortcuts,
    /// How many entries of the file are added as new shortcuts.
    pub added: usize,
    /// How many entries of the file update or replace a shortcut the
    /// user has (the same id, or the same trigger where both apply).
    pub updated: usize,
    /// The entries left out.
    pub skipped: Vec<SkippedEntry>,
    /// Names of shortcuts that were on (in the file or in the current
    /// set) and end up switched off because another one answers their
    /// trigger in the same place.
    pub switched_off: Vec<String>,
}

impl ImportOutcome {
    /// How many entries of the file are in the merged set.
    pub fn imported(&self) -> usize {
        self.added + self.updated
    }
}

/// Reads an export file and merges it into `current` (decision 63/3).
/// Every entry is checked as a typed shortcut is (https only, one `%s`
/// after the host, the trigger's characters and length, a name); the
/// ones that fail are skipped and reported. Ids of containers not in
/// `known_containers` are dropped from an entry's scope, and an entry
/// left with none is skipped. An entry without a usable id gets one from
/// `new_uuid`, and so does an id of a built-in this build does not ship.
/// How the valid entries meet the current set is [`merge_into`]'s rule.
pub fn import(
    text: &str,
    current: &SearchShortcuts,
    known_containers: &[String],
    language: Language,
    new_uuid: &mut dyn FnMut() -> String,
) -> Result<ImportOutcome, FileProblem> {
    let file: ShortcutsFile =
        serde_json::from_str(text).map_err(|_| FileProblem::NotShortcutsFile)?;
    if file.kind != FILE_KIND {
        return Err(FileProblem::NotShortcutsFile);
    }
    if file.version > FILE_VERSION {
        return Err(FileProblem::NewerVersion);
    }
    let mut entries: Vec<ReadEntry> = Vec::new();
    let mut skipped = Vec::new();
    let mut ids = HashSet::new();
    for (index, value) in file.shortcuts.into_iter().enumerate() {
        let entry: Option<FileEntry> = serde_json::from_value(value).ok();
        let name = entry
            .as_ref()
            .and_then(|entry| entry.name.as_deref())
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(|name| name.chars().take(60).collect());
        let position = index + 1;
        if entries.len() >= SHORTCUT_LIMIT {
            skipped.push(SkippedEntry {
                name,
                position,
                problem: EntryProblem::TooMany,
            });
            continue;
        }
        match imported_entry(entry, known_containers, &mut ids, new_uuid) {
            Ok(shortcut) => entries.push(ReadEntry {
                shortcut,
                name,
                position,
            }),
            Err(problem) => skipped.push(SkippedEntry {
                name,
                position,
                problem,
            }),
        }
    }
    let mut outcome = merge_into(current, entries, language);
    outcome.skipped.extend(skipped);
    outcome.skipped.sort_by_key(|entry| entry.position);
    Ok(outcome)
}

/// A file entry that passed the checks, with what the report needs if
/// the merge must still leave it out.
struct ReadEntry {
    shortcut: SearchShortcut,
    name: Option<String>,
    position: usize,
}

/// Merges checked file entries into `current`, in file order
/// (decision 63/3, ADR 0039 "Import merges"). A merge adds and updates;
/// it never deletes, so the file's `deleted_built_ins` is not applied.
///
/// 1. **Same id: updated in place.** An entry whose id a current shortcut
///    has takes that shortcut's place in the list with the file's name,
///    trigger, address, scope and on/off.
/// 2. **Else same trigger where both apply: replaced.** An entry whose
///    trigger a current shortcut uses, in a place both can apply (their
///    scopes overlap), replaces it: it takes that one's place in the list
///    and keeps its own id. When several could be replaced, the one that
///    is on wins, then the first in the list. A replaced built-in counts
///    as deleted, so Restore Defaults brings it back.
/// 3. **Else: added** at the end, unless the set would then hold more
///    than [`SHORTCUT_LIMIT`]; such an entry is skipped
///    ([`EntryProblem::TooMany`]).
///
/// A current shortcut is updated or replaced at most once per import, so
/// a second file entry with the same trigger is added and then settled by
/// the usual clash rule (the first one keeps the trigger). Afterwards the
/// set is settled as a stored one is (`SearchShortcuts::settled`).
fn merge_into(
    current: &SearchShortcuts,
    entries: Vec<ReadEntry>,
    language: Language,
) -> ImportOutcome {
    let mut list = current.list.clone();
    let mut deleted_built_ins = current.deleted_built_ins.clone();
    // Ids in `list` that this import has written: never matched again.
    let mut touched: HashSet<String> = HashSet::new();
    let mut added = 0;
    let mut updated = 0;
    let mut skipped = Vec::new();
    for entry in entries {
        let shortcut = entry.shortcut;
        if let Some(position) = list.iter().position(|existing| existing.id == shortcut.id) {
            touched.insert(shortcut.id.clone());
            list[position] = shortcut;
            updated += 1;
        } else if let Some(position) = replaceable_by_trigger(&list, &touched, &shortcut) {
            let replaced = &list[position];
            if replaced.is_built_in() && !deleted_built_ins.contains(&replaced.id) {
                deleted_built_ins.push(replaced.id.clone());
            }
            touched.insert(shortcut.id.clone());
            list[position] = shortcut;
            updated += 1;
        } else if list.len() >= SHORTCUT_LIMIT {
            skipped.push(SkippedEntry {
                name: entry.name,
                position: entry.position,
                problem: EntryProblem::TooMany,
            });
        } else {
            touched.insert(shortcut.id.clone());
            list.push(shortcut);
            added += 1;
        }
    }
    let enabled_before: Vec<String> = list
        .iter()
        .filter(|shortcut| shortcut.enabled)
        .map(|shortcut| shortcut.id.clone())
        .collect();
    let shortcuts = SearchShortcuts {
        list,
        deleted_built_ins,
    }
    .settled(language);
    let switched_off = enabled_before
        .iter()
        .filter_map(|id| shortcuts.get(id))
        .filter(|shortcut| !shortcut.enabled)
        .map(|shortcut| shortcut.name.clone())
        .collect();
    ImportOutcome {
        shortcuts,
        added,
        updated,
        skipped,
        switched_off,
    }
}

/// The place in `list` of the shortcut an imported `shortcut` replaces
/// by trigger (rule 2 of [`merge_into`]): one not yet `touched` by this
/// import, with the same trigger, in a scope that meets the imported
/// one's; a switched-on one first, else the first in the list.
fn replaceable_by_trigger(
    list: &[SearchShortcut],
    touched: &HashSet<String>,
    shortcut: &SearchShortcut,
) -> Option<usize> {
    let candidates: Vec<usize> = (0..list.len())
        .filter(|&index| {
            let existing = &list[index];
            !touched.contains(&existing.id)
                && existing.trigger == shortcut.trigger
                && existing.scope_overlaps(shortcut)
        })
        .collect();
    candidates
        .iter()
        .copied()
        .find(|&index| list[index].enabled)
        .or_else(|| candidates.first().copied())
}

/// One file entry as a shortcut, or why it cannot be one. `ids` holds
/// the ids already taken by earlier entries.
fn imported_entry(
    entry: Option<FileEntry>,
    known_containers: &[String],
    ids: &mut HashSet<String>,
    new_uuid: &mut dyn FnMut() -> String,
) -> Result<SearchShortcut, EntryProblem> {
    let entry = entry.ok_or(EntryProblem::Malformed)?;
    let (Some(name), Some(trigger), Some(url)) = (entry.name, entry.trigger, entry.url) else {
        return Err(EntryProblem::Malformed);
    };
    let containers = match entry.containers {
        None => None,
        Some(chosen) => {
            let known: Vec<String> = without_repeats(&chosen)
                .into_iter()
                .filter(|id| {
                    id == SHARED_SCOPE
                        || known_containers
                            .iter()
                            .any(|known| known.eq_ignore_ascii_case(id))
                })
                .collect();
            if known.is_empty() {
                return Err(EntryProblem::NoKnownContainer);
            }
            Some(known)
        }
    };
    let id = entry
        .id
        .map(|id| id.trim().to_ascii_lowercase())
        .filter(|id| (is_user_id(id) || built_in(id).is_some()) && !ids.contains(id))
        .unwrap_or_else(|| user_id(&new_uuid()));
    let draft = ShortcutDraft {
        name,
        trigger,
        url,
        containers,
    };
    let shortcut = validated(&draft, &id, entry.enabled.unwrap_or(true), &[])
        .map_err(EntryProblem::Invalid)?;
    ids.insert(id);
    Ok(shortcut)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::search_engine::{LegacyKeyword, SearchEngines};

    const WORK: &str = "6f1d2c4e-0000-4000-8000-000000000001";
    const HOME: &str = "6f1d2c4e-0000-4000-8000-000000000002";

    /// UUIDs in order: …0a01, …0a02, …
    fn counter() -> impl FnMut() -> String {
        let mut next = 0;
        move || {
            next += 1;
            format!("00000000-0000-4000-8000-{next:012x}")
        }
    }

    fn draft(name: &str, trigger: &str, url: &str) -> ShortcutDraft {
        ShortcutDraft {
            name: name.into(),
            trigger: trigger.into(),
            url: url.into(),
            containers: None,
        }
    }

    fn engines_for(set: &SearchShortcuts, scope: &WindowScope) -> SearchEngines {
        SearchEngines::default().with_shortcuts(set.active_for(scope))
    }

    fn stock_engines() -> SearchEngines {
        engines_for(
            &SearchShortcuts::stock(Language::English),
            &WindowScope::Shared,
        )
    }

    #[test]
    fn a_bang_at_the_start_or_the_end_searches_its_site() {
        let engines = stock_engines();
        for typed in ["!w rust", "rust !w", "  !w   rust  ", "rust\t!w"] {
            let plan = engines.plan(typed);
            assert_eq!(plan.engine_name, "Wikipedia", "{typed}");
            assert_eq!(plan.query, "rust", "{typed}");
            assert_eq!(
                plan.url, "https://en.wikipedia.org/w/index.php?search=rust",
                "{typed}"
            );
            assert_eq!(
                plan.shortcut,
                Some(search_engine::ShortcutUse {
                    trigger: "w".into(),
                    opens_home: false
                })
            );
        }
        let plan = engines.plan("!yt lofi beats");
        assert_eq!(
            plan.url,
            "https://www.youtube.com/results?search_query=lofi%20beats"
        );
        assert_eq!(
            engines.plan("tabs !k").url,
            "https://kagi.com/search?q=tabs"
        );
    }

    #[test]
    fn the_bang_is_matched_in_any_case_and_only_as_a_whole_word() {
        let engines = stock_engines();
        assert_eq!(engines.plan("!W Rust").engine_name, "Wikipedia");
        assert_eq!(engines.plan("RUST !YT").engine_name, "YouTube");
        // Not whole words, or not at an end: the default engine, words kept.
        for typed in [
            "!wrust", "rust!w", "a !w b", "w rust", "!ww rust", "!!w rust", "! w",
        ] {
            let plan = engines.plan(typed);
            assert_eq!(plan.engine_name, "DuckDuckGo", "{typed}");
            assert_eq!(plan.query, typed.trim(), "{typed}");
        }
    }

    #[test]
    fn the_start_wins_and_an_unknown_start_lets_the_end_answer() {
        let engines = stock_engines();
        assert_eq!(engines.plan("!w rust !yt").engine_name, "Wikipedia");
        assert_eq!(engines.plan("!w rust !yt").query, "rust !yt");
        let plan = engines.plan("!nothing here !yt");
        assert_eq!(plan.engine_name, "YouTube");
        assert_eq!(plan.query, "!nothing here");
        // An unknown bang goes to the default engine as typed, where
        // DuckDuckGo's own bangs still work.
        assert_eq!(
            engines.plan("!imdb dune").url,
            "https://duckduckgo.com/?q=%21imdb%20dune"
        );
    }

    #[test]
    fn a_bang_alone_opens_the_front_page() {
        let engines = stock_engines();
        for typed in ["!w", " !W ", "!w   "] {
            let plan = engines.plan(typed);
            assert_eq!(plan.url, "https://en.wikipedia.org/", "{typed}");
            assert_eq!(plan.query, "");
            assert!(plan.shortcut.is_some_and(|used| used.opens_home));
        }
        assert_eq!(engines.plan("!maps").url, "https://www.openstreetmap.org/");
    }

    #[test]
    fn unicode_words_are_encoded_as_utf8_and_cannot_leave_their_place() {
        let engines = stock_engines();
        assert_eq!(
            engines.plan("!w İstanbul çay").url,
            "https://en.wikipedia.org/w/index.php?search=%C4%B0stanbul%20%C3%A7ay"
        );
        assert_eq!(
            engines.plan("a/../b?x=1#y %s &q=2 !g").url,
            "https://www.google.com/search?q=a%2F..%2Fb%3Fx%3D1%23y%20%25s%20%26q%3D2"
        );
        // A trigger in another script works when the user makes one.
        let mut set = SearchShortcuts::stock(Language::Turkish);
        set.add(
            &draft("Sözlük", "!sözlük", "https://sozluk.gov.tr/?q=%s"),
            WORK,
        )
        .unwrap();
        let engines = engines_for(&set, &WindowScope::Shared);
        assert_eq!(
            engines.plan("ağaç !SÖZLÜK").url,
            "https://sozluk.gov.tr/?q=a%C4%9Fa%C3%A7"
        );
    }

    #[test]
    fn every_built_in_is_https_with_one_placeholder_and_a_unique_trigger() {
        let mut triggers = HashSet::new();
        let mut ids = HashSet::new();
        for language in Language::ALL {
            for shortcut in SearchShortcuts::stock(language).list {
                assert_eq!(
                    search_engine::validated_address(&shortcut.url).as_deref(),
                    Ok(shortcut.url.as_str())
                );
                assert!(shortcut.is_built_in());
                triggers.insert(shortcut.trigger);
                ids.insert(shortcut.id);
            }
        }
        assert_eq!(triggers.len(), BUILT_INS.len());
        assert_eq!(ids.len(), BUILT_INS.len());
        let wanted = [
            "w", "yt", "ddg", "k", "g", "gh", "maps", "r", "so", "mdn", "wt",
        ];
        assert!(wanted.iter().all(|trigger| triggers.contains(*trigger)));
    }

    #[test]
    fn wikipedia_and_wiktionary_follow_the_interface_language_until_edited() {
        let turkish = SearchShortcuts::stock(Language::Turkish);
        assert_eq!(
            turkish.get("builtin.wikipedia").unwrap().url,
            "https://tr.wikipedia.org/w/index.php?search=%s"
        );
        assert_eq!(
            turkish.get("builtin.wiktionary").unwrap().url,
            "https://tr.wiktionary.org/w/index.php?search=%s"
        );
        assert_eq!(
            turkish.get("builtin.youtube"),
            SearchShortcuts::stock(Language::English).get("builtin.youtube")
        );
        // Stored in Turkish, read in English: follows.
        let english = SearchShortcuts::from_json(&turkish.to_json(), Language::English).unwrap();
        assert_eq!(
            english.get("builtin.wikipedia").unwrap().url,
            "https://en.wikipedia.org/w/index.php?search=%s"
        );
        // An edited address stays as the user wrote it.
        let mut edited = turkish.clone();
        let mut changed = ShortcutDraft::from_shortcut(edited.get("builtin.wikipedia").unwrap());
        changed.url = "https://de.wikipedia.org/w/index.php?search=%s".into();
        edited.edit("builtin.wikipedia", &changed).unwrap();
        let read = SearchShortcuts::from_json(&edited.to_json(), Language::English).unwrap();
        assert_eq!(
            read.get("builtin.wikipedia").unwrap().url,
            "https://de.wikipedia.org/w/index.php?search=%s"
        );
    }

    #[test]
    fn a_scoped_shortcut_works_only_where_it_is_allowed() {
        let mut set = SearchShortcuts::stock(Language::English);
        let mut jira = draft("Jira", "j", "https://jira.work.example/search?q=%s");
        jira.containers = Some(vec![WORK.to_uppercase(), WORK.into()]);
        set.add(&jira, "aa000000-0000-4000-8000-000000000001")
            .unwrap();
        let mut shared_only = draft("Notes", "n", "https://notes.example/?q=%s");
        shared_only.containers = Some(vec![SHARED_SCOPE.into()]);
        set.add(&shared_only, "aa000000-0000-4000-8000-000000000002")
            .unwrap();
        // Stored once, in lower case.
        assert_eq!(
            set.list.last().unwrap().containers,
            Some(vec![SHARED_SCOPE.to_string()])
        );
        assert_eq!(
            set.list[set.list.len() - 2].containers,
            Some(vec![WORK.to_string()])
        );

        let work = engines_for(&set, &WindowScope::Container(WORK.to_uppercase()));
        assert_eq!(work.plan("!j bug").engine_name, "Jira");
        assert_eq!(work.plan("!n x").engine_name, "DuckDuckGo");
        let home = engines_for(&set, &WindowScope::Container(HOME.into()));
        assert_eq!(home.plan("!j bug").engine_name, "DuckDuckGo");
        let shared = engines_for(&set, &WindowScope::Shared);
        assert_eq!(shared.plan("!n x").engine_name, "Notes");
        assert_eq!(shared.plan("!j bug").engine_name, "DuckDuckGo");
        // Private windows: only the shortcuts for every container.
        let private = engines_for(&set, &WindowScope::Private);
        assert_eq!(private.plan("!j bug").engine_name, "DuckDuckGo");
        assert_eq!(private.plan("!n x").engine_name, "DuckDuckGo");
        assert_eq!(private.plan("!w x").engine_name, "Wikipedia");
        // Switched off: nowhere.
        set.set_enabled("builtin.wikipedia", false).unwrap();
        let shared = engines_for(&set, &WindowScope::Shared);
        assert_eq!(shared.plan("!w x").engine_name, "DuckDuckGo");
    }

    #[test]
    fn typed_shortcuts_are_checked() {
        let set = SearchShortcuts::stock(Language::English);
        let check = |typed: ShortcutDraft| validated(&typed, "user.x", true, &set.list);
        let url = "https://example.com/?q=%s";
        assert_eq!(
            check(draft(" ", "x", url)),
            Err(ShortcutProblem::NameMissing)
        );
        for trigger in [
            "",
            "!",
            "a b",
            "a/b",
            "!x!",
            "abcdefghijklmnopqrstu",
            "é\u{0}",
        ] {
            assert_eq!(
                check(draft("X", trigger, url)),
                Err(ShortcutProblem::TriggerMalformed),
                "{trigger:?}"
            );
        }
        assert_eq!(
            check(draft("X", "x", "http://example.com/?q=%s")),
            Err(ShortcutProblem::Address(EngineProblem::AddressNotHttps))
        );
        assert_eq!(
            check(draft("X", "x", "https://example.com/")),
            Err(ShortcutProblem::Address(EngineProblem::PlaceholderMissing))
        );
        assert_eq!(
            check(draft("X", "W", url)),
            Err(ShortcutProblem::TriggerTaken("Wikipedia".into()))
        );
        let mut nowhere = draft("X", "x", url);
        nowhere.containers = Some(vec![" ".into()]);
        assert_eq!(check(nowhere), Err(ShortcutProblem::NoContainerChosen));
        let made = check(draft(" Mine ", " !Mine.v2 ", " HTTPS://example.com/?q=%s ")).unwrap();
        assert_eq!(made.name, "Mine");
        assert_eq!(made.trigger, "mine.v2");
        assert_eq!(made.url, url);
        assert_eq!(made.typed_trigger(), "!mine.v2");
    }

    #[test]
    fn one_trigger_may_serve_containers_that_never_meet() {
        let mut set = SearchShortcuts::stock(Language::English);
        let mut work = draft("Work wiki", "ww", "https://work.example/?q=%s");
        work.containers = Some(vec![WORK.into()]);
        set.add(&work, "aa000000-0000-4000-8000-000000000001")
            .unwrap();
        let mut home = draft("Home wiki", "ww", "https://home.example/?q=%s");
        home.containers = Some(vec![HOME.into()]);
        set.add(&home, "aa000000-0000-4000-8000-000000000002")
            .unwrap();
        let everywhere = draft("Any wiki", "ww", "https://any.example/?q=%s");
        assert_eq!(
            set.add(&everywhere, "aa000000-0000-4000-8000-000000000003"),
            Err(ShortcutProblem::TriggerTaken("Work wiki".into()))
        );
        let at_home = engines_for(&set, &WindowScope::Container(HOME.into()));
        assert_eq!(at_home.plan("!ww x").engine_name, "Home wiki");
    }

    #[test]
    fn switching_on_is_refused_while_another_shortcut_answers_the_trigger() {
        let mut set = SearchShortcuts::stock(Language::English);
        set.set_enabled("builtin.wikipedia", false).unwrap();
        set.add(&draft("Wiki", "w", "https://wiki.example/?q=%s"), WORK)
            .unwrap();
        assert_eq!(
            set.set_enabled("builtin.wikipedia", true),
            Err(ShortcutProblem::TriggerTaken("Wiki".into()))
        );
        assert!(!set.get("builtin.wikipedia").unwrap().enabled);
        // Editing keeps the switch as it was, and the trigger check
        // ignores the shortcut being edited.
        let id = user_id(WORK);
        let mut renamed = ShortcutDraft::from_shortcut(set.get(&id).unwrap());
        renamed.name = "My Wiki".into();
        set.edit(&id, &renamed).unwrap();
        assert_eq!(set.get(&id).unwrap().name, "My Wiki");
        assert!(set.get(&id).unwrap().enabled);
    }

    #[test]
    fn deleting_and_restoring_defaults() {
        let language = Language::English;
        let mut set = SearchShortcuts::stock(language);
        assert!(!set.differs_from_stock(language));
        set.add(&draft("Mine", "m", "https://mine.example/?q=%s"), WORK)
            .unwrap();
        assert!(!set.differs_from_stock(language));
        set.remove("builtin.youtube");
        set.remove("builtin.youtube");
        let mut kagi = ShortcutDraft::from_shortcut(set.get("builtin.kagi").unwrap());
        kagi.trigger = "kg".into();
        set.edit("builtin.kagi", &kagi).unwrap();
        set.set_enabled("builtin.google", false).unwrap();
        assert_eq!(set.deleted_built_ins, ["builtin.youtube"]);
        assert!(set.differs_from_stock(language));

        // A deleted built-in stays deleted across a restart.
        let read = SearchShortcuts::from_json(&set.to_json(), language).unwrap();
        assert!(read.get("builtin.youtube").is_none());
        assert_eq!(read, set);

        // The user's own shortcut takes "g" while Google is off.
        set.add(&draft("Gitea", "g", "https://gitea.example/?q=%s"), HOME)
            .unwrap();
        set.restore_defaults(language);
        for stock in SearchShortcuts::stock(language).list {
            if stock.id != "builtin.google" {
                assert_eq!(set.get(&stock.id), Some(&stock));
            }
        }
        assert!(set.deleted_built_ins.is_empty());
        assert_eq!(set.get("builtin.kagi").unwrap().trigger, "k");
        assert!(set.get("builtin.youtube").is_some());
        // Own shortcuts are kept, after the built-ins.
        let names: Vec<&str> = set.list[BUILT_INS.len()..]
            .iter()
            .map(|shortcut| shortcut.name.as_str())
            .collect();
        assert_eq!(names, ["Mine", "Gitea"]);
        // Google comes back, but switched off: "g" is the user's.
        assert!(!set.get("builtin.google").unwrap().enabled);
        assert!(set.get(&user_id(HOME)).unwrap().enabled);
    }

    #[test]
    fn keywords_of_custom_engines_move_into_shortcuts_once() {
        let keywords = [
            LegacyKeyword {
                engine_name: "Wiki".into(),
                address: "https://wiki.example/?q=%s".into(),
                keyword: "w".into(),
            },
            LegacyKeyword {
                engine_name: "Crates".into(),
                address: "https://crates.io/search?q=%s".into(),
                keyword: "!cr".into(),
            },
            LegacyKeyword {
                engine_name: "Odd".into(),
                address: "https://odd.example/?q=%s".into(),
                keyword: "a/b".into(),
            },
            LegacyKeyword {
                engine_name: "Plain".into(),
                address: "http://plain.example/?q=%s".into(),
                keyword: "p".into(),
            },
        ];
        let set = SearchShortcuts::migrated(&keywords, Language::English, &mut counter());
        let own: Vec<(&str, &str)> = set
            .list
            .iter()
            .filter(|shortcut| !shortcut.is_built_in())
            .map(|shortcut| (shortcut.name.as_str(), shortcut.trigger.as_str()))
            .collect();
        assert_eq!(own, [("Wiki", "w"), ("Crates", "cr")]);
        // The user's "w" wins; Wikipedia is kept but switched off.
        assert!(!set.get("builtin.wikipedia").unwrap().enabled);
        let engines = engines_for(&set, &WindowScope::Shared);
        assert_eq!(engines.plan("!w rust").url, "https://wiki.example/?q=rust");
        assert_eq!(
            engines.plan("serde !cr").url,
            "https://crates.io/search?q=serde"
        );
        // The bare keyword form is gone: one rule, the bang.
        assert_eq!(engines.plan("w rust").engine_name, "DuckDuckGo");
        // Nothing to move: the stock set.
        assert_eq!(
            SearchShortcuts::migrated(&[], Language::Turkish, &mut counter()),
            SearchShortcuts::stock(Language::Turkish)
        );
    }

    #[test]
    fn stored_sets_are_checked_again() {
        let json = format!(
            r#"{{"list":[
                {{"id":"builtin.wikipedia","name":"Wikipedia","trigger":"w","url":"https://en.wikipedia.org/w/index.php?search=%s"}},
                {{"id":"builtin.wikipedia","name":"Twin","trigger":"tw","url":"https://twin.example/?q=%s"}},
                {{"id":"user.{WORK}","name":"Bad","trigger":"b","url":"http://bad.example/?q=%s"}},
                {{"id":"made-up","name":"Odd","trigger":"o","url":"https://odd.example/?q=%s"}},
                {{"id":"user.{HOME}","name":"Wiki","trigger":"W","url":"https://wiki.example/?q=%s","containers":["SHARED"]}}
            ],"deleted_built_ins":["builtin.youtube","builtin.nothing","builtin.wikipedia"]}}"#
        );
        let set = SearchShortcuts::from_json(&json, Language::English).unwrap();
        let ids: Vec<&str> = set
            .list
            .iter()
            .map(|shortcut| shortcut.id.as_str())
            .collect();
        let user_wiki = format!("user.{HOME}");
        assert_eq!(ids[..2], ["builtin.wikipedia", user_wiki.as_str()]);
        // The missing built-ins come back, except the deleted one.
        assert_eq!(set.list.len(), 2 + BUILT_INS.len() - 2);
        assert!(set.get("builtin.youtube").is_none());
        assert_eq!(set.deleted_built_ins, ["builtin.youtube"]);
        let wiki = set.get(&format!("user.{HOME}")).unwrap();
        assert_eq!(wiki.trigger, "w");
        assert_eq!(wiki.containers, Some(vec![SHARED_SCOPE.to_string()]));
        // Clash in the shared store: the user's wins.
        assert!(wiki.enabled);
        assert!(!set.get("builtin.wikipedia").unwrap().enabled);
        assert_eq!(
            SearchShortcuts::from_json("nonsense", Language::English),
            None
        );
    }

    /// A stored set full of the user's own shortcuts and missing the
    /// built-ins: the built-ins come back and the user's last ones make
    /// room for them, so the set still holds no more than the limit.
    #[test]
    fn a_stored_set_with_built_ins_added_back_stays_within_the_limit() {
        let mut next_uuid = counter();
        let entries: Vec<String> = (0..SHORTCUT_LIMIT)
            .map(|index| {
                format!(
                    r#"{{"id":"user.{}","name":"S{index}","trigger":"s{index}","url":"https://s.example/?q=%s"}}"#,
                    next_uuid()
                )
            })
            .collect();
        let json = format!(r#"{{"list":[{}]}}"#, entries.join(","));
        let set = SearchShortcuts::from_json(&json, Language::English).unwrap();
        assert_eq!(set.list.len(), SHORTCUT_LIMIT);
        for stock in &BUILT_INS {
            assert!(set.get(stock.id).is_some(), "{} is back", stock.id);
        }
        let users: Vec<&str> = set
            .list
            .iter()
            .filter(|shortcut| !shortcut.is_built_in())
            .map(|shortcut| shortcut.name.as_str())
            .collect();
        let kept = SHORTCUT_LIMIT - BUILT_INS.len();
        assert_eq!(users.len(), kept);
        assert_eq!(users[0], "S0");
        assert_eq!(users[kept - 1], format!("S{}", kept - 1));
    }

    #[test]
    fn dropping_user_shortcuts_starts_at_the_end_and_spares_built_ins() {
        let user = |name: &str| SearchShortcut {
            id: format!("user.{name}"),
            name: name.into(),
            trigger: name.into(),
            url: "https://s.example/?q=%s".into(),
            enabled: true,
            containers: None,
        };
        let stock = BUILT_INS[0].shortcut(Language::English);
        let mut list = vec![user("a"), stock.clone(), user("b"), user("c")];
        drop_last_user_shortcuts(&mut list, 2);
        assert_eq!(list, [user("a"), stock.clone()]);
        // More than there are: only the user's go.
        drop_last_user_shortcuts(&mut list, 5);
        assert_eq!(list, [stock]);
    }

    #[test]
    fn export_and_import_round_trip() {
        let language = Language::English;
        let mut set = SearchShortcuts::stock(language);
        set.remove("builtin.reddit");
        let mut scoped = draft("Jira", "j", "https://jira.example/?q=%s");
        scoped.containers = Some(vec![WORK.into(), SHARED_SCOPE.into()]);
        set.add(&scoped, HOME).unwrap();
        set.set_enabled("builtin.mdn", false).unwrap();
        let text = set.export();
        assert!(text.contains(r#""kind": "wong-search-shortcuts""#));
        assert!(text.contains(r#""version": 1"#));
        // Into the set it came from: every entry updates itself.
        let outcome = import(&text, &set, &[WORK.to_string()], language, &mut counter()).unwrap();
        assert_eq!(outcome.shortcuts, set);
        assert_eq!(outcome.updated, set.list.len());
        assert_eq!(outcome.added, 0);
        assert!(outcome.skipped.is_empty());
        assert!(outcome.switched_off.is_empty());
        // Into the stock set: the same shortcuts, but a merge deletes
        // nothing, so Reddit (deleted in the file) stays.
        let stock = SearchShortcuts::stock(language);
        let outcome = import(&text, &stock, &[WORK.to_string()], language, &mut counter()).unwrap();
        assert!(outcome.shortcuts.get("builtin.reddit").is_some());
        assert!(outcome.shortcuts.deleted_built_ins.is_empty());
        assert!(!outcome.shortcuts.get("builtin.mdn").unwrap().enabled);
        assert_eq!(
            outcome.shortcuts.get(&format!("user.{HOME}")),
            set.get(&format!("user.{HOME}"))
        );
        assert_eq!((outcome.added, outcome.updated), (1, set.list.len() - 1));
    }

    #[test]
    fn an_imported_file_is_checked_entry_by_entry() {
        let text = format!(
            r#"{{"kind":"wong-search-shortcuts","version":1,"shortcuts":[
                {{"name":"Good","trigger":"!good","url":"https://good.example/?q=%s"}},
                {{"name":"Plain","trigger":"p","url":"http://plain.example/?q=%s"}},
                {{"name":"No place","trigger":"np","url":"https://np.example/"}},
                {{"name":"Host","trigger":"h","url":"https://%s.example/"}},
                {{"name":"Spaced","trigger":"a b","url":"https://s.example/?q=%s"}},
                {{"name":"Long","trigger":"abcdefghijklmnopqrstuvwxyz","url":"https://l.example/?q=%s"}},
                {{"trigger":"x","url":"https://x.example/?q=%s"}},
                42,
                {{"name":"Elsewhere","trigger":"e","url":"https://e.example/?q=%s","containers":["{HOME}"]}},
                {{"name":"Here","trigger":"here","url":"https://h.example/?q=%s","containers":["{HOME}","{WORK}"]}},
                {{"id":"builtin.future","name":"Future","trigger":"fu","url":"https://f.example/?q=%s"}},
                {{"id":"user.{WORK}","name":"Wiki","trigger":"W","url":"https://wiki.example/?q=%s"}},
                {{"id":"user.{WORK}","name":"Again","trigger":"ag","url":"https://ag.example/?q=%s"}},
                {{"name":"Second wiki","trigger":"w","url":"https://wiki2.example/?q=%s"}}
            ]}}"#
        );
        let outcome = import(
            &text,
            &SearchShortcuts::stock(Language::English),
            &[WORK.to_string()],
            Language::English,
            &mut counter(),
        )
        .unwrap();
        let skipped: Vec<(String, &EntryProblem)> = outcome
            .skipped
            .iter()
            .map(|entry| {
                let label = entry
                    .name
                    .clone()
                    .unwrap_or_else(|| entry.position.to_string());
                (label, &entry.problem)
            })
            .collect();
        let skipped: Vec<(&str, &EntryProblem)> = skipped
            .iter()
            .map(|(label, problem)| (label.as_str(), *problem))
            .collect();
        assert_eq!(
            skipped,
            [
                (
                    "Plain",
                    &EntryProblem::Invalid(ShortcutProblem::Address(
                        EngineProblem::AddressNotHttps
                    ))
                ),
                (
                    "No place",
                    &EntryProblem::Invalid(ShortcutProblem::Address(
                        EngineProblem::PlaceholderMissing
                    ))
                ),
                (
                    "Host",
                    &EntryProblem::Invalid(ShortcutProblem::Address(
                        EngineProblem::PlaceholderInHost
                    ))
                ),
                (
                    "Spaced",
                    &EntryProblem::Invalid(ShortcutProblem::TriggerMalformed)
                ),
                (
                    "Long",
                    &EntryProblem::Invalid(ShortcutProblem::TriggerMalformed)
                ),
                ("7", &EntryProblem::Malformed),
                ("8", &EntryProblem::Malformed),
                ("Elsewhere", &EntryProblem::NoKnownContainer),
            ]
        );
        assert_eq!(outcome.imported(), 6);
        // "Wiki" replaces the built-in Wikipedia by its trigger; the other
        // five are new.
        assert_eq!((outcome.added, outcome.updated), (5, 1));
        let set = &outcome.shortcuts;
        let here = set
            .list
            .iter()
            .find(|shortcut| shortcut.name == "Here")
            .unwrap();
        assert_eq!(here.containers, Some(vec![WORK.to_string()]));
        // An unknown built-in id and a repeated id get new ids.
        let future = set
            .list
            .iter()
            .find(|shortcut| shortcut.name == "Future")
            .unwrap();
        assert!(is_user_id(&future.id));
        let again = set
            .list
            .iter()
            .find(|shortcut| shortcut.name == "Again")
            .unwrap();
        assert!(is_user_id(&again.id) && again.id != format!("user.{WORK}"));
        // "Wiki" took Wikipedia's place (first) and its trigger; the
        // second "w" could replace nothing more, so it is added and
        // switched off, and reported.
        assert_eq!(set.list[0].name, "Wiki");
        assert_eq!(outcome.switched_off, ["Second wiki"]);
        assert!(set.get("builtin.wikipedia").is_none());
        assert_eq!(set.deleted_built_ins, ["builtin.wikipedia"]);
        // The current shortcuts the file did not touch stay.
        assert!(set.get("builtin.youtube").is_some());
    }

    #[test]
    fn files_that_are_not_shortcut_files_are_refused() {
        let mut uuid = counter();
        let current = SearchShortcuts::stock(Language::English);
        let mut read =
            |text: &str| import(text, &current, &[], Language::English, &mut uuid).map(|_| ());
        assert_eq!(read("not json"), Err(FileProblem::NotShortcutsFile));
        assert_eq!(
            read(r#"{"kind":"wong-shortcuts","version":1,"shortcuts":[]}"#),
            Err(FileProblem::NotShortcutsFile)
        );
        assert_eq!(
            read(r#"{"kind":"wong-search-shortcuts","version":2,"shortcuts":[]}"#),
            Err(FileProblem::NewerVersion)
        );
        assert_eq!(
            read(r#"{"kind":"wong-search-shortcuts","shortcuts":[]}"#),
            Err(FileProblem::NotShortcutsFile)
        );
        assert_eq!(
            read(r#"{"kind":"wong-search-shortcuts","version":1,"shortcuts":[]}"#),
            Ok(())
        );
    }

    #[test]
    fn an_imported_file_is_cut_at_the_limit() {
        let entries: Vec<String> = (0..SHORTCUT_LIMIT + 3)
            .map(|index| {
                format!(
                    r#"{{"name":"S{index}","trigger":"s{index}","url":"https://s.example/?q=%s"}}"#
                )
            })
            .collect();
        let text = format!(
            r#"{{"kind":"wong-search-shortcuts","version":1,"shortcuts":[{}]}}"#,
            entries.join(",")
        );
        let current = SearchShortcuts::stock(Language::English);
        let outcome = import(&text, &current, &[], Language::English, &mut counter()).unwrap();
        // The file is read up to the limit (3 left out), and the merged set
        // holds at most the limit: the built-ins already take some room.
        let room = SHORTCUT_LIMIT - BUILT_INS.len();
        assert_eq!(outcome.added, room);
        assert_eq!(outcome.skipped.len(), 3 + BUILT_INS.len());
        assert!(
            outcome
                .skipped
                .iter()
                .all(|entry| entry.problem == EntryProblem::TooMany)
        );
        // Reported in file order: the first left out follows the last added.
        assert_eq!(outcome.skipped[0].position, room + 1);
        assert_eq!(outcome.shortcuts.list.len(), SHORTCUT_LIMIT);
    }

    /// An export file holding `entries` (JSON objects), for the merge tests.
    fn file_of(entries: &[String]) -> String {
        format!(
            r#"{{"kind":"wong-search-shortcuts","version":1,"shortcuts":[{}]}}"#,
            entries.join(",")
        )
    }

    /// `current` with `entries` merged in, every container known.
    fn merged(current: &SearchShortcuts, entries: &[String]) -> ImportOutcome {
        import(
            &file_of(entries),
            current,
            &[WORK.to_string(), HOME.to_string()],
            Language::English,
            &mut counter(),
        )
        .unwrap()
    }

    #[test]
    fn an_import_with_a_known_id_updates_that_shortcut_in_place() {
        let mut current = SearchShortcuts::stock(Language::English);
        current
            .add(&draft("Jira", "j", "https://jira.example/?q=%s"), HOME)
            .unwrap();
        let jira_id = format!("user.{HOME}");
        let outcome = merged(
            &current,
            &[
                format!(
                    r#"{{"id":"{jira_id}","name":"Jira Cloud","trigger":"jc","url":"https://cloud.example/?q=%s","enabled":false,"containers":["{WORK}"]}}"#
                ),
                r#"{"id":"builtin.youtube","name":"YouTube","trigger":"yt","url":"https://yt.example/?q=%s"}"#.to_string(),
            ],
        );
        assert_eq!((outcome.added, outcome.updated), (0, 2));
        let set = &outcome.shortcuts;
        assert_eq!(set.list.len(), current.list.len());
        // Same places, the file's fields.
        let jira_place = current.list.iter().position(|s| s.id == jira_id).unwrap();
        let jira = &set.list[jira_place];
        assert_eq!(jira.id, jira_id);
        assert_eq!(
            (jira.name.as_str(), jira.trigger.as_str(), jira.enabled),
            ("Jira Cloud", "jc", false)
        );
        assert_eq!(jira.containers, Some(vec![WORK.to_string()]));
        let youtube_place = current
            .list
            .iter()
            .position(|s| s.id == "builtin.youtube")
            .unwrap();
        assert_eq!(set.list[youtube_place].url, "https://yt.example/?q=%s");
        // Everything the file did not name is as it was.
        for (before, after) in current.list.iter().zip(&set.list) {
            if before.id != jira_id && before.id != "builtin.youtube" {
                assert_eq!(before, after);
            }
        }
    }

    #[test]
    fn an_import_with_a_known_trigger_replaces_that_shortcut() {
        let current = SearchShortcuts::stock(Language::English);
        let outcome = merged(
            &current,
            &[
                r#"{"name":"Wiki mirror","trigger":"!W","url":"https://mirror.example/?q=%s"}"#
                    .to_string(),
            ],
        );
        assert_eq!((outcome.added, outcome.updated), (0, 1));
        let mut set = outcome.shortcuts;
        // It takes Wikipedia's place and keeps its own (new) id.
        assert_eq!(set.list[0].name, "Wiki mirror");
        assert!(is_user_id(&set.list[0].id));
        assert_eq!(set.list.len(), current.list.len());
        assert_eq!(
            engines_for(&set, &WindowScope::Shared).plan("!w rust").url,
            "https://mirror.example/?q=rust"
        );
        // The replaced built-in counts as deleted: Restore Defaults brings
        // it back, switched off while the import holds its trigger.
        assert_eq!(set.deleted_built_ins, ["builtin.wikipedia"]);
        set.restore_defaults(Language::English);
        assert!(!set.get("builtin.wikipedia").unwrap().enabled);
        assert!(
            set.list
                .iter()
                .any(|s| s.name == "Wiki mirror" && s.enabled)
        );
    }

    #[test]
    fn a_trigger_match_prefers_the_shortcut_that_is_on() {
        // Wikipedia is off; the user's own "w" answers.
        let keywords = [LegacyKeyword {
            engine_name: "Wiki".into(),
            address: "https://wiki.example/?q=%s".into(),
            keyword: "w".into(),
        }];
        let current = SearchShortcuts::migrated(&keywords, Language::English, &mut counter());
        let outcome = merged(
            &current,
            &[
                r#"{"name":"New wiki","trigger":"w","url":"https://new.example/?q=%s"}"#
                    .to_string(),
            ],
        );
        let set = &outcome.shortcuts;
        assert!(set.list.iter().all(|s| s.name != "Wiki"));
        assert!(set.list.iter().any(|s| s.name == "New wiki" && s.enabled));
        // The built-in was not the one replaced: still there, still off.
        assert!(!set.get("builtin.wikipedia").unwrap().enabled);
        assert!(set.deleted_built_ins.is_empty());
    }

    #[test]
    fn a_trigger_in_containers_that_never_meet_is_added_beside() {
        let mut current = SearchShortcuts::stock(Language::English);
        let mut work_docs = draft("Docs", "d", "https://work.example/?q=%s");
        work_docs.containers = Some(vec![WORK.into()]);
        current.add(&work_docs, WORK).unwrap();
        let outcome = merged(
            &current,
            &[format!(
                r#"{{"name":"Home docs","trigger":"d","url":"https://home.example/?q=%s","containers":["{HOME}"]}}"#
            )],
        );
        assert_eq!((outcome.added, outcome.updated), (1, 0));
        let set = &outcome.shortcuts;
        assert!(set.get(&format!("user.{WORK}")).unwrap().enabled);
        assert!(set.list.iter().any(|s| s.name == "Home docs" && s.enabled));
        assert!(outcome.switched_off.is_empty());
    }

    #[test]
    fn an_import_never_deletes_and_reports_what_it_switches_off() {
        let mut current = SearchShortcuts::stock(Language::English);
        current
            .add(&draft("Early", "e", "https://early.example/?q=%s"), WORK)
            .unwrap();
        current
            .add(&draft("Mine", "m", "https://mine.example/?q=%s"), HOME)
            .unwrap();
        // The file deletes YouTube and moves "Early" onto "m".
        let text = format!(
            r#"{{"kind":"wong-search-shortcuts","version":1,"shortcuts":[
                {{"id":"user.{WORK}","name":"Early","trigger":"m","url":"https://early.example/?q=%s"}}
            ],"deleted_built_ins":["builtin.youtube"]}}"#
        );
        let outcome = import(&text, &current, &[], Language::English, &mut counter()).unwrap();
        let set = &outcome.shortcuts;
        assert!(set.get("builtin.youtube").is_some());
        assert!(set.deleted_built_ins.is_empty());
        assert_eq!(set.list.len(), current.list.len());
        // "Early" comes first in the list, so it keeps "m"; the current
        // "Mine" is switched off, and the report names it.
        assert!(set.get(&format!("user.{WORK}")).unwrap().enabled);
        assert!(!set.get(&format!("user.{HOME}")).unwrap().enabled);
        assert_eq!(outcome.switched_off, ["Mine"]);
    }

    #[test]
    fn a_bare_keyword_is_not_a_shortcut_but_its_migrated_bang_is() {
        // Decision 63/1: only `!trigger` calls a shortcut.
        let keywords = [LegacyKeyword {
            engine_name: "Wiki".into(),
            address: "https://wiki.example/?q=%s".into(),
            keyword: "w".into(),
        }];
        let set = SearchShortcuts::migrated(&keywords, Language::English, &mut counter());
        let engines = engines_for(&set, &WindowScope::Shared);
        let bare = engines.plan("w rust");
        assert_eq!(bare.engine_name, "DuckDuckGo");
        assert!(bare.url.contains("w%20rust"), "{}", bare.url);
        assert!(find_bang("w rust", &set.active_for(&WindowScope::Shared)).is_none());
        let bang = engines.plan("!w rust");
        assert_eq!(bang.engine_name, "Wiki");
        assert_eq!(bang.url, "https://wiki.example/?q=rust");
    }

    #[test]
    fn triggers_are_normalized() {
        assert_eq!(normalized_trigger("!W"), Some("w".into()));
        assert_eq!(normalized_trigger(" so "), Some("so".into()));
        assert_eq!(normalized_trigger("Çay"), Some("çay".into()));
        assert_eq!(normalized_trigger("!"), None);
        assert_eq!(normalized_trigger("!!w"), None);
    }
}
