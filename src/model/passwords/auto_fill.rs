//! When a login is filled without a click (project decision 80, 3A:
//! "optional per-site auto-fill"; ADR 0048, "Phase 2: auto-fill").
//!
//! Auto-fill is off unless the user turned it on for one login. Even then
//! it happens only when every rule of [`decide`] holds, in this order:
//!
//! 1. not a private window, and the tab has a known place;
//! 2. the report comes from the main frame (a subframe never auto-fills,
//!    not even one of the same origin), whose origin is https and is the
//!    address the tab shows;
//! 3. the tab is on screen;
//! 4. this is the first try since the page committed: one fill per
//!    navigation, whatever the outcome;
//! 5. the tab is not **tainted** ([`NavigationTrail::tainted`]): since
//!    wong's own last load in it (the address field, a bookmark, a
//!    restored tab, the home page), no navigation came from another
//!    origin. A navigation another origin's page started (a link, a form,
//!    a script, a meta refresh), or one that a server redirected across
//!    origins, taints the tab; every later navigation the page on screen
//!    starts, a reload and back or forward keep the taint, so a
//!    reflected script that reloads its page, or a landing page that
//!    sends the tab on to the login page, gains nothing. Only wong's own
//!    load clears it (when no redirect on its way crossed origins). A
//!    navigation whose starter is unknown, and a tab a page opened (a
//!    pop-up, a link opened in a new tab), start tainted. wong cannot
//!    tell a page's script from the user's click on that page, so it
//!    does not try;
//! 6. the login form posts to this same origin (or has no action);
//! 7. exactly one login matches the page (`matching::login_matches`):
//!    with two or more, the user chooses, so nothing is filled;
//! 8. that login was saved on **exactly** this origin: a login with "also
//!    subdomains" is offered on a subdomain in the field menu, never
//!    filled there by itself (a sibling subdomain taken over by someone
//!    else could otherwise reload itself and receive it);
//! 9. that login has auto-fill on;
//! 10. the manager is unlocked now. It never asks: a page load must not
//!     put a Touch ID prompt on screen.
//!
//! Then the script fills only visible fields of that form, after its own
//! live check of the frame's origin, like any fill.

use super::login::{LoginId, LoginMetadata, Place};
use super::matching;
use super::origin::Origin;

/// Why nothing was filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    PrivateWindow,
    UnknownPlace,
    NotMainFrame,
    NotHttps,
    TabHidden,
    AlreadyTried,
    ReachedFromOtherOrigin,
    FormPostsElsewhere,
    NoLogin,
    SeveralLogins,
    /// The one matching login was saved on a parent host ("also
    /// subdomains"): offered in the menu, never auto-filled.
    NotExactOrigin,
    NotOptedIn,
    Locked,
}

/// What to do with a login form a page reported after it loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Fill(LoginId),
    Skip(Skip),
}

/// Where a form posts, as far as auto-fill cares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormAction {
    /// No `action`: it posts to its own page, or the page logs in by
    /// script.
    None,
    /// An address, which must have the page's origin.
    To(Origin),
    /// An address that is not one (`javascript:`, garbage): treated as
    /// elsewhere.
    Unreadable,
}

impl FormAction {
    /// The action a script reported: empty for none.
    pub fn from_report(action: Option<&str>) -> FormAction {
        match action.map(str::trim).filter(|action| !action.is_empty()) {
            None => FormAction::None,
            Some(address) => Origin::parse(address).map_or(FormAction::Unreadable, FormAction::To),
        }
    }

    /// Whether the form posts to `page`'s own origin (rule 6). An
    /// unreadable action counts as elsewhere.
    fn stays_on(&self, page: &Origin) -> bool {
        match self {
            FormAction::None => true,
            FormAction::To(origin) => origin == page,
            FormAction::Unreadable => false,
        }
    }
}

/// Who started a main-frame navigation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Initiator {
    /// Not known (no source frame, a blank or opaque one, or a navigation
    /// wong did not see decided): counts as another origin.
    #[default]
    Unknown,
    /// wong itself: the address field, a bookmark, a restored tab, the
    /// home page (`load_on_wongs_behalf`).
    Own,
    /// A page of this origin (`WKNavigationAction.sourceFrame`): a link, a
    /// form, a script, a meta refresh, a reload or back and forward from
    /// that page.
    Page(Origin),
}

/// Whether a tab that has seen no navigation yet (a new tab, one a page
/// opened) is tainted: yes, until wong's own load clears it.
pub const NEW_TAB_TAINTED: bool = true;

/// How one main-frame navigation went, from its start to its commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationTrail {
    /// Every origin the main frame's request had, in order: the first
    /// request and each server redirect.
    origins: Vec<Option<Origin>>,
    initiator: Initiator,
}

impl NavigationTrail {
    /// A navigation for `address` started by `initiator`.
    pub fn started(address: Option<&str>, initiator: Initiator) -> NavigationTrail {
        NavigationTrail {
            origins: vec![address.and_then(Origin::parse)],
            initiator,
        }
    }

    /// The server redirected the request to `address`.
    pub fn redirected(&mut self, address: Option<&str>) {
        self.origins.push(address.and_then(Origin::parse));
    }

    /// Whether the tab is tainted once this navigation committed at
    /// `page` (`None` for a page without a readable origin), given whether
    /// it was tainted before (`previous_tainted`, [`NEW_TAB_TAINTED`] for
    /// a fresh tab). The taint is sticky (security review M1):
    ///
    /// - wong's own load clears it, unless a redirect on its way crossed
    ///   origins;
    /// - a page's navigation keeps the earlier taint, and adds one when
    ///   that page's origin, or a redirect on the way, is another origin;
    /// - an unknown starter taints.
    pub fn tainted(&self, page: Option<&Origin>, previous_tainted: bool) -> bool {
        let Some(page) = page else {
            return true;
        };
        let redirected_across = self
            .origins
            .iter()
            .any(|origin| origin.as_ref() != Some(page));
        match &self.initiator {
            Initiator::Own => redirected_across,
            Initiator::Page(starter) => previous_tainted || redirected_across || starter != page,
            Initiator::Unknown => true,
        }
    }
}

/// Everything [`decide`] looks at. The facts come from WebKit and wong's
/// own state, never from the page: the script only says that a login
/// form is there, and where it posts.
pub struct Facts<'a> {
    /// The tab's place (`None` when its store is not the expected one).
    pub place: Option<&'a Place>,
    /// `WKFrameInfo.isMainFrame` of the frame that reported.
    pub is_main_frame: bool,
    /// The frame's origin, from `WKFrameInfo`, when it is usable and the
    /// main frame's address has the same one (`frames::frame_verdict`).
    pub page: Option<&'a Origin>,
    pub tab_shown: bool,
    pub already_tried: bool,
    /// Whether the tab is tainted ([`NavigationTrail::tainted`]; a tab
    /// wong saw no navigation of counts as tainted).
    pub tainted: bool,
    pub form_action: &'a FormAction,
    /// Every saved login (metadata only).
    pub logins: &'a [LoginMetadata],
    pub unlocked: bool,
}

/// Whether to fill a login into the form a page reported, and which (see
/// the module's rules).
pub fn decide(facts: &Facts) -> Decision {
    match check(facts) {
        Ok(id) => Decision::Fill(id),
        Err(skip) => Decision::Skip(skip),
    }
}

/// The module's rules in their order; the first that fails names the
/// skip, so the cheap facts are checked before the logins are matched.
fn check(facts: &Facts) -> Result<LoginId, Skip> {
    let place = facts.place.ok_or(Skip::UnknownPlace)?;
    if *place == Place::Private {
        return Err(Skip::PrivateWindow);
    }
    if !facts.is_main_frame {
        return Err(Skip::NotMainFrame);
    }
    let page = facts
        .page
        .filter(|page| page.is_https())
        .ok_or(Skip::NotHttps)?;
    if !facts.tab_shown {
        return Err(Skip::TabHidden);
    }
    if facts.already_tried {
        return Err(Skip::AlreadyTried);
    }
    if facts.tainted {
        return Err(Skip::ReachedFromOtherOrigin);
    }
    if !facts.form_action.stays_on(page) {
        return Err(Skip::FormPostsElsewhere);
    }
    let matches = matching::matching_logins(facts.logins, page, place);
    let login = match matches.as_slice() {
        [] => return Err(Skip::NoLogin),
        [only] => *only,
        _ => return Err(Skip::SeveralLogins),
    };
    if login.origin != *page {
        return Err(Skip::NotExactOrigin);
    }
    if !login.auto_fill {
        return Err(Skip::NotOptedIn);
    }
    if !facts.unlocked {
        return Err(Skip::Locked);
    }
    Ok(login.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(address: &str) -> Origin {
        Origin::parse(address).unwrap()
    }

    fn login(byte: u8, address: &str, auto_fill: bool) -> LoginMetadata {
        let mut login = LoginMetadata::new(
            LoginId::from_random_bytes([byte; 16]),
            origin(address),
            &format!("user{byte}"),
            "",
            1,
        );
        login.auto_fill = auto_fill;
        login
    }

    /// The facts of a case where everything allows a fill; each test
    /// changes one of them.
    struct Case {
        place: Option<Place>,
        is_main_frame: bool,
        page: Option<Origin>,
        tab_shown: bool,
        already_tried: bool,
        tainted: bool,
        form_action: FormAction,
        logins: Vec<LoginMetadata>,
        unlocked: bool,
    }

    impl Case {
        fn allowed() -> Case {
            Case {
                place: Some(Place::Shared),
                is_main_frame: true,
                page: Some(origin("https://bank.example")),
                tab_shown: true,
                already_tried: false,
                tainted: false,
                form_action: FormAction::from_report(Some("https://bank.example/session")),
                logins: vec![
                    login(1, "https://bank.example", true),
                    login(2, "https://other.example", true),
                ],
                unlocked: true,
            }
        }

        fn decide(&self) -> Decision {
            decide(&Facts {
                place: self.place.as_ref(),
                is_main_frame: self.is_main_frame,
                page: self.page.as_ref(),
                tab_shown: self.tab_shown,
                already_tried: self.already_tried,
                tainted: self.tainted,
                form_action: &self.form_action,
                logins: &self.logins,
                unlocked: self.unlocked,
            })
        }
    }

    fn skipped(case: &Case) -> Skip {
        match case.decide() {
            Decision::Skip(skip) => skip,
            Decision::Fill(id) => panic!("filled {id:?}"),
        }
    }

    #[test]
    fn one_opted_in_login_on_its_own_page_is_filled() {
        assert_eq!(
            Case::allowed().decide(),
            Decision::Fill(LoginId::from_random_bytes([1; 16]))
        );
    }

    #[test]
    fn auto_fill_is_off_unless_turned_on() {
        let mut case = Case::allowed();
        case.logins[0].auto_fill = false;
        assert_eq!(skipped(&case), Skip::NotOptedIn);
    }

    #[test]
    fn two_matching_logins_are_never_auto_filled() {
        let mut case = Case::allowed();
        case.logins.push(login(3, "https://bank.example", false));
        assert_eq!(skipped(&case), Skip::SeveralLogins);
        case.logins[2].auto_fill = true;
        assert_eq!(skipped(&case), Skip::SeveralLogins);
    }

    #[test]
    fn no_matching_login_fills_nothing() {
        let mut case = Case::allowed();
        case.page = Some(origin("https://bank.example:8443"));
        case.form_action = FormAction::None;
        assert_eq!(skipped(&case), Skip::NoLogin);
    }

    #[test]
    fn private_windows_and_unknown_places_never_auto_fill() {
        let mut case = Case::allowed();
        case.place = Some(Place::Private);
        assert_eq!(skipped(&case), Skip::PrivateWindow);
        case.place = None;
        assert_eq!(skipped(&case), Skip::UnknownPlace);
    }

    #[test]
    fn subframes_never_auto_fill_even_of_the_same_origin() {
        let mut case = Case::allowed();
        case.is_main_frame = false;
        assert_eq!(skipped(&case), Skip::NotMainFrame);
    }

    #[test]
    fn a_frame_without_a_usable_https_origin_is_skipped() {
        let mut case = Case::allowed();
        case.page = None;
        assert_eq!(skipped(&case), Skip::NotHttps);
        case.page = Some(origin("http://bank.example"));
        assert_eq!(skipped(&case), Skip::NotHttps);
    }

    #[test]
    fn hidden_tabs_and_second_tries_are_skipped() {
        let mut case = Case::allowed();
        case.tab_shown = false;
        assert_eq!(skipped(&case), Skip::TabHidden);
        let mut again = Case::allowed();
        again.already_tried = true;
        assert_eq!(skipped(&again), Skip::AlreadyTried);
    }

    #[test]
    fn a_tainted_tab_is_skipped() {
        let mut case = Case::allowed();
        case.tainted = true;
        assert_eq!(skipped(&case), Skip::ReachedFromOtherOrigin);
    }

    fn bank() -> Origin {
        origin("https://bank.example")
    }

    fn page_of(address: &str) -> Initiator {
        Initiator::Page(origin(address))
    }

    /// Commits the navigations one after another in one tab, starting
    /// from a fresh tab, and returns the taint after each.
    fn walk(steps: &[NavigationTrail], pages: &[&str]) -> Vec<bool> {
        let mut tainted = NEW_TAB_TAINTED;
        steps
            .iter()
            .zip(pages)
            .map(|(trail, page)| {
                tainted = trail.tainted(Origin::parse(page).as_ref(), tainted);
                tainted
            })
            .collect()
    }

    #[test]
    fn wongs_own_load_clears_the_taint_unless_redirected_across() {
        let own = NavigationTrail::started(Some("https://bank.example/login"), Initiator::Own);
        assert!(!own.tainted(Some(&bank()), true));
        let mut bounced =
            NavigationTrail::started(Some("https://tracker.example/go"), Initiator::Own);
        bounced.redirected(Some("https://bank.example/login"));
        assert!(bounced.tainted(Some(&bank()), false));
        let mut within = NavigationTrail::started(Some("https://bank.example/"), Initiator::Own);
        within.redirected(Some("https://bank.example/login"));
        assert!(!within.tainted(Some(&bank()), true));
    }

    #[test]
    fn a_page_of_another_origin_taints() {
        let sent = NavigationTrail::started(
            Some("https://bank.example/login"),
            page_of("https://evil.example"),
        );
        assert!(sent.tainted(Some(&bank()), false));
        let own_link = NavigationTrail::started(
            Some("https://bank.example/login"),
            page_of("https://bank.example"),
        );
        assert!(!own_link.tainted(Some(&bank()), false));
    }

    #[test]
    fn unknown_starters_and_unreadable_pages_taint() {
        let unknown =
            NavigationTrail::started(Some("https://bank.example/login"), Initiator::Unknown);
        assert!(unknown.tainted(Some(&bank()), false));
        let own = NavigationTrail::started(None, Initiator::Own);
        assert!(own.tainted(None, false));
        const { assert!(NEW_TAB_TAINTED, "a fresh tab starts tainted") };
    }

    #[test]
    fn a_reload_after_a_taint_stays_tainted() {
        // evil.example sends the tab to a reflected script on the bank,
        // which reloads its page.
        let steps = [
            NavigationTrail::started(
                Some("https://bank.example/search?q=payload"),
                page_of("https://evil.example"),
            ),
            NavigationTrail::started(
                Some("https://bank.example/search?q=payload"),
                page_of("https://bank.example"),
            ),
        ];
        let pages = ["https://bank.example/search", "https://bank.example/search"];
        assert_eq!(walk(&steps, &pages), [true, true]);
    }

    #[test]
    fn two_hops_through_the_landing_page_stay_tainted() {
        // A link from another site to the bank's home page, which then
        // sends the tab on to its login page by script or meta refresh.
        let steps = [
            NavigationTrail::started(
                Some("https://bank.example/"),
                page_of("https://news.example"),
            ),
            NavigationTrail::started(
                Some("https://bank.example/login"),
                page_of("https://bank.example"),
            ),
            NavigationTrail::started(
                Some("https://bank.example/login"),
                page_of("https://bank.example"),
            ),
        ];
        let pages = [
            "https://bank.example/",
            "https://bank.example/login",
            "https://bank.example/login",
        ];
        assert_eq!(walk(&steps, &pages), [true, true, true]);
    }

    #[test]
    fn a_typed_address_clears_and_same_origin_links_keep_it_clean() {
        let steps = [
            NavigationTrail::started(
                Some("https://bank.example/"),
                page_of("https://news.example"),
            ),
            NavigationTrail::started(Some("https://bank.example/login"), Initiator::Own),
            NavigationTrail::started(
                Some("https://bank.example/account"),
                page_of("https://bank.example"),
            ),
            NavigationTrail::started(
                Some("https://bank.example/login"),
                page_of("https://bank.example"),
            ),
        ];
        let pages = [
            "https://bank.example/",
            "https://bank.example/login",
            "https://bank.example/account",
            "https://bank.example/login",
        ];
        assert_eq!(walk(&steps, &pages), [true, false, false, false]);
    }

    #[test]
    fn a_tab_a_page_opened_starts_tainted() {
        // A pop-up or a link opened in a new tab: its first navigation is
        // the page's, from a fresh tab.
        let opened = NavigationTrail::started(
            Some("https://bank.example/login"),
            page_of("https://bank.example"),
        );
        assert!(opened.tainted(Some(&bank()), NEW_TAB_TAINTED));
    }

    #[test]
    fn a_form_posting_to_another_origin_is_skipped() {
        let mut case = Case::allowed();
        for action in [
            "https://collector.example/steal",
            "javascript:void(0)",
            "http://bank.example/session",
        ] {
            case.form_action = FormAction::from_report(Some(action));
            assert_eq!(skipped(&case), Skip::FormPostsElsewhere, "{action}");
        }
        case.form_action = FormAction::from_report(Some(""));
        assert!(matches!(case.decide(), Decision::Fill(_)));
        case.form_action = FormAction::from_report(None);
        assert!(matches!(case.decide(), Decision::Fill(_)));
    }

    #[test]
    fn a_locked_manager_fills_nothing_and_asks_nothing() {
        let mut case = Case::allowed();
        case.unlocked = false;
        assert_eq!(skipped(&case), Skip::Locked);
    }

    #[test]
    fn a_container_login_auto_fills_only_in_its_container() {
        let mut case = Case::allowed();
        case.logins[0].container = "work".to_string();
        assert_eq!(skipped(&case), Skip::NoLogin);
        case.place = Some(Place::Container("work".to_string()));
        assert!(matches!(case.decide(), Decision::Fill(_)));
    }

    #[test]
    fn a_subdomain_login_is_never_auto_filled_on_a_subdomain() {
        let mut parent = login(7, "https://example.com", true);
        parent.subdomains = true;
        for (page, expected) in [
            ("https://x.example.com", Skip::NotExactOrigin),
            ("https://login.x.example.com", Skip::NotExactOrigin),
        ] {
            let mut case = Case::allowed();
            case.page = Some(origin(page));
            case.form_action = FormAction::None;
            case.logins = vec![parent.clone()];
            assert_eq!(skipped(&case), expected, "{page}");
        }
        let mut home = Case::allowed();
        home.page = Some(origin("https://example.com"));
        home.form_action = FormAction::None;
        home.logins = vec![parent];
        assert!(matches!(home.decide(), Decision::Fill(_)), "its own origin");
    }

    #[test]
    fn a_subdomain_login_counts_as_a_match() {
        let mut case = Case::allowed();
        let mut wide = login(4, "https://example", false);
        wide.subdomains = true;
        // One-label hosts never cover subdomains, so this one is no match.
        case.logins.push(wide);
        assert!(matches!(case.decide(), Decision::Fill(_)));
        let mut parent = login(5, "https://parent.example", false);
        parent.subdomains = true;
        case.page = Some(origin("https://eu.parent.example"));
        case.form_action = FormAction::None;
        case.logins = vec![parent, login(6, "https://eu.parent.example", true)];
        assert_eq!(skipped(&case), Skip::SeveralLogins);
    }
}
