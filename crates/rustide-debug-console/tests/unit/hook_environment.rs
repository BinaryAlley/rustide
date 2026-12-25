//! Unit tests for [`hook_environment`].

use std::{collections::BTreeMap, path::Path};

use crate::{ConsoleSecret, hook_environment};

/// Covers DEBUGRUN-144: the names are those that the hook looks for, and the hooks of the user stay, behind ours.
#[test]
fn hook_environment_when_called_should_name_the_hook_first_and_what_it_needs() {
    // Arrange
    let hook = Path::new("hook.dll");
    let separator = if cfg!(windows) { ';' } else { ':' };
    let behind = format!("hook.dll{separator}first.dll{separator}second.dll");
    let of_the_user = format!("first.dll{separator}second.dll");
    let cases = [("none", None, "hook.dll"), ("an empty one", Some(""), "hook.dll"), ("two", Some(of_the_user.as_str()), behind.as_str())];

    for (case, user_hooks, expected_hooks) in cases {
        // Act
        let environment = hook_environment(hook, user_hooks, Path::new("the-pipe"), &ConsoleSecret::new("0a1b".to_owned()), 4_711);

        // Assert
        let expected = [
            ("DOTNET_STARTUP_HOOKS", expected_hooks),
            ("RUSTIDE_CONSOLE_PIPE", "the-pipe"),
            ("RUSTIDE_CONSOLE_PROCESS", "4711"),
            ("RUSTIDE_CONSOLE_SECRET", "0a1b"),
        ];
        let expected: BTreeMap<String, String> = expected.into_iter().map(|(name, value)| (name.to_owned(), value.to_owned())).collect();
        assert_eq!(environment, expected, "case: {case}");
    }
}
