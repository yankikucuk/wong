//! A site's rules for new passwords, read from its password field (ADR
//! 0048, "Phase 2: the generator").
//!
//! - [`parse`] reads Apple's `passwordrules` attribute, as documented in
//!   Apple's "Password Rules" validation tool and its password manager
//!   resources: `required: upper; required: digit; allowed: [-().&@?'#,/"+];
//!   max-consecutive: 2; minlength: 20; maxlength: 30;`. Each `required`
//!   line asks for at least one character of its classes; `allowed` widens
//!   what may be used; with neither, every printable ASCII character is
//!   allowed. Unknown properties and classes are ignored, so a rule written
//!   for a newer version still yields what can be read.
//! - [`parse_pattern`] reads an HTML `pattern` of the simplest kind: one
//!   character class with a count, such as `[A-Za-z0-9]{8,16}` or `\d+`.
//!   Anything more is not guessed at: the script then checks the generated
//!   password against the real pattern before it fills.
//!
//! The text comes from the page, so both readers are bounded and never
//! fail: what they cannot read, they leave out.

use super::generator::{CharacterSet, DIGITS, LOWERCASE, UPPERCASE};

/// The longest attribute read; longer ones are cut there.
pub const RULES_LIMIT: usize = 1024;
/// The largest length a site's rules may ask for: every length read from
/// `passwordrules` or a pattern is cut to this (security review M2), so a
/// hostile `minlength: 999999999999` can neither overflow an allocation
/// nor make the generator draw for minutes.
pub const LENGTH_LIMIT: usize = 128;
/// The most `required` lines kept.
const REQUIRED_LIMIT: usize = 8;

/// Apple's `special` class: printable ASCII punctuation (the space is
/// left out, a generated password never holds one).
pub const SPECIAL: &str = "-~!@#$%^&*_+=`|(){}[:;\"'<>,.?]/\\";

/// A whole number of digits, cut to [`LENGTH_LIMIT`]; `None` when it is
/// not one. Digits too many for any integer type are the limit too.
fn bounded_length(text: &str) -> Option<usize> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value = text.parse::<u128>().unwrap_or(u128::MAX);
    Some(
        usize::try_from(value)
            .unwrap_or(usize::MAX)
            .min(LENGTH_LIMIT),
    )
}

/// Every printable ASCII character but the space.
fn ascii_printable() -> CharacterSet {
    CharacterSet::of(&(0x21u8..=0x7e).map(char::from).collect::<String>())
}

/// The printable ASCII characters (the space excluded) of `text`: what
/// the generator can use from a set the page wrote out itself.
fn printable_set(text: &str) -> CharacterSet {
    let kept: String = text
        .chars()
        .filter(|character| ('\u{21}'..='\u{7e}').contains(character))
        .collect();
    CharacterSet::of(&kept)
}

/// The characters of a pattern's `\w`: ASCII letters, digits and `_`.
fn word_characters() -> String {
    format!("{LOWERCASE}{UPPERCASE}{DIGITS}_")
}

/// What a `passwordrules` attribute says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordRules {
    /// One set per `required` line: at least one of its characters.
    pub required: Vec<CharacterSet>,
    /// The union of the `allowed` lines.
    pub allowed: CharacterSet,
    /// `max-consecutive`: the longest run of one character allowed.
    pub max_consecutive: Option<usize>,
    /// `minlength`, cut to [`LENGTH_LIMIT`].
    pub min_length: Option<usize>,
    /// `maxlength`, cut to [`LENGTH_LIMIT`].
    pub max_length: Option<usize>,
}

impl PasswordRules {
    /// Every character a password may hold: the allowed and the required
    /// ones, or all printable ASCII when the rules name none.
    pub fn allowed_characters(&self) -> CharacterSet {
        let named = self
            .required
            .iter()
            .fold(self.allowed.clone(), |all, set| all.union(set));
        if named.is_empty() {
            ascii_printable()
        } else {
            named
        }
    }

    /// Whether the rules say anything at all.
    pub fn is_empty(&self) -> bool {
        *self == PasswordRules::default()
    }
}

/// Reads a `passwordrules` attribute. Never fails: what it cannot read is
/// left out.
pub fn parse(text: &str) -> PasswordRules {
    let text: String = text.chars().take(RULES_LIMIT).collect();
    let mut rules = PasswordRules::default();
    let mut reader = text.chars().peekable();
    loop {
        let name = read_until(&mut reader, |character| {
            character == ':' || character == ';'
        });
        let name = name.trim().to_ascii_lowercase();
        match reader.next() {
            Some(':') => {}
            Some(_) => continue,
            None => break,
        }
        match name.as_str() {
            "required" | "allowed" => {
                let set = read_classes(&mut reader);
                if set.is_empty() {
                    continue;
                }
                if name == "allowed" {
                    rules.allowed = rules.allowed.union(&set);
                } else if rules.required.len() < REQUIRED_LIMIT {
                    rules.required.push(set);
                }
            }
            "max-consecutive" => rules.max_consecutive = read_number(&mut reader),
            "minlength" => rules.min_length = read_number(&mut reader),
            "maxlength" => rules.max_length = read_number(&mut reader),
            _ => {
                read_until(&mut reader, |character| character == ';');
                reader.next();
            }
        }
    }
    rules
}

type Reader<'a> = std::iter::Peekable<std::str::Chars<'a>>;

/// Reads up to (not including) the first character `stop` accepts.
fn read_until(reader: &mut Reader, stop: impl Fn(char) -> bool) -> String {
    let mut read = String::new();
    while let Some(&character) = reader.peek() {
        if stop(character) {
            break;
        }
        read.push(character);
        reader.next();
    }
    read
}

/// A whole number up to the next `;`, which is consumed; `None` for
/// anything else or zero.
fn read_number(reader: &mut Reader) -> Option<usize> {
    let text = read_until(reader, |character| character == ';');
    reader.next();
    bounded_length(&text).filter(|number| *number > 0)
}

/// The union of the comma-separated classes up to the next `;` (which is
/// consumed): named ones and `[custom]` sets.
fn read_classes(reader: &mut Reader) -> CharacterSet {
    let mut set = CharacterSet::default();
    loop {
        while reader
            .peek()
            .is_some_and(|character| character.is_whitespace())
        {
            reader.next();
        }
        match reader.peek() {
            None => break,
            Some(';') => {
                reader.next();
                break;
            }
            Some(',') => {
                reader.next();
            }
            Some('[') => {
                reader.next();
                set = set.union(&read_custom_class(reader));
            }
            Some(_) => {
                let name = read_until(reader, |character| character == ',' || character == ';');
                set = set.union(&named_class(name.trim()));
            }
        }
    }
    set
}

/// The characters of a `[...]` set; the opening bracket is read already.
/// A `]` right after the opening bracket is a character, as in Apple's
/// grammar; the next one closes the set. Only printable ASCII is kept.
fn read_custom_class(reader: &mut Reader) -> CharacterSet {
    let mut characters = String::new();
    if reader.peek() == Some(&']') {
        characters.push(']');
        reader.next();
    }
    for character in reader.by_ref() {
        if character == ']' {
            break;
        }
        characters.push(character);
    }
    printable_set(&characters)
}

/// A named class; unknown names are empty.
fn named_class(name: &str) -> CharacterSet {
    match name.to_ascii_lowercase().as_str() {
        "upper" => CharacterSet::of(UPPERCASE),
        "lower" => CharacterSet::of(LOWERCASE),
        "digit" => CharacterSet::of(DIGITS),
        "special" => CharacterSet::of(SPECIAL),
        // wong generates ASCII only, so "unicode" allows what
        // "ascii-printable" does.
        "ascii-printable" | "unicode" => ascii_printable(),
        _ => CharacterSet::default(),
    }
}

/// An HTML `pattern` of the simplest kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternRule {
    /// The characters it allows; `None` for `.` (any).
    pub alphabet: Option<CharacterSet>,
    /// The count's lower bound, cut to [`LENGTH_LIMIT`].
    pub min_length: usize,
    /// The count's upper bound, cut likewise; `None` for `+`, `*` or `{n,}`.
    pub max_length: Option<usize>,
}

/// Reads `pattern` when it is one character class (`[...]`, `\d`, `\w` or
/// `.`) with an optional count (`{n}`, `{n,}`, `{n,m}`, `+`, `*`), with or
/// without `^` and `$`. `None` for anything else.
pub fn parse_pattern(pattern: &str) -> Option<PatternRule> {
    if pattern.len() > RULES_LIMIT {
        return None;
    }
    let body = pattern.strip_prefix('^').unwrap_or(pattern);
    let body = body.strip_suffix('$').unwrap_or(body);
    let (alphabet, rest) = pattern_class(body)?;
    let (min_length, max_length) = pattern_count(rest)?;
    if max_length.is_some_and(|most| most < min_length) {
        return None;
    }
    Some(PatternRule {
        alphabet,
        min_length,
        max_length,
    })
}

/// The class at the start of `body` and what follows it.
fn pattern_class(body: &str) -> Option<(Option<CharacterSet>, &str)> {
    if let Some(rest) = body.strip_prefix(r"\d") {
        return Some((Some(CharacterSet::of(DIGITS)), rest));
    }
    if let Some(rest) = body.strip_prefix(r"\w") {
        return Some((Some(CharacterSet::of(&word_characters())), rest));
    }
    if let Some(rest) = body.strip_prefix('.') {
        return Some((None, rest));
    }
    let inner = body.strip_prefix('[')?;
    let close = inner.find(']')?;
    let (members, rest) = (&inner[..close], &inner[close + 1..]);
    Some((Some(bracket_members(members)?), rest))
}

/// The characters of a bracket expression's inside: plain characters,
/// ranges like `a-z`, and the escapes `\d`, `\w`, `\-`, `\\`. Negation
/// (`^` first) and anything else escaped are not read.
fn bracket_members(members: &str) -> Option<CharacterSet> {
    if members.starts_with('^') || members.is_empty() {
        return None;
    }
    let characters: Vec<char> = members.chars().collect();
    let mut set = String::new();
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        if character == '\\' {
            let escaped = *characters.get(index + 1)?;
            match escaped {
                'd' => set.push_str(DIGITS),
                'w' => set.push_str(&word_characters()),
                '-' | '\\' | '.' | '_' | '@' | '!' | '#' | '$' | '%' | '&' | '*' => {
                    set.push(escaped)
                }
                _ => return None,
            }
            index += 2;
            continue;
        }
        let is_range = characters.get(index + 1) == Some(&'-') && index + 2 < characters.len();
        if is_range {
            let end = characters[index + 2];
            if end < character || !character.is_ascii() || !end.is_ascii() {
                return None;
            }
            set.extend(character..=end);
            index += 3;
            continue;
        }
        set.push(character);
        index += 1;
    }
    let set = printable_set(&set);
    (!set.is_empty()).then_some(set)
}

/// The count after the class: `(minimum, maximum)`.
fn pattern_count(rest: &str) -> Option<(usize, Option<usize>)> {
    match rest {
        "" => Some((1, Some(1))),
        "+" => Some((1, None)),
        "*" => Some((0, None)),
        _ => {
            let inside = rest.strip_prefix('{')?.strip_suffix('}')?;
            match inside.split_once(',') {
                None => {
                    let exact = bounded_length(inside)?;
                    Some((exact, Some(exact)))
                }
                Some((low, high)) => {
                    let low = bounded_length(low)?;
                    let high = high.trim();
                    let high = if high.is_empty() {
                        None
                    } else {
                        Some(bounded_length(high)?)
                    };
                    Some((low, high))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apples_example_rules_are_read() {
        let rules = parse(
            "required: upper; required: digit; allowed: lower, [-().&@?'#,/\"+]; \
             max-consecutive: 2; minlength: 20; maxlength: 30;",
        );
        assert_eq!(rules.required.len(), 2);
        assert_eq!(rules.required[0], CharacterSet::of(UPPERCASE));
        assert_eq!(rules.required[1], CharacterSet::of(DIGITS));
        assert!(rules.allowed.contains('a') && rules.allowed.contains(','));
        assert!(rules.allowed.contains('"') && rules.allowed.contains('-'));
        assert!(!rules.allowed.contains('!'));
        assert_eq!(rules.max_consecutive, Some(2));
        assert_eq!(rules.min_length, Some(20));
        assert_eq!(rules.max_length, Some(30));
        let allowed = rules.allowed_characters();
        assert!(allowed.contains('Z') && allowed.contains('7') && !allowed.contains('!'));
    }

    #[test]
    fn one_required_line_with_several_classes_is_one_requirement() {
        let rules = parse("required: lower, upper; required: digit");
        assert_eq!(rules.required.len(), 2);
        assert_eq!(
            rules.required[0],
            CharacterSet::of(&format!("{LOWERCASE}{UPPERCASE}"))
        );
    }

    #[test]
    fn names_and_classes_ignore_case_and_spacing() {
        let rules = parse("  REQUIRED :Upper ;MaxLength:  12 ;");
        assert_eq!(rules.required, [CharacterSet::of(UPPERCASE)]);
        assert_eq!(rules.max_length, Some(12));
    }

    #[test]
    fn custom_sets_may_hold_separators_and_a_leading_bracket() {
        let rules = parse("allowed: [;,:]; required: []x]");
        assert_eq!(rules.allowed, CharacterSet::of(";,:"));
        assert_eq!(rules.required, [CharacterSet::of("]x")]);
    }

    #[test]
    fn without_named_characters_everything_printable_is_allowed() {
        let rules = parse("minlength: 8");
        let allowed = rules.allowed_characters();
        assert!(allowed.contains('~') && allowed.contains('a') && !allowed.contains(' '));
        assert_eq!(allowed.len(), 94);
        assert!(parse("").is_empty());
    }

    #[test]
    fn nonsense_is_left_out_without_failing() {
        let rules = parse("colour: blue; required: emoji; maxlength: -3; minlength: lots; :;;");
        assert!(rules.is_empty(), "{rules:?}");
        let partial = parse("required: digit; whatever; maxlength: 9");
        assert_eq!(partial.required, [CharacterSet::of(DIGITS)]);
        assert_eq!(partial.max_length, Some(9));
        let unclosed = parse("allowed: [abc");
        assert_eq!(unclosed.allowed, CharacterSet::of("abc"));
        let long = "required: digit; ".repeat(200);
        assert_eq!(parse(&long).required.len(), REQUIRED_LIMIT);
    }

    #[test]
    fn non_ascii_in_custom_sets_is_dropped() {
        let rules = parse("allowed: [aé ß]");
        assert_eq!(rules.allowed, CharacterSet::of("a"));
    }

    #[test]
    fn simple_patterns_are_read() {
        let rule = parse_pattern("[A-Za-z0-9]{8,16}").unwrap();
        assert_eq!(rule.min_length, 8);
        assert_eq!(rule.max_length, Some(16));
        assert_eq!(rule.alphabet.as_ref().unwrap().len(), 62);
        let digits = parse_pattern(r"^\d{6}$").unwrap();
        assert_eq!(digits.alphabet, Some(CharacterSet::of(DIGITS)));
        assert_eq!((digits.min_length, digits.max_length), (6, Some(6)));
        let any = parse_pattern(".{12,}").unwrap();
        assert_eq!(
            (any.alphabet, any.min_length, any.max_length),
            (None, 12, None)
        );
        let plus = parse_pattern(r"[\w\-!]+").unwrap();
        assert!(plus.alphabet.as_ref().unwrap().contains('-'));
        assert!(plus.alphabet.as_ref().unwrap().contains('_'));
        assert_eq!((plus.min_length, plus.max_length), (1, None));
    }

    #[test]
    fn hostile_lengths_are_cut_to_the_limit() {
        let rules = parse(
            "minlength: 999999999999999999; maxlength: 99999999999999999999999999999999999999999;",
        );
        assert_eq!(rules.min_length, Some(LENGTH_LIMIT));
        assert_eq!(rules.max_length, Some(LENGTH_LIMIT));
        assert_eq!(
            parse("max-consecutive: 4000000000;").max_consecutive,
            Some(LENGTH_LIMIT)
        );
        let pattern = parse_pattern("[a-z]{99999999999,}").unwrap();
        assert_eq!(
            (pattern.min_length, pattern.max_length),
            (LENGTH_LIMIT, None)
        );
        let exact = parse_pattern("[a-z]{1000000}").unwrap();
        assert_eq!(exact.max_length, Some(LENGTH_LIMIT));
        assert_eq!(parse("minlength: 1e9;").min_length, None);
        assert_eq!(parse("minlength: -5;").min_length, None);
    }

    #[test]
    fn complex_patterns_are_not_guessed() {
        for pattern in [
            "(?=.*[A-Z])(?=.*\\d).{8,}",
            "[^ ]{8,}",
            "[a-z]{8,}[0-9]",
            "[a-z]|[0-9]",
            "[z-a]{8}",
            "[a-z]{9,3}",
            "[\\p{L}]{8,}",
            "",
        ] {
            assert_eq!(parse_pattern(pattern), None, "{pattern}");
        }
    }
}
