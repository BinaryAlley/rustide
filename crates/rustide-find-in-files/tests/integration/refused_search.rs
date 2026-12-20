//! Integration tests for a search that is refused before it begins, as with a folder that does not exist (FINDFILES-081, FINDFILES-083).

use rustide_commands::CommandOutcome;
use serde_json::Value;

use crate::{
    find_shell::{FIND_ALL, shop},
    folders::look_in,
    replace_shell::REPLACE_ALL,
    window_shell::WindowShell,
};

/// What stands behind the numbers.
const NOTHING_SEARCHED: &str = "Nothing was searched.";

/// Covers FINDFILES-083: the line below the results says behind the numbers that nothing was searched, and not that something was stopped. The status bar has
/// the reason. The next search takes the sentence away.
#[test]
fn find_all_when_a_folder_is_missing_should_say_that_nothing_was_searched() {
    let files = shop();
    for (command, name) in [(FIND_ALL, "Nowhere"), (FIND_ALL, "Loose.txt"), (REPLACE_ALL, "Nowhere")] {
        // Arrange
        let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        windows.shell.find("class", &[]);
        let folders = look_in(&files, &["Shop/Library", &format!("Outside/{name}")]);
        let mut arguments = vec![("text", "Total"), ("lookIn", folders.as_str())];
        if command == REPLACE_ALL {
            arguments.push(("newText", "Sum"));
        }

        // Act
        let outcome = windows.shell.run(command, &arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{command}, {name}: {outcome:?}");
        let summary = windows.results_window("summary").as_str().unwrap_or_default().to_owned();
        assert!(summary.starts_with("Matching lines: 0") && summary.ends_with(NOTHING_SEARCHED), "{command}, {name}: {summary:?}");
        assert!(!summary.contains("stopped"), "{command}, {name}: {summary:?}");
        assert!(windows.shell.status().contains(name), "{command}, {name}: {}", windows.shell.status());
        assert_eq!(windows.shown(), Vec::<String>::new(), "{command}, {name}");
        windows.shell.find("Total", &[]);
        assert_ne!(windows.results_window("summary"), Value::Null);
        assert!(!windows.results_window("summary").as_str().is_some_and(|line| line.contains(NOTHING_SEARCHED)), "{command}, {name}");
    }
}
