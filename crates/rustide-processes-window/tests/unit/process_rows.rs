//! Unit tests for the rows of the window Processes (specs/debugger/processes-window.md).

use std::path::PathBuf;

use rustide_user_interface::SortDirection;

use super::*;

/// Returns the program with the start `start_number` and the process `process_id` of the file `path`.
fn program(start_number: u64, process_id: Option<u32>, path: &str) -> DebuggedProgram {
    DebuggedProgram {
        start_number,
        project: PathBuf::from("Shop.csproj"),
        name: "Shop".to_owned(),
        path: path.to_owned(),
        process_id,
        process_name: None,
        phase: DebugPhase::Running,
        pause_reason: None,
        is_current: false,
        has_unseen_stop: false,
    }
}

/// Returns the numbers of the starts of the rows of `programs`, sorted by `column` in `direction`.
fn order(programs: &[ProcessRow], column: ProcessColumn, direction: SortDirection) -> Vec<Option<u64>> {
    let rows = ProcessRows::of(programs, Some(ColumnSorting { column: column.id(), direction }));
    (0..rows.row_count()).map(|position| rows.key_at(position)).collect()
}

/// Covers PROCESSES-003: a row says Starting, Running or Break, and what is debugged and how it is reached.
#[test]
fn text_when_the_phase_changes_should_say_it_in_the_column_state() {
    for (phase, expected) in [(DebugPhase::Starting, "Starting"), (DebugPhase::Running, "Running"), (DebugPhase::Paused, "Break")] {
        // Act
        let row = ProcessRow::of(&DebuggedProgram { phase, ..program(1, Some(20), "North.dll") });

        // Assert
        let texts = ProcessColumn::WITH_TEXT.map(|column| row.text(column));
        assert_eq!(texts, ["North.dll", "20", "North.dll", expected, ".NET", "Default"], "{phase:?}");
    }
}

/// Covers PROCESSES-005: only the current program has a mark, and only while it is paused.
#[test]
fn has_mark_when_called_should_hold_for_the_paused_current_program_alone() {
    let cases = [(DebugPhase::Paused, true, true), (DebugPhase::Paused, false, false), (DebugPhase::Running, true, false), (DebugPhase::Starting, true, false)];
    for (phase, is_current, expected) in cases {
        // Act
        let row = ProcessRow::of(&DebuggedProgram { phase, is_current, ..program(1, Some(20), "North.dll") });

        // Assert
        assert_eq!((row.has_mark(), row.text(ProcessColumn::Mark).is_empty()), (expected, !expected), "{phase:?} {is_current}");
    }
}

/// Covers PROCESSES-006: names are sorted without regard to capitals and numbers by their value; without a sorting the rows stand as they were started.
#[test]
fn of_when_sorted_should_order_the_rows_by_the_column() {
    // Arrange
    let programs = [program(1, Some(100), "south.dll"), program(2, Some(9), "North.dll"), program(3, None, "West.dll")].map(|one| ProcessRow::of(&one));

    // Act
    let by_name = order(&programs, ProcessColumn::Name, SortDirection::Up);
    let by_name_down = order(&programs, ProcessColumn::Name, SortDirection::Down);
    let by_id = order(&programs, ProcessColumn::Id, SortDirection::Up);
    let unsorted = ProcessRows::of(&programs, None);

    // Assert
    assert_eq!((by_name, by_name_down), (vec![Some(2), Some(1), Some(3)], vec![Some(3), Some(1), Some(2)]));
    assert_eq!(by_id, [Some(2), Some(1), Some(3)]);
    assert_eq!([0, 1, 2].map(|position| unsorted.key_at(position)), [Some(1), Some(2), Some(3)]);
}

/// Covers PROCESSES-010: a row whose process is not known has no number and cannot be selected.
#[test]
fn can_be_selected_when_the_process_is_not_known_should_be_false() {
    // Arrange
    let rows = ProcessRows::of(&[program(1, None, "North.dll"), program(2, Some(7), "South.dll")].map(|one| ProcessRow::of(&one)), None);

    // Act
    let selectable = [1, 2, 3].map(|key| rows.can_be_selected(key));

    // Assert
    assert_eq!(selectable, [false, true, false]);
    assert_eq!((rows.key_of_process(7), rows.key_of_process(8)), (Some(2), None));
}

/// Covers PROCESSES-003 and PROCESSES-030: the name is the file name of the process once that is known, and stands in one line.
#[test]
fn of_when_the_debugger_told_the_process_should_have_its_file_name_in_one_line() {
    // Arrange
    let told = PathBuf::from("bin").join("South\nWest.exe").to_string_lossy().into_owned();

    // Act
    let row = ProcessRow::of(&DebuggedProgram { process_name: Some(told), ..program(1, Some(7), "South\n.dll") });

    // Assert
    let (name, path) = (row.text(ProcessColumn::Name), row.text(ProcessColumn::Path));
    assert!(name.starts_with("South") && name.ends_with("West.exe"), "{name:?}");
    assert!(!name.contains('\n') && !path.contains('\n'), "{name:?} {path:?}");
}
