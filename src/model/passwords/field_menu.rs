//! When the field menu may open and which choice in it counts (security
//! review M1 and M2; ADR 0048, "The field menu").
//!
//! A page can move the focus and can post messages through wong's script
//! whenever it likes, so the menu's rules do not trust timing the page
//! controls:
//!
//! - every request gets a new generation; an item carries the generation
//!   and the login's id, and a choice counts only for the request still
//!   current, in the tab still on screen (M2);
//! - a choice made within [`SELECTION_GRACE`] of the menu appearing is
//!   ignored: the click or key that was already on its way when the menu
//!   opened must not pick a login (M1);
//! - after the user dismisses the menu, it does not open again for that
//!   tab for [`REOPEN_PAUSE`], so a page cannot keep pushing it back (M1).
//!
//! That the menu opens only after the user's own click or arrow key on
//! the field is decided in the script (trusted events only).

use std::time::{Duration, Instant};

use super::login::LoginId;

/// How long after the menu appears a choice is ignored.
pub const SELECTION_GRACE: Duration = Duration::from_millis(400);

/// How long the menu stays closed for a tab after it was dismissed.
pub const REOPEN_PAUSE: Duration = Duration::from_millis(1500);

/// A request generation as [`Choice::encode`] and its siblings write it:
/// ASCII digits only. Rust's integer parser also takes a leading `+`,
/// which no item text wong writes has, so it is refused here rather than
/// read as the same generation.
fn parse_generation(text: &str) -> Option<u64> {
    let digits_only = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits_only {
        return None;
    }
    text.parse().ok()
}

/// What a menu item stands for: its request's generation and the login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub generation: u64,
    pub login: LoginId,
}

impl Choice {
    /// The text kept in the item (`representedObject`): `generation:id`.
    pub fn encode(&self) -> String {
        format!("{}:{}", self.generation, self.login.as_str())
    }

    /// The choice an item's text stands for, or `None` for anything else.
    pub fn decode(text: &str) -> Option<Choice> {
        let (generation, login) = text.split_once(':')?;
        Some(Choice {
            generation: parse_generation(generation)?,
            login: LoginId::parse(login)?,
        })
    }
}

/// What a generator item of the menu does (phase 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneratorAction {
    /// Fill the password shown in the item.
    Use,
    /// Make another one and show the menu again.
    Another,
}

/// What a generator item stands for: its request's generation and what
/// it does. It follows the same rules as a login's [`Choice`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeneratorChoice {
    pub generation: u64,
    pub action: GeneratorAction,
}

impl GeneratorChoice {
    /// The text kept in the item: `generation:use` or
    /// `generation:another`.
    pub fn encode(&self) -> String {
        let action = match self.action {
            GeneratorAction::Use => "use",
            GeneratorAction::Another => "another",
        };
        format!("{}:{action}", self.generation)
    }

    /// The choice an item's text stands for, or `None` for anything else.
    pub fn decode(text: &str) -> Option<GeneratorChoice> {
        let (generation, action) = text.split_once(':')?;
        let action = match action {
            "use" => GeneratorAction::Use,
            "another" => GeneratorAction::Another,
            _ => return None,
        };
        Some(GeneratorChoice {
            generation: parse_generation(generation)?,
            action,
        })
    }
}

/// What a verification code item of the menu does (phase 3, ADR 0049).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeAction {
    /// Fill the login's code into the code field.
    Fill,
    /// Add a code to the login (a login on this site without one).
    Add,
}

/// What a code item stands for: its request's generation, what it does,
/// and the login. It follows the same rules as a login's [`Choice`]: the
/// current request, the tab on screen, after the grace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeChoice {
    pub generation: u64,
    pub action: CodeAction,
    pub login: LoginId,
}

impl CodeChoice {
    /// The text kept in the item: `generation:fill:id` or
    /// `generation:add:id`.
    pub fn encode(&self) -> String {
        let action = match self.action {
            CodeAction::Fill => "fill",
            CodeAction::Add => "add",
        };
        format!("{}:{action}:{}", self.generation, self.login.as_str())
    }

    /// The choice an item's text stands for, or `None` for anything else
    /// (a part more or less, an unknown action, a malformed id).
    pub fn decode(text: &str) -> Option<CodeChoice> {
        let mut parts = text.split(':');
        let generation = parse_generation(parts.next()?)?;
        let action = match parts.next()? {
            "fill" => CodeAction::Fill,
            "add" => CodeAction::Add,
            _ => return None,
        };
        let login = LoginId::parse(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        Some(CodeChoice {
            generation,
            action,
            login,
        })
    }
}

/// The menu's state in one window.
#[derive(Clone, Debug, Default)]
pub struct FieldMenuState {
    generation: u64,
    /// The tab (page key) and generation of the request waiting or shown.
    current: Option<(usize, u64)>,
    shown_at: Option<Instant>,
    /// The tab whose menu was dismissed last, and when.
    dismissed: Option<(usize, Instant)>,
}

impl FieldMenuState {
    /// Whether a menu may be asked for in tab `page` now: not within
    /// [`REOPEN_PAUSE`] of being dismissed there.
    pub fn may_open(&self, page: usize, now: Instant) -> bool {
        !self.dismissed.is_some_and(|(dismissed_page, at)| {
            dismissed_page == page
                && now
                    .checked_duration_since(at)
                    .is_none_or(|waited| waited < REOPEN_PAUSE)
        })
    }

    /// A new request for tab `page`; returns its generation. Every older
    /// request's items stop counting.
    pub fn request(&mut self, page: usize) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.current = Some((page, self.generation));
        self.shown_at = None;
        self.generation
    }

    /// The menu of the current request appeared at `now`.
    pub fn shown(&mut self, now: Instant) {
        self.shown_at = Some(now);
    }

    /// The menu closed without a choice.
    pub fn dismissed(&mut self, now: Instant) {
        if let Some((page, _)) = self.current.take() {
            self.dismissed = Some((page, now));
        }
        self.shown_at = None;
    }

    /// Whether `choice`, made at `now` in the menu of tab `page`, counts:
    /// it belongs to the current request of that tab, the tab is still on
    /// screen (`tab_selected`), and the menu has been open for at least
    /// [`SELECTION_GRACE`]. A counted choice ends the request.
    pub fn accept(
        &mut self,
        choice: &Choice,
        page: usize,
        tab_selected: bool,
        now: Instant,
    ) -> bool {
        self.accept_generation(choice.generation, page, tab_selected, now)
    }

    /// [`Self::accept`] for an item of request `generation`, whatever it
    /// stands for (a login or a generator item).
    pub fn accept_generation(
        &mut self,
        generation: u64,
        page: usize,
        tab_selected: bool,
        now: Instant,
    ) -> bool {
        let current = self.current == Some((page, generation));
        let waited = self.shown_at.is_some_and(|shown| {
            now.checked_duration_since(shown)
                .is_some_and(|open| open >= SELECTION_GRACE)
        });
        let accepted = current && tab_selected && waited;
        if accepted {
            self.current = None;
            self.shown_at = None;
        }
        accepted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login() -> LoginId {
        LoginId::from_random_bytes([4; 16])
    }

    fn at(start: Instant, milliseconds: u64) -> Instant {
        start + Duration::from_millis(milliseconds)
    }

    #[test]
    fn choices_round_trip_through_the_item() {
        let choice = Choice {
            generation: 42,
            login: login(),
        };
        assert_eq!(Choice::decode(&choice.encode()), Some(choice));
        assert_eq!(Choice::decode("42"), None);
        assert_eq!(Choice::decode("x:0404"), None);
        assert_eq!(Choice::decode("1:not-an-id"), None);
    }

    #[test]
    fn a_generation_is_digits_only() {
        let id = login();
        for generation in [
            "+42",
            "-42",
            " 42",
            "42 ",
            "",
            "4_2",
            "18446744073709551616",
        ] {
            assert_eq!(
                Choice::decode(&format!("{generation}:{}", id.as_str())),
                None,
                "{generation:?}"
            );
            assert_eq!(
                GeneratorChoice::decode(&format!("{generation}:use")),
                None,
                "{generation:?}"
            );
            assert_eq!(
                CodeChoice::decode(&format!("{generation}:fill:{}", id.as_str())),
                None,
                "{generation:?}"
            );
        }
        assert_eq!(parse_generation("0"), Some(0));
        assert_eq!(parse_generation("18446744073709551615"), Some(u64::MAX));
    }

    #[test]
    fn generator_choices_round_trip_and_obey_the_grace() {
        for action in [GeneratorAction::Use, GeneratorAction::Another] {
            let choice = GeneratorChoice {
                generation: 9,
                action,
            };
            assert_eq!(GeneratorChoice::decode(&choice.encode()), Some(choice));
        }
        assert_eq!(GeneratorChoice::decode("9:fill"), None);
        assert_eq!(
            GeneratorChoice::decode(
                &Choice {
                    generation: 9,
                    login: login()
                }
                .encode()
            ),
            None
        );
        let start = Instant::now();
        let mut state = FieldMenuState::default();
        let generation = state.request(3);
        state.shown(start);
        assert!(!state.accept_generation(generation, 3, true, at(start, 100)));
        assert!(state.accept_generation(generation, 3, true, at(start, 450)));
        assert!(
            !state.accept_generation(generation, 3, true, at(start, 900)),
            "only once"
        );
    }

    #[test]
    fn code_choices_round_trip_and_refuse_anything_else() {
        for action in [CodeAction::Fill, CodeAction::Add] {
            let choice = CodeChoice {
                generation: 12,
                action,
                login: login(),
            };
            assert_eq!(CodeChoice::decode(&choice.encode()), Some(choice));
        }
        let id = login();
        for text in [
            format!("12:copy:{}", id.as_str()),
            format!("x:fill:{}", id.as_str()),
            "12:fill:not-an-id".to_string(),
            format!("12:fill:{}:more", id.as_str()),
            format!("12:{}", id.as_str()),
        ] {
            assert_eq!(CodeChoice::decode(&text), None, "{text}");
        }
        // A login's choice is not a code's, and the other way round.
        let fill = Choice {
            generation: 12,
            login: id.clone(),
        };
        assert_eq!(CodeChoice::decode(&fill.encode()), None);
        let code = CodeChoice {
            generation: 12,
            action: CodeAction::Fill,
            login: id,
        };
        assert_eq!(Choice::decode(&code.encode()), None);
    }

    #[test]
    fn a_choice_counts_after_the_grace_in_the_current_request() {
        let start = Instant::now();
        let mut state = FieldMenuState::default();
        let generation = state.request(7);
        state.shown(start);
        let choice = Choice {
            generation,
            login: login(),
        };
        assert!(state.accept(&choice, 7, true, at(start, 500)));
        assert!(!state.accept(&choice, 7, true, at(start, 900)), "only once");
    }

    #[test]
    fn a_choice_right_after_the_menu_appeared_is_ignored() {
        let start = Instant::now();
        let mut state = FieldMenuState::default();
        let generation = state.request(7);
        state.shown(start);
        let choice = Choice {
            generation,
            login: login(),
        };
        assert!(!state.accept(&choice, 7, true, at(start, 100)));
        assert!(state.accept(&choice, 7, true, at(start, 450)));
    }

    #[test]
    fn an_older_request_or_another_tab_fills_nothing() {
        let start = Instant::now();
        let mut state = FieldMenuState::default();
        let old = state.request(7);
        let _newer = state.request(8);
        state.shown(start);
        let stale = Choice {
            generation: old,
            login: login(),
        };
        assert!(!state.accept(&stale, 7, true, at(start, 900)));
        assert!(!state.accept(&stale, 8, true, at(start, 900)));
    }

    #[test]
    fn a_tab_that_is_no_longer_shown_fills_nothing() {
        let start = Instant::now();
        let mut state = FieldMenuState::default();
        let generation = state.request(7);
        state.shown(start);
        let choice = Choice {
            generation,
            login: login(),
        };
        assert!(!state.accept(&choice, 7, false, at(start, 900)));
    }

    #[test]
    fn a_menu_never_shown_takes_no_choice() {
        let start = Instant::now();
        let mut state = FieldMenuState::default();
        let generation = state.request(7);
        let choice = Choice {
            generation,
            login: login(),
        };
        assert!(!state.accept(&choice, 7, true, at(start, 900)));
    }

    #[test]
    fn a_dismissed_menu_stays_closed_for_a_while_in_its_tab() {
        let start = Instant::now();
        let mut state = FieldMenuState::default();
        state.request(7);
        state.shown(start);
        state.dismissed(at(start, 100));
        assert!(!state.may_open(7, at(start, 1000)));
        assert!(state.may_open(8, at(start, 1000)));
        assert!(state.may_open(7, at(start, 1700)));
    }
}
