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
        let host = unsafe { origin.host() }.to_string();
        let site = content_blocking::site_key(&host);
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
            .map(|capability| settings::media_permission(&site, *capability))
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
        let question = text(question).replace("{site}", &site);
        let can_remember = self.ivars().mode == BrowsingMode::Standard;
        page_dialogs::show_permission_request(
            window,
            &question,
            can_remember,
            move |allowed, remember| {
                let decision = if allowed {
                    Decision::Allow
                } else {
                    Decision::Deny
                };
                if remember {
                    for capability in &capabilities {
                        settings::set_media_permission(&site, *capability, Some(decision));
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
        let site = content_blocking::site_key(&unsafe { origin.host() }.to_string());
        match settings::media_permission(&site, Capability::Location) {
            Some(Decision::Allow) => return decision_handler.call((WKPermissionDecision::Grant,)),
            Some(Decision::Deny) => return decision_handler.call((WKPermissionDecision::Deny,)),
            None => {}
        }
        let Some(window) = self.ivars().window.get() else {
            return decision_handler.call((WKPermissionDecision::Deny,));
        };
        let question = text(Text::PermissionLocation).replace("{site}", &site);
        let can_remember = self.ivars().mode == BrowsingMode::Standard;
        page_dialogs::show_permission_request(
            window,
            &question,
            can_remember,
            move |allowed, remember| {
                if remember {
                    let decision = if allowed {
                        Decision::Allow
                    } else {
                        Decision::Deny
                    };
                    settings::set_media_permission(&site, Capability::Location, Some(decision));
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

/// Whether two hosts belong to the same site: equal, or one inside the
/// other (`login.example.com` and `example.com`).
fn is_same_site(page_host: &str, asking_host: &str) -> bool {
    let page = page_host.trim_start_matches("www.").to_ascii_lowercase();
    let asking = asking_host.trim_start_matches("www.").to_ascii_lowercase();
    page == asking || page.ends_with(&format!(".{asking}")) || asking.ends_with(&format!(".{page}"))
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
