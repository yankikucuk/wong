//! Which launch arguments are addresses to open (`wong apple.com
//! example.org`) and which are switches (security review L1 of ADR 0048,
//! phase 2).
//!
//! An argument that starts with `-` is never an address, in any build:
//! opening it would type it into the address field, and anything that is
//! not a web address there becomes a search sent to the search engine. A
//! debug build's `--wong-test-…` switch, macOS's own
//! `-AppleLanguages '(en)'` or `-NSDocumentRevisionsDebugMode YES`, and the
//! `-psn_…` Finder once passed would all have been searched for.
//!
//! The shapes:
//!
//! - `--name` or `--name=value`: one argument;
//! - `-psn_…`: one argument (it carries its own value);
//! - `-Name value` (Cocoa's argument domain, read into `NSUserDefaults`):
//!   the switch and the argument after it, unless that one starts with
//!   `-` too.

/// The arguments after the program's name that are addresses or files to
/// open, in order.
pub fn addresses(arguments: &[String]) -> Vec<String> {
    let mut addresses = Vec::new();
    let mut index = 0;
    while index < arguments.len() {
        let argument = &arguments[index];
        index += 1;
        if !argument.starts_with('-') {
            addresses.push(argument.clone());
            continue;
        }
        if takes_a_value(argument)
            && arguments
                .get(index)
                .is_some_and(|next| !next.starts_with('-'))
        {
            index += 1;
        }
    }
    addresses
}

/// Whether a switch is followed by its value as the next argument: Cocoa's
/// `-Name value` form, not `--name[=value]` or `-psn_…`.
fn takes_a_value(switch: &str) -> bool {
    !switch.starts_with("--") && !switch.starts_with("-psn_") && switch.len() > 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(list: &[&str]) -> Vec<String> {
        list.iter().map(|argument| argument.to_string()).collect()
    }

    #[test]
    fn plain_arguments_are_addresses() {
        assert_eq!(
            addresses(&arguments(&["apple.com", "notes.html"])),
            ["apple.com", "notes.html"]
        );
    }

    #[test]
    fn switches_and_their_values_are_never_addresses() {
        let given = arguments(&[
            "-AppleLanguages",
            "(en)",
            "example.org",
            "-NSDocumentRevisionsDebugMode",
            "YES",
            "--wong-test-panel-answer=/Users/someone/answer",
            "--wong-test-authenticator",
            "-psn_0_12345",
            "apple.com",
        ]);
        assert_eq!(addresses(&given), ["example.org", "apple.com"]);
    }

    #[test]
    fn a_switch_without_a_value_does_not_swallow_the_next_switch() {
        let given = arguments(&[
            "-NSQuitAlwaysKeepsWindows",
            "--wong-test-authenticator",
            "a.example",
        ]);
        assert_eq!(addresses(&given), ["a.example"]);
        assert!(addresses(&arguments(&["-", "-x"])).is_empty());
    }
}
