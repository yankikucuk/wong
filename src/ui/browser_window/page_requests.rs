//! Answering what pages ask for: camera, microphone, location, logins and
//! files to upload.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    // MARK: Site permissions
    /// Answers a camera/microphone request from the remembered decision, or
    /// asks the user (project decision 30, 7g).
    pub(super) fn decide_media_permission(
        &self,
        origin: &WKSecurityOrigin,
        kind: WKMediaCaptureType,
        decision_handler: block2::RcBlock<dyn Fn(WKPermissionDecision)>,
    ) {
        let asking = AskingPage::of(origin, self.ivars().mode);
        let (capabilities, question): (&[Capability], Text) = if kind == WKMediaCaptureType::Camera
        {
            (&[Capability::Camera], Text::PermissionCamera)
        } else if kind == WKMediaCaptureType::Microphone {
            (&[Capability::Microphone], Text::PermissionMicrophone)
        } else {
            (
                &[Capability::Camera, Capability::Microphone],
                Text::PermissionCameraAndMicrophone,
            )
        };
        let saved: Vec<Option<Decision>> = capabilities
            .iter()
            .map(|capability| asking.saved_answer(*capability))
            .collect();
        match site_permissions::combined(&saved) {
            Some(Decision::Allow) => return decision_handler.call((WKPermissionDecision::Grant,)),
            Some(Decision::Deny) => return decision_handler.call((WKPermissionDecision::Deny,)),
            None => {}
        }
        let Some(window) = self.ivars().window.get() else {
            return decision_handler.call((WKPermissionDecision::Deny,));
        };
        let capabilities = capabilities.to_vec();
        let question = text(question).replace("{site}", &asking.name);
        let remember = self.remember_choice(&asking, page_dialogs::RememberChoice::Offered);
        page_dialogs::show_permission_request(
            window,
            &question,
            remember,
            move |allowed, remember| {
                let decision = if allowed {
                    Decision::Allow
                } else {
                    Decision::Deny
                };
                if remember {
                    for capability in &capabilities {
                        asking.remember(*capability, decision);
                    }
                }
                let answer = if allowed {
                    WKPermissionDecision::Grant
                } else {
                    WKPermissionDecision::Deny
                };
                decision_handler.call((answer,));
            },
            self.mtm(),
        );
    }

    /// Location requests: refused at once by default; with "Ask" in
    /// Settings they work like camera requests.
    pub(super) fn decide_location_permission(
        &self,
        origin: &WKSecurityOrigin,
        decision_handler: block2::RcBlock<dyn Fn(WKPermissionDecision)>,
    ) {
        if !settings::location_requests_allowed() {
            return decision_handler.call((WKPermissionDecision::Deny,));
        }
        let asking = AskingPage::of(origin, self.ivars().mode);
        match asking.saved_answer(Capability::Location) {
            Some(Decision::Allow) => return decision_handler.call((WKPermissionDecision::Grant,)),
            Some(Decision::Deny) => return decision_handler.call((WKPermissionDecision::Deny,)),
            None => {}
        }
        let Some(window) = self.ivars().window.get() else {
            return decision_handler.call((WKPermissionDecision::Deny,));
        };
        let question = text(Text::PermissionLocation).replace("{site}", &asking.name);
        let remember = self.remember_choice(&asking, page_dialogs::RememberChoice::Offered);
        page_dialogs::show_permission_request(
            window,
            &question,
            remember,
            move |allowed, remember| {
                if remember {
                    let decision = if allowed {
                        Decision::Allow
                    } else {
                        Decision::Deny
                    };
                    asking.remember(Capability::Location, decision);
                }
                let answer = if allowed {
                    WKPermissionDecision::Grant
                } else {
                    WKPermissionDecision::Deny
                };
                decision_handler.call((answer,));
            },
            self.mtm(),
        );
    }

    /// Whether an answer for `asking` may be remembered: never in private
    /// windows, never for pages without a web origin; otherwise `offered`.
    fn remember_choice(
        &self,
        asking: &AskingPage,
        offered: page_dialogs::RememberChoice,
    ) -> page_dialogs::RememberChoice {
        if self.ivars().mode == BrowsingMode::Standard && asking.origin.is_some() {
            offered
        } else {
            page_dialogs::RememberChoice::Unavailable
        }
    }

    // MARK: Downloads
    /// Decides whether a download WebKit is about to start may go ahead
    /// (decision 53b) and tells `done`. The site's remembered answer is
    /// used when there is one (never in a private window); otherwise the
    /// user is asked, with "remember" already on so a site asks once. While a question is open, other
    /// downloads from this window are refused rather than stacked up as
    /// more questions.
    ///
    /// The site asked about is the page the tab shows; for a tab that shows
    /// no website yet (a typed address, a link opened in a new tab) it is
    /// the site the file comes from.
    pub(super) fn ask_before_download(
        &self,
        web_view: &WKWebView,
        file: Option<&NSURL>,
        done: impl Fn(bool) + 'static,
    ) {
        let asking = AskingPage::starting_download(web_view, file, self.ivars().mode);
        match asking.saved_answer(Capability::Downloads) {
            Some(Decision::Allow) => return done(true),
            Some(Decision::Deny) => return done(false),
            None => {}
        }
        let Some(window) = self.ivars().window.get() else {
            return done(false);
        };
        if self.ivars().download_question_open.replace(true) {
            return done(false);
        }
        let question = text(Text::PermissionDownloads).replace("{site}", &asking.name);
        let remember = self.remember_choice(&asking, page_dialogs::RememberChoice::Ticked);
        let controller = self.retain();
        page_dialogs::show_permission_request(
            window,
            &question,
            remember,
            move |allowed, remember| {
                controller.ivars().download_question_open.set(false);
                if remember {
                    let decision = if allowed {
                        Decision::Allow
                    } else {
                        Decision::Deny
                    };
                    asking.remember(Capability::Downloads, decision);
                }
                done(allowed);
            },
            self.mtm(),
        );
    }

    // MARK: Site login
    /// Asks for credentials when a site uses HTTP Basic, Digest or NTLM
    /// authentication. Credentials last for this session only.
    pub(super) fn answer_authentication_challenge(
        &self,
        web_view: &WKWebView,
        challenge: &NSURLAuthenticationChallenge,
        completion_handler: block2::RcBlock<
            dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
        >,
    ) {
        let challenge = unwrap_forwarding_proxy(challenge);
        // Debug builds only: the local test page's certificate, when one
        // was named at launch (ADR 0048).
        #[cfg(debug_assertions)]
        if let Some(credential) = crate::services::test_certificate::credential_for(&challenge) {
            return completion_handler.call((
                NSURLSessionAuthChallengeDisposition::UseCredential,
                Retained::as_ptr(&credential).cast_mut(),
            ));
        }
        let space = challenge.protectionSpace();
        let previous_failures = challenge.previousFailureCount();
        let method = space.authenticationMethod();
        let asks_for_password = unsafe {
            [
                NSURLAuthenticationMethodHTTPBasic,
                NSURLAuthenticationMethodHTTPDigest,
                NSURLAuthenticationMethodNTLM,
                NSURLAuthenticationMethodDefault,
            ]
        }
        .iter()
        .any(|candidate| method.isEqualToString(candidate));
        // Only the page's own site may ask: a picture or script from another
        // site must not put a login sheet over the page (a phishing trick,
        // decision 46 audit). While a page loads, the web view's address is
        // already the new one, so a site asking for its own login still
        // gets the sheet.
        let page_host = unsafe { web_view.URL() }.and_then(|url| url.host());
        let same_site = page_host.is_some_and(|page_host| {
            is_same_site(&page_host.to_string(), &space.host().to_string())
        });
        let window = self.ivars().window.get();
        let (true, true, Some(window)) = (asks_for_password, same_site, window) else {
            return completion_handler.call((
                NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                ptr::null_mut(),
            ));
        };
        let request = page_dialogs::LoginRequest {
            site: space.host().to_string(),
            realm: space.realm().map(|realm| realm.to_string()),
            failed_before: previous_failures > 0,
            insecure: !space.receivesCredentialSecurely(),
        };
        page_dialogs::show_login(
            window,
            &request,
            move |answer| match answer {
                Some((user, password)) => {
                    let credential = NSURLCredential::credentialWithUser_password_persistence(
                        &NSString::from_str(&user),
                        &NSString::from_str(&password),
                        NSURLCredentialPersistence::ForSession,
                    );
                    completion_handler.call((
                        NSURLSessionAuthChallengeDisposition::UseCredential,
                        Retained::as_ptr(&credential).cast_mut(),
                    ));
                }
                // The site's own "unauthorised" page is shown.
                None => completion_handler.call((
                    NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                    ptr::null_mut(),
                )),
            },
            self.mtm(),
        );
    }

    // MARK: File upload
    /// Shows an open sheet for a file input and hands the chosen files to
    /// the page (nothing when cancelled).
    pub(super) fn choose_files_for_upload(
        &self,
        parameters: &WKOpenPanelParameters,
        completion_handler: block2::RcBlock<dyn Fn(*mut NSArray<NSURL>)>,
    ) {
        let Some(window) = self.ivars().window.get() else {
            return completion_handler.call((ptr::null_mut(),));
        };
        let panel = objc2_app_kit::NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(unsafe { parameters.allowsDirectories() });
        panel.setAllowsMultipleSelection(unsafe { parameters.allowsMultipleSelection() });
        panel.setPrompt(Some(&NSString::from_str(text(Text::PanelChoose))));
        let chosen = panel.clone();
        let done = block2::RcBlock::new(move |response: isize| {
            if response == objc2_app_kit::NSModalResponseOK {
                let urls = chosen.URLs();
                completion_handler.call((Retained::as_ptr(&urls).cast_mut(),));
            } else {
                completion_handler.call((ptr::null_mut(),));
            }
        });
        panel.beginSheetModalForWindow_completionHandler(window, &done);
    }
}

/// The page behind a permission request: the origin its answers are kept
/// for (decision 53c) and the name shown in the question.
struct AskingPage {
    /// `None` for pages that are not web origins (local files); those are
    /// asked every time.
    origin: Option<String>,
    /// How the question names the page.
    name: String,
    /// The mode of the window the page is in: a private window neither
    /// reads nor writes remembered answers.
    mode: BrowsingMode,
}

impl AskingPage {
    /// The page of the security origin WebKit asks for.
    fn of(origin: &WKSecurityOrigin, mode: BrowsingMode) -> AskingPage {
        let (scheme, host, port) = unsafe { (origin.protocol(), origin.host(), origin.port()) };
        let origin = site_permissions::origin(
            &scheme.to_string(),
            &host.to_string(),
            u16::try_from(port).ok(),
        );
        AskingPage::named(origin, mode)
    }

    /// The page a download is asked about: the one the tab shows, or the
    /// file's own site when the tab shows no website yet.
    fn starting_download(
        web_view: &WKWebView,
        file: Option<&NSURL>,
        mode: BrowsingMode,
    ) -> AskingPage {
        let shown_page = unsafe { web_view.backForwardList().currentItem() }
            .and_then(|item| history_item_url(&item))
            .and_then(|page| origin_of_url(&page));
        let origin = shown_page.or_else(|| file.and_then(origin_of_url));
        AskingPage::named(origin, mode)
    }

    /// The page of `origin`, named by its site, or "this page" when it
    /// has no web origin.
    fn named(origin: Option<String>, mode: BrowsingMode) -> AskingPage {
        let name = match &origin {
            Some(origin) => site_permissions::display_name(origin).to_string(),
            None => text(Text::PermissionThisPage).to_string(),
        };
        AskingPage { origin, name, mode }
    }

    /// The remembered answer this page's window may act on: none in a
    /// private window, which asks every time, so a site cannot learn from
    /// a silent grant or refusal what was answered in standard browsing.
    fn saved_answer(&self, capability: Capability) -> Option<Decision> {
        let origin = self.origin.as_deref()?;
        site_permissions::answer_for_window(self.mode == BrowsingMode::Private, || {
            settings::media_permission(origin, capability)
        })
    }

    /// Stores an answer for a standard window's page. The question never
    /// offers "remember" in a private window; this check keeps the rule
    /// here as well.
    fn remember(&self, capability: Capability, decision: Decision) {
        if self.mode != BrowsingMode::Standard {
            return;
        }
        if let Some(origin) = &self.origin {
            settings::set_media_permission(origin, capability, Some(decision));
        }
    }
}

/// Whether two hosts belong to the same site: equal, or one inside the
/// other (`login.example.com` and `example.com`).
fn is_same_site(page_host: &str, asking_host: &str) -> bool {
    let page = page_host.trim_start_matches("www.").to_ascii_lowercase();
    let asking = asking_host.trim_start_matches("www.").to_ascii_lowercase();
    page == asking || page.ends_with(&format!(".{asking}")) || asking.ends_with(&format!(".{page}"))
}

/// A history item's address, or `None` when WebKit has none for it. The
/// objc2 getter is declared never nil and would panic and abort the app on
/// nil, as `url_response_of` in the window controller explains for
/// navigation responses; this asks with an optional result instead.
fn history_item_url(item: &objc2_web_kit::WKBackForwardListItem) -> Option<Retained<NSURL>> {
    unsafe { objc2::msg_send![item, URL] }
}

#[cfg(test)]
mod tests {
    use super::is_same_site;

    #[test]
    fn only_the_page_site_may_ask_for_a_login() {
        assert!(is_same_site("example.com", "example.com"));
        assert!(is_same_site("www.example.com", "login.example.com"));
        assert!(is_same_site("intranet.example.com", "example.com"));
        assert!(!is_same_site("forum.example", "attacker.example"));
        assert!(!is_same_site("example.com", "badexample.com"));
    }
}
