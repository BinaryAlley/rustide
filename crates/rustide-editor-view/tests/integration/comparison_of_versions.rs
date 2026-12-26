//! Integration tests for [`ComparisonOfVersions`], which a tab of another feature holds (COMPARE-073, COMPARE-101, COMPARE-105).

use std::path::{Path, PathBuf};

use gpui::{AnyView, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement as _, Render, SharedString, Task, Window, div};
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_editor_view::{ComparedVersion, ComparisonDocument, ComparisonOfVersions};
use rustide_text::{ComparedSide, TextEncoding};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, DocumentView, StateRegistry, active_document};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// A tab that holds a comparison.
struct Holder {
    /// The comparison.
    comparison: Entity<ComparisonDocument>,
    /// What the document well keeps the tab as.
    path: PathBuf,
    /// The focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for Holder {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Holder {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().child(self.comparison.clone())
    }
}

impl DocumentView for Holder {
    fn title(&self) -> SharedString {
        "Held".into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _: &App) -> Value {
        Value::Null
    }

    fn held_view(&self, _: &App) -> Option<AnyView> {
        Some(self.comparison.clone().into())
    }
}

/// Returns the version called `version` of `Sample.cs` in the folder of `fixture`, with `text`.
fn version(fixture: &EditorFixture, name: &str, text: &str) -> Result<ComparedVersion, String> {
    let path = fixture.file("Sample.cs", "the file itself\n")?;
    Ok(ComparedVersion { path, version: name.to_owned().into(), text: TextFile { text: text.to_owned(), encoding: TextEncoding::Utf8, line_ending: None } })
}

/// Opens a tab that holds the comparison of `left` with `right`.
///
/// # Errors
///
/// Returns why there is none.
fn hold(fixture: &EditorFixture, left: &str, right: &str) -> Result<Entity<ComparisonDocument>, String> {
    let versions = ComparisonOfVersions { left: version(fixture, "a1b2c3d4", left)?, right: version(fixture, "e5f6a7b8", right)? };
    let comparison = fixture.context.update(|app| {
        let comparison = versions.create(app)?;
        let held = comparison.clone();
        let holder = app.new(|context| Holder { comparison: held, path: "held:1".into(), focus_handle: context.focus_handle() });
        let entry = DocumentEntry::new(&holder, app);
        fixture.documents.update(app, |well, context| well.open(entry, context));
        Ok::<_, String>(comparison)
    })?;
    fixture.wait_for_structure();
    Ok(comparison)
}

/// Covers COMPARE-073 and COMPARE-101: the state and the commands of comparisons find the one that a tab holds, with a version at both sides.
#[test]
fn create_when_a_tab_holds_the_comparison_should_be_the_active_one() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let comparison = hold(&fixture, "one\ntwo\nthree\n", "one\nchanged\nthree\nfour\n").expect("the comparison is created");

    // Assert
    let state = fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default();
    assert_eq!(state["differenceCount"], 2, "{state}");
    assert_eq!((&state["left"]["version"], &state["right"]["version"]), (&json!("a1b2c3d4"), &json!("e5f6a7b8")), "{state}");
    assert_eq!((&state["left"]["canEdit"], &state["right"]["canEdit"]), (&json!(false), &json!(false)), "{state}");
    assert_eq!(fixture.run("comparison.go-to-difference", &[("index", "1")]), CommandOutcome::Completed);
    let line = fixture.context.read(|app| comparison.read(app).editor(ComparedSide::Right).read(app).model().map(|model| model.caret_line().get()));
    assert_eq!(line, Some(3));
}

/// Covers COMPARE-073: typing changes neither version, and the file is not opened.
#[test]
fn type_text_when_versions_are_compared_should_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = hold(&fixture, "one\n", "two\n").expect("the comparison is created");

    // Act
    fixture.type_text("x");

    // Assert
    let texts = fixture.context.read(|app| {
        [ComparedSide::Left, ComparedSide::Right].map(|side| comparison.read(app).editor(side).read(app).model().map(|model| model.snapshot().to_text()))
    });
    assert_eq!(texts, [Some("one\n".to_owned()), Some("two\n".to_owned())]);
    let is_held = fixture.context.read(|app| active_document(app).is_some_and(|entry| entry.path() == Path::new("held:1")));
    assert!(is_held && fixture.context.read(|app| fixture.documents.read(app).documents().len()) == 1);
}

/// Covers COMPARE-104 and COMPARE-105: no comparison is created for an agent that may not use one of the paths.
#[test]
fn create_when_a_path_is_closed_to_the_agent_should_refuse() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let versions = ComparisonOfVersions {
        left: version(&fixture, "a1b2c3d4", "one\n").expect("the file is written"),
        right: version(&fixture, "e5f6a7b8", "two\n").expect("the file is written"),
    };

    // Act
    let result = fixture.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| versions.create(agent_app)));

    // Assert
    let refusal = result.err().unwrap_or_default();
    assert!(!refusal.is_empty(), "the agent is told why");
}
