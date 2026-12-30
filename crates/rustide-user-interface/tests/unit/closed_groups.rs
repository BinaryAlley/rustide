//! Unit tests for [`ClosedGroups`].

use std::{collections::BTreeSet, path::Path};

use serde_json::{Value, json};

use crate::{ClosedGroups, RememberedPlace as _};

/// The path of the solution, which the names of groups have nothing to do with.
const SOLUTION: &str = "Shop.slnx";

/// Covers SOLSTATE-043 and SOLSTATE-004: the names are read as they were written, and without one nothing is written.
#[test]
fn from_value_when_groups_were_written_should_return_them() {
    // Arrange
    let closed = ClosedGroups { names: ["Later", "Slow parts", ""].map(str::to_owned).into() };

    // Act
    let written = closed.to_value(Path::new(SOLUTION)).expect("groups are closed");

    // Assert
    assert_eq!(ClosedGroups::from_value(&written, Path::new(SOLUTION)), closed);
    assert_eq!(ClosedGroups::default().to_value(Path::new(SOLUTION)), None);
}

/// Covers SOLSTATE-046 for what somebody has written into the file.
#[test]
fn from_value_when_it_makes_no_sense_should_leave_that_out() {
    // Arrange
    let many: Vec<String> = (0..30_000).map(|index| format!("Group {index}")).collect();
    let read = |value: Value| ClosedGroups::from_value(&value, Path::new(SOLUTION)).names;

    // Act
    let nonsense = [json!(null), json!([]), json!({ "closed": "Later" }), json!({ "closed": { "a": 1 } })].map(read);
    let mixed = read(json!({ "closed": [1, null, ["Later"], "Later"] }));
    let limited = read(json!({ "closed": many }));

    // Assert
    assert!(nonsense.iter().all(BTreeSet::is_empty), "{nonsense:?}");
    assert_eq!(mixed, ["Later".to_owned()].into());
    assert_eq!(limited.len(), 20_000);
}

/// Covers SOLSTATE-046: no more groups are written than are read.
#[test]
fn to_value_when_very_many_groups_are_closed_should_write_a_part() {
    // Arrange
    let closed = ClosedGroups { names: (0..30_000).map(|index| format!("Group {index}")).collect() };

    // Act
    let written = closed.to_value(Path::new(SOLUTION)).expect("groups are closed");

    // Assert
    assert_eq!(written.get("closed").and_then(Value::as_array).map(Vec::len), Some(20_000));
}
