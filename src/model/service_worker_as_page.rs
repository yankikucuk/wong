//! Running a Manifest V3 extension's background service worker as a page
//! (project decision 78, ADR 0047). Pure rules, no file system.
//!
//! WebKit runs an extension's service worker on its WebContent process's
//! main thread, and `new WebSocket()` there deadlocks for good (ADR 0044).
//! WebKit runs a background *document* normally, and since WebKit's own
//! manifest parser lets `preferred_environment: ["document"]` pick the
//! `scripts` key over `service_worker`, an extension whose background is
//! only a service worker can be loaded from a copy whose manifest also
//! lists that worker as a background script. This module decides which
//! manifests qualify ([`classify`]), makes that one change to the
//! manifest text ([`rewrite_manifest`]), refuses workers that need a real
//! service worker ([`scan`], [`static_imports`]) and names the cached copy
//! ([`cache_key_text`]). `ui::extensions::page_background` does the file
//! work.

use serde_json::Value;

/// Bump when the rewrite or the scan rules change, so every prepared copy
/// and every cached decision is made again with the new rules.
pub const FORMAT_VERSION: u32 = 1;

/// What an extension's `background` manifest entry asks for, as far as
/// this workaround cares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackgroundShape {
    /// Not `manifest_version: 3` (MV2 backgrounds are pages already).
    NotManifestVersion3,
    /// No `background` entry, or one that is not an object.
    NoBackground,
    /// The only shape the workaround changes: `service_worker` and no
    /// `scripts`, `page` or `preferred_environment`.
    ServiceWorkerOnly {
        /// The worker's path as the manifest writes it.
        worker: String,
        /// `type: "module"`: the worker is an ES module.
        is_module: bool,
    },
    /// The extension already chose a document background, offers one, or
    /// states its own preference: left exactly as it is.
    AlreadyChosen,
    /// A `service_worker` WebKit would refuse anyway (empty, absolute, or
    /// leaving the extension's folder): left as it is.
    UnusableWorker,
}

/// Why a manifest could not be rewritten.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RewriteError {
    /// Not valid JSON (WebKit's parser does not accept comments either).
    InvalidJson(String),
    /// Valid JSON, but not the [`BackgroundShape::ServiceWorkerOnly`] shape.
    NotServiceWorkerOnly,
    /// The top-level object names `background` more than once; which one
    /// a parser keeps is not something to guess.
    AmbiguousBackground,
}

impl std::fmt::Display for RewriteError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RewriteError::InvalidJson(message) => write!(formatter, "invalid JSON: {message}"),
            RewriteError::NotServiceWorkerOnly => {
                formatter.write_str("the background is not a service worker only")
            }
            RewriteError::AmbiguousBackground => {
                formatter.write_str("the manifest has more than one background entry")
            }
        }
    }
}

/// Reads the background shape of a parsed `manifest.json`.
pub fn classify(manifest: &Value) -> BackgroundShape {
    if manifest.get("manifest_version").and_then(Value::as_u64) != Some(3) {
        return BackgroundShape::NotManifestVersion3;
    }
    let Some(background) = manifest.get("background").and_then(Value::as_object) else {
        return BackgroundShape::NoBackground;
    };
    // The mere presence of these keys counts, whatever their value: the
    // extension has said something about its background that a rewrite
    // must not second-guess.
    if ["scripts", "page", "preferred_environment"]
        .iter()
        .any(|key| background.contains_key(*key))
    {
        return BackgroundShape::AlreadyChosen;
    }
    let Some(worker) = background.get("service_worker").and_then(Value::as_str) else {
        return BackgroundShape::NoBackground;
    };
    if relative_resource_path(worker).is_none() {
        return BackgroundShape::UnusableWorker;
    }
    BackgroundShape::ServiceWorkerOnly {
        worker: worker.to_string(),
        is_module: background.get("type").and_then(Value::as_str) == Some("module"),
    }
}

/// A path the manifest names, as a path relative to the extension's
/// root: a leading `/` is the root itself (as in extension URLs), `.`
/// parts are dropped, and anything that leaves the root (`..` above it)
/// or carries a scheme, a query or a backslash gives `None`.
pub fn relative_resource_path(path: &str) -> Option<String> {
    if path.is_empty() || path.contains(['\\', '\0', '?', '#']) || path.contains("://") {
        return None;
    }
    walk_path(Vec::new(), path)
}

/// Walks the `/`-separated parts of `path` down from the folder `parts`
/// (relative to the extension's root): `.` and empty parts stay, `..`
/// goes up one. `None` when that would leave the root, or when nothing
/// is left to name a file.
fn walk_path<'a>(mut parts: Vec<&'a str>, path: &'a str) -> Option<String> {
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The manifest text with `scripts: [<worker>]` and
/// `preferred_environment: ["document"]` added at the start of its
/// `background` object. Every other byte stays as it was (key order,
/// spacing, `service_worker`, `type`), so the copy differs from the
/// original only by what the workaround needs; `type: "module"` makes
/// WebKit load the script as a module in the page as it did in the
/// worker.
pub fn rewrite_manifest(text: &str) -> Result<String, RewriteError> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let parsed: Value =
        serde_json::from_str(body).map_err(|error| RewriteError::InvalidJson(error.to_string()))?;
    let BackgroundShape::ServiceWorkerOnly { worker, .. } = classify(&parsed) else {
        return Err(RewriteError::NotServiceWorkerOnly);
    };
    let opening_brace = background_object_start(text)?;
    let worker_json = serde_json::to_string(&worker)
        .map_err(|error| RewriteError::InvalidJson(error.to_string()))?;
    let insertion =
        format!("\"scripts\": [{worker_json}], \"preferred_environment\": [\"document\"], ");
    let split_at = opening_brace + 1;
    let rewritten = format!("{}{insertion}{}", &text[..split_at], &text[split_at..]);
    // The result must parse and say what was meant; a scanner mistake
    // must never reach WebKit.
    let check: Value =
        serde_json::from_str(rewritten.strip_prefix('\u{feff}').unwrap_or(&rewritten))
            .map_err(|error| RewriteError::InvalidJson(error.to_string()))?;
    let background = &check["background"];
    if background["scripts"] != Value::Array(vec![Value::String(worker.clone())])
        || background["service_worker"] != Value::String(worker)
    {
        return Err(RewriteError::AmbiguousBackground);
    }
    Ok(rewritten)
}

/// The byte offset of the `{` that opens the top-level `background`
/// value. The text was already parsed as valid JSON, so this only walks
/// the top-level members; it never needs to understand values beyond
/// skipping them.
fn background_object_start(text: &str) -> Result<usize, RewriteError> {
    let bytes = text.as_bytes();
    let invalid = || RewriteError::InvalidJson("unexpected structure".into());
    let mut index = if text.starts_with('\u{feff}') { 3 } else { 0 };
    index = skip_whitespace(bytes, index);
    if bytes.get(index) != Some(&b'{') {
        return Err(invalid());
    }
    index += 1;
    let mut found = None;
    loop {
        index = skip_whitespace(bytes, index);
        match bytes.get(index) {
            Some(b'}') => break,
            Some(b'"') => {}
            _ => return Err(invalid()),
        }
        let key_end = skip_string(bytes, index).ok_or_else(invalid)?;
        // Decoded, so an escaped spelling of "background" counts too.
        let key: String = serde_json::from_str(&text[index..key_end]).map_err(|_| invalid())?;
        index = skip_whitespace(bytes, key_end);
        if bytes.get(index) != Some(&b':') {
            return Err(invalid());
        }
        index = skip_whitespace(bytes, index + 1);
        if key == "background" {
            if found.is_some() {
                return Err(RewriteError::AmbiguousBackground);
            }
            if bytes.get(index) != Some(&b'{') {
                return Err(invalid());
            }
            found = Some(index);
        }
        index = skip_value(bytes, index).ok_or_else(invalid)?;
        index = skip_whitespace(bytes, index);
        match bytes.get(index) {
            Some(b',') => index += 1,
            Some(b'}') => break,
            _ => return Err(invalid()),
        }
    }
    found.ok_or(RewriteError::NotServiceWorkerOnly)
}

fn skip_whitespace(bytes: &[u8], mut index: usize) -> usize {
    while matches!(bytes.get(index), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        index += 1;
    }
    index
}

/// The index just after the string that starts at `index` (a `"`).
fn skip_string(bytes: &[u8], mut index: usize) -> Option<usize> {
    index += 1;
    loop {
        match bytes.get(index)? {
            b'\\' => index += 2,
            b'"' => return Some(index + 1),
            _ => index += 1,
        }
    }
}

/// The index just after the JSON value that starts at `index`.
fn skip_value(bytes: &[u8], index: usize) -> Option<usize> {
    match bytes.get(index)? {
        b'"' => skip_string(bytes, index),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut position = index;
            loop {
                match bytes.get(position)? {
                    b'"' => {
                        position = skip_string(bytes, position)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(position + 1);
                        }
                    }
                    _ => {}
                }
                position += 1;
            }
        }
        _ => {
            // Numbers, true, false, null: up to the next delimiter.
            let mut position = index;
            while let Some(byte) = bytes.get(position) {
                if matches!(byte, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r') {
                    break;
                }
                position += 1;
            }
            Some(position)
        }
    }
}

// MARK: The scan

/// A service-worker-only feature found in a worker's text. Any of these
/// either does not exist in a page (so the background would throw where
/// it worked before) or means the extension relies on a service worker's
/// own life cycle, which a page does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ServiceWorkerFeature {
    /// `importScripts(…)`: classic workers load more code with it; a page
    /// has no such function. Bundlers' chunk loaders call it too
    /// (webpack's `importScripts(o.p + o.u(chunk))`), which is real use.
    ImportScripts,
    /// A member of `registration` read (`self.registration.pushManager`,
    /// `registration.showNotification`). Reading `self.registration` on
    /// its own is feature detection (it is `undefined` in a page), which
    /// is how Bitwarden picks its web push service, so it is not counted.
    Registration,
    /// A member of `clients` (`clients.claim()`, `self.clients.matchAll`).
    Clients,
    /// `skipWaiting`, in any form.
    SkipWaiting,
    /// `addEventListener("install" | "activate" | "push" | "fetch", …)`.
    LifecycleListener,
    /// `oninstall`, `onactivate`, `onpush`, `onfetch`.
    LifecycleHandler,
    /// `ServiceWorkerGlobalScope` used as a value (`self instanceof …`
    /// throws in a page). `typeof ServiceWorkerGlobalScope` is feature
    /// detection and is not counted.
    ServiceWorkerGlobalScope,
}

impl ServiceWorkerFeature {
    /// How the feature is written, for logs and Settings.
    pub fn label(self) -> &'static str {
        match self {
            ServiceWorkerFeature::ImportScripts => "importScripts()",
            ServiceWorkerFeature::Registration => "registration",
            ServiceWorkerFeature::Clients => "clients",
            ServiceWorkerFeature::SkipWaiting => "skipWaiting()",
            ServiceWorkerFeature::LifecycleListener => "install/activate/push/fetch events",
            ServiceWorkerFeature::LifecycleHandler => "oninstall/onactivate/onpush/onfetch",
            ServiceWorkerFeature::ServiceWorkerGlobalScope => "ServiceWorkerGlobalScope",
        }
    }

    /// The stable name kept in the cache file.
    pub fn key(self) -> &'static str {
        match self {
            ServiceWorkerFeature::ImportScripts => "import_scripts",
            ServiceWorkerFeature::Registration => "registration",
            ServiceWorkerFeature::Clients => "clients",
            ServiceWorkerFeature::SkipWaiting => "skip_waiting",
            ServiceWorkerFeature::LifecycleListener => "lifecycle_listener",
            ServiceWorkerFeature::LifecycleHandler => "lifecycle_handler",
            ServiceWorkerFeature::ServiceWorkerGlobalScope => "service_worker_global_scope",
        }
    }

    /// The feature whose [`Self::key`] is `key`.
    pub fn from_key(key: &str) -> Option<ServiceWorkerFeature> {
        ALL_FEATURES
            .into_iter()
            .find(|feature| feature.key() == key)
    }
}

const ALL_FEATURES: [ServiceWorkerFeature; 7] = [
    ServiceWorkerFeature::ImportScripts,
    ServiceWorkerFeature::Registration,
    ServiceWorkerFeature::Clients,
    ServiceWorkerFeature::SkipWaiting,
    ServiceWorkerFeature::LifecycleListener,
    ServiceWorkerFeature::LifecycleHandler,
    ServiceWorkerFeature::ServiceWorkerGlobalScope,
];

/// Events only a service worker gets; listening for them means the
/// extension depends on the worker's life cycle or on push and fetch.
const LIFECYCLE_EVENTS: [&str; 4] = ["install", "activate", "push", "fetch"];

/// The service-worker-only features `source` uses, in the order of
/// [`ServiceWorkerFeature`], each once.
///
/// A text scan, not a parser: words inside strings and comments count
/// too. That errs on the safe side (a false finding only keeps the
/// extension on its service worker, as before), and it is the best a
/// minified bundle allows without a JavaScript parser. Identifiers are
/// matched whole (`ipcclients.x` is not `clients.x`).
pub fn scan(source: &str) -> Vec<ServiceWorkerFeature> {
    let mut found = Vec::new();
    let mut note = |feature| {
        if !found.contains(&feature) {
            found.push(feature);
        }
    };
    for (start, word) in identifiers(source) {
        let after = skip_spaces(source, start + word.len());
        let next = source[after..].chars().next();
        let previous_word = previous_identifier(source, start);
        match word {
            "importScripts" if next == Some('(') => note(ServiceWorkerFeature::ImportScripts),
            "registration" if member_access_follows(source, after) => {
                note(ServiceWorkerFeature::Registration)
            }
            "clients" if member_access_follows(source, after) => {
                note(ServiceWorkerFeature::Clients)
            }
            "skipWaiting" => note(ServiceWorkerFeature::SkipWaiting),
            "oninstall" | "onactivate" | "onpush" | "onfetch" => {
                note(ServiceWorkerFeature::LifecycleHandler)
            }
            "ServiceWorkerGlobalScope" if previous_word != Some("typeof") => {
                note(ServiceWorkerFeature::ServiceWorkerGlobalScope)
            }
            "addEventListener" if listens_for_lifecycle_event(source, after) => {
                note(ServiceWorkerFeature::LifecycleListener)
            }
            _ => {}
        }
    }
    found.sort_by_key(|feature| ALL_FEATURES.iter().position(|known| known == feature));
    found
}

fn is_identifier_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '$'
}

/// Every identifier-like word in `source` with its byte offset.
fn identifiers(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut words = Vec::new();
    let mut start = None;
    for (index, character) in source.char_indices() {
        match (is_identifier_character(character), start) {
            (true, None) => start = Some(index),
            (false, Some(begin)) => {
                words.push((begin, &source[begin..index]));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(begin) = start {
        words.push((begin, &source[begin..]));
    }
    words.into_iter()
}

fn skip_spaces(source: &str, index: usize) -> usize {
    index
        + source[index..]
            .chars()
            .take_while(|character| character.is_whitespace())
            .map(char::len_utf8)
            .sum::<usize>()
}

/// The identifier just before `start`, across spaces only.
fn previous_identifier(source: &str, start: usize) -> Option<&str> {
    let before = source[..start].trim_end();
    let word_start = before
        .char_indices()
        .rev()
        .take_while(|(_, character)| is_identifier_character(*character))
        .last()
        .map(|(index, _)| index)?;
    Some(&before[word_start..])
}

/// A plain `.` member access (not `?.`, which guards a missing value).
fn member_access_follows(source: &str, index: usize) -> bool {
    let rest = &source[index..];
    rest.starts_with('.') && !rest.starts_with("..")
}

/// `( "install"` (or `'…'`, `` `…` ``) after `addEventListener`.
fn listens_for_lifecycle_event(source: &str, index: usize) -> bool {
    let rest = &source[index..];
    let Some(rest) = rest.strip_prefix('(') else {
        return false;
    };
    let rest = rest.trim_start();
    let Some(quote) = rest
        .chars()
        .next()
        .filter(|c| matches!(c, '"' | '\'' | '`'))
    else {
        return false;
    };
    let rest = &rest[1..];
    LIFECYCLE_EVENTS.iter().any(|event| {
        rest.strip_prefix(event)
            .is_some_and(|after| after.starts_with(quote))
    })
}

/// The relative module specifiers `source` imports statically
/// (`import … from "./a.js"`, `import "./b.js"`, `export … from "../c.js"`),
/// for following a module worker's imports into other files. Bare names
/// (`"lodash"`) and URLs are not files of the extension and are left out;
/// `import()` with a string is followed too, since the page would run it
/// the same way.
pub fn static_imports(source: &str) -> Vec<String> {
    let mut specifiers = Vec::new();
    for (start, word) in identifiers(source) {
        let after = skip_spaces(source, start + word.len());
        let rest = &source[after..];
        let candidate = match word {
            // `from "x"` closes `import … from` and `export … from`.
            "from" => quoted(rest),
            // `import "x"` and `import("x")`.
            "import" => quoted(rest.strip_prefix('(').map_or(rest, str::trim_start)),
            _ => None,
        };
        if let Some(specifier) = candidate
            && (specifier.starts_with("./")
                || specifier.starts_with("../")
                || specifier.starts_with('/'))
            && !specifiers.contains(&specifier)
        {
            specifiers.push(specifier);
        }
    }
    specifiers
}

/// The string literal at the start of `text`, without its quotes.
fn quoted(text: &str) -> Option<String> {
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let body = &text[1..];
    let end = body.find(quote)?;
    let value = &body[..end];
    (!value.contains('\n')).then(|| value.to_string())
}

/// `specifier`, imported by the file at `importer` (both relative to the
/// extension's root), as a path relative to that root; `None` when it
/// leaves the root. A query or fragment is dropped.
pub fn resolve_import(importer: &str, specifier: &str) -> Option<String> {
    let specifier = specifier.split(['?', '#']).next()?;
    if let Some(from_root) = specifier.strip_prefix('/') {
        return relative_resource_path(from_root);
    }
    let folder = importer.rsplit_once('/').map_or("", |(folder, _)| folder);
    let parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    walk_path(parts, specifier)
}

// MARK: The cache

/// One file of the original extension as the cache sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStamp {
    /// Relative to the extension's resource (empty for a `.zip` itself).
    pub path: String,
    /// Size in bytes.
    pub size: u64,
    /// Modification time in nanoseconds since 1970.
    pub modified_nanoseconds: u128,
}

/// The text the prepared copy is keyed by: [`FORMAT_VERSION`], the
/// resource's name, and every file's path, size and modification time,
/// sorted by path. Any replaced, added, removed or touched file changes
/// it, and so does a new version of these rules. Hashing every byte would
/// also catch an edit that keeps the size and time, which only a
/// deliberate tool does; reading a 20 MB bundle at every launch is not
/// worth that. The service stores this text's SHA-256.
pub fn cache_key_text(resource_name: &str, files: &[FileStamp]) -> String {
    let mut sorted: Vec<&FileStamp> = files.iter().collect();
    sorted.sort_by(|left, right| left.path.cmp(&right.path));
    let mut text = format!("wong-service-worker-as-page {FORMAT_VERSION}\n{resource_name}\n");
    for file in sorted {
        text.push_str(&format!(
            "{}\t{}\t{}\n",
            file.path, file.size, file.modified_nanoseconds
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shape(manifest: Value) -> BackgroundShape {
        classify(&manifest)
    }

    #[test]
    fn only_a_manifest_v3_service_worker_alone_qualifies() {
        assert_eq!(
            shape(json!({"manifest_version": 3, "background": {"service_worker": "bg.js"}})),
            BackgroundShape::ServiceWorkerOnly {
                worker: "bg.js".into(),
                is_module: false
            }
        );
        assert_eq!(
            shape(
                json!({"manifest_version": 3, "background": {"service_worker": "bg.js", "type": "module"}})
            ),
            BackgroundShape::ServiceWorkerOnly {
                worker: "bg.js".into(),
                is_module: true
            }
        );
        assert_eq!(
            shape(json!({"manifest_version": 2, "background": {"scripts": ["bg.js"]}})),
            BackgroundShape::NotManifestVersion3
        );
        assert_eq!(
            shape(
                json!({"manifest_version": 2, "background": {"page": "bg.html", "persistent": true}})
            ),
            BackgroundShape::NotManifestVersion3
        );
        assert_eq!(
            shape(json!({"manifest_version": 3})),
            BackgroundShape::NoBackground
        );
        assert_eq!(
            shape(json!({"manifest_version": 3, "background": "bg.js"})),
            BackgroundShape::NoBackground
        );
        for extra in [
            json!({"scripts": ["a.js"]}),
            json!({"page": "a.html"}),
            json!({"preferred_environment": ["service_worker"]}),
            json!({"preferred_environment": "document"}),
        ] {
            let mut background = json!({"service_worker": "bg.js"});
            for (key, value) in extra.as_object().unwrap() {
                background[key] = value.clone();
            }
            assert_eq!(
                shape(json!({"manifest_version": 3, "background": background})),
                BackgroundShape::AlreadyChosen
            );
        }
        assert_eq!(
            shape(json!({"manifest_version": 3, "background": {"scripts": ["a.js"]}})),
            BackgroundShape::AlreadyChosen
        );
        for worker in ["", "../outside.js", "https://example.com/bg.js", "a\\b.js"] {
            assert_eq!(
                shape(json!({"manifest_version": 3, "background": {"service_worker": worker}})),
                BackgroundShape::UnusableWorker,
                "{worker}"
            );
        }
    }

    #[test]
    fn the_rewrite_adds_scripts_and_the_preference_and_keeps_every_other_byte() {
        let original = "{\n  \"name\": \"Demo\",\n  \"manifest_version\": 3,\n  \"background\": {\n    \"service_worker\": \"bg.js\"\n  },\n  \"permissions\": [\"storage\"],\n  \"z\": {\"nested\": [1, 2.50, {\"background\": 1}]}\n}\n";
        let rewritten = rewrite_manifest(original).unwrap();
        assert_eq!(
            rewritten,
            original.replace(
                "\"background\": {",
                "\"background\": {\"scripts\": [\"bg.js\"], \"preferred_environment\": [\"document\"], "
            )
        );
        let parsed: Value = serde_json::from_str(&rewritten).unwrap();
        assert_eq!(parsed["background"]["service_worker"], "bg.js");
        assert_eq!(parsed["background"]["scripts"], json!(["bg.js"]));
        assert_eq!(
            parsed["background"]["preferred_environment"],
            json!(["document"])
        );
        assert_eq!(parsed["z"]["nested"][1], json!(2.5));
        // The copy no longer qualifies, so it is never rewritten twice.
        assert_eq!(classify(&parsed), BackgroundShape::AlreadyChosen);
    }

    #[test]
    fn a_module_worker_keeps_its_type() {
        let original = r#"{"manifest_version":3,"background":{"type":"module","service_worker":"sw/main.js"}}"#;
        let parsed: Value = serde_json::from_str(&rewrite_manifest(original).unwrap()).unwrap();
        assert_eq!(parsed["background"]["type"], "module");
        assert_eq!(parsed["background"]["scripts"], json!(["sw/main.js"]));
    }

    #[test]
    fn odd_but_valid_spellings_are_handled() {
        // A byte order mark, an escaped key, strings holding braces and
        // quotes before the background, and odd characters in the path.
        let original = "\u{feff}{\"d\":\"}{\\\"\",\"manifest_version\":3,\"b\\u0061ckground\":{\"service_worker\":\"a \\\"b\\\".js\"}}";
        let rewritten = rewrite_manifest(original).unwrap();
        assert!(rewritten.starts_with('\u{feff}'));
        let parsed: Value = serde_json::from_str(rewritten.trim_start_matches('\u{feff}')).unwrap();
        assert_eq!(parsed["background"]["scripts"], json!(["a \"b\".js"]));
        assert_eq!(parsed["d"], "}{\"");
    }

    #[test]
    fn manifests_that_cannot_be_rewritten_say_why() {
        assert!(matches!(
            rewrite_manifest("{\"manifest_version\": 3, // comment\n}"),
            Err(RewriteError::InvalidJson(_))
        ));
        assert!(matches!(
            rewrite_manifest("not json"),
            Err(RewriteError::InvalidJson(_))
        ));
        assert_eq!(
            rewrite_manifest(r#"{"manifest_version":2,"background":{"scripts":["a.js"]}}"#),
            Err(RewriteError::NotServiceWorkerOnly)
        );
        assert_eq!(
            rewrite_manifest(
                r#"{"manifest_version":3,"background":{"service_worker":"a.js"},"background":{"service_worker":"b.js"}}"#
            ),
            Err(RewriteError::AmbiguousBackground)
        );
    }

    #[test]
    fn the_scan_finds_real_service_worker_use() {
        let cases = [
            (
                "importScripts('a.js');",
                ServiceWorkerFeature::ImportScripts,
            ),
            (
                "self.importScripts (x)",
                ServiceWorkerFeature::ImportScripts,
            ),
            (
                "e[t]||importScripts(o.p+o.u(t))",
                ServiceWorkerFeature::ImportScripts,
            ),
            (
                "self.registration.showNotification(t)",
                ServiceWorkerFeature::Registration,
            ),
            (
                "registration.pushManager.subscribe()",
                ServiceWorkerFeature::Registration,
            ),
            ("clients.claim()", ServiceWorkerFeature::Clients),
            ("self.clients.matchAll()", ServiceWorkerFeature::Clients),
            ("self.skipWaiting()", ServiceWorkerFeature::SkipWaiting),
            (
                "addEventListener(\"install\", e => {})",
                ServiceWorkerFeature::LifecycleListener,
            ),
            (
                "self.addEventListener( 'activate',f)",
                ServiceWorkerFeature::LifecycleListener,
            ),
            (
                "addEventListener(`push`,f)",
                ServiceWorkerFeature::LifecycleListener,
            ),
            (
                "addEventListener(\"fetch\",f)",
                ServiceWorkerFeature::LifecycleListener,
            ),
            ("self.onfetch = f", ServiceWorkerFeature::LifecycleHandler),
            ("oninstall=f", ServiceWorkerFeature::LifecycleHandler),
            (
                "self instanceof ServiceWorkerGlobalScope",
                ServiceWorkerFeature::ServiceWorkerGlobalScope,
            ),
        ];
        for (source, feature) in cases {
            assert_eq!(scan(source), vec![feature], "{source}");
        }
    }

    #[test]
    fn the_scan_ignores_feature_detection_and_lookalikes() {
        let harmless = [
            // Bitwarden's web push detection: a value, not a member.
            "const e=null===self||void 0===self?void 0:self.registration;e!=null?a(e):b()",
            "const r = self.registration?.pushManager",
            "typeof ServiceWorkerGlobalScope !== 'undefined'",
            "o.g.importScripts&&(e=o.g.location+'')",
            "ipcclientsubscription.free(); wordlist = 'describe,clients,owns'",
            "addEventListener('message', f); addEventListener('installed', g)",
            "chrome.runtime.onInstalled.addListener(f)",
            "const onfetching = 1; skipWaitingList = []",
            "new WebSocket('wss://example.invalid/hub')",
        ];
        for source in harmless {
            assert_eq!(scan(source), Vec::new(), "{source}");
        }
    }

    #[test]
    fn findings_are_listed_once_in_a_fixed_order() {
        let source = "clients.claim(); importScripts('a'); importScripts('b'); clients.get(1)";
        assert_eq!(
            scan(source),
            vec![
                ServiceWorkerFeature::ImportScripts,
                ServiceWorkerFeature::Clients
            ]
        );
        for feature in ALL_FEATURES {
            assert_eq!(ServiceWorkerFeature::from_key(feature.key()), Some(feature));
        }
    }

    #[test]
    fn static_imports_are_followed_within_the_extension() {
        let source = r#"import a from "./a.js"; import {b} from '../lib/b.js';
            import "./side.js"; export * from "./c.js"; import x from "lodash";
            const m = await import("./lazy.js"); import y from "https://cdn.example/y.js";"#;
        assert_eq!(
            static_imports(source),
            vec!["./a.js", "../lib/b.js", "./side.js", "./c.js", "./lazy.js"]
        );
        assert_eq!(
            resolve_import("sw/main.js", "./a.js").as_deref(),
            Some("sw/a.js")
        );
        assert_eq!(
            resolve_import("sw/main.js", "../lib/b.js?v=1").as_deref(),
            Some("lib/b.js")
        );
        assert_eq!(
            resolve_import("main.js", "/root.js").as_deref(),
            Some("root.js")
        );
        assert_eq!(resolve_import("main.js", "../escape.js"), None);
    }

    #[test]
    fn resource_paths_stay_inside_the_extension() {
        assert_eq!(relative_resource_path("bg.js").as_deref(), Some("bg.js"));
        assert_eq!(
            relative_resource_path("/js/./bg.js").as_deref(),
            Some("js/bg.js")
        );
        assert_eq!(
            relative_resource_path("a/../bg.js").as_deref(),
            Some("bg.js")
        );
        assert_eq!(relative_resource_path("../bg.js"), None);
        assert_eq!(relative_resource_path("bg.js?x"), None);
        assert_eq!(relative_resource_path("/"), None);
    }

    #[test]
    fn the_cache_key_changes_with_any_file_and_with_the_rules() {
        let files = vec![
            FileStamp {
                path: "b.js".into(),
                size: 10,
                modified_nanoseconds: 1,
            },
            FileStamp {
                path: "a.js".into(),
                size: 5,
                modified_nanoseconds: 2,
            },
        ];
        let key = cache_key_text("ext", &files);
        assert!(key.starts_with(&format!("wong-service-worker-as-page {FORMAT_VERSION}\n")));
        // Order of discovery does not matter.
        let mut reversed = files.clone();
        reversed.reverse();
        assert_eq!(cache_key_text("ext", &reversed), key);
        // Size, time, name, an added file: each changes the key.
        let mut bigger = files.clone();
        bigger[0].size = 11;
        assert_ne!(cache_key_text("ext", &bigger), key);
        let mut touched = files.clone();
        touched[1].modified_nanoseconds = 3;
        assert_ne!(cache_key_text("ext", &touched), key);
        assert_ne!(cache_key_text("other.zip", &files), key);
        let mut more = files.clone();
        more.push(FileStamp {
            path: "c.js".into(),
            size: 0,
            modified_nanoseconds: 0,
        });
        assert_ne!(cache_key_text("ext", &more), key);
    }
}
