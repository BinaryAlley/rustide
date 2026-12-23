//! Integration tests for showing the Find Symbol Results window again after a person put it away (specs/editor/go-to-definition.md, GODEF-004): new
//! results open a window that was closed and slide out one that is auto-hidden.

use std::{path::Path, sync::Arc};

use rustide_language::{SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::{StateRegistry, ToolWindowId};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// The identifier of the Find Symbol Results window, as the state `shell.docking` lists it.
const RESULTS_WINDOW: ToolWindowId = ToolWindowId::new("find-symbol-results");

/// The text of the document that the command runs in: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The text of the file that the place is in: a name is declared on line 1.
const TARGET: &str = "class Target;\n";

/// A way in which a person puts the window out of sight.
#[derive(Debug, Clone, Copy)]
enum PutAway {
    /// The window is closed.
    Closed,
    /// The window is auto-hidden and slid in to the edge of the main window.
    AutoHidden,
}

/// Returns the place of the name that line 1 of the file `path` declares.
fn location(path: &Path) -> SymbolLocation {
    SymbolLocation { path: path.to_path_buf(), start_line: 1, start_column: 7, end_line: 1, end_column: 13, code: Vec::new() }
}

/// Returns whether the state `symbol-results.window` says that the window is shown.
fn is_results_window_shown(fixture: &EditorFixture) -> bool {
    let state = fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null);
    state.get("isShown") == Some(&json!(true))
}

/// Puts the results window of `fixture` out of sight in the way `put_away`.
///
/// # Errors
///
/// Returns why the window could not be put away.
fn put_the_results_window_away(fixture: &EditorFixture, put_away: PutAway) -> Result<(), String> {
    fixture.context.update(|app| {
        fixture.docking.update(app, |docking, context| match put_away {
            PutAway::Closed => docking.close(RESULTS_WINDOW, context).map_err(|error| error.to_string()),
            PutAway::AutoHidden => {
                let hidden = docking.toggle_auto_hide(RESULTS_WINDOW, context).map_err(|error| error.to_string());
                docking.slide_in(context);
                hidden
            }
        })
    })?;
    fixture.settle();
    Ok(())
}

/// Covers GODEF-004: places that Go To Implementation finds are shown in the results window also after a person closed it, and when it is auto-hidden it
/// slides out.
#[test]
fn go_to_implementation_when_the_results_window_was_closed_or_auto_hidden_should_show_it_again() {
    for (case, put_away) in [("closed", PutAway::Closed), ("auto-hidden", PutAway::AutoHidden)] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let service = Arc::new(FakeLanguageService::default());
        fixture.classify_csharp_semantically_with(&service);
        let target = fixture.file("Target.cs", TARGET).expect("the file can be written");
        fixture.open("Use.cs", USE).expect("the file opens");
        fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
        service.set_symbol_locations(SymbolRelation::Implementation, vec![location(&target), location(&target)]);
        fixture.run("edit.go-to-implementation", &[]);
        let was_shown_at_first = is_results_window_shown(&fixture);
        put_the_results_window_away(&fixture, put_away).expect("the window can be put away");
        let was_shown_when_put_away = is_results_window_shown(&fixture);

        // Act
        fixture.run("edit.go-to-implementation", &[]);

        // Assert
        assert!(was_shown_at_first, "{case}: the first results show the window");
        assert!(!was_shown_when_put_away, "{case}: the window is out of sight");
        assert!(is_results_window_shown(&fixture), "{case}: new results show the window again");
    }
}
