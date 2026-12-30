//! Unit tests for [`FoldedGroups`].

use std::path::{Path, PathBuf};

use rustide_user_interface::RememberedPlace as _;
use serde_json::{Value, json};

use crate::{
    folded_groups::{FoldedGroups, GroupPath, project_identity},
    test_rows::RowKind,
};

/// Returns the folder `name` below the root of a drive.
fn folder(name: &str) -> PathBuf {
    [if cfg!(windows) { "C:\\" } else { "/" }, name].iter().collect()
}

/// Returns the path of the solution in the folder `name`.
fn solution_in(name: &str) -> PathBuf {
    folder(name).join("Shop.slnx")
}

/// Returns the group of the project `Shop.Tests` in `project_folder` with the groups `inner` in it.
fn group(project_folder: &Path, inner: &[(RowKind, &str)]) -> GroupPath {
    let project_path = project_folder.join("Shop.Tests").join("Shop.Tests.csproj");
    let project = (RowKind::Project, project_identity(&project_path, "net10.0"));
    [project].into_iter().chain(inner.iter().map(|(kind, name)| (*kind, (*name).to_owned()))).collect()
}

/// Returns `paths` as folded.
fn folded(paths: Vec<GroupPath>) -> FoldedGroups {
    let mut groups = FoldedGroups::default();
    groups.fold(paths);
    groups
}

/// Returns a project, a namespace, a class and a method in `project_folder`.
fn groups_in(project_folder: &Path) -> FoldedGroups {
    let inner = [(RowKind::Namespace, "Shop.Orders"), (RowKind::Class, "CartTests"), (RowKind::Method, "Adds")];
    folded((0..=inner.len()).filter_map(|count| Some(group(project_folder, inner.get(..count)?))).collect())
}

/// Covers SOLSTATE-043: what was written is read again, also when the solution was moved, and a project that is not in its folder stays where it is.
#[test]
fn from_value_when_groups_were_written_should_return_them() {
    for (case, project_folder, moved) in
        [("a project of the solution", folder("work"), folder("moved")), ("a project elsewhere", folder("elsewhere"), folder("elsewhere"))]
    {
        // Act
        let written = groups_in(&project_folder).to_value(&solution_in("work")).expect("groups are folded");
        let read = FoldedGroups::from_value(&written, &solution_in("work"));
        let read_after_moving = FoldedGroups::from_value(&written, &solution_in("moved"));

        // Assert
        assert_eq!(read, groups_in(&project_folder), "case: {case}, written: {written}");
        assert_eq!(read_after_moving, groups_in(&moved), "case: {case}, written: {written}");
    }
    assert_eq!(FoldedGroups::default().to_value(&solution_in("work")), None);
}

/// Covers TESTEXP-026: only the groups that are named are unfolded.
#[test]
fn unfold_when_a_group_is_named_should_leave_the_others_folded() {
    // Arrange
    let (class, namespace) = ([(RowKind::Class, "CartTests")], [(RowKind::Namespace, "CartTests")]);
    let both = folded(vec![group(&folder("work"), &class), group(&folder("work"), &namespace)]);
    let only_class = folded(vec![group(&folder("work"), &class)]);
    let keys: Vec<u64> = only_class.0.keys().copied().collect();

    // Act
    let mut unfolded = both.clone();
    unfolded.unfold(&keys);

    // Assert
    assert_eq!(unfolded, folded(vec![group(&folder("work"), &namespace)]));
    assert!(keys.iter().all(|key| both.has(*key) && !unfolded.has(*key)), "a clone does not change with the other one");
}

/// Covers SOLSTATE-046 for what somebody has written into the file.
#[test]
fn from_value_when_it_makes_no_sense_should_leave_that_out() {
    // Arrange
    let project = |path: &str| json!({ "project": path, "framework": "net10.0" });
    let with_groups = |groups: Value| json!({ "project": "Shop.Tests/Shop.Tests.csproj", "framework": "net10.0", "groups": groups });
    let nonsense = json!({ "folded": [
        null, 5, "Shop", project(""), project("../Shop.Tests.csproj"), project("a\u{0}b"), json!({ "project": "Shop.csproj" }),
        with_groups(json!([["test", "Adds"]])), with_groups(json!([["class"]])), with_groups(json!([5])),
    ] });
    let many: Vec<Value> = (0..30_000).map(|index| with_groups(json!([["class", format!("Tests{index}")]]))).collect();
    let deep = json!({ "folded": [with_groups(json!(vec![["namespace", "Shop"]; 1_000]))] });
    let read = |value: &Value| FoldedGroups::from_value(value, &solution_in("work"));

    // Act
    let (of_nonsense, of_many, of_deep) = (read(&nonsense), read(&json!({ "folded": many })), read(&deep));

    // Assert
    assert_eq!(of_nonsense, FoldedGroups::default());
    assert_eq!([json!(null), json!({ "folded": 3 })].map(|value| read(&value)), [FoldedGroups::default(), FoldedGroups::default()]);
    assert_eq!(of_many.0.len(), 20_000);
    assert!(of_deep.0.values().all(|path| path.len() < 10), "groups are not in each other without end");
}
