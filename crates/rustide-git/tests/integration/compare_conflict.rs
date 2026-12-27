//! Integration tests for the comparisons of a file in conflict (COMPARE-076, GITCONFLICT-020, GITCONFLICT-023).

use rustide_commands::CommandOutcome;
use rustide_editor_view::register_text_editor;
use rustide_git::{IndexStage, OngoingOperation, OngoingOperationKind, RepositoryReading, RepositorySnapshot, fixtures::RepositorySnapshotOverrides};
use rustide_testkit::Override;
use rustide_user_interface::StateRegistry;
use serde_json::json;

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, path_in_repository, run_as_agent, window_above_the_solution},
    changes_window::{ChangesWindow, in_conflict, modified, row_selector, snapshot_of},
    compare_staged::{line_above_one_editor, shown},
    git_shell::work_path,
};

/// The command.
const COMPARE: &str = "git.compare-conflict";

/// The texts of the common version, of what Git calls ours and of what it calls theirs.
const TEXTS: [(IndexStage, &str); 3] = [(IndexStage::Common, "common\n"), (IndexStage::Ours, "ours\n"), (IndexStage::Theirs, "theirs\n")];

/// Returns the repository with `clash.txt` in conflict while `kind` is in progress, if anything is.
fn snapshot_during(kind: Option<OngoingOperationKind>) -> RepositorySnapshot {
    let operation = kind.map(|kind| OngoingOperation { kind, step: None, current: "main".to_owned(), incoming: "topic".to_owned() });
    snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(operation),
        files: Override::Fixed(vec![in_conflict("clash.txt")]),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Opens the window with that repository, in which Git has [`TEXTS`].
///
/// # Errors
///
/// Returns why the window could not be opened.
fn window_during(kind: Option<OngoingOperationKind>) -> Result<ChangesWindow, String> {
    let changes = ChangesWindow::with_snapshot(&snapshot_during(kind))?;
    changes.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    for (stage, text) in TEXTS {
        changes.git.shell.reader.answer_committed_file(stage.name(), "clash.txt", Some(text));
    }
    Ok(changes)
}

/// Compares the versions `sides` of `clash.txt`.
fn compare(changes: &mut ChangesWindow, sides: &str) -> CommandOutcome {
    let outcome = changes.run(COMPARE, &[("path", &work_path("clash.txt").to_string_lossy()), ("sides", sides)]);
    changes.git.window.run_until_parked();
    outcome
}

/// Covers COMPARE-076 and GITCONFLICT-020: each choice compares its two versions, whose names say which they are and of which branch. None can be edited.
#[test]
fn compare_conflict_when_a_merge_has_a_conflict_should_compare_the_named_versions() {
    let cases = [
        ("currentAndIncoming", ["Current, main", "Incoming, topic"], ["ours\n", "theirs\n"]),
        ("current", ["Common", "Current, main"], ["common\n", "ours\n"]),
        ("incoming", ["Common", "Incoming, topic"], ["common\n", "theirs\n"]),
    ];
    for (sides, names, texts) in cases {
        // Arrange
        let mut changes = window_during(Some(OngoingOperationKind::Merge)).expect("the window opens");

        // Act
        let outcome = compare(&mut changes, sides);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "sides: {sides}");
        assert_eq!(shown(&changes), Some((names.map(|name| format!("clash.txt ({name})")), texts.map(str::to_owned))), "sides: {sides}");
        let state = changes.git.shell.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default();
        assert_eq!((&state["left"]["canEdit"], &state["right"]["canEdit"]), (&json!(false), &json!(false)), "sides: {sides}, {state}");
    }
}

/// Covers COMPARE-076 and GITCONFLICT-023: in a rebase the user's own commits are Current, which Git calls theirs. Without an operation, as after applying a
/// stash, the names say only which side it is.
#[test]
fn compare_conflict_when_it_is_no_merge_should_name_the_sides_as_the_window_does() {
    let cases = [
        (Some(OngoingOperationKind::Rebase), ["Current, main", "Incoming, topic"], ["theirs\n", "ours\n"]),
        (Some(OngoingOperationKind::CherryPick), ["Current, main", "Incoming, topic"], ["ours\n", "theirs\n"]),
        (None, ["Current", "Incoming"], ["ours\n", "theirs\n"]),
    ];
    for (kind, names, texts) in cases {
        // Arrange
        let mut changes = window_during(kind).expect("the window opens");

        // Act
        compare(&mut changes, "currentAndIncoming");

        // Assert
        assert_eq!(shown(&changes), Some((names.map(|name| format!("clash.txt ({name})")), texts.map(str::to_owned))), "operation: {kind:?}");
    }
}

/// Covers COMPARE-076 and COMPARE-064: a version that a side deleted, or that both sides added, does not exist.
#[test]
fn compare_conflict_when_a_side_has_no_version_should_show_nothing_there() {
    // Arrange
    let mut changes = window_during(Some(OngoingOperationKind::Merge)).expect("the window opens");
    changes.git.shell.reader.answer_committed_file(IndexStage::Theirs.name(), "clash.txt", None);

    // Act
    compare(&mut changes, "incoming");

    // Assert
    let expected = (["clash.txt (Common)", "clash.txt (Does not exist)"].map(str::to_owned), ["common\n".to_owned(), String::new()]);
    assert_eq!(shown(&changes), Some(expected));
}

/// Covers COMPARE-076: a file that is not in conflict and sides that do not exist are refused, and nothing opens.
#[test]
fn compare_conflict_when_there_is_no_such_conflict_should_say_so() {
    for (path, sides, said) in [("other.txt", "current", "conflict"), ("clash.txt", "both", "both")] {
        // Arrange
        let mut changes = window_during(Some(OngoingOperationKind::Merge)).expect("the window opens");

        // Act
        let outcome = changes.run(COMPARE, &[("path", &work_path(path).to_string_lossy()), ("sides", sides)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(said)), "{path}, {sides}: {outcome:?}");
        assert_eq!(shown(&changes), None, "{path}, {sides}");
    }
}

/// Covers COMPARE-076 and GITCONFLICT-020: the three rows of the context menu compare, and are not marked as missing.
#[test]
fn context_menu_when_a_file_is_in_conflict_should_compare_its_versions() {
    let cases = [
        ("Compare Current and Incoming", ["ours\n", "theirs\n"]),
        ("Compare Current (Local)", ["common\n", "ours\n"]),
        ("Compare Incoming (Remote)", ["common\n", "theirs\n"]),
    ];
    for (label, texts) in cases {
        // Arrange
        let mut changes = window_during(Some(OngoingOperationKind::Merge)).expect("the window opens");
        let row = changes.index_of("unmerged", "clash.txt").expect("the row is there");

        // Act
        changes.right_click(row_selector("unmerged", row));
        let is_chosen = changes.choose_in_context_menu(label);
        changes.git.window.run_until_parked();

        // Assert
        assert!(is_chosen, "the menu has the row {label}");
        assert_eq!(shown(&changes).map(|(_, known)| known), Some(texts.map(str::to_owned)), "row: {label}");
    }
}

/// Covers COMPARE-051 and COMPARE-076: once the conflict is resolved, the versions are gone from Git, and the comparison keeps what it shows.
#[test]
fn comparison_when_the_conflict_is_resolved_should_keep_its_versions() {
    // Arrange
    let mut changes = window_during(Some(OngoingOperationKind::Merge)).expect("the window opens");
    compare(&mut changes, "currentAndIncoming");
    let before = shown(&changes);
    for (stage, _) in TEXTS {
        changes.git.shell.reader.answer_committed_file(stage.name(), "clash.txt", None);
    }
    let resolved = snapshot_of(RepositorySnapshotOverrides { files: Override::Fixed(vec![modified("clash.txt")]), ..RepositorySnapshotOverrides::default() });

    // Act
    changes.git.shell.refresh();
    let answered = changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(resolved)));
    changes.git.window.run_until_parked();

    // Assert
    assert_eq!(answered, Ok(()));
    assert!(before.is_some(), "the comparison opened");
    assert_eq!(shown(&changes), before);
}

/// Covers COMPARE-076, COMPARE-104 and COMPARE-105: an agent compares a file in conflict in its folders without a permission, and none outside.
#[test]
fn compare_conflict_when_an_agent_compares_a_file_should_stay_in_its_folders() {
    for (path, is_open) in [("Shop/clash.txt", true), ("Other/clash.txt", false)] {
        // Arrange
        let changes = window_above_the_solution(vec![in_conflict(path)]);
        for (stage, text) in TEXTS {
            changes.git.shell.reader.answer_committed_file(stage.name(), path, Some(text));
        }

        // Act
        let arguments = [("path", path_in_repository(path)), ("sides", "current".to_owned())];
        let outcome = run_as_agent(&changes.git.shell, None, &[], COMPARE, &arguments.each_ref().map(|(name, value)| (*name, value.as_str())));

        // Assert
        let expected = if is_open { CommandOutcome::Completed } else { CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() } };
        assert_eq!(outcome, expected, "path: {path}");
        assert_eq!(shown(&changes).is_some(), is_open, "path: {path}");
        assert_eq!(changes.git.shell.reader.committed_file_reads().is_empty(), !is_open, "path: {path}");
    }
}

/// Covers COMPARE-012 and COMPARE-101: with one editor for both, the line above says what the removed lines are of. The state names the sides without a branch.
#[test]
fn compare_conflict_when_shown_in_one_editor_should_name_both_sides() {
    let cases = [
        ("currentAndIncoming", "clash.txt (Current, main) \u{2192} clash.txt (Incoming, topic)", ["current", "incoming"]),
        ("current", "clash.txt (Common) \u{2192} clash.txt (Current, main)", ["common", "current"]),
        ("incoming", "clash.txt (Common) \u{2192} clash.txt (Incoming, topic)", ["common", "incoming"]),
    ];
    for (sides, line, versions) in cases {
        // Arrange
        let mut changes = window_during(Some(OngoingOperationKind::Merge)).expect("the window opens");

        // Act
        compare(&mut changes, sides);

        // Assert
        assert_eq!(line_above_one_editor(&mut changes.git.shell), Some((line.to_owned(), versions.map(|name| json!(name)))), "sides: {sides}");
    }
}
