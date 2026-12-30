//! Unit tests for [`CollectedCoverage`].

use std::path::Path;

use crate::collected_coverage::{CollectedCoverage, CollectedMember};

mod collected_coverage_limits;

/// Returns the results of a test project for one member on line 3 of `file`, which ran `hits` times and took its branches as `branches` says.
fn collected(file: &str, hits: i64, branches: &[bool]) -> CollectedCoverage {
    let mut collected = CollectedCoverage::default();
    let mut member = CollectedMember::default();
    member.add_line(3, hits);
    for is_taken in branches {
        member.add_branch(3, *is_taken);
    }
    let number = collected.number_of(Path::new(file)).unwrap_or_default();
    collected.add("Shop.Core", "Shop.Core.Cart", (number, "Add()".to_owned()), member);
    collected
}

/// Returns the member of `collected` on `file`.
fn member_on<'collected>(collected: &'collected CollectedCoverage, file: &str) -> Option<&'collected CollectedMember> {
    let number = u32::try_from(collected.files().iter().position(|path| path == Path::new(file))?).ok()?;
    collected.assemblies.get("Shop.Core")?.get("Shop.Core.Cart")?.get(&(number, "Add()".to_owned()))
}

/// Covers COVERAGE-005: several test projects of one run give one result.
#[test]
fn absorb_when_two_test_projects_reach_a_member_should_add_their_hits_and_branches() {
    // Arrange
    let mut all = collected("/Shop/Other.cs", 0, &[]);

    // Act
    let outcome =
        [collected("/Shop/Cart.cs", 1, &[true, false]), collected("/Shop/Cart.cs", 2, &[false, true])].into_iter().try_for_each(|next| all.absorb(next));

    // Assert
    assert_eq!(outcome, Ok(()));
    let member = member_on(&all, "/Shop/Cart.cs").expect("the member was added");
    assert_eq!(member.lines.get(&3), Some(&3));
    assert_eq!(member.branches.get(&3), Some(&vec![true, true]));
    assert_eq!(all.files().len(), 2);
}

/// Covers COVERAGE-005: branches that the compiler wrote another way for another framework are not added to each other.
#[test]
fn absorb_when_the_branches_differ_in_number_should_keep_the_better_ones() {
    // Arrange
    let mut all = collected("/Shop/Cart.cs", 1, &[true, false]);

    // Act
    let outcome = all.absorb(collected("/Shop/Cart.cs", 1, &[true, true, false]));

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(member_on(&all, "/Shop/Cart.cs").and_then(|member| member.branches.get(&3)), Some(&vec![true, true, false]));
}

/// Covers COVERAGE-015: a line number that no file can have is left out, and a number of runs below zero is none.
#[test]
fn add_line_when_no_file_can_have_the_line_should_leave_it_out() {
    // Arrange
    let mut member = CollectedMember::default();

    // Act
    for line in [i64::MIN, -1, 0, i64::from(u32::MAX), i64::MAX] {
        member.add_line(line, 1);
        member.add_branch(line, true);
    }
    member.add_line(1, -5);

    // Assert
    assert_eq!(member.lines.into_iter().collect::<Vec<_>>(), [(1, 0)]);
    assert!(member.branches.is_empty());
}
