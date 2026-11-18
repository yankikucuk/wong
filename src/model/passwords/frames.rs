//! Which frames the password manager listens to and fills (ADR 0048,
//! "Detecting logins").
//!
//! The facts come from WebKit, never from the page: the frame's
//! `securityOrigin` and `isMainFrame` from `WKScriptMessage.frameInfo`,
//! and the main frame's origin from the web view's current address. A
//! frame is used only when it is https and is either the main frame or a
//! subframe of the same origin as the main frame. Everything else (plain
//! http, `about:`, `data:`, `blob:`, `file:`, wong's own pages, extension
//! pages, a cross-origin iframe on a login page) is ignored, so it can
//! neither report a capture nor receive a login.

use super::origin::Origin;

/// What WebKit says about a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameFacts {
    /// `securityOrigin.protocol`, `host` and `port` (0 for the default).
    pub scheme: String,
    pub host: String,
    pub port: u16,
    /// `isMainFrame`.
    pub is_main_frame: bool,
}

/// Whether to use a frame, and its origin when so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameVerdict {
    /// Listen to it and fill it; this is its origin.
    Use(Origin),
    /// Ignore it, for this reason.
    Ignore(Ignored),
}

/// Why a frame is ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ignored {
    /// Not an https frame (http, `about:`, `data:`, `blob:`, `file:`,
    /// `wong:`, an extension page, an opaque origin).
    NotHttps,
    /// A subframe whose origin is not the main frame's.
    CrossOriginFrame,
    /// The main frame's origin is unknown or not https, so a subframe
    /// cannot be judged.
    UnknownTopOrigin,
}

/// The verdict for the frame `facts` describe, in a page whose main frame
/// has `top` (the web view's current address's origin).
pub fn frame_verdict(facts: &FrameFacts, top: Option<&Origin>) -> FrameVerdict {
    let origin =
        Origin::from_parts(&facts.scheme, &facts.host, Some(facts.port)).filter(Origin::is_https);
    let Some(origin) = origin else {
        return FrameVerdict::Ignore(Ignored::NotHttps);
    };
    let Some(top) = top.filter(|top| top.is_https()) else {
        return FrameVerdict::Ignore(Ignored::UnknownTopOrigin);
    };
    if facts.is_main_frame {
        // The main frame's own report must agree with the address the
        // web view shows; a mismatch means the page moved on meanwhile.
        return if origin == *top {
            FrameVerdict::Use(origin)
        } else {
            FrameVerdict::Ignore(Ignored::UnknownTopOrigin)
        };
    }
    if origin == *top {
        FrameVerdict::Use(origin)
    } else {
        FrameVerdict::Ignore(Ignored::CrossOriginFrame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(scheme: &str, host: &str, port: u16, is_main_frame: bool) -> FrameFacts {
        FrameFacts {
            scheme: scheme.to_string(),
            host: host.to_string(),
            port,
            is_main_frame,
        }
    }

    fn top(address: &str) -> Origin {
        Origin::parse(address).unwrap()
    }

    #[test]
    fn the_https_main_frame_is_used() {
        let verdict = frame_verdict(
            &facts("https", "example.com", 0, true),
            Some(&top("https://example.com/login")),
        );
        assert_eq!(verdict, FrameVerdict::Use(top("https://example.com")));
    }

    #[test]
    fn a_same_origin_subframe_is_used() {
        let verdict = frame_verdict(
            &facts("https", "example.com", 443, false),
            Some(&top("https://example.com")),
        );
        assert_eq!(verdict, FrameVerdict::Use(top("https://example.com")));
    }

    #[test]
    fn a_cross_origin_subframe_is_ignored() {
        for (host, port) in [
            ("ads.example.net", 0),
            ("example.com", 8443),
            ("www.example.com", 0),
        ] {
            let verdict = frame_verdict(
                &facts("https", host, port, false),
                Some(&top("https://example.com")),
            );
            assert_eq!(
                verdict,
                FrameVerdict::Ignore(Ignored::CrossOriginFrame),
                "{host}"
            );
        }
    }

    #[test]
    fn frames_that_are_not_https_are_ignored() {
        let page = top("https://example.com");
        for (scheme, host) in [
            ("http", "example.com"),
            ("about", ""),
            ("data", ""),
            ("blob", "example.com"),
            ("file", ""),
            ("wong", "history"),
            ("webkit-extension", "0a1b2c3d"),
            ("", ""),
        ] {
            let verdict = frame_verdict(&facts(scheme, host, 0, true), Some(&page));
            assert_eq!(
                verdict,
                FrameVerdict::Ignore(Ignored::NotHttps),
                "{scheme}:"
            );
        }
    }

    #[test]
    fn without_a_secure_top_origin_nothing_is_used() {
        let frame = facts("https", "example.com", 0, false);
        assert_eq!(
            frame_verdict(&frame, None),
            FrameVerdict::Ignore(Ignored::UnknownTopOrigin)
        );
        assert_eq!(
            frame_verdict(&frame, Some(&top("http://example.com"))),
            FrameVerdict::Ignore(Ignored::UnknownTopOrigin)
        );
    }

    #[test]
    fn a_main_frame_that_disagrees_with_the_address_is_ignored() {
        let verdict = frame_verdict(
            &facts("https", "example.com", 0, true),
            Some(&top("https://other.example")),
        );
        assert_eq!(verdict, FrameVerdict::Ignore(Ignored::UnknownTopOrigin));
    }
}
