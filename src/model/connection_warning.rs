//! Whether a page gets the insecure-connection warning, and how strong
//! (decision 56d). Pure and tested; the window passes the scheme of the
//! shown page's address and whether a password field was seen on it.

/// The warning the address field shows at its leading edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionWarning {
    /// The page came over plain http: what is read and typed there can be
    /// seen and changed on the way.
    Insecure,
    /// As `Insecure`, and the page has a password field, so a password
    /// typed there would travel unencrypted.
    InsecureWithPassword,
}

/// The warning for a page whose address has `scheme`. Only plain http is
/// warned about: https is encrypted, and wong's own pages, local files
/// and blank pages never leave the Mac.
pub fn connection_warning(
    scheme: Option<&str>,
    has_password_field: bool,
) -> Option<ConnectionWarning> {
    let is_plain_http = scheme.is_some_and(|scheme| scheme.eq_ignore_ascii_case("http"));
    match (is_plain_http, has_password_field) {
        (false, _) => None,
        (true, false) => Some(ConnectionWarning::Insecure),
        (true, true) => Some(ConnectionWarning::InsecureWithPassword),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_http_is_warned_about() {
        assert_eq!(
            connection_warning(Some("http"), false),
            Some(ConnectionWarning::Insecure)
        );
        assert_eq!(
            connection_warning(Some("HTTP"), false),
            Some(ConnectionWarning::Insecure)
        );
        for scheme in ["https", "wong", "file", "about", "data"] {
            assert_eq!(connection_warning(Some(scheme), false), None, "{scheme}");
        }
        assert_eq!(connection_warning(None, false), None);
    }

    #[test]
    fn a_password_field_makes_the_warning_stronger_on_http_only() {
        assert_eq!(
            connection_warning(Some("http"), true),
            Some(ConnectionWarning::InsecureWithPassword)
        );
        // A password field on an encrypted page is no reason to warn.
        assert_eq!(connection_warning(Some("https"), true), None);
        assert_eq!(connection_warning(None, true), None);
    }
}
