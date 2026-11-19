//! The lock in front of every password wong shows or hands out (project
//! decision 80, 2A; ADR 0048, "The lock").
//!
//! The first reveal, copy or fill asks the user to authenticate (Touch ID
//! or the Mac's password, through the [`Authenticator`] the service layer
//! provides). After that the manager stays unlocked for the chosen
//! [`LockTimeout`], measured with a monotonic [`Clock`], and is locked
//! again at once by [`LockGate::lock`] (screen lock, sleep, switching
//! user, quitting).
//!
//! Two races are closed here rather than left to callers:
//!
//! - a lock that happens while the user is still authenticating wins: the
//!   request that asked is refused even if the user then passes, because
//!   the person who passed may not be the one who asked;
//! - while one authentication is on screen, every other request is
//!   refused at once, so a page cannot pile up prompts.
//!
//! The unlock time is in memory only; nothing about the lock is stored.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How long the manager stays unlocked after the user authenticated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockTimeout {
    /// Ask for every reveal, copy and fill.
    EveryTime,
    /// Stay unlocked this many minutes.
    Minutes(u32),
}

impl LockTimeout {
    /// The default: 15 minutes (decision 80, 2A).
    pub const DEFAULT: LockTimeout = LockTimeout::Minutes(15);

    /// The choices Settings > Passwords offers, shortest first.
    pub const CHOICES: [LockTimeout; 5] = [
        LockTimeout::EveryTime,
        LockTimeout::Minutes(1),
        LockTimeout::Minutes(5),
        LockTimeout::Minutes(15),
        LockTimeout::Minutes(60),
    ];

    /// How long an unlock lasts; `None` for every time.
    pub fn duration(self) -> Option<Duration> {
        match self {
            LockTimeout::EveryTime => None,
            LockTimeout::Minutes(minutes) => Some(Duration::from_secs(u64::from(minutes) * 60)),
        }
    }

    /// Whether this timeout keeps the manager unlocked longer than
    /// `other` ("every time" is the shortest). Making it longer weakens
    /// the lock, so it needs an unlock first (security review L10).
    pub fn is_longer_than(self, other: LockTimeout) -> bool {
        let span = |timeout: LockTimeout| timeout.duration().unwrap_or_default();
        span(self) > span(other)
    }

    /// The setting's stored text.
    pub fn code(self) -> String {
        match self {
            LockTimeout::EveryTime => "every-time".to_string(),
            LockTimeout::Minutes(minutes) => minutes.to_string(),
        }
    }

    /// A stored text read back; anything not among [`Self::CHOICES`] is
    /// `None`, and the caller uses [`Self::DEFAULT`].
    pub fn from_code(code: &str) -> Option<LockTimeout> {
        LockTimeout::CHOICES
            .into_iter()
            .find(|choice| choice.code() == code)
    }
}

/// A source of monotonic time.
pub trait Clock {
    fn now(&self) -> Instant;
}

/// Asks the person at the Mac to prove they are its owner. `done` is
/// called once, on the main thread, with whether they passed.
pub trait Authenticator {
    fn authenticate(&self, reason: &str, done: Box<dyn FnOnce(bool)>);
}

/// What a request for a password gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// Unlocked: go ahead.
    Granted,
    /// Ask the user; hand the ticket back with the answer.
    Ask(Ticket),
    /// Another authentication is on screen: refused.
    Busy,
}

/// Proof that an authentication was started at a given lock generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    generation: u64,
}

/// The lock's state, without any clock or prompt: tested on its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LockState {
    unlocked_at: Option<Instant>,
    /// Goes up on every lock, so an answer to an older prompt is refused.
    generation: u64,
    asking: bool,
}

impl LockState {
    /// Whether a password may be used at `now` without asking.
    pub fn is_unlocked(&self, now: Instant, timeout: LockTimeout) -> bool {
        let (Some(unlocked_at), Some(lasts)) = (self.unlocked_at, timeout.duration()) else {
            return false;
        };
        // A clock that went backwards proves nothing: locked.
        now.checked_duration_since(unlocked_at)
            .is_some_and(|elapsed| elapsed < lasts)
    }

    /// A request for a password at `now`.
    pub fn request(&mut self, now: Instant, timeout: LockTimeout) -> Access {
        if self.asking {
            return Access::Busy;
        }
        if self.is_unlocked(now, timeout) {
            return Access::Granted;
        }
        self.asking = true;
        Access::Ask(Ticket {
            generation: self.generation,
        })
    }

    /// A request that must authenticate now, unlocked or not ("every
    /// time" for one operation: an export). Refused while another prompt
    /// is on screen, like any request.
    pub fn request_fresh(&mut self) -> Access {
        if self.asking {
            return Access::Busy;
        }
        self.asking = true;
        Access::Ask(Ticket {
            generation: self.generation,
        })
    }

    /// The answer to the authentication `ticket` started. Returns whether
    /// the request that asked may go ahead.
    pub fn finish(&mut self, ticket: Ticket, passed: bool, now: Instant) -> bool {
        self.asking = false;
        if !passed || ticket.generation != self.generation {
            return false;
        }
        self.unlocked_at = Some(now);
        true
    }

    /// Locks at once and makes every prompt on screen worthless.
    pub fn lock(&mut self) {
        self.unlocked_at = None;
        self.generation = self.generation.wrapping_add(1);
    }
}

/// How a request the gate let through was authenticated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authenticated {
    /// The user passed a prompt made for this request.
    Prompted,
    /// The gate was unlocked already: no prompt.
    OpenWindow,
}

/// The lock with its clock, its authenticator and the chosen timeout.
pub struct LockGate<C: Clock, A: Authenticator> {
    state: Rc<RefCell<LockState>>,
    clock: Rc<C>,
    authenticator: A,
    timeout: Cell<LockTimeout>,
}

impl<C: Clock + 'static, A: Authenticator> LockGate<C, A> {
    /// A locked gate: nothing is unlocked until the first authentication.
    pub fn new(clock: C, authenticator: A, timeout: LockTimeout) -> LockGate<C, A> {
        LockGate {
            state: Rc::new(RefCell::new(LockState::default())),
            clock: Rc::new(clock),
            authenticator,
            timeout: Cell::new(timeout),
        }
    }

    /// Calls `then(true)` when a password may be used now, asking the user
    /// first when the gate is locked; `then(false)` when they did not pass,
    /// the gate was locked meanwhile, or another prompt is on screen.
    /// `reason` is the sentence the system prompt shows.
    pub fn with_access(&self, reason: &str, then: impl FnOnce(bool) + 'static) {
        let now = self.clock.now();
        let access = self.state.borrow_mut().request(now, self.timeout.get());
        self.answer(access, reason, move |granted| then(granted.is_some()));
    }

    /// Like [`Self::with_access`], and says how the request went through:
    /// `then(Some(Authenticated::Prompted))` when the user passed a prompt
    /// made for it, `then(Some(Authenticated::OpenWindow))` when the gate
    /// was unlocked already, `then(None)` when refused. A password fill
    /// uses it: only a fill that prompted covers the copy of its code
    /// (decision 84).
    pub fn with_access_noting_prompt(
        &self,
        reason: &str,
        then: impl FnOnce(Option<Authenticated>) + 'static,
    ) {
        let now = self.clock.now();
        let access = self.state.borrow_mut().request(now, self.timeout.get());
        self.answer(access, reason, then);
    }

    /// Like [`Self::with_access`], but always asks, even while unlocked:
    /// for an operation that hands out every password at once (an
    /// export, decision 80, 8A). A passed prompt also unlocks the gate
    /// for the usual time, as any authentication does.
    pub fn with_fresh_access(&self, reason: &str, then: impl FnOnce(bool) + 'static) {
        let access = self.state.borrow_mut().request_fresh();
        self.answer(access, reason, move |granted| then(granted.is_some()));
    }

    /// Calls `then(true)` only when the gate is open now, never asking:
    /// for what must not prompt on its own (auto-fill on page load).
    pub fn if_unlocked(&self, then: impl FnOnce(bool)) {
        then(self.is_unlocked());
    }

    /// Hands `access` to `then`, asking the authenticator first when it
    /// says so; `then` learns how it went through, or `None`.
    fn answer(
        &self,
        access: Access,
        reason: &str,
        then: impl FnOnce(Option<Authenticated>) + 'static,
    ) {
        match access {
            Access::Granted => then(Some(Authenticated::OpenWindow)),
            Access::Busy => then(None),
            Access::Ask(ticket) => {
                let state = self.state.clone();
                let clock = self.clock.clone();
                self.authenticator.authenticate(
                    reason,
                    Box::new(move |passed| {
                        let allowed = state.borrow_mut().finish(ticket, passed, clock.now());
                        then(allowed.then_some(Authenticated::Prompted));
                    }),
                );
            }
        }
    }

    /// Locks at once.
    pub fn lock(&self) {
        self.state.borrow_mut().lock();
    }

    /// Whether the gate is open now (Settings shows "Unlocked").
    pub fn is_unlocked(&self) -> bool {
        self.state
            .borrow()
            .is_unlocked(self.clock.now(), self.timeout.get())
    }

    /// The timeout in force.
    pub fn timeout(&self) -> LockTimeout {
        self.timeout.get()
    }

    /// A new timeout applies to the unlock in progress too: shortening it
    /// can lock at once.
    pub fn set_timeout(&self, timeout: LockTimeout) {
        self.timeout.set(timeout);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clock the test moves by hand.
    struct FakeClock {
        start: Instant,
        offset: Rc<Cell<Duration>>,
    }

    impl Clock for FakeClock {
        fn now(&self) -> Instant {
            self.start + self.offset.get()
        }
    }

    type Pending = Rc<RefCell<Vec<(String, Box<dyn FnOnce(bool)>)>>>;

    /// An authenticator whose prompts the test answers when it wants.
    struct FakeAuthenticator {
        pending: Pending,
    }

    impl Authenticator for FakeAuthenticator {
        fn authenticate(&self, reason: &str, done: Box<dyn FnOnce(bool)>) {
            self.pending.borrow_mut().push((reason.to_string(), done));
        }
    }

    struct Harness {
        gate: LockGate<FakeClock, FakeAuthenticator>,
        offset: Rc<Cell<Duration>>,
        pending: Pending,
        answers: Rc<RefCell<Vec<bool>>>,
    }

    impl Harness {
        fn new(timeout: LockTimeout) -> Harness {
            let offset = Rc::new(Cell::new(Duration::ZERO));
            let pending: Pending = Rc::new(RefCell::new(Vec::new()));
            let gate = LockGate::new(
                FakeClock {
                    start: Instant::now(),
                    offset: offset.clone(),
                },
                FakeAuthenticator {
                    pending: pending.clone(),
                },
                timeout,
            );
            Harness {
                gate,
                offset,
                pending,
                answers: Rc::new(RefCell::new(Vec::new())),
            }
        }

        fn request(&self) {
            let answers = self.answers.clone();
            self.gate
                .with_access("fill", move |allowed| answers.borrow_mut().push(allowed));
        }

        /// Answers the oldest prompt on screen.
        fn answer(&self, passed: bool) {
            let (_, done) = self.pending.borrow_mut().remove(0);
            done(passed);
        }

        fn wait(&self, seconds: u64) {
            self.offset
                .set(self.offset.get() + Duration::from_secs(seconds));
        }

        fn prompts(&self) -> usize {
            self.pending.borrow().len()
        }

        fn answers(&self) -> Vec<bool> {
            self.answers.borrow().clone()
        }
    }

    #[test]
    fn the_gate_says_whether_it_prompted() {
        let harness = Harness::new(LockTimeout::Minutes(15));
        let seen: Rc<RefCell<Vec<Option<Authenticated>>>> = Rc::default();
        let record = |seen: &Rc<RefCell<Vec<Option<Authenticated>>>>| {
            let seen = seen.clone();
            move |how| seen.borrow_mut().push(how)
        };
        harness
            .gate
            .with_access_noting_prompt("fill", record(&seen));
        harness.answer(true);
        harness
            .gate
            .with_access_noting_prompt("fill", record(&seen));
        harness.gate.lock();
        harness
            .gate
            .with_access_noting_prompt("fill", record(&seen));
        harness.answer(false);
        assert_eq!(
            *seen.borrow(),
            [
                Some(Authenticated::Prompted),
                Some(Authenticated::OpenWindow),
                None
            ]
        );
    }

    #[test]
    fn the_first_request_asks_and_later_ones_pass_until_the_timeout() {
        let harness = Harness::new(LockTimeout::Minutes(15));
        harness.request();
        assert_eq!(harness.prompts(), 1);
        assert!(harness.answers().is_empty(), "nothing before the answer");
        harness.answer(true);
        assert_eq!(harness.answers(), [true]);
        harness.wait(14 * 60);
        harness.request();
        assert_eq!(harness.prompts(), 0, "still unlocked");
        assert_eq!(harness.answers(), [true, true]);
        harness.wait(60);
        harness.request();
        assert_eq!(harness.prompts(), 1, "15 minutes are over");
    }

    #[test]
    fn a_fresh_request_asks_even_while_unlocked() {
        let harness = Harness::new(LockTimeout::Minutes(60));
        harness.request();
        harness.answer(true);
        assert!(harness.gate.is_unlocked());
        let answers = harness.answers.clone();
        harness
            .gate
            .with_fresh_access("export", move |allowed| answers.borrow_mut().push(allowed));
        assert_eq!(harness.prompts(), 1, "asked although unlocked");
        harness.answer(false);
        assert_eq!(harness.answers(), [true, false]);
    }

    #[test]
    fn a_fresh_request_is_refused_while_a_prompt_is_on_screen() {
        let harness = Harness::new(LockTimeout::DEFAULT);
        harness.request();
        let answers = harness.answers.clone();
        harness
            .gate
            .with_fresh_access("export", move |allowed| answers.borrow_mut().push(allowed));
        assert_eq!(harness.prompts(), 1);
        assert_eq!(harness.answers(), [false]);
    }

    #[test]
    fn a_lock_during_a_fresh_prompt_refuses_it() {
        let harness = Harness::new(LockTimeout::DEFAULT);
        let answers = harness.answers.clone();
        harness
            .gate
            .with_fresh_access("export", move |allowed| answers.borrow_mut().push(allowed));
        harness.gate.lock();
        harness.answer(true);
        assert_eq!(harness.answers(), [false]);
    }

    #[test]
    fn the_unprompted_check_never_asks() {
        let harness = Harness::new(LockTimeout::DEFAULT);
        let seen = Rc::new(Cell::new(None));
        let record = seen.clone();
        harness.gate.if_unlocked(move |open| record.set(Some(open)));
        assert_eq!(seen.get(), Some(false));
        assert_eq!(harness.prompts(), 0);
        harness.request();
        harness.answer(true);
        let record = seen.clone();
        harness.gate.if_unlocked(move |open| record.set(Some(open)));
        assert_eq!(seen.get(), Some(true));
    }

    #[test]
    fn a_failed_authentication_is_refused_and_stays_locked() {
        let harness = Harness::new(LockTimeout::DEFAULT);
        harness.request();
        harness.answer(false);
        assert_eq!(harness.answers(), [false]);
        assert!(!harness.gate.is_unlocked());
        harness.request();
        assert_eq!(harness.prompts(), 1);
    }

    #[test]
    fn every_time_asks_every_time() {
        let harness = Harness::new(LockTimeout::EveryTime);
        harness.request();
        harness.answer(true);
        harness.request();
        assert_eq!(harness.prompts(), 1);
        harness.answer(true);
        assert_eq!(harness.answers(), [true, true]);
        assert!(!harness.gate.is_unlocked());
    }

    #[test]
    fn locking_ends_the_unlock_at_once() {
        let harness = Harness::new(LockTimeout::Minutes(60));
        harness.request();
        harness.answer(true);
        assert!(harness.gate.is_unlocked());
        harness.gate.lock();
        assert!(!harness.gate.is_unlocked());
        harness.request();
        assert_eq!(harness.prompts(), 1);
    }

    #[test]
    fn a_lock_during_the_prompt_refuses_even_a_passed_answer() {
        let harness = Harness::new(LockTimeout::DEFAULT);
        harness.request();
        // The screen locks while the prompt is still on screen.
        harness.gate.lock();
        harness.answer(true);
        assert_eq!(harness.answers(), [false]);
        assert!(!harness.gate.is_unlocked());
    }

    #[test]
    fn requests_during_a_prompt_are_refused_without_another_prompt() {
        let harness = Harness::new(LockTimeout::DEFAULT);
        harness.request();
        harness.request();
        harness.request();
        assert_eq!(harness.prompts(), 1);
        assert_eq!(harness.answers(), [false, false]);
        harness.answer(true);
        assert_eq!(harness.answers(), [false, false, true]);
    }

    #[test]
    fn shortening_the_timeout_applies_to_the_running_unlock() {
        let harness = Harness::new(LockTimeout::Minutes(60));
        harness.request();
        harness.answer(true);
        harness.wait(10 * 60);
        assert!(harness.gate.is_unlocked());
        harness.gate.set_timeout(LockTimeout::Minutes(5));
        assert!(!harness.gate.is_unlocked());
    }

    #[test]
    fn a_clock_running_backwards_counts_as_locked() {
        let mut state = LockState::default();
        let later = Instant::now() + Duration::from_secs(100);
        let Access::Ask(ticket) = state.request(later, LockTimeout::DEFAULT) else {
            panic!("a locked state asks");
        };
        assert!(state.finish(ticket, true, later));
        let earlier = later - Duration::from_secs(1);
        assert!(!state.is_unlocked(earlier, LockTimeout::DEFAULT));
    }

    #[test]
    fn the_reason_reaches_the_prompt() {
        let harness = Harness::new(LockTimeout::DEFAULT);
        harness.gate.with_access("copy the password", |_| {});
        assert_eq!(harness.pending.borrow()[0].0, "copy the password");
    }

    #[test]
    fn only_a_longer_timeout_counts_as_longer() {
        assert!(LockTimeout::Minutes(60).is_longer_than(LockTimeout::Minutes(15)));
        assert!(LockTimeout::Minutes(1).is_longer_than(LockTimeout::EveryTime));
        assert!(!LockTimeout::EveryTime.is_longer_than(LockTimeout::Minutes(1)));
        assert!(!LockTimeout::Minutes(5).is_longer_than(LockTimeout::Minutes(15)));
        assert!(!LockTimeout::DEFAULT.is_longer_than(LockTimeout::DEFAULT));
    }

    #[test]
    fn timeout_codes_round_trip() {
        for choice in LockTimeout::CHOICES {
            assert_eq!(LockTimeout::from_code(&choice.code()), Some(choice));
        }
        assert_eq!(LockTimeout::from_code("7"), None);
        assert_eq!(LockTimeout::from_code(""), None);
        assert_eq!(
            LockTimeout::DEFAULT.duration(),
            Some(Duration::from_secs(900))
        );
    }
}
