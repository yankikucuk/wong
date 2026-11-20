//! What the site information panel says about a site (decision 55, ADR
//! 0034 step S6): one line per thing wong does or allows for the site.
//!
//! The panel shows a short list: trackers and ads, cookies from other
//! sites, camera and microphone, location, downloads. Each line names a
//! subject and where it stands, and says which remembered answers a
//! "Forget" beside it takes away. There are no counts (decision 44).
//!
//! Pure and tested; the window gathers the [`SiteFacts`] from the
//! settings and draws the lines.

use super::site_permissions::{Capability, Decision};

/// What a line of the list is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// Tracker and ad blocking (the content rule lists).
    Trackers,
    /// Cookies set by other sites than the one shown.
    OtherSiteCookies,
    /// Camera and microphone with the same standing, on one line.
    CameraAndMicrophone,
    /// The camera alone, when the microphone stands differently.
    Camera,
    /// The microphone alone, when the camera stands differently.
    Microphone,
    Location,
    Downloads,
}

/// Where a subject stands for the site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Kept away from the site, or refused to it.
    Blocked,
    /// Blocking is switched off, for this site or everywhere.
    NotBlocked,
    /// The site may use it without being asked again.
    Allowed,
    /// wong asks the user each time the site wants it.
    Asks,
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusLine {
    /// What the line is about.
    pub subject: Subject,
    /// Where it stands for the site.
    pub standing: Standing,
    /// Whether the line carries a check mark: protection that is working.
    pub assured: bool,
    /// The remembered answers behind this line. Empty when nothing was
    /// remembered; otherwise "Forget" removes exactly these.
    pub remembered: Vec<Capability>,
}

/// What is known about the shown site.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SiteFacts {
    /// Tracker and ad blocking is on in Settings.
    pub protection_enabled: bool,
    /// The user switched blocking off for this site.
    pub protection_off_for_site: bool,
    /// Settings > Privacy lets sites ask for the location; otherwise
    /// every request is refused.
    pub location_may_be_asked: bool,
    /// The remembered answers for the page's origin.
    pub camera: Option<Decision>,
    /// The remembered microphone answer.
    pub microphone: Option<Decision>,
    /// The remembered location answer.
    pub location: Option<Decision>,
    /// The remembered downloads answer.
    pub downloads: Option<Decision>,
}

impl SiteFacts {
    /// Whether trackers and ads are being blocked on the site: what the
    /// panel's master switch shows.
    pub fn is_protected(&self) -> bool {
        self.protection_enabled && !self.protection_off_for_site
    }
}

/// The lines of the list, in the order the panel shows them.
pub fn status_lines(facts: &SiteFacts) -> Vec<StatusLine> {
    let mut lines = vec![
        StatusLine {
            subject: Subject::Trackers,
            standing: if facts.is_protected() {
                Standing::Blocked
            } else {
                Standing::NotBlocked
            },
            assured: facts.is_protected(),
            remembered: Vec::new(),
        },
        // WebKit keeps other sites' cookies out whatever the switch says
        // (measured for ADR 0033), so this line never changes.
        StatusLine {
            subject: Subject::OtherSiteCookies,
            standing: Standing::Blocked,
            assured: true,
            remembered: Vec::new(),
        },
    ];
    if facts.camera == facts.microphone {
        lines.push(answered(
            Subject::CameraAndMicrophone,
            facts.camera,
            &[Capability::Camera, Capability::Microphone],
        ));
    } else {
        lines.push(answered(
            Subject::Camera,
            facts.camera,
            &[Capability::Camera],
        ));
        lines.push(answered(
            Subject::Microphone,
            facts.microphone,
            &[Capability::Microphone],
        ));
    }
    lines.push(location_line(facts));
    lines.push(answered(
        Subject::Downloads,
        facts.downloads,
        &[Capability::Downloads],
    ));
    lines
}

/// A line for something the site has to ask for: the remembered answer,
/// or "asks" when there is none.
fn answered(subject: Subject, answer: Option<Decision>, capabilities: &[Capability]) -> StatusLine {
    StatusLine {
        subject,
        standing: match answer {
            Some(Decision::Allow) => Standing::Allowed,
            Some(Decision::Deny) => Standing::Blocked,
            None => Standing::Asks,
        },
        assured: false,
        remembered: match answer {
            Some(_) => capabilities.to_vec(),
            None => Vec::new(),
        },
    }
}

/// The location line. While Settings refuses every location request, the
/// line says so whatever was remembered earlier; a remembered answer can
/// still be forgotten.
fn location_line(facts: &SiteFacts) -> StatusLine {
    let mut line = answered(Subject::Location, facts.location, &[Capability::Location]);
    if !facts.location_may_be_asked {
        line.standing = Standing::Blocked;
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn protected() -> SiteFacts {
        SiteFacts {
            protection_enabled: true,
            ..SiteFacts::default()
        }
    }

    fn line(lines: &[StatusLine], subject: Subject) -> &StatusLine {
        lines
            .iter()
            .find(|line| line.subject == subject)
            .expect("the subject has a line")
    }

    #[test]
    fn a_site_without_answers_shows_five_lines_in_order() {
        let lines = status_lines(&protected());
        let subjects: Vec<Subject> = lines.iter().map(|line| line.subject).collect();
        assert_eq!(
            subjects,
            [
                Subject::Trackers,
                Subject::OtherSiteCookies,
                Subject::CameraAndMicrophone,
                Subject::Location,
                Subject::Downloads,
            ]
        );
        assert!(lines.iter().all(|line| line.remembered.is_empty()));
        assert_eq!(
            line(&lines, Subject::CameraAndMicrophone).standing,
            Standing::Asks
        );
        assert_eq!(line(&lines, Subject::Downloads).standing, Standing::Asks);
    }

    #[test]
    fn trackers_are_blocked_only_while_protection_is_on_for_the_site() {
        let on = status_lines(&protected());
        assert_eq!(line(&on, Subject::Trackers).standing, Standing::Blocked);
        assert!(line(&on, Subject::Trackers).assured);

        let off_for_site = SiteFacts {
            protection_off_for_site: true,
            ..protected()
        };
        assert!(!off_for_site.is_protected());
        let lines = status_lines(&off_for_site);
        assert_eq!(
            line(&lines, Subject::Trackers).standing,
            Standing::NotBlocked
        );
        assert!(!line(&lines, Subject::Trackers).assured);

        let off_everywhere = SiteFacts::default();
        assert!(!off_everywhere.is_protected());
        assert_eq!(
            line(&status_lines(&off_everywhere), Subject::Trackers).standing,
            Standing::NotBlocked
        );
    }

    #[test]
    fn other_sites_cookies_stay_blocked_whatever_the_switch_says() {
        for facts in [protected(), SiteFacts::default()] {
            let lines = status_lines(&facts);
            let cookies = line(&lines, Subject::OtherSiteCookies);
            assert_eq!(cookies.standing, Standing::Blocked);
            assert!(cookies.assured);
        }
    }

    #[test]
    fn camera_and_microphone_share_a_line_while_they_agree() {
        let both_allowed = SiteFacts {
            camera: Some(Decision::Allow),
            microphone: Some(Decision::Allow),
            ..protected()
        };
        let lines = status_lines(&both_allowed);
        let media = line(&lines, Subject::CameraAndMicrophone);
        assert_eq!(media.standing, Standing::Allowed);
        assert_eq!(
            media.remembered,
            [Capability::Camera, Capability::Microphone]
        );
    }

    #[test]
    fn camera_and_microphone_split_when_they_differ() {
        let camera_only = SiteFacts {
            camera: Some(Decision::Deny),
            ..protected()
        };
        let lines = status_lines(&camera_only);
        assert!(
            lines
                .iter()
                .all(|line| line.subject != Subject::CameraAndMicrophone)
        );
        let camera = line(&lines, Subject::Camera);
        assert_eq!(camera.standing, Standing::Blocked);
        assert_eq!(camera.remembered, [Capability::Camera]);
        let microphone = line(&lines, Subject::Microphone);
        assert_eq!(microphone.standing, Standing::Asks);
        assert!(microphone.remembered.is_empty());
    }

    #[test]
    fn location_is_blocked_unless_settings_let_sites_ask() {
        let lines = status_lines(&protected());
        assert_eq!(line(&lines, Subject::Location).standing, Standing::Blocked);

        let may_ask = SiteFacts {
            location_may_be_asked: true,
            ..protected()
        };
        assert_eq!(
            line(&status_lines(&may_ask), Subject::Location).standing,
            Standing::Asks
        );

        let allowed = SiteFacts {
            location: Some(Decision::Allow),
            ..may_ask
        };
        let lines = status_lines(&allowed);
        assert_eq!(line(&lines, Subject::Location).standing, Standing::Allowed);
        assert_eq!(
            line(&lines, Subject::Location).remembered,
            [Capability::Location]
        );
    }

    #[test]
    fn a_remembered_location_answer_can_be_forgotten_while_location_is_off() {
        let remembered_then_switched_off = SiteFacts {
            location: Some(Decision::Allow),
            ..protected()
        };
        let lines = status_lines(&remembered_then_switched_off);
        let location = line(&lines, Subject::Location);
        assert_eq!(location.standing, Standing::Blocked);
        assert_eq!(location.remembered, [Capability::Location]);
    }

    #[test]
    fn a_remembered_download_answer_shows_and_can_be_forgotten() {
        for (answer, standing) in [
            (Decision::Allow, Standing::Allowed),
            (Decision::Deny, Standing::Blocked),
        ] {
            let facts = SiteFacts {
                downloads: Some(answer),
                ..protected()
            };
            let lines = status_lines(&facts);
            let downloads = line(&lines, Subject::Downloads);
            assert_eq!(downloads.standing, standing);
            assert_eq!(downloads.remembered, [Capability::Downloads]);
        }
    }
}
