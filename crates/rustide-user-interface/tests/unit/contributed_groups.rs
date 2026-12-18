//! Unit tests for [`ContributedGroups`].

use gpui::TestAppContext;

use crate::{
    GroupPlace, RegistrationError,
    contributed_groups::{ContributedGroup, ContributedGroups, merge_groups},
};

/// A group with nothing but its identifier and its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BareGroup(&'static str, u32);

impl ContributedGroup for BareGroup {
    fn id(&self) -> &'static str {
        self.0
    }

    fn place(&self) -> GroupPlace {
        GroupPlace::new(self.1)
    }
}

#[test]
fn all_when_groups_were_registered_out_of_order_should_return_them_by_place_and_then_by_id() {
    // Arrange
    let context = TestAppContext::single();
    let before_any = context.read(|app| ContributedGroups::<BareGroup>::all(app).to_vec());
    context
        .update(|app| [BareGroup("c", 200), BareGroup("b", 200), BareGroup("d", 100)].into_iter().try_for_each(|group| ContributedGroups::register(app, group)))
        .expect("the ids are new");

    // Act
    let groups = context.read(|app| ContributedGroups::<BareGroup>::all(app).to_vec());

    // Assert
    assert_eq!(before_any, []);
    assert_eq!(groups, [BareGroup("d", 100), BareGroup("b", 200), BareGroup("c", 200)]);
}

#[test]
fn register_when_the_id_is_taken_should_fail_and_keep_the_first_group() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| ContributedGroups::register(app, BareGroup("a", 200))).expect("the id is new");

    // Act
    let result = context.update(|app| ContributedGroups::register(app, BareGroup("a", 100)));

    // Assert
    assert_eq!(result, Err(RegistrationError::DuplicateGroup { id: "a" }));
    assert_eq!(context.read(|app| ContributedGroups::<BareGroup>::all(app).to_vec()), [BareGroup("a", 200)]);
}

/// A name of an own or contributed entry; `-` is a separator.
type Name = &'static str;

/// A case of merging: its name, the own entries, the place and the entries of each contributed group, and the groups expected.
type MergeCase = (&'static str, &'static [Name], &'static [(u32, &'static [Name])], &'static [&'static [Name]]);

#[test]
fn merge_groups_when_called_should_place_the_contributed_groups_and_leave_out_separators_and_empty_groups() {
    // Arrange
    let cases: [MergeCase; 7] = [
        ("nothing at all", &[], &[], &[]),
        ("only own entries", &["a", "-", "b", "-"], &[], &[&["a"], &["b"]]),
        ("only contributed entries", &[], &[(5, &["x"])], &[&["x"]]),
        ("equal places", &["a", "-", "b"], &[(100, &["x"]), (100, &["y"])], &[&["a"], &["x"], &["y"], &["b"]]),
        ("an empty own group keeps its place", &["a", "-", "-", "b"], &[(250, &["x"])], &[&["a"], &["x"], &["b"]]),
        ("separators in a contributed group", &["a", "-", "b"], &[(150, &["-", "x", "-", "-", "y", "-"])], &[&["a"], &["x", "y"], &["b"]]),
        ("a contributed group of separators", &["a", "-", "b"], &[(150, &["-", "-"])], &[&["a"], &["b"]]),
    ];

    for (case, own, contributed, expected) in cases {
        let contributed_groups = contributed.iter().map(|(place, entries)| (GroupPlace::new(*place), entries.to_vec()));

        // Act
        let groups = merge_groups(own.to_vec(), contributed_groups, |name| *name == "-");

        // Assert
        assert_eq!(groups, expected, "case: {case}");
    }
}
