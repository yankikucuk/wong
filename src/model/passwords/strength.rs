//! Weak and reused passwords (ADR 0048, "Phase 2: weak and reused
//! passwords"). Local only: nothing here ever reaches the network, and
//! nothing it finds is written anywhere.
//!
//! - [`weakness`] judges one password: too short, too little estimated
//!   entropy, or one of the most common passwords (or such a word with
//!   digits and symbols around it, or in "leet" spelling).
//! - [`SecurityReport`] holds what a check of every login found: which
//!   are weak and which share a password. It holds login ids and reasons,
//!   never a password or a hash of one; the service layer finds reuse with
//!   a keyed hash whose key lives only for the check
//!   (`services::passwords::manager`), and keeps the report in memory
//!   until the manager locks or a login changes.
//!
//! The common list (`common-passwords.txt`) is the first 3,000 distinct
//! entries, lower-cased, of `xato-net-10-million-passwords-10000.txt` in
//! SecLists (MIT licence; the data is Mark Burnett's ten-million-password
//! set, which he released to the public domain), at commit
//! 0247dfd46495df842868b2ab6a2cce0c75709215. One entry was left out under
//! the repository's vocabulary rule.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use super::lock::LockTimeout;
use super::login::LoginId;
use super::secret::wipe_string;

/// The common passwords, one per line, lower case.
const COMMON_PASSWORDS: &str = include_str!("common-passwords.txt");

/// Shorter than this is weak, whatever it is made of (NIST SP 800-63B's
/// minimum for a password a person chose).
pub const MINIMUM_LENGTH: usize = 8;
/// Less estimated entropy than this is weak.
pub const MINIMUM_BITS: f64 = 50.0;
/// A common word inside a password counts only from this length on, so
/// "abc" in a long passphrase does not make it weak.
const CORE_MINIMUM: usize = 4;

/// Why a password is weak.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weakness {
    /// Fewer than [`MINIMUM_LENGTH`] characters.
    Short,
    /// One of the most common passwords, or one with digits and symbols
    /// added around it.
    Common,
    /// Less estimated entropy than [`MINIMUM_BITS`].
    Guessable,
}

/// The common list as a set, built once on first use.
fn common_set() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| {
        COMMON_PASSWORDS
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect()
    })
}

/// Whether `password` is weak, and why. Compared case-insensitively.
pub fn weakness(password: &str) -> Option<Weakness> {
    if password.chars().count() < MINIMUM_LENGTH {
        return Some(Weakness::Short);
    }
    if is_common(password) {
        return Some(Weakness::Common);
    }
    (estimated_bits(password) < MINIMUM_BITS).then_some(Weakness::Guessable)
}

/// Whether `password`, its "leet" reading, or its core without leading and
/// trailing digits and symbols is on the common list. The two copies made
/// for the comparison are wiped before returning (security review L4).
fn is_common(password: &str) -> bool {
    let mut lower = lowercase_copy(password);
    // Sized up front: every "leet" character maps to an ASCII letter that
    // is no longer than it, so the buffer never grows and leaves no
    // unwiped copy behind.
    let mut unleeted = String::with_capacity(lower.len());
    unleeted.extend(lower.chars().map(unleet));
    let set = common_set();
    let found = [lower.as_str(), unleeted.as_str()].into_iter().any(|form| {
        let core = form.trim_matches(|character: char| !character.is_alphabetic());
        set.contains(form) || (core.chars().count() >= CORE_MINIMUM && set.contains(core))
    });
    wipe_string(&mut lower);
    wipe_string(&mut unleeted);
    found
}

/// `password` in lower case, in a buffer sized exactly once. A lower-case
/// letter can take more bytes than its capital (`İ` becomes `i̇`, `Ⱥ`
/// becomes `ⱥ`), and `str::to_lowercase` then grows its buffer, leaving
/// the bytes it held so far in freed memory nobody wipes. Measuring first
/// means the copy never moves, so the caller's wipe reaches all of it.
/// Lowers letter by letter: unlike `str::to_lowercase` a final capital
/// sigma becomes `σ`, not `ς`, which changes nothing here because the
/// common list is ASCII.
fn lowercase_copy(password: &str) -> String {
    let lowered = || password.chars().flat_map(char::to_lowercase);
    let length = lowered().map(char::len_utf8).sum();
    let mut lower = String::with_capacity(length);
    lower.extend(lowered());
    lower
}

/// The letter a "leet" digit or symbol stands for.
fn unleet(character: char) -> char {
    match character {
        '0' => 'o',
        '1' | '!' => 'i',
        '3' => 'e',
        '4' | '@' => 'a',
        '5' | '$' => 's',
        '7' => 't',
        other => other,
    }
}

/// A rough estimate of a password's entropy in bits, for a warning only:
/// each character adds log2 of the pool its classes span (lower case 26,
/// upper case 26, digits 10, ASCII symbols 33, anything else 100), except
/// one that repeats the one before or continues a run (`abc`, `321`),
/// which adds one bit. Reads the password in place, copying nothing.
fn estimated_bits(password: &str) -> f64 {
    let pool = pool_size(password) as f64;
    let mut bits = 0.0;
    let mut previous: Option<char> = None;
    for character in password.chars() {
        let predictable =
            previous.is_some_and(|before| (character as i64 - before as i64).abs() <= 1);
        bits += if predictable { 1.0 } else { pool.log2() };
        previous = Some(character);
    }
    bits
}

/// How many characters the classes `password` uses span together; at
/// least 1, so its logarithm is never negative infinity.
fn pool_size(password: &str) -> usize {
    let has = |test: fn(&char) -> bool| password.chars().any(|character| test(&character));
    let mut pool = 0;
    if has(char::is_ascii_lowercase) {
        pool += 26;
    }
    if has(char::is_ascii_uppercase) {
        pool += 26;
    }
    if has(char::is_ascii_digit) {
        pool += 10;
    }
    if has(|character| character.is_ascii_punctuation() || *character == ' ') {
        pool += 33;
    }
    if has(|character| !character.is_ascii()) {
        pool += 100;
    }
    pool.max(1)
}

/// How long a check is shown when the lock asks every time: there is no
/// unlock window for it to live in, so it lasts this long from the
/// authentication that made it.
pub const REPORT_LIFETIME_EVERY_TIME: std::time::Duration = std::time::Duration::from_secs(60);

/// Whether a check made `age` ago may still be shown: with an unlock
/// timeout, only while the manager is unlocked (security review L5: never
/// longer than the unlock it was made in); with "every time", for
/// [`REPORT_LIFETIME_EVERY_TIME`].
pub fn report_still_valid(timeout: LockTimeout, unlocked: bool, age: std::time::Duration) -> bool {
    match timeout {
        LockTimeout::EveryTime => age < REPORT_LIFETIME_EVERY_TIME,
        LockTimeout::Minutes(_) => unlocked,
    }
}

/// What a check of every login found. Ids only, in memory only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecurityReport {
    /// Logins whose password is weak, and why.
    pub weak: HashMap<LoginId, Weakness>,
    /// Logins whose password at least one other login has too.
    pub reused: HashSet<LoginId>,
    /// How many logins were checked (damaged ones are not).
    pub checked: usize,
}

impl SecurityReport {
    /// A report from each login's weakness and a fingerprint of its
    /// password (the service passes a keyed hash; any value that is equal
    /// exactly when the passwords are equal will do).
    pub fn from_checks<F: Eq + std::hash::Hash>(
        checks: impl IntoIterator<Item = (LoginId, Option<Weakness>, F)>,
    ) -> SecurityReport {
        let mut report = SecurityReport::default();
        let mut by_fingerprint: HashMap<F, Vec<LoginId>> = HashMap::new();
        for (id, weakness, fingerprint) in checks {
            report.checked += 1;
            if let Some(weakness) = weakness {
                report.weak.insert(id.clone(), weakness);
            }
            by_fingerprint.entry(fingerprint).or_default().push(id);
        }
        for ids in by_fingerprint.into_values().filter(|ids| ids.len() > 1) {
            report.reused.extend(ids);
        }
        report
    }

    /// Whether the login needs the user's attention.
    pub fn flags(&self, id: &LoginId) -> bool {
        self.weak.contains_key(id) || self.reused.contains(id)
    }

    /// How many logins are weak, reused, or either.
    pub fn counts(&self) -> (usize, usize, usize) {
        let either = self
            .weak
            .keys()
            .chain(self.reused.iter())
            .collect::<HashSet<_>>()
            .len();
        (self.weak.len(), self.reused.len(), either)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(byte: u8) -> LoginId {
        LoginId::from_random_bytes([byte; 16])
    }

    #[test]
    fn the_list_is_compact_and_lower_case() {
        let set = common_set();
        assert_eq!(set.len(), 3000);
        assert!(set.iter().all(|entry| entry.to_lowercase() == *entry));
        assert!(set.contains("password") && set.contains("qwerty"));
    }

    #[test]
    fn short_passwords_are_weak() {
        assert_eq!(weakness("kX9#vB2"), Some(Weakness::Short));
        assert_eq!(weakness(""), Some(Weakness::Short));
    }

    #[test]
    fn common_passwords_are_weak_in_any_case_or_dress() {
        for password in [
            "password",
            "PassWord",
            "P@ssw0rd",
            "Password123!",
            "!!qwerty2024",
            "letmein99",
        ] {
            assert_eq!(weakness(password), Some(Weakness::Common), "{password}");
        }
    }

    #[test]
    fn the_lowercase_copy_is_sized_once_and_reads_like_to_lowercase() {
        // Capitals whose lower case takes more bytes than they do.
        for password in ["PassWord", "İSTANBUL-Ⱥ-ŞİFRE", "gökyüzü", ""] {
            let copy = lowercase_copy(password);
            assert_eq!(copy, password.to_lowercase(), "{password}");
            assert_eq!(copy.capacity(), copy.len(), "{password}");
        }
        assert_eq!(weakness("PASSWORD"), Some(Weakness::Common));
    }

    #[test]
    fn low_entropy_passwords_are_weak() {
        assert_eq!(weakness("kdjfhwle"), Some(Weakness::Guessable));
        assert_eq!(weakness("aaaaaaaaaaaaaaaaaaaa"), Some(Weakness::Guessable));
        assert_eq!(weakness("abcdefghijklmnopqrst"), Some(Weakness::Guessable));
        assert_eq!(weakness("98765432109876543"), Some(Weakness::Guessable));
    }

    #[test]
    fn strong_passwords_pass() {
        for password in [
            "qetXa7-mobNa4-kirWu9-tazLe2",
            "Tq8#mZ2vL9xR",
            "correct horse battery staple",
            "gökyüzü-mavi-deniz-yeşil",
        ] {
            assert_eq!(weakness(password), None, "{password}");
        }
    }

    #[test]
    fn runs_and_repeats_add_one_bit() {
        assert!((estimated_bits("aaaa") - (26f64.log2() + 3.0)).abs() < 1e-9);
        assert!((estimated_bits("Ab") - 52f64.log2() * 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_report_never_outlives_the_unlock() {
        use std::time::Duration;
        let fifteen = LockTimeout::Minutes(15);
        assert!(report_still_valid(
            fifteen,
            true,
            Duration::from_secs(14 * 60)
        ));
        assert!(!report_still_valid(fifteen, false, Duration::from_secs(1)));
        assert!(report_still_valid(
            LockTimeout::EveryTime,
            false,
            Duration::from_secs(59)
        ));
        assert!(!report_still_valid(
            LockTimeout::EveryTime,
            false,
            Duration::from_secs(60)
        ));
    }

    #[test]
    fn reuse_is_found_from_fingerprints() {
        let report = SecurityReport::from_checks([
            (id(1), None, "x"),
            (id(2), Some(Weakness::Short), "y"),
            (id(3), None, "x"),
            (id(4), None, "z"),
        ]);
        assert_eq!(report.checked, 4);
        assert_eq!(report.reused, HashSet::from([id(1), id(3)]));
        assert_eq!(report.weak.get(&id(2)), Some(&Weakness::Short));
        assert_eq!(report.counts(), (1, 2, 3));
        assert!(report.flags(&id(1)) && report.flags(&id(2)) && !report.flags(&id(4)));
    }
}
