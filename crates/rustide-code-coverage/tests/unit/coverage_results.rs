//! Unit tests for [`CoverageResults`].

use std::path::Path;

use rustide_platform::PathDestination;

use crate::{
    collected_coverage::{CollectedCoverage, CollectedMember},
    coverage_line::LineKind,
    coverage_results::{CoverageNumbers, CoverageResults, FileFacts},
};

/// Returns what the disk says of a file as it was tested, with ten lines.
fn unchanged() -> FileFacts {
    FileFacts { line_count: Some(10), is_changed: false, destination: PathDestination::by_name(Path::new("/Shop/Cart.cs")) }
}

/// Adds a member of the class `class` of `assembly` in `file` whose lines ran as `lines` says.
fn add(collected: &mut CollectedCoverage, (assembly, class, file): (&str, &str, &str), lines: &[(i64, i64)]) {
    let mut member = CollectedMember::default();
    for (line, hits) in lines {
        member.add_line(*line, *hits);
    }
    let number = collected.number_of(Path::new(file)).unwrap_or_default();
    collected.add(assembly, class, (number, format!("Member{}", lines.len())), member);
}

/// Covers COVERAGE-005, COVERAGE-053: a file that two assemblies share counts once in the summary, and with each class.
#[test]
fn new_when_two_assemblies_share_a_file_should_count_it_once_in_the_summary() {
    // Arrange
    let mut collected = CollectedCoverage::default();
    add(&mut collected, ("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[(1, 1), (2, 0)]);
    add(&mut collected, ("Shop.Web", "Shop.Core.Cart", "/Shop/Cart.cs"), &[(1, 0), (2, 3)]);

    // Act
    let results = CoverageResults::new(collected, vec![unchanged()]);

    // Assert
    let one_file = |covered_lines| CoverageNumbers { covered_lines, coverable_lines: 2, total_lines: 10, covered_branches: 0, branches: 0 };
    assert_eq!(results.summary(), one_file(2));
    let classes: Vec<CoverageNumbers> = results.assemblies().iter().flat_map(|assembly| &assembly.classes).map(|class| class.numbers).collect();
    assert_eq!(classes, [one_file(1), one_file(1)]);
    let file = results.file_at(Path::new("/Shop/Cart.cs")).expect("the file has results");
    assert!(results.lines_of(file).iter().all(|line| line.kind() == LineKind::Covered));
}

/// Covers COVERAGE-015: a line behind the end of its file is left out, unless the file is another one now.
#[test]
fn new_when_a_line_is_behind_the_end_of_its_file_should_leave_it_out() {
    // Arrange
    let results_with = |facts| {
        let mut collected = CollectedCoverage::default();
        add(&mut collected, ("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[(10, 1), (11, 1)]);
        CoverageResults::new(collected, vec![facts])
    };

    // Act
    let (unchanged, changed) = (results_with(unchanged()), results_with(FileFacts { is_changed: true, ..unchanged() }));

    // Assert
    assert_eq!((unchanged.summary().coverable_lines, changed.summary().coverable_lines), (1, 2));
}

/// Covers COVERAGE-120: the namespace of a class inside another one is that of the outer one.
#[test]
fn namespace_when_a_class_is_inside_another_one_should_be_that_of_the_outer_one() {
    // Arrange
    let mut collected = CollectedCoverage::default();
    for class in ["Program", "Shop.Core.Cart", "Shop.Core.Cart/Line.Item"] {
        add(&mut collected, ("Shop.Core", class, "/Shop/Cart.cs"), &[(1, 1)]);
    }

    // Act
    let results = CoverageResults::new(collected, vec![unchanged()]);

    // Assert
    let namespaces: Vec<&str> = results.assemblies().iter().flat_map(|assembly| &assembly.classes).map(super::ClassCoverage::namespace).collect();
    assert_eq!(namespaces, ["", "Shop.Core", "Shop.Core"]);
}
