//! Puts a store's proxy setting into WebKit (project decision 60a,
//! ADR 0037).
//!
//! `WKWebsiteDataStore.proxyConfigurations` (macOS 14) takes an array of
//! Network.framework proxy configurations. objc2 has no binding for
//! Network.framework, so the few C functions needed are declared here.
//! Network.framework's objects are OS objects: at run time they are
//! Objective-C objects with ordinary reference counting, so they are held
//! in `Retained` (which releases them when dropped) and can go into an
//! `NSArray`.
//!
//! The rules (what a valid proxy is, which store has which) live in
//! `model::proxies` and `model::containers`; the password lives in the
//! macOS Keychain, under [`KEYCHAIN_SERVICE`] and the store's account
//! (`ProxyScope::keychain_account`). Nothing here logs a setting.

use std::ffi::{CString, c_char};

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::NSArray;
use objc2_web_kit::WKWebsiteDataStore;

use crate::model::containers::ProxyScope;
use crate::model::proxies::{Proxy, ProxyKind};

/// The Keychain service proxy passwords are saved under, one account per
/// store.
const KEYCHAIN_SERVICE: &str = "com.playerberry.wong.proxy";

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
    /// `nw_endpoint_t nw_endpoint_create_host(const char *hostname,
    /// const char *port)`; returns a retained endpoint.
    fn nw_endpoint_create_host(hostname: *const c_char, port: *const c_char) -> *mut AnyObject;

    /// Returns a retained HTTP CONNECT configuration; a null `tls` reaches
    /// the proxy over cleartext HTTP/1.1.
    fn nw_proxy_config_create_http_connect(
        endpoint: *mut AnyObject,
        tls: *mut AnyObject,
    ) -> *mut AnyObject;

    /// Returns a retained SOCKS5 configuration.
    fn nw_proxy_config_create_socksv5(endpoint: *mut AnyObject) -> *mut AnyObject;

    /// `password` may be null.
    fn nw_proxy_config_set_username_and_password(
        config: *mut AnyObject,
        username: *const c_char,
        password: *const c_char,
    );

    fn nw_proxy_config_set_failover_allowed(config: *mut AnyObject, failover_allowed: bool);

    fn nw_proxy_config_add_excluded_domain(config: *mut AnyObject, domain: *const c_char);
    /// Limits the proxy to host names ending in `domain` (macOS 14).
    fn nw_proxy_config_add_match_domain(config: *mut AnyObject, domain: *const c_char);
}

/// Gives `store` the proxy that `scope` has in the settings, or takes its
/// proxy away when the scope has none. Call when a store is created and
/// again whenever the setting changes; WebKit hands the new
/// configuration to the store's network session at once.
pub fn apply(store: &WKWebsiteDataStore, scope: &ProxyScope) {
    let containers = crate::services::settings::containers();
    set_configurations(store, containers.proxy(scope).map(|proxy| (proxy, scope)));
}

/// Gives a private window's store the proxy chosen for private windows
/// (decision 61a, `settings::private_window_proxy`), with the password
/// of the proxy it was chosen from, or takes its proxy away when none is
/// chosen or the chosen one is gone. Call when the window's store is
/// made and whenever a proxy setting changes, so a change to the source
/// is followed.
pub fn apply_private(store: &WKWebsiteDataStore) {
    let chosen = crate::services::settings::private_window_proxy();
    set_configurations(
        store,
        chosen.as_ref().map(|(source, proxy)| (proxy, source)),
    );
}

/// Sets `store`'s proxy configurations to `proxy` (with the password
/// saved for the scope given beside it), or to none.
fn set_configurations(store: &WKWebsiteDataStore, proxy: Option<(&Proxy, &ProxyScope)>) {
    let configurations = proxy.and_then(|(proxy, scope)| configuration_array(proxy, scope));
    // SAFETY: `proxyConfigurations` is a nullable copy property of
    // WKWebsiteDataStore (macOS 14; wong needs 27) holding
    // nw_proxy_config_t objects; nil means no proxy.
    unsafe {
        let _: () = match &configurations {
            Some(array) => msg_send![store, setProxyConfigurations: &**array],
            None => msg_send![store, setProxyConfigurations: std::ptr::null::<NSArray>()],
        };
    }
}

/// The store a stored proxy belongs to: a container's store by its
/// identifier, the shared store by having none. Private windows'
/// stores (not persistent) belong to no scope: their proxy is the one
/// chosen for private windows ([`proxy_of`]).
pub fn scope_of(store: &WKWebsiteDataStore) -> Option<ProxyScope> {
    if let Some(identifier) = unsafe { store.identifier() } {
        let id = identifier.UUIDString().to_string().to_ascii_lowercase();
        return Some(ProxyScope::Container(id));
    }
    unsafe { store.isPersistent() }.then_some(ProxyScope::Shared)
}

/// The proxy `store`'s traffic goes through, as the settings say: its
/// scope's, or for a private window's store the one chosen for private
/// windows. The http exception for I2P and Yggdrasil (decision 60c)
/// asks this, so it holds in a private window with a proxy too.
pub fn proxy_of(store: &WKWebsiteDataStore) -> Option<Proxy> {
    match scope_of(store) {
        Some(scope) => crate::services::settings::containers()
            .proxy(&scope)
            .cloned(),
        None => crate::services::settings::private_window_proxy().map(|(_, proxy)| proxy),
    }
}

/// The saved password of the proxy of `scope`, or an empty string.
pub fn saved_password(scope: &ProxyScope) -> String {
    security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, scope.keychain_account())
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default()
}

/// Saves `password` for the proxy of `scope`, or with `None` removes the
/// saved one. Returns whether the Keychain took it.
pub fn save_password(scope: &ProxyScope, password: Option<&str>) -> bool {
    let account = scope.keychain_account();
    match password {
        Some(password) => security_framework::passwords::set_generic_password(
            KEYCHAIN_SERVICE,
            account,
            password.as_bytes(),
        )
        .is_ok(),
        None => {
            // Nothing saved is as good as removed.
            let _ =
                security_framework::passwords::delete_generic_password(KEYCHAIN_SERVICE, account);
            true
        }
    }
}

/// A one-element array with the Network.framework configuration for
/// `proxy`, its password read from the Keychain when it has one. `None`
/// when Network.framework refuses the endpoint, which the checks in
/// `model::proxies` should make impossible.
fn configuration_array(proxy: &Proxy, scope: &ProxyScope) -> Option<Retained<NSArray<AnyObject>>> {
    let password = proxy.has_password.then(|| saved_password(scope));
    let configuration = configuration(proxy, password.as_deref())?;
    Some(NSArray::from_retained_slice(&[configuration]))
}

/// Builds the `nw_proxy_config_t` for `proxy`. Failover stays off (it is
/// off by default; set here so the rule is written down): when the proxy
/// cannot be reached, pages fail instead of connecting around it.
fn configuration(proxy: &Proxy, password: Option<&str>) -> Option<Retained<AnyObject>> {
    let host = CString::new(proxy.host.as_str()).ok()?;
    let port = CString::new(proxy.port.to_string()).ok()?;
    // SAFETY: both strings are NUL-terminated and outlive the call; the
    // function returns a +1 object or null.
    let endpoint =
        unsafe { Retained::from_raw(nw_endpoint_create_host(host.as_ptr(), port.as_ptr())) }?;
    let endpoint_pointer = Retained::as_ptr(&endpoint) as *mut AnyObject;
    // SAFETY: the endpoint is valid; the configuration retains what it
    // keeps of it, so `endpoint` may be released afterwards. Both
    // functions return a +1 object or null.
    let configuration = unsafe {
        Retained::from_raw(match proxy.kind {
            ProxyKind::HttpConnect => {
                nw_proxy_config_create_http_connect(endpoint_pointer, std::ptr::null_mut())
            }
            ProxyKind::Socks5 => nw_proxy_config_create_socksv5(endpoint_pointer),
        })
    }?;
    let configuration_pointer = Retained::as_ptr(&configuration) as *mut AnyObject;
    // SAFETY: the configuration is valid and every string is
    // NUL-terminated and alive during its call; Network.framework copies
    // what it keeps.
    unsafe {
        nw_proxy_config_set_failover_allowed(configuration_pointer, false);
        if !proxy.username.is_empty() {
            let username = CString::new(proxy.username.as_str()).ok()?;
            let password = password
                .filter(|password| !password.is_empty())
                .and_then(|password| CString::new(password).ok());
            nw_proxy_config_set_username_and_password(
                configuration_pointer,
                username.as_ptr(),
                password
                    .as_ref()
                    .map_or(std::ptr::null(), |password| password.as_ptr()),
            );
        }
        for domain in &proxy.excluded_domains {
            if let Ok(domain) = CString::new(domain.as_str()) {
                nw_proxy_config_add_excluded_domain(configuration_pointer, domain.as_ptr());
            }
        }
        // Match domains make every other host connect directly.
        if proxy.only_overlay_networks {
            for domain in crate::model::proxies::OVERLAY_MATCH_DOMAINS {
                if let Ok(domain) = CString::new(domain) {
                    nw_proxy_config_add_match_domain(configuration_pointer, domain.as_ptr());
                }
            }
        }
    }
    Some(configuration)
}
