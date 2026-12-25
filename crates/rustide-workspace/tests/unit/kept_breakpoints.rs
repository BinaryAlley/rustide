//! Unit tests for [`KeptBreakpoints`].

use std::path::Path;

use super::*;

/// Returns a breakpoint on `line` of the file `name` that waits for the one at the place `waits_for` in its list.
fn breakpoint(name: &str, line: u32, waits_for: Option<u64>) -> Breakpoint {
    let at = |column| SourcePosition { line, column: Some(column) };
    let mut breakpoint = Breakpoint::new(Path::new(name).to_path_buf(), at(9)..at(20));
    breakpoint.settings.waits_for = waits_for.map(BreakpointId::new);
    breakpoint
}

/// Covers BREAKPOINT-017, BREAKPOINT-072 and BREAKPOINT-086: one that is there stays as it is, the others come behind it, and what they wait for is named by its
/// place in the new list.
#[test]
fn add_when_one_is_there_already_should_add_the_others_with_what_they_wait_for() {
    // Arrange
    let mut kept = KeptBreakpoints { breakpoints: vec![breakpoint("Shelf.cs", 1, None), breakpoint("Cart.cs", 4, Some(1))], ..KeptBreakpoints::default() };
    let there = Breakpoint { is_enabled: false, ..breakpoint("Cart.cs", 4, None) };
    let other = vec![breakpoint("Cart.cs", 9, Some(3)), breakpoint("Cart.cs", 8, Some(1)), there, breakpoint("Cart.cs", 9, None)];

    // Act
    let added = kept.add(KeptBreakpoints { breakpoints: other, ..KeptBreakpoints::default() });

    // Assert
    let expected =
        [breakpoint("Shelf.cs", 1, None), breakpoint("Cart.cs", 4, Some(1)), breakpoint("Cart.cs", 9, Some(2)), breakpoint("Cart.cs", 8, Some(3))];
    assert_eq!((added, kept.breakpoints), (2, expected.to_vec()));
}

/// Covers BREAKPOINT-066: a group that is there with other capitals keeps its name, also for the breakpoints that are added, and the others come too.
#[test]
fn add_when_groups_differ_in_their_capitals_should_keep_the_first_name() {
    // Arrange
    let mut kept = KeptBreakpoints::default();
    kept.groups.add("Totals").expect("the name can be used");
    let mut other = KeptBreakpoints { breakpoints: vec![Breakpoint { group: Some("TOTALS".to_owned()), ..breakpoint("Cart.cs", 4, None) }], ..kept.clone() };
    other.groups.add("Empty").expect("the name can be used");

    // Act
    kept.add(other);

    // Assert
    assert_eq!(kept.groups.names().collect::<Vec<_>>(), ["Empty", "Totals"]);
    assert_eq!(kept.breakpoints.first().and_then(|added| added.group.as_deref()), Some("Totals"));
}
