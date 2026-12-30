//! Unit tests for [`CoverageLine`].

use crate::coverage_line::{CoverageLine, LineKind, MemberLine, best_lines, lines_of_members};

/// Returns a line of a member that ran `hits` times and took `covered_branches` of `branches`.
const fn member(line: u32, hits: u32, covered_branches: u16, branches: u16) -> MemberLine {
    MemberLine { line, hits, covered_branches, branches }
}

/// Returns the number and the kind of each of `lines`.
fn kinds(lines: &[CoverageLine]) -> Vec<(u32, LineKind)> {
    lines.iter().map(|line| (line.line, line.kind())).collect()
}

/// Covers COVERAGE-020: a line is covered, partially covered or uncovered by how often it ran and by its branches.
#[test]
fn lines_of_members_when_each_line_has_one_member_should_go_by_hits_and_branches() {
    // Act
    let lines = lines_of_members(vec![member(9, 0, 0, 2), member(7, 3, 0, 0), member(8, 1, 1, 2), member(10, 2, 2, 2)]);

    // Assert
    assert_eq!(kinds(&lines), [(7, LineKind::Covered), (8, LineKind::PartiallyCovered), (9, LineKind::Uncovered), (10, LineKind::Covered)]);
}

/// Covers COVERAGE-020: a line on which a lambda expression did not run is partially covered, though the method around it ran.
#[test]
fn lines_of_members_when_a_member_on_the_line_did_not_run_should_be_partially_covered() {
    // Act
    let lines = lines_of_members(vec![member(4, 2, 0, 0), member(4, 0, 0, 0)]);

    // Assert
    assert_eq!(kinds(&lines), [(4, LineKind::PartiallyCovered)]);
    assert_eq!(lines.first().map(|line| line.hits), Some(2));
}

/// Covers COVERAGE-005: a file that several assemblies were built from has each line as in the one that covers it best.
#[test]
fn best_lines_when_assemblies_share_a_file_should_take_the_better_of_each_line() {
    // Arrange
    let first = lines_of_members(vec![member(1, 1, 0, 0), member(2, 0, 0, 0), member(3, 1, 1, 2)]);
    let second = lines_of_members(vec![member(1, 0, 0, 0), member(2, 5, 0, 0), member(4, 0, 0, 0)]);

    // Act
    let lines = best_lines(vec![first, second]);

    // Assert
    assert_eq!(kinds(&lines), [(1, LineKind::Covered), (2, LineKind::Covered), (3, LineKind::PartiallyCovered), (4, LineKind::Uncovered)]);
}

/// Covers COVERAGE-022: the tooltip says what the bar means, with the numbers where there are any.
#[test]
fn tooltip_when_a_line_has_branches_should_say_how_many_were_taken() {
    // Arrange
    let tooltip = |shown: MemberLine| lines_of_members(vec![shown]).first().map(CoverageLine::tooltip).unwrap_or_default();

    // Act
    let (partial, covered, uncovered) = (tooltip(member(1, 3, 1, 2)), tooltip(member(1, 1, 0, 0)), tooltip(member(1, 0, 0, 2)));

    // Assert
    assert!(partial.starts_with("Partially covered: 1 of 2 branches"), "{partial}");
    assert!(covered.starts_with("Covered") && !covered.contains("branches"), "{covered}");
    assert!(uncovered.starts_with("Not covered"), "{uncovered}");
}
