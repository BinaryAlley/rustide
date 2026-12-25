//! Unit tests for [`BreakpointsFile`].

use std::{fs, path::Path, slice};

use serde_json::{Value, json};

use crate::{
    Breakpoint, BreakpointAction, BreakpointExpression, BreakpointId, BreakpointMessage, BreakpointSettings, BreakpointsFile, BreakpointsFileError,
    ExpressionKind, HitComparison, HitCondition, KeptBreakpoints, SourcePosition,
};

/// Returns a breakpoint on `line` of the file named `name` in `folder`.
fn breakpoint(folder: &Path, name: &str, line: u32, is_enabled: bool) -> Breakpoint {
    let at = |column| SourcePosition { line, column: Some(column) };
    Breakpoint { is_enabled, ..Breakpoint::new(folder.join(name), at(9)..at(20)) }
}

/// Returns `breakpoints` without a group.
fn kept(breakpoints: &[Breakpoint]) -> KeptBreakpoints {
    KeptBreakpoints { breakpoints: breakpoints.to_vec(), ..KeptBreakpoints::default() }
}

#[test]
fn read_when_file_does_not_exist_should_return_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());

    // Act
    let read = file.read(&folder.path().join("Shop.sln"));

    // Assert
    assert_eq!(read, Ok(KeptBreakpoints::default()));
}

/// Covers BREAKPOINT-004 and BREAKPOINT-017.
#[test]
fn write_when_called_for_two_solutions_should_keep_the_breakpoints_of_each() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let (shop, warehouse) = (folder.path().join("Shop.sln"), folder.path().join("Warehouse.sln"));
    let of_shop = [breakpoint(folder.path(), "Cart.cs", 5, true), breakpoint(folder.path(), "Cart.cs", 9, false)];
    let of_warehouse = [breakpoint(folder.path(), "Shelf.cs", 3, true)];
    file.write(&shop, &kept(&[breakpoint(folder.path(), "Old.cs", 1, true)])).expect("the file can be written");

    // Act
    file.write(&warehouse, &kept(&of_warehouse)).expect("the file can be written");
    file.write(&shop, &kept(&of_shop)).expect("the file can be written");

    // Assert
    assert_eq!(file.read(&shop), Ok(kept(&of_shop)));
    assert_eq!(file.read(&warehouse), Ok(kept(&of_warehouse)));
}

/// Covers BREAKPOINT-017: what was set before the kept breakpoints could be read is added to them, and other solutions keep theirs. While the file cannot be
/// used it stays as it is.
#[test]
fn add_when_the_solution_has_breakpoints_should_keep_both() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let (shop, warehouse) = (folder.path().join("Shop.sln"), folder.path().join("Warehouse.sln"));
    let [there, disabled, new, other] = [(5, true), (9, false), (7, true), (3, true)].map(|(line, is_on)| breakpoint(folder.path(), "Cart.cs", line, is_on));
    file.write(&warehouse, &kept(slice::from_ref(&other))).expect("the file can be written");
    file.write(&shop, &kept(&[there.clone(), disabled.clone()])).expect("the file can be written");
    let set = kept(&[new.clone(), Breakpoint { is_enabled: true, ..disabled.clone() }]);

    // Act
    let added = file.add(&shop, &set);
    let read = (file.read(&shop), file.read(&warehouse));
    fs::write(file.path(), r#"{"format":99,"solutions":[]}"#).expect("the file can be written");
    let refused = file.add(&shop, &set);

    // Assert
    assert_eq!(added, Ok(()));
    assert_eq!(read, (Ok(kept(&[new, Breakpoint { is_enabled: true, ..disabled }, there])), Ok(kept(&[other]))));
    assert!(matches!(refused, Err(BreakpointsFileError::Newer { format: 99, .. })), "{refused:?}");
}

/// Covers BREAKPOINT-080: every setting is kept, and the breakpoint that another one waits for by its place in the list.
#[test]
fn write_when_breakpoints_have_settings_should_keep_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let shop = folder.path().join("Shop.sln");
    let with = |line: u32, settings: BreakpointSettings| Breakpoint { settings, ..breakpoint(folder.path(), "Cart.cs", line, true) };
    let expression = |kind, text: &str| BreakpointExpression::new(kind, text.to_owned()).ok();
    let hits = |comparison, count| HitCondition::new(comparison, count).ok();
    let action = |text: &str, should_go_on| BreakpointMessage::new(text.to_owned()).ok().map(|message| BreakpointAction { message, should_go_on });
    let all = BreakpointSettings {
        expression: expression(ExpressionKind::IsTrue, "round == 3"),
        hit_condition: hits(HitComparison::MultipleOf, 2),
        action: action("round {round}", true),
        is_disabled_once_hit: true,
        waits_for: Some(BreakpointId::new(3)),
    };
    let written = kept(&[
        with(5, all),
        with(6, BreakpointSettings { expression: expression(ExpressionKind::HasChanged, "total"), ..BreakpointSettings::default() }),
        with(7, BreakpointSettings { hit_condition: hits(HitComparison::Equal, 1), action: action("here", false), ..BreakpointSettings::default() }),
        with(8, BreakpointSettings { hit_condition: hits(HitComparison::AtLeast, u64::MAX), ..BreakpointSettings::default() }),
    ]);

    // Act
    file.write(&shop, &written).expect("the file can be written");

    // Assert
    assert_eq!(file.read(&shop), Ok(written));
}

/// Covers BREAKPOINT-080 and BREAKPOINT-086: what makes no sense in the settings is left out while the breakpoint stays, and a breakpoint that waits for one
/// that is not there, for itself or in a circle waits for none.
#[test]
fn read_when_settings_make_no_sense_should_leave_them_out_and_keep_the_breakpoint() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let shop = folder.path().join("Shop.sln");
    let cart = folder.path().join("Cart.cs").to_string_lossy().into_owned();
    let entry = |line: u32, settings: Value| {
        let mut entry = json!({ "file": cart, "line": line, "column": 9, "endLine": line, "endColumn": 20 });
        if let (Some(fields), Value::Object(more)) = (entry.as_object_mut(), settings) {
            fields.extend(more);
        }
        entry
    };
    let entries = json!([
        entry(1, json!({ "waitsFor": 4 })),
        json!("nothing"),
        entry(2, json!({ "waitsFor": 2 })),
        entry(3, json!({ "waitsFor": 1 })),
        entry(4, json!({ "waitsFor": 5 })),
        entry(5, json!({ "waitsFor": 99 })),
        entry(6, json!({ "waitsFor": -1, "expression": "round\n", "when": "isTrue" })),
        entry(7, json!({ "expression": "x".repeat(5_000), "when": "isTrue", "hits": "equal", "count": 0 })),
        entry(8, json!({ "expression": "round", "when": "sometimes", "hits": "never", "count": 3 })),
        entry(9, json!({ "message": "round {", "isDisabledOnceHit": "yes" })),
        entry(10, json!({ "waitsFor": 1, "isDisabledOnceHit": true, "message": 7 })),
    ]);
    let content = json!({ "format": 1, "solutions": [{ "path": shop.to_string_lossy(), "breakpoints": entries }]});
    fs::write(file.path(), content.to_string()).expect("the file can be written");

    // Act
    let read = file.read(&shop).expect("the file reads");

    // Assert
    let lines: Vec<u32> = read.breakpoints.iter().map(Breakpoint::line).collect();
    assert_eq!(lines, (1..=10).collect::<Vec<u32>>());
    let kept: Vec<(u32, &BreakpointSettings)> =
        read.breakpoints.iter().map(|found| (found.line(), &found.settings)).filter(|(_, settings)| **settings != BreakpointSettings::default()).collect();
    let expected = BreakpointSettings { is_disabled_once_hit: true, waits_for: Some(BreakpointId::new(1)), ..BreakpointSettings::default() };
    let waiting = BreakpointSettings { waits_for: Some(BreakpointId::new(1)), ..BreakpointSettings::default() };
    assert_eq!(kept, [(3, &waiting), (10, &expected)]);
}

#[test]
fn write_when_there_are_no_breakpoints_should_forget_the_solution() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let shop = folder.path().join("Shop.sln");
    file.write(&shop, &kept(&[breakpoint(folder.path(), "Cart.cs", 5, true)])).expect("the file can be written");

    // Act
    file.write(&shop, &KeptBreakpoints::default()).expect("the file can be written");

    // Assert
    let text = fs::read_to_string(file.path()).expect("the file can be read");
    assert!(!text.contains("Shop.sln"), "the solution is still there: {text}");
}

#[test]
fn write_when_there_are_too_many_solutions_should_forget_the_oldest() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let one = kept(&[breakpoint(folder.path(), "Cart.cs", 5, true)]);
    let solution = |number: usize| folder.path().join(format!("Shop{number}.sln"));

    // Act
    for number in 0..=super::CAPACITY {
        file.write(&solution(number), &one).expect("the file can be written");
    }

    // Assert
    assert_eq!(file.read(&solution(0)), Ok(KeptBreakpoints::default()));
    assert_eq!(file.read(&solution(1)), Ok(one));
}

#[test]
fn read_when_entries_make_no_sense_should_leave_them_out() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let shop = folder.path().join("Shop.sln");
    let cart = folder.path().join("Cart.cs").to_string_lossy().into_owned();
    let content = serde_json::json!({ "format": 1, "solutions": [{ "path": shop.to_string_lossy(), "breakpoints": [
        { "file": "Cart.cs", "line": 5, "column": 9, "endLine": 5, "endColumn": 20 },
        { "file": cart, "line": 0, "column": 9, "endLine": 5, "endColumn": 20 },
        { "file": cart, "line": 5, "column": 20, "endLine": 5, "endColumn": 9 },
        { "file": cart, "line": 99_999_999_999_u64, "column": 1, "endLine": 5, "endColumn": 9 },
        { "file": cart, "line": -4, "column": 1, "endLine": 5, "endColumn": 9 },
        { "file": cart },
        "nothing",
        { "file": cart, "line": 5, "column": 9, "endLine": 5, "endColumn": 20 },
    ]}]});
    fs::write(file.path(), content.to_string()).expect("the file can be written");

    // Act
    let read = file.read(&shop);

    // Assert
    assert_eq!(read, Ok(kept(&[breakpoint(folder.path(), "Cart.cs", 5, true)])));
}

#[test]
fn read_and_write_when_a_newer_rustide_wrote_the_file_should_return_newer_and_leave_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let shop = folder.path().join("Shop.sln");
    let text = r#"{"format":99,"solutions":[]}"#;
    fs::write(file.path(), text).expect("the file can be written");

    // Act
    let read = file.read(&shop);
    let written = file.write(&shop, &kept(&[breakpoint(folder.path(), "Cart.cs", 5, true)]));

    // Assert
    let newer = BreakpointsFileError::Newer { path: file.path().to_path_buf(), format: 99 };
    assert_eq!((read, written), (Err(newer.clone()), Err(newer)));
    assert_eq!(fs::read_to_string(file.path()).expect("the file can be read"), text);
}

#[test]
fn read_when_file_makes_no_sense_should_keep_it_under_another_name() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    fs::write(file.path(), "not json").expect("the file can be written");

    // Act
    let read = file.read(&folder.path().join("Shop.sln"));

    // Assert
    assert!(matches!(read, Err(BreakpointsFileError::Unusable { .. })), "unexpected result: {read:?}");
    assert!(folder.path().join("breakpoints.broken.json").exists(), "the broken file is gone");
}

/// Covers BREAKPOINT-017 with BREAKPOINT-066 and BREAKPOINT-069: labels, groups and the group of each breakpoint are kept, also a group without a breakpoint.
#[test]
fn write_when_there_are_labels_and_groups_should_keep_them() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = BreakpointsFile::new(folder.path());
    let shop = folder.path().join("Shop.sln");
    let mut written = kept(&[breakpoint(folder.path(), "Cart.cs", 5, true), breakpoint(folder.path(), "Cart.cs", 9, false)]);
    for name in ["Totals", "Empty"] {
        written.groups.add(name).expect("the name can be used");
    }
    if let Some(first) = written.breakpoints.first_mut() {
        first.labels = vec!["slow".to_owned(), "to check".to_owned()];
        first.group = Some("Totals".to_owned());
    }

    // Act
    file.write(&shop, &written).expect("the file can be written");
    let read = file.read(&shop);
    file.write(&shop, &KeptBreakpoints { breakpoints: Vec::new(), ..written.clone() }).expect("the file can be written");

    // Assert
    assert_eq!(read, Ok(written.clone()));
    assert_eq!(file.read(&shop), Ok(KeptBreakpoints { breakpoints: Vec::new(), groups: written.groups }), "groups alone are kept too");
}
