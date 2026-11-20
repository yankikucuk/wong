//! The password generator (project decision 80, 7A; ADR 0048, "Phase 2:
//! the generator").
//!
//! The default is 24 letters and digits in four readable groups joined
//! by dashes, `qetXa7-mobNa4-kirWu9-tazLe2`: each group alternates
//! consonants and vowels so it can be read out, carries one capital and
//! ends in a digit. With groups off, every character is drawn from the
//! whole alphabet instead.
//!
//! Two rules keep it honest:
//!
//! - **No bias.** Every character is picked with [`uniform_index`], which
//!   draws 32 random bits and throws away the values that would favour the
//!   low indices (rejection sampling), so each choice is exactly uniform.
//!   The bits come from a [`RandomSource`]; the app's is
//!   `SecRandomCopyBytes` (`services::passwords::random`).
//! - **Known strength.** A [`Recipe`] says what each position may hold, so
//!   its entropy is computed, not guessed ([`Recipe::entropy_bits`]): the
//!   sum of each position's choices for a grouped recipe, and an exact
//!   count by inclusion and exclusion for a random one with required
//!   character classes.
//!
//! Site rules (`maxlength`, `minlength`, a simple `pattern` and Apple's
//! `passwordrules`) are turned into a recipe by [`plan`]; when they cannot
//! be met, it falls back and says why ([`PlanNote`]).

use std::collections::BTreeSet;

use super::password_rules::{LENGTH_LIMIT, PasswordRules, PatternRule};
use super::secret::Secret;

/// Consonants of the readable groups: no `l` (reads as `1` or `I`) and no
/// `y` (a vowel in some languages, which spoils the rhythm).
pub const CONSONANTS: &str = "bcdfghjkmnpqrstvwxz";
/// Vowels of the readable groups, lower case only (`O` reads as `0`).
pub const VOWELS: &str = "aeiou";
/// Digits that end a readable group: no `0` or `1`, which read as `o`
/// and `i`.
pub const GROUP_DIGITS: &str = "23456789";
/// Symbols wong adds when the user asks for symbols. No dash (it joins
/// groups), no quotes, brackets or backslash, which some sites mishandle.
pub const SYMBOLS: &str = "!#$%&*+.:=?@_~";
/// What joins the readable groups.
pub const GROUP_SEPARATOR: char = '-';
/// The longest a readable group is.
pub const GROUP_SIZE: usize = 6;

/// The lower-case letters a random run draws from (the readable groups
/// use their own, smaller sets without look-alikes).
pub const LOWERCASE: &str = "abcdefghijklmnopqrstuvwxyz";
/// The capitals a random run draws from.
pub const UPPERCASE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
/// The digits a random run draws from.
pub const DIGITS: &str = "0123456789";

/// The entropy a generated password should have: readable groups are kept
/// only while they reach it, and the menu says so when a password falls
/// under it (security review L2).
pub const STRONG_BITS: f64 = 80.0;

/// How many times a random recipe is drawn again before its rules are
/// taken to be impossible.
const ATTEMPTS: usize = 1000;

/// A set of characters one position draws from, kept sorted so the same
/// set always maps an index to the same character.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CharacterSet(BTreeSet<char>);

impl CharacterSet {
    /// The set of the characters in `characters`.
    pub fn of(characters: &str) -> CharacterSet {
        CharacterSet(characters.chars().collect())
    }

    /// How many characters a position drawn from this set can be.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the set has no character (a rule nothing can meet).
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether `character` is in the set.
    pub fn contains(&self, character: char) -> bool {
        self.0.contains(&character)
    }

    /// The character at `index` in sorted order.
    fn nth(&self, index: usize) -> Option<char> {
        self.0.iter().nth(index).copied()
    }

    /// Every character of either set.
    pub fn union(&self, other: &CharacterSet) -> CharacterSet {
        CharacterSet(self.0.union(&other.0).copied().collect())
    }

    /// The characters both sets hold.
    pub fn intersection(&self, other: &CharacterSet) -> CharacterSet {
        CharacterSet(self.0.intersection(&other.0).copied().collect())
    }

    /// Whether every character of `other` is in this set.
    pub fn contains_all(&self, other: &CharacterSet) -> bool {
        other.0.is_subset(&self.0)
    }

    /// Whether the two sets share a character.
    pub fn meets(&self, other: &CharacterSet) -> bool {
        !self.0.is_disjoint(&other.0)
    }
}

/// What the generator was asked for in Settings > Passwords.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeneratorSettings {
    /// Letters, digits and symbols, not counting the dashes between
    /// groups.
    pub length: usize,
    /// Readable groups joined by dashes, or one random run.
    pub groups: bool,
    /// Adds [`SYMBOLS`].
    pub symbols: bool,
}

impl GeneratorSettings {
    /// The shortest length Settings offers (decision 80, 7A).
    pub const MINIMUM_LENGTH: usize = 12;
    /// The longest length Settings offers (decision 80, 7A).
    pub const MAXIMUM_LENGTH: usize = 64;
    /// Decision 80, 7A.
    pub const DEFAULT: GeneratorSettings = GeneratorSettings {
        length: 24,
        groups: true,
        symbols: false,
    };

    /// The settings with the length kept inside the allowed range.
    pub fn clamped(self) -> GeneratorSettings {
        GeneratorSettings {
            length: self
                .length
                .clamp(Self::MINIMUM_LENGTH, Self::MAXIMUM_LENGTH),
            ..self
        }
    }

    /// The setting's stored text: `length:groups:symbols`, the switches
    /// as 1 or 0 (`24:1:0`).
    pub fn code(self) -> String {
        format!(
            "{}:{}:{}",
            self.length,
            u8::from(self.groups),
            u8::from(self.symbols)
        )
    }

    /// A stored text read back; `None` for anything [`Self::code`] does not
    /// write, and the caller uses [`Self::DEFAULT`]. The length is kept
    /// inside the allowed range.
    pub fn from_code(code: &str) -> Option<GeneratorSettings> {
        let mut parts = code.split(':');
        // Digits only, as [`Self::code`] writes it: Rust's integer parser
        // would also take a leading `+`.
        let length_text = parts.next()?;
        if length_text.is_empty() || !length_text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let length = length_text.parse().ok()?;
        let switch = |part: Option<&str>| match part {
            Some("1") => Some(true),
            Some("0") => Some(false),
            _ => None,
        };
        let groups = switch(parts.next())?;
        let symbols = switch(parts.next())?;
        if parts.next().is_some() {
            return None;
        }
        Some(
            GeneratorSettings {
                length,
                groups,
                symbols,
            }
            .clamped(),
        )
    }
}

impl Default for GeneratorSettings {
    fn default() -> GeneratorSettings {
        GeneratorSettings::DEFAULT
    }
}

/// What a password is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recipe {
    /// One set per position; a set of one character is a fixed one (the
    /// dash between groups).
    Template(Vec<CharacterSet>),
    /// `length` characters from `alphabet`, at least one of each set in
    /// `required`, and never more than `max_consecutive` equal characters
    /// in a row.
    Random {
        length: usize,
        alphabet: CharacterSet,
        required: Vec<CharacterSet>,
        max_consecutive: Option<usize>,
    },
}

/// Why no password came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerateError {
    /// The random source failed.
    Random,
    /// The recipe cannot be met (an empty set, more required sets than
    /// characters, or no draw passed its rules).
    Impossible,
}

/// A source of random bytes.
pub trait RandomSource {
    /// Fills `bytes` with random bytes, or fails.
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), GenerateError>;
}

/// A uniformly chosen number below `bound` (at least 1, at most 2^16).
///
/// 32 random bits are drawn; values at or above the largest multiple of
/// `bound` that fits in 32 bits are thrown away, so every remainder is
/// equally likely (no modulo bias). With `bound` at most 2^16, fewer than
/// one draw in 65,536 is thrown away; a source that keeps producing such
/// values (a broken one) fails after 64 draws.
pub fn uniform_index(source: &mut dyn RandomSource, bound: usize) -> Result<usize, GenerateError> {
    let bound = u32::try_from(bound)
        .ok()
        .filter(|bound| (1..=1 << 16).contains(bound))
        .ok_or(GenerateError::Impossible)?;
    let accepted_below = (u32::MAX / bound) * bound;
    for _ in 0..64 {
        let mut bytes = [0u8; 4];
        source.fill(&mut bytes)?;
        let value = u32::from_le_bytes(bytes);
        if value < accepted_below {
            // A u32 remainder always fits a usize on the platforms wong
            // runs on.
            return usize::try_from(value % bound).map_err(|_| GenerateError::Impossible);
        }
    }
    Err(GenerateError::Random)
}

impl Recipe {
    /// The recipe of `settings` with no site rules. Readable groups only
    /// while they reach [`STRONG_BITS`] (from 24 characters); a shorter
    /// length gets random letters and digits, which carry more per
    /// character.
    pub fn from_settings(settings: GeneratorSettings) -> Recipe {
        let settings = settings.clamped();
        let grouped = Recipe::Template(grouped_template(settings.length, settings.symbols));
        if settings.groups && grouped.entropy_bits() >= STRONG_BITS {
            grouped
        } else {
            let (alphabet, required) = default_classes(settings.symbols);
            Recipe::Random {
                length: settings.length,
                alphabet,
                required,
                max_consecutive: None,
            }
        }
    }

    /// The number of characters a password of this recipe has.
    pub fn length(&self) -> usize {
        match self {
            Recipe::Template(slots) => slots.len(),
            Recipe::Random { length, .. } => *length,
        }
    }

    /// One password.
    pub fn generate(&self, source: &mut dyn RandomSource) -> Result<String, GenerateError> {
        match self {
            Recipe::Template(slots) => draw_slots(slots, source),
            Recipe::Random {
                length,
                alphabet,
                required,
                max_consecutive,
            } => {
                if !self.is_possible() {
                    return Err(GenerateError::Impossible);
                }
                let slots = vec![alphabet.clone(); *length];
                for _ in 0..ATTEMPTS {
                    let password = draw_slots(&slots, source)?;
                    if meets_rules(&password, required, *max_consecutive) {
                        return Ok(password);
                    }
                }
                Err(GenerateError::Impossible)
            }
        }
    }

    /// Whether the recipe can produce anything at all.
    fn is_possible(&self) -> bool {
        match self {
            Recipe::Template(slots) => slots.iter().all(|slot| !slot.is_empty()),
            Recipe::Random {
                length,
                alphabet,
                required,
                max_consecutive,
            } => {
                *length > 0
                    && !alphabet.is_empty()
                    && required.len() <= *length
                    && required.iter().all(|set| alphabet.meets(set))
                    && max_consecutive.is_none_or(|most| most > 0)
                    && !(max_consecutive == &Some(1) && alphabet.len() < 2 && *length > 1)
            }
        }
    }

    /// The entropy of a password of this recipe, in bits: the base-2
    /// logarithm of how many passwords it can produce, each equally
    /// likely.
    ///
    /// For a template, the sum over positions. For a random recipe, the
    /// passwords with at least one character of every required set are
    /// counted exactly by inclusion and exclusion; a `max_consecutive`
    /// rule removes a few more, which this does not subtract (with two or
    /// more allowed in a row it changes the result by a fraction of a
    /// bit).
    pub fn entropy_bits(&self) -> f64 {
        match self {
            Recipe::Template(slots) => slots.iter().map(|slot| (slot.len() as f64).log2()).sum(),
            Recipe::Random {
                length,
                alphabet,
                required,
                ..
            } => random_entropy_bits(*length, alphabet, required),
        }
    }
}

/// The alphabet and required classes of a random password: lower case,
/// upper case and digits, plus symbols when asked for.
pub fn default_classes(symbols: bool) -> (CharacterSet, Vec<CharacterSet>) {
    let mut required = vec![
        CharacterSet::of(LOWERCASE),
        CharacterSet::of(UPPERCASE),
        CharacterSet::of(DIGITS),
    ];
    if symbols {
        required.push(CharacterSet::of(SYMBOLS));
    }
    let alphabet = required
        .iter()
        .fold(CharacterSet::default(), |all, set| all.union(set));
    (alphabet, required)
}

/// The positions of `characters` letters and digits in readable groups
/// of at most [`GROUP_SIZE`], as even as can be, joined by dashes.
///
/// A group of six is consonant, vowel, consonant, Capital, vowel, digit
/// (`mobNa4`); shorter groups drop vowels and consonants from the middle
/// (`qetX7`, `teX7`). With symbols, every second group ends in a symbol
/// instead of a digit, so the password holds both.
pub fn grouped_template(characters: usize, symbols: bool) -> Vec<CharacterSet> {
    let groups = characters.div_ceil(GROUP_SIZE).max(1);
    let base = characters / groups;
    let longer = characters % groups;
    let mut slots = Vec::new();
    for group in 0..groups {
        if group > 0 {
            slots.push(CharacterSet::of(&GROUP_SEPARATOR.to_string()));
        }
        let size = base + usize::from(group < longer);
        let last = if symbols && group % 2 == 1 {
            CharacterSet::of(SYMBOLS)
        } else {
            CharacterSet::of(GROUP_DIGITS)
        };
        slots.extend(group_slots(size, last));
    }
    slots
}

/// One readable group of `size` positions ending in `last`.
fn group_slots(size: usize, last: CharacterSet) -> Vec<CharacterSet> {
    let consonant = CharacterSet::of(CONSONANTS);
    let capital = CharacterSet::of(&CONSONANTS.to_ascii_uppercase());
    let vowel = CharacterSet::of(VOWELS);
    let pattern: Vec<&CharacterSet> = match size {
        0 => vec![],
        1 => vec![&last],
        2 => vec![&capital, &last],
        3 => vec![&consonant, &capital, &last],
        4 => vec![&consonant, &vowel, &capital, &last],
        5 => vec![&consonant, &vowel, &consonant, &capital, &last],
        _ => vec![&consonant, &vowel, &consonant, &capital, &vowel, &last],
    };
    pattern.into_iter().cloned().collect()
}

/// How many characters a grouped password of `characters` letters and
/// digits has with its dashes.
pub fn grouped_length(characters: usize) -> usize {
    characters + characters.div_ceil(GROUP_SIZE).max(1) - 1
}

/// One character for each of `slots`, each drawn uniformly from its set.
fn draw_slots(
    slots: &[CharacterSet],
    source: &mut dyn RandomSource,
) -> Result<String, GenerateError> {
    let mut password = String::with_capacity(slots.len());
    for slot in slots {
        let index = uniform_index(source, slot.len())?;
        password.push(slot.nth(index).ok_or(GenerateError::Impossible)?);
    }
    Ok(password)
}

/// Whether `password` has a character of every `required` set and no run
/// of equal characters longer than `max_consecutive`.
pub fn meets_rules(
    password: &str,
    required: &[CharacterSet],
    max_consecutive: Option<usize>,
) -> bool {
    let has_each = required
        .iter()
        .all(|set| password.chars().any(|character| set.contains(character)));
    has_each && max_consecutive.is_none_or(|most| longest_run(password) <= most)
}

/// The longest run of one character repeated.
fn longest_run(password: &str) -> usize {
    let mut longest = 0;
    let mut current = 0;
    let mut previous = None;
    for character in password.chars() {
        current = if previous == Some(character) {
            current + 1
        } else {
            1
        };
        longest = longest.max(current);
        previous = Some(character);
    }
    longest
}

/// The entropy of `length` characters from `alphabet` with every set of
/// `required` present: log2 of
/// Σ over subsets S of `required` of (−1)^|S| · (|alphabet| − |∪S|)^length.
/// More than eight required sets are not expected from any site; past
/// that the count is not refined further (it only gets smaller).
fn random_entropy_bits(length: usize, alphabet: &CharacterSet, required: &[CharacterSet]) -> f64 {
    let required: Vec<CharacterSet> = required
        .iter()
        .take(8)
        .map(|set| set.intersection(alphabet))
        .collect();
    let exponent = i32::try_from(length).unwrap_or(i32::MAX);
    let mut count = 0.0f64;
    for subset in 0u32..(1 << required.len()) {
        let excluded = required
            .iter()
            .enumerate()
            .filter(|(index, _)| subset & (1 << index) != 0)
            .fold(CharacterSet::default(), |all, (_, set)| all.union(set));
        let remaining = (alphabet.len() - excluded.len()) as f64;
        let sign = if subset.count_ones() % 2 == 0 {
            1.0
        } else {
            -1.0
        };
        count += sign * remaining.powi(exponent);
    }
    if count < 1.0 { 0.0 } else { count.log2() }
}

/// A password made for a field, with what the user should know about it.
#[derive(Debug)]
pub struct Generated {
    pub password: Secret,
    /// Its entropy ([`Recipe::entropy_bits`]).
    pub bits: f64,
    pub note: Option<PlanNote>,
}

/// A new password for a field with `site` rules, from `settings`, drawn
/// from `source`. When the planned recipe cannot be drawn (rules that
/// looked possible but no draw passed them), the rules are left out as in
/// [`length_only_plan`]. `None` when the site's limits contradict each
/// other or the random source failed.
pub fn generate_for(
    settings: GeneratorSettings,
    site: &SiteRules,
    source: &mut dyn RandomSource,
) -> Option<Generated> {
    let Plan::Generate { recipe, note } = plan(settings, site) else {
        return None;
    };
    match recipe.generate(source) {
        Ok(password) => Some(Generated {
            password: Secret::new(password),
            bits: recipe.entropy_bits(),
            note,
        }),
        Err(GenerateError::Random) => None,
        Err(GenerateError::Impossible) => {
            let Plan::Generate { recipe, note } = length_only_plan(settings, site) else {
                return None;
            };
            let password = recipe.generate(source).ok()?;
            Some(Generated {
                password: Secret::new(password),
                bits: recipe.entropy_bits(),
                note: note.or(Some(PlanNote::RulesIgnored)),
            })
        }
    }
}

/// A site's limits on a new password, as its field states them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiteRules {
    /// The field's `minlength`, when it has one.
    pub min_length: Option<usize>,
    /// The field's `maxlength`, when it has one.
    pub max_length: Option<usize>,
    /// The field's `passwordrules`, parsed.
    pub password_rules: Option<PasswordRules>,
    /// The field's `pattern`, when it is one wong understands.
    pub pattern: Option<PatternRule>,
    /// The field has a `pattern` wong could not read: the script checks
    /// the password against it before it fills.
    pub pattern_unreadable: bool,
}

/// What the generator does on a site.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// Generate with this recipe; `note` says what the user should know.
    Generate {
        recipe: Recipe,
        note: Option<PlanNote>,
    },
    /// Nothing can be generated: the site's own limits contradict each
    /// other (a minimum above its maximum).
    Unavailable,
}

/// What the menu tells the user about a generated password.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanNote {
    /// The password, of this many characters, has less than
    /// [`STRONG_BITS`]: the site's limits or the chosen length keep it
    /// short.
    Weak(usize),
    /// The site's `passwordrules` or `pattern` could not be met together;
    /// they were left out, only its length limits are kept. The site may
    /// refuse the password.
    RulesIgnored,
}

/// The recipe for a new password on a site with `site` rules, starting
/// from the user's `settings`.
///
/// 1. The length limits of the field, its `passwordrules` and its pattern
///    are combined; a minimum above the maximum makes the plan
///    [`Plan::Unavailable`].
/// 2. The readable groups are kept when everything they can hold is
///    allowed, every required set is sure to be met, the dashes still fit
///    the maximum, and they reach [`STRONG_BITS`].
/// 3. Otherwise a random recipe draws from the user's classes that the
///    site allows, adding each required set the site insists on.
/// 4. When that cannot be met, the rules (not the length limits) are left
///    out and the user is told ([`PlanNote::RulesIgnored`]).
pub fn plan(settings: GeneratorSettings, site: &SiteRules) -> Plan {
    let settings = settings.clamped();
    if *site == SiteRules::default() {
        // A field without limits gets the user's recipe as it is.
        let recipe = Recipe::from_settings(settings);
        let note = strength_note(&recipe);
        return Plan::Generate { recipe, note };
    }
    let rules = site.password_rules.as_ref();
    let pattern = site.pattern.as_ref();
    let Some((minimum, maximum)) = length_bounds(settings, site, rules, pattern) else {
        return length_only_plan(settings, site);
    };
    let allowed = allowed_alphabet(rules, pattern);
    let required: Vec<CharacterSet> = rules
        .map(|rules| rules.required.clone())
        .unwrap_or_default();
    let max_consecutive = rules.and_then(|rules| rules.max_consecutive);
    if settings.groups
        && let Some(recipe) =
            grouped_recipe(settings, minimum, maximum, allowed.as_ref(), &required)
    {
        let note = strength_note(&recipe);
        return Plan::Generate { recipe, note };
    }
    let recipe = random_recipe(
        settings,
        minimum,
        maximum,
        allowed.as_ref(),
        &required,
        max_consecutive,
    );
    match recipe {
        Some(recipe) if recipe.is_possible() => {
            let note = strength_note(&recipe);
            Plan::Generate { recipe, note }
        }
        _ => length_only_plan(settings, site),
    }
}

/// The plan with the site's `passwordrules` and pattern left out, keeping
/// only the field's own length limits: the fallback when the rules cannot
/// be met, also when a recipe that looked possible fails to draw.
pub fn length_only_plan(settings: GeneratorSettings, site: &SiteRules) -> Plan {
    let had_rules = site.password_rules.is_some() || site.pattern.is_some();
    let plain = SiteRules {
        min_length: site.min_length,
        max_length: site.max_length,
        ..SiteRules::default()
    };
    if had_rules {
        return match plan(settings, &plain) {
            // That the rules were left out matters more than a short
            // length, which the length limits alone would also give.
            Plan::Generate { recipe, .. } => Plan::Generate {
                recipe,
                note: Some(PlanNote::RulesIgnored),
            },
            Plan::Unavailable => Plan::Unavailable,
        };
    }
    let Some((minimum, maximum)) = length_bounds(settings, &plain, None, None) else {
        return Plan::Unavailable;
    };
    match random_recipe(settings, minimum, maximum, None, &[], None) {
        Some(recipe) if recipe.is_possible() => {
            let note = strength_note(&recipe);
            Plan::Generate { recipe, note }
        }
        _ => Plan::Unavailable,
    }
}

/// The shortest and longest password every limit allows, or `None` when
/// they contradict each other. Both are cut to [`LENGTH_LIMIT`] (security
/// review M2); without any maximum, the longer of the minimum and the
/// user's length (with the dashes of readable groups) is the maximum,
/// never an unbounded one.
fn length_bounds(
    settings: GeneratorSettings,
    site: &SiteRules,
    rules: Option<&PasswordRules>,
    pattern: Option<&PatternRule>,
) -> Option<(usize, usize)> {
    let minimum = [
        site.min_length,
        rules.and_then(|rules| rules.min_length),
        pattern.map(|pattern| pattern.min_length),
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or(1)
    .clamp(1, LENGTH_LIMIT);
    let maximum = [
        site.max_length,
        rules.and_then(|rules| rules.max_length),
        pattern.and_then(|pattern| pattern.max_length),
    ]
    .into_iter()
    .flatten()
    .min()
    // The user's length with room for the dashes of readable groups.
    .unwrap_or_else(|| minimum.max(grouped_length(settings.length)))
    .min(LENGTH_LIMIT);
    (minimum <= maximum).then_some((minimum, maximum))
}

/// The characters the site allows, or `None` when it says nothing.
fn allowed_alphabet(
    rules: Option<&PasswordRules>,
    pattern: Option<&PatternRule>,
) -> Option<CharacterSet> {
    let from_rules = rules.map(PasswordRules::allowed_characters);
    let from_pattern = pattern.and_then(|pattern| pattern.alphabet.clone());
    match (from_rules, from_pattern) {
        (Some(rules), Some(pattern)) => Some(rules.intersection(&pattern)),
        (rules, pattern) => rules.or(pattern),
    }
}

/// [`PlanNote::Weak`] when `recipe` has less than [`STRONG_BITS`].
fn strength_note(recipe: &Recipe) -> Option<PlanNote> {
    (recipe.entropy_bits() < STRONG_BITS).then_some(PlanNote::Weak(recipe.length()))
}

/// The readable groups, when the site allows them and they reach
/// [`STRONG_BITS`].
fn grouped_recipe(
    settings: GeneratorSettings,
    minimum: usize,
    maximum: usize,
    allowed: Option<&CharacterSet>,
    required: &[CharacterSet],
) -> Option<Recipe> {
    let mut characters = settings.length;
    while characters > 0 && grouped_length(characters) > maximum {
        characters -= 1;
    }
    while grouped_length(characters) < minimum && characters < GeneratorSettings::MAXIMUM_LENGTH {
        characters += 1;
    }
    let total = grouped_length(characters);
    if characters < GeneratorSettings::MINIMUM_LENGTH || total < minimum || total > maximum {
        return None;
    }
    let slots = grouped_template(characters, settings.symbols);
    let everything_allowed =
        allowed.is_none_or(|allowed| slots.iter().all(|slot| allowed.contains_all(slot)));
    // A required set is sure to be met when some position always draws
    // from inside it.
    let requirements_met = required
        .iter()
        .all(|set| slots.iter().any(|slot| set.contains_all(slot)));
    let recipe = Recipe::Template(slots);
    let strong = recipe.entropy_bits() >= STRONG_BITS;
    (everything_allowed && requirements_met && strong).then_some(recipe)
}

/// A random recipe within the site's limits: the user's classes the site
/// allows, plus each set the site requires.
fn random_recipe(
    settings: GeneratorSettings,
    minimum: usize,
    maximum: usize,
    allowed: Option<&CharacterSet>,
    site_required: &[CharacterSet],
    max_consecutive: Option<usize>,
) -> Option<Recipe> {
    let (wanted, wanted_classes) = default_classes(settings.symbols);
    let mut alphabet = match allowed {
        Some(allowed) => wanted.intersection(allowed),
        None => wanted,
    };
    for set in site_required {
        if !alphabet.meets(set) {
            alphabet = alphabet.union(set);
        }
    }
    if alphabet.is_empty() {
        alphabet = allowed.cloned()?;
    }
    let mut required: Vec<CharacterSet> = wanted_classes
        .iter()
        .map(|class| class.intersection(&alphabet))
        .filter(|class| !class.is_empty())
        .collect();
    for set in site_required {
        let set = set.intersection(&alphabet);
        if !set.is_empty() && !required.contains(&set) {
            required.push(set);
        }
    }
    let length = settings.length.clamp(minimum, maximum);
    Some(Recipe::Random {
        length,
        alphabet,
        required,
        max_consecutive,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::passwords::password_rules;

    /// A deterministic source for tests (xorshift64*): not secure, only
    /// repeatable.
    pub struct TestSource(pub u64);

    impl RandomSource for TestSource {
        fn fill(&mut self, bytes: &mut [u8]) -> Result<(), GenerateError> {
            for byte in bytes {
                self.0 ^= self.0 >> 12;
                self.0 ^= self.0 << 25;
                self.0 ^= self.0 >> 27;
                *byte = (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 56) as u8;
            }
            Ok(())
        }
    }

    /// Replays fixed 32-bit values, then fails.
    struct Scripted(Vec<u32>);

    impl RandomSource for Scripted {
        fn fill(&mut self, bytes: &mut [u8]) -> Result<(), GenerateError> {
            if self.0.is_empty() {
                return Err(GenerateError::Random);
            }
            bytes.copy_from_slice(&self.0.remove(0).to_le_bytes());
            Ok(())
        }
    }

    fn generate(recipe: &Recipe, seed: u64) -> String {
        recipe.generate(&mut TestSource(seed)).unwrap()
    }

    #[test]
    fn the_default_is_four_readable_groups_of_six() {
        let recipe = Recipe::from_settings(GeneratorSettings::DEFAULT);
        let password = generate(&recipe, 7);
        let groups: Vec<&str> = password.split('-').collect();
        assert_eq!(groups.len(), 4, "{password}");
        for group in &groups {
            let characters: Vec<char> = group.chars().collect();
            assert_eq!(characters.len(), 6, "{password}");
            assert!(CONSONANTS.contains(characters[0]));
            assert!(VOWELS.contains(characters[1]));
            assert!(characters[3].is_ascii_uppercase());
            assert!(GROUP_DIGITS.contains(characters[5]));
        }
        assert_eq!(password.len(), 27);
        assert!(meets_rules(
            &password,
            &[
                CharacterSet::of(LOWERCASE),
                CharacterSet::of(UPPERCASE),
                CharacterSet::of(DIGITS)
            ],
            Some(1)
        ));
    }

    #[test]
    fn the_default_entropy_is_over_80_bits() {
        let bits = Recipe::from_settings(GeneratorSettings::DEFAULT).entropy_bits();
        // Per group: 19 · 5 · 19 · 19 · 5 · 8 = 1,371,800 choices.
        let expected = 4.0 * 1_371_800f64.log2();
        assert!((bits - expected).abs() < 1e-9, "{bits}");
        assert!(bits > 81.5 && bits < 81.6, "{bits}");
    }

    #[test]
    fn random_entropy_counts_the_required_classes_exactly() {
        // Two characters of "ab" with "a" required: aa, ab, ba (3, not 4).
        let recipe = Recipe::Random {
            length: 2,
            alphabet: CharacterSet::of("ab"),
            required: vec![CharacterSet::of("a")],
            max_consecutive: None,
        };
        assert!((recipe.entropy_bits() - 3f64.log2()).abs() < 1e-12);
        // 24 characters of 62 with three classes required: a hair under
        // 24 · log2(62).
        let plain = Recipe::from_settings(GeneratorSettings {
            groups: false,
            ..GeneratorSettings::DEFAULT
        });
        let bits = plain.entropy_bits();
        let ceiling = 24.0 * 62f64.log2();
        assert!(bits < ceiling && bits > ceiling - 0.1, "{bits}");
    }

    #[test]
    fn every_character_is_drawn_without_bias() {
        // 62 characters, 62,000 draws: each count should be near 1,000.
        // A modulo-biased draw from one byte (256 % 62 = 8) would give
        // the first eight characters about 1,240 each.
        let alphabet = CharacterSet::of(&format!("{LOWERCASE}{UPPERCASE}{DIGITS}"));
        let mut counts = vec![0usize; alphabet.len()];
        let mut source = TestSource(42);
        for _ in 0..62_000 {
            counts[uniform_index(&mut source, alphabet.len()).unwrap()] += 1;
        }
        let expected = 1000.0;
        let chi_square: f64 = counts
            .iter()
            .map(|count| (*count as f64 - expected).powi(2) / expected)
            .sum();
        // 61 degrees of freedom: the 99.9th percentile is about 100.9.
        assert!(chi_square < 100.9, "chi-square {chi_square}");
        assert!(
            counts.iter().all(|count| (850..1150).contains(count)),
            "{counts:?}"
        );
    }

    #[test]
    fn values_that_would_bias_are_thrown_away() {
        // For a bound of 10, values from 4,294,967,290 up are rejected.
        let mut source = Scripted(vec![u32::MAX, 4_294_967_290, 13]);
        assert_eq!(uniform_index(&mut source, 10), Ok(3));
        let mut broken = Scripted(vec![u32::MAX; 64]);
        assert_eq!(uniform_index(&mut broken, 10), Err(GenerateError::Random));
        assert_eq!(
            uniform_index(&mut TestSource(1), 0),
            Err(GenerateError::Impossible)
        );
    }

    #[test]
    fn passwords_differ_and_follow_the_settings() {
        let symbols = Recipe::from_settings(GeneratorSettings {
            length: 30,
            groups: false,
            symbols: true,
        });
        let first = generate(&symbols, 1);
        let second = generate(&symbols, 2);
        assert_ne!(first, second);
        assert_eq!(first.chars().count(), 30);
        assert!(first.chars().any(|character| SYMBOLS.contains(character)));
        let grouped_symbols = Recipe::from_settings(GeneratorSettings {
            symbols: true,
            ..GeneratorSettings::DEFAULT
        });
        let password = generate(&grouped_symbols, 3);
        assert!(
            password
                .chars()
                .any(|character| SYMBOLS.contains(character))
        );
        assert!(
            password
                .chars()
                .any(|character| GROUP_DIGITS.contains(character))
        );
    }

    #[test]
    fn settings_codes_round_trip() {
        let settings = GeneratorSettings {
            length: 40,
            groups: false,
            symbols: true,
        };
        assert_eq!(settings.code(), "40:0:1");
        assert_eq!(GeneratorSettings::from_code("40:0:1"), Some(settings));
        assert_eq!(
            GeneratorSettings::from_code("400:1:0").map(|read| read.length),
            Some(64)
        );
        for broken in [
            "", "24", "24:1", "24:1:2", "x:1:0", "24:1:0:1", "+24:1:0", "-24:1:0", " 24:1:0",
            ":1:0",
        ] {
            assert_eq!(GeneratorSettings::from_code(broken), None, "{broken}");
        }
    }

    #[test]
    fn lengths_are_kept_between_12_and_64() {
        for (asked, expected) in [(5, 12), (12, 12), (40, 40), (100, 64)] {
            let recipe = Recipe::from_settings(GeneratorSettings {
                length: asked,
                groups: false,
                symbols: false,
            });
            assert_eq!(generate(&recipe, 9).len(), expected);
        }
        let grouped = Recipe::from_settings(GeneratorSettings {
            length: 28,
            ..GeneratorSettings::DEFAULT
        });
        let password = generate(&grouped, 4);
        let sizes: Vec<usize> = password.split('-').map(str::len).collect();
        assert_eq!(sizes, [6, 6, 6, 5, 5]);
    }

    #[test]
    fn groups_under_80_bits_give_way_to_random_characters() {
        for length in [12, 16, 20, 23] {
            let recipe = Recipe::from_settings(GeneratorSettings {
                length,
                ..GeneratorSettings::DEFAULT
            });
            assert!(matches!(recipe, Recipe::Random { .. }), "{length}");
            let note = plan(
                GeneratorSettings {
                    length,
                    ..GeneratorSettings::DEFAULT
                },
                &SiteRules::default(),
            );
            let expected_weak = recipe.entropy_bits() < STRONG_BITS;
            assert!(
                matches!(
                    note,
                    Plan::Generate {
                        note: Some(PlanNote::Weak(_)),
                        ..
                    }
                ) == expected_weak,
                "{length}"
            );
        }
        let default = Recipe::from_settings(GeneratorSettings::DEFAULT);
        assert!(matches!(default, Recipe::Template(_)));
        assert!(default.entropy_bits() >= STRONG_BITS);
    }

    #[test]
    fn a_max_length_too_short_for_strong_groups_gives_random_characters() {
        // With maxlength 16 the readable groups would carry about 47 bits;
        // 16 random letters and digits carry 95.
        let site = SiteRules {
            max_length: Some(16),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, note } = plan(GeneratorSettings::DEFAULT, &site) else {
            panic!("a plan");
        };
        assert_eq!(recipe.length(), 16);
        assert!(!generate(&recipe, 5).contains('-'));
        assert!(recipe.entropy_bits() > 90.0);
        assert_eq!(note, None);
        let roomy = SiteRules {
            max_length: Some(30),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, .. } = plan(GeneratorSettings::DEFAULT, &roomy) else {
            panic!("a plan");
        };
        assert!(generate(&recipe, 5).contains('-'), "groups when they fit");
    }

    #[test]
    fn a_short_max_length_is_noted() {
        let site = SiteRules {
            max_length: Some(8),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, note } = plan(GeneratorSettings::DEFAULT, &site) else {
            panic!("a plan");
        };
        assert_eq!(generate(&recipe, 6).len(), 8);
        assert_eq!(note, Some(PlanNote::Weak(8)));
    }

    #[test]
    fn a_min_length_lengthens_the_password() {
        let site = SiteRules {
            min_length: Some(40),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, .. } = plan(GeneratorSettings::DEFAULT, &site) else {
            panic!("a plan");
        };
        assert!(generate(&recipe, 7).len() >= 40);
    }

    #[test]
    fn contradicting_limits_generate_nothing() {
        let site = SiteRules {
            min_length: Some(30),
            max_length: Some(10),
            ..SiteRules::default()
        };
        assert_eq!(plan(GeneratorSettings::DEFAULT, &site), Plan::Unavailable);
    }

    #[test]
    fn password_rules_that_forbid_the_dash_give_a_random_password() {
        let rules = password_rules::parse(
            "required: upper; required: lower; required: digit; maxlength: 16;",
        );
        let site = SiteRules {
            password_rules: Some(rules),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, note } = plan(GeneratorSettings::DEFAULT, &site) else {
            panic!("a plan");
        };
        assert_eq!(note, None);
        let password = generate(&recipe, 8);
        assert_eq!(password.len(), 16);
        assert!(
            password
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        );
    }

    #[test]
    fn password_rules_that_allow_the_groups_keep_them() {
        let rules = password_rules::parse(
            "required: lower; required: upper; required: digit; allowed: [-]; max-consecutive: 2;",
        );
        let site = SiteRules {
            password_rules: Some(rules),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, .. } = plan(GeneratorSettings::DEFAULT, &site) else {
            panic!("a plan");
        };
        assert!(matches!(recipe, Recipe::Template(_)));
    }

    #[test]
    fn a_required_special_character_is_met() {
        let rules = password_rules::parse(
            "minlength: 20; required: lower, upper; required: digit; required: [!@#];",
        );
        let site = SiteRules {
            password_rules: Some(rules),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, note } = plan(GeneratorSettings::DEFAULT, &site) else {
            panic!("a plan");
        };
        assert_eq!(note, None);
        for seed in 1..50 {
            let password = generate(&recipe, seed);
            assert!(password.len() >= 20);
            assert!(
                password.chars().any(|character| "!@#".contains(character)),
                "{password}"
            );
            assert!(password.chars().any(|character| character.is_ascii_digit()));
        }
    }

    #[test]
    fn max_consecutive_is_honoured() {
        let rules = password_rules::parse("allowed: [ab]; max-consecutive: 2; maxlength: 12;");
        let site = SiteRules {
            password_rules: Some(rules),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, .. } = plan(GeneratorSettings::DEFAULT, &site) else {
            panic!("a plan");
        };
        for seed in 1..30 {
            let password = generate(&recipe, seed);
            assert_eq!(password.len(), 12);
            assert!(
                !password.contains("aaa") && !password.contains("bbb"),
                "{password}"
            );
        }
    }

    #[test]
    fn impossible_rules_fall_back_to_the_length_limits_and_say_so() {
        // Only "a" allowed, never twice in a row, twelve characters.
        let rules = password_rules::parse("allowed: [a]; max-consecutive: 1;");
        let site = SiteRules {
            max_length: Some(30),
            password_rules: Some(rules),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, note } = plan(GeneratorSettings::DEFAULT, &site) else {
            panic!("a fallback plan");
        };
        assert_eq!(note, Some(PlanNote::RulesIgnored));
        assert!(recipe.length() <= 30);
        assert!(
            generate(&recipe, 11)
                .chars()
                .any(|character| character.is_ascii_uppercase())
        );
    }

    #[test]
    fn generating_for_a_site_reports_strength_and_notes() {
        let plain = generate_for(
            GeneratorSettings::DEFAULT,
            &SiteRules::default(),
            &mut TestSource(21),
        )
        .unwrap();
        assert_eq!(plain.password.expose().len(), 27);
        assert!(plain.bits > 81.0);
        assert_eq!(plain.note, None);
        let contradicting = SiteRules {
            min_length: Some(9),
            max_length: Some(3),
            ..SiteRules::default()
        };
        assert!(
            generate_for(
                GeneratorSettings::DEFAULT,
                &contradicting,
                &mut TestSource(1)
            )
            .is_none()
        );
    }

    #[test]
    fn rules_no_draw_can_meet_fall_back_with_a_note() {
        // Three characters at most, but four sets to meet (lower case and
        // a, b, c each): the rules cannot be met.
        let rules = password_rules::parse(
            "required: [a]; required: [b]; required: [c]; max-consecutive: 1; maxlength: 3;",
        );
        let site = SiteRules {
            max_length: Some(20),
            password_rules: Some(rules),
            ..SiteRules::default()
        };
        let generated =
            generate_for(GeneratorSettings::DEFAULT, &site, &mut TestSource(5)).unwrap();
        assert!(generated.password.expose().len() <= 20);
        assert!(generated.note.is_some());
    }

    #[test]
    fn a_failing_random_source_generates_nothing() {
        struct Broken;
        impl RandomSource for Broken {
            fn fill(&mut self, _bytes: &mut [u8]) -> Result<(), GenerateError> {
                Err(GenerateError::Random)
            }
        }
        assert!(
            generate_for(
                GeneratorSettings::DEFAULT,
                &SiteRules::default(),
                &mut Broken
            )
            .is_none()
        );
    }

    #[test]
    fn hostile_lengths_neither_crash_nor_hang() {
        let started = std::time::Instant::now();
        for rules in [
            "minlength: 999999999999999999;",
            "minlength: 1000000; maxlength: 2000000;",
            "required: [a]; required: [b]; minlength: 99999999999999999999999;",
        ] {
            let site = SiteRules {
                password_rules: Some(password_rules::parse(rules)),
                ..SiteRules::default()
            };
            let generated =
                generate_for(GeneratorSettings::DEFAULT, &site, &mut TestSource(3)).unwrap();
            assert!(generated.password.expose().len() <= LENGTH_LIMIT, "{rules}");
        }
        let pattern = SiteRules {
            pattern: password_rules::parse_pattern("[a-z]{99999999999,}"),
            ..SiteRules::default()
        };
        let generated =
            generate_for(GeneratorSettings::DEFAULT, &pattern, &mut TestSource(4)).unwrap();
        assert_eq!(generated.password.expose().len(), LENGTH_LIMIT);
        let field = SiteRules {
            min_length: Some(4096),
            ..SiteRules::default()
        };
        let generated =
            generate_for(GeneratorSettings::DEFAULT, &field, &mut TestSource(5)).unwrap();
        assert!(generated.password.expose().len() <= LENGTH_LIMIT);
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn an_unbounded_maximum_is_the_users_length() {
        let site = SiteRules {
            pattern: password_rules::parse_pattern("[a-z0-9]+"),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, .. } = plan(GeneratorSettings::DEFAULT, &site) else {
            panic!("a plan");
        };
        assert_eq!(recipe.length(), GeneratorSettings::DEFAULT.length);
    }

    #[test]
    fn a_simple_pattern_shapes_the_password() {
        let site = SiteRules {
            pattern: password_rules::parse_pattern("[A-Za-z0-9]{8,14}"),
            ..SiteRules::default()
        };
        let Plan::Generate { recipe, note } = plan(GeneratorSettings::DEFAULT, &site) else {
            panic!("a plan");
        };
        let password = generate(&recipe, 12);
        assert!((8..=14).contains(&password.len()), "{password}");
        assert!(
            password
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        );
        assert_eq!(note, None);
    }
}
