//! Site routing (project decision 39), like Zen's space routing: a site
//! always opens in the workspace the user chose for it.
//!
//! A route maps a domain (`github.com`) to a workspace id; it also covers
//! the domain's subdomains (`gist.github.com`). wong applies routes when a
//! page is opened from the address field, a suggestion or another app; a
//! page reached by following a link stays in its tab.
//!
//! Pure Rust and tested; `settings` stores the routes as JSON.

use serde::{Deserialize, Serialize};

/// One route: pages of `domain` opened from the address field or from
/// another app go to `workspace`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    /// Lower case, without a leading `www.`.
    pub domain: String,
    /// The id of the workspace its pages open in.
    pub workspace: String,
}

/// Every route, as stored in the settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routes {
    /// In the order they were made; [`Routes::set`] keeps one per domain.
    pub list: Vec<Route>,
}

impl Routes {
    /// The stored routes without the broken ones; nothing stored, or
    /// anything unreadable, is none.
    pub fn from_json(json: Option<&str>) -> Routes {
        let mut routes: Routes = json
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default();
        routes
            .list
            .retain(|route| is_domain(&route.domain) && !route.workspace.is_empty());
        routes
    }

    /// The routes as stored in the settings.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Routes `host`'s site to `workspace`, replacing an older route for it.
    pub fn set(&mut self, host: &str, workspace: &str) {
        let domain = route_domain(host);
        if !is_domain(&domain) {
            return;
        }
        self.list.retain(|route| route.domain != domain);
        self.list.push(Route {
            domain,
            workspace: workspace.to_string(),
        });
    }

    /// Removes the route of `domain` (as stored, see [`Route::domain`]).
    pub fn remove(&mut self, domain: &str) {
        self.list.retain(|route| route.domain != domain);
    }

    /// Drops routes into a deleted workspace.
    pub fn forget_workspace(&mut self, workspace: &str) {
        self.list.retain(|route| route.workspace != workspace);
    }

    /// The workspace `host` is routed to: the most specific matching route
    /// (`gist.github.com` before `github.com`).
    pub fn workspace_for(&self, host: &str) -> Option<&str> {
        let host = route_domain(host);
        self.list
            .iter()
            .filter(|route| host == route.domain || host.ends_with(&format!(".{}", route.domain)))
            .max_by_key(|route| route.domain.len())
            .map(|route| route.workspace.as_str())
    }
}

/// The domain a route for `host` is stored under.
pub fn route_domain(host: &str) -> String {
    let lower = host.trim().trim_end_matches('.').to_ascii_lowercase();
    lower.strip_prefix("www.").unwrap_or(&lower).to_string()
}

fn is_domain(domain: &str) -> bool {
    !domain.is_empty()
        && domain.len() <= 253
        && domain.split('.').all(|label| {
            !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_match_their_domain_and_subdomains() {
        let mut routes = Routes::default();
        routes.set("www.GitHub.com", "work");
        routes.set("gist.github.com", "study");
        assert_eq!(routes.workspace_for("github.com"), Some("work"));
        assert_eq!(routes.workspace_for("api.github.com"), Some("work"));
        assert_eq!(routes.workspace_for("gist.github.com"), Some("study"));
        assert_eq!(routes.workspace_for("notgithub.com"), None);
    }

    #[test]
    fn setting_again_replaces_and_workspaces_can_be_forgotten() {
        let mut routes = Routes::default();
        routes.set("example.org", "a");
        routes.set("www.example.org", "b");
        assert_eq!(routes.list.len(), 1);
        assert_eq!(routes.workspace_for("example.org"), Some("b"));
        routes.forget_workspace("b");
        assert!(routes.list.is_empty());
    }

    #[test]
    fn stored_routes_are_cleaned() {
        let json = r#"{"list":[{"domain":"ok.org","workspace":"w"},{"domain":"bad domain","workspace":"w"},{"domain":"x.org","workspace":""}]}"#;
        let routes = Routes::from_json(Some(json));
        assert_eq!(routes.list.len(), 1);
        assert_eq!(Routes::from_json(Some(&routes.to_json())), routes);
    }
}
