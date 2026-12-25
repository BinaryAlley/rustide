use proptest::{collection::vec as any_list, prelude::any, proptest};
use rustide_debug_adapter::ExceptionSelection;
use serde_json::{Value, json};

use super::*;
use crate::exception_group::RUNTIME_GROUP;

/// Returns the name `text`.
fn name(text: &str) -> TypeName {
    TypeName::parse(text).expect("it is a name")
}

/// Returns the type `text` of the runtime's group.
fn runtime_type(text: &str) -> ExceptionTarget {
    ExceptionTarget::Type(RUNTIME_GROUP, name(text))
}

/// Returns what the settings file has of `choices`.
fn kept(choices: &ExceptionChoices) -> Value {
    serde_json::to_value(choices).expect("the choices can be written")
}

/// Covers DEBUGRUN-065 and DEBUGRUN-067: at first the documented types are listed in alphabetical order, whatever their capitals, none is checked, and the
/// program continues at none.
#[test]
fn listed_when_nothing_was_chosen_should_have_the_documented_types_unchecked() {
    // Act
    let listed = ExceptionChoices::default().listed(RUNTIME_GROUP);

    // Assert
    let names: Vec<&str> = listed.types.iter().map(|listed_type| listed_type.name.as_str()).collect();
    assert_eq!(names.len(), RUNTIME_GROUP.types.len(), "every type of the list is the name of a type");
    assert!(names.contains(&"System.FormatException") && names.contains(&"System.Exception"), "{names:?}");
    assert!(names.is_sorted_by_key(|shown| shown.to_lowercase()), "{names:?}");
    assert!(listed.types.iter().all(|listed_type| listed_type.flags == ExceptionFlags::default() && !listed_type.is_added));
    assert_eq!(listed.others, ExceptionFlags::default());
}

/// The types of the list are in the order in which they are looked up, each once, and none is of a vendor's user interface framework (DEBUGRUN-064).
#[test]
fn runtime_group_should_be_in_the_order_of_its_look_up_and_of_no_vendor() {
    // Act
    let types = RUNTIME_GROUP.types;

    // Assert
    assert!(types.is_sorted_by(|one, other| one < other), "{types:?}");
    assert!(types.iter().all(|listed| listed.starts_with("System.") && !listed.starts_with("System.Windows.")), "{types:?}");
}

/// Covers DEBUGRUN-066: an added type stands in its alphabetical place and is checked; a name that is in the list already is only checked.
#[test]
fn add_when_the_type_is_new_or_listed_should_check_it_once() {
    // Arrange
    let mut choices = ExceptionChoices::default();
    let count = choices.listed(RUNTIME_GROUP).types.len();

    // Act
    let added = [choices.add(RUNTIME_GROUP, name("Shop.App.CartException")), choices.add(RUNTIME_GROUP, name("System.FormatException"))];
    let again = choices.add(RUNTIME_GROUP, name("Shop.App.CartException"));

    // Assert
    assert_eq!((added, again), ([Ok(()), Ok(())], Ok(())));
    let listed = choices.listed(RUNTIME_GROUP);
    assert_eq!(listed.types.len(), count + 1);
    assert!(listed.types.is_sorted_by_key(|listed_type| listed_type.name.as_str().to_lowercase()));
    let checked: Vec<(&str, bool)> =
        listed.types.iter().filter(|listed_type| listed_type.flags.breaks).map(|listed_type| (listed_type.name.as_str(), listed_type.is_added)).collect();
    assert_eq!(checked, [("Shop.App.CartException", true), ("System.FormatException", false)]);
}

/// Covers DEBUGRUN-066: a deleted type counts as not in the list, and comes back, checked, when it is added again.
#[test]
fn delete_when_a_type_is_listed_should_take_it_and_its_choices_out() {
    // Arrange
    let mut choices = ExceptionChoices::default();
    choices.add(RUNTIME_GROUP, name("Shop.App.CartException")).expect("there is room");
    choices.choose(&runtime_type("System.FormatException"), ExceptionChoice::Continue, true);

    // Act
    choices.delete(RUNTIME_GROUP, name("Shop.App.CartException"));
    choices.delete(RUNTIME_GROUP, name("System.FormatException"));
    let when_deleted = choices.listed(RUNTIME_GROUP);
    let file = kept(&choices);
    choices.add(RUNTIME_GROUP, name("System.FormatException")).expect("there is room");
    let when_added_again = choices.listed(RUNTIME_GROUP).flags_of(&runtime_type("System.FormatException"));

    // Assert
    assert_eq!(["Shop.App.CartException", "System.FormatException"].map(|deleted| when_deleted.flags_of(&runtime_type(deleted))), [None, None]);
    assert_eq!(file, json!({ "dotnet": { "deleted": ["System.FormatException"] } }), "DEBUGRUN-068");
    assert_eq!(when_added_again, Some(ExceptionFlags { breaks: true, continues: false }));
}

/// Covers DEBUGRUN-066: more types than there is room for are refused, but a type of the documentation can still come back.
#[test]
fn add_when_there_are_too_many_should_refuse_only_new_ones() {
    // Arrange
    let mut choices = ExceptionChoices::default();
    let added = (0..MAXIMUM_ADDED_TYPES).flat_map(|index| choices.add(RUNTIME_GROUP, name(&format!("Shop.App.E{index}")))).count();

    // Act
    let [one_more, listed_already, documented] =
        ["Shop.App.OneMore", "Shop.App.E0", "System.FormatException"].map(|text| choices.add(RUNTIME_GROUP, name(text)));

    // Assert
    assert_eq!(added, MAXIMUM_ADDED_TYPES);
    assert!(one_more.is_err_and(|reason| reason.contains("1000")));
    assert_eq!((listed_already, documented), (Ok(()), Ok(())));
}

/// Covers DEBUGRUN-065 and DEBUGRUN-068: a group turns all its types and the others on or off, and nothing is kept of a group that is as at first.
#[test]
fn choose_when_given_a_group_should_change_all_of_it() {
    for choice in [ExceptionChoice::Break, ExceptionChoice::Continue] {
        // Arrange
        let mut choices = ExceptionChoices::default();
        choices.choose(&runtime_type("System.FormatException"), choice, true);

        // Act
        choices.choose(&ExceptionTarget::Group(RUNTIME_GROUP), choice, true);
        let when_on = choices.listed(RUNTIME_GROUP);
        choices.choose(&ExceptionTarget::Group(RUNTIME_GROUP), choice, false);

        // Assert
        let expected = ExceptionFlags { breaks: choice == ExceptionChoice::Break, continues: choice == ExceptionChoice::Continue };
        assert_eq!(when_on.others, expected);
        assert!(when_on.types.iter().all(|listed_type| listed_type.flags == expected), "{choice:?}");
        assert_eq!(kept(&choices), json!({}), "{choice:?}");
    }
}

/// Covers DEBUGRUN-065: the row of the types that are not in the list is chosen by itself.
#[test]
fn choose_when_given_the_others_should_leave_the_list_alone() {
    // Arrange
    let mut choices = ExceptionChoices::default();

    // Act
    choices.choose(&ExceptionTarget::Others(RUNTIME_GROUP), ExceptionChoice::Break, true);

    // Assert
    let listed = choices.listed(RUNTIME_GROUP);
    assert_eq!(kept(&choices), json!({ "dotnet": { "breaksAtOthers": true } }));
    assert!(listed.others.breaks && listed.types.iter().all(|listed_type| !listed_type.flags.breaks));
    let ExceptionSelection::AllBut(names) = listed.breaks().thrown else { panic!("every other type is meant: {:?}", listed.breaks()) };
    assert_eq!(names.len(), RUNTIME_GROUP.types.len());
}

/// Covers DEBUGRUN-068: a settings file with nonsense does no harm: a group that is not known and a type that is not in the list count for nothing, and what
/// is no name is left out, while the others stay.
#[test]
fn listed_when_the_settings_file_has_nonsense_should_ignore_it() {
    // Arrange
    let file = json!({
        "another": { "breaksAtOthers": true },
        "dotnet": { "added": ["System.Exception", "Shop.App.CartException"], "breaking": ["Shop.App.Unknown", "System.Exception"], "future": 1 },
    });
    let choices: ExceptionChoices = serde_json::from_value(file).expect("it can be read");

    // Act
    let listed = choices.listed(RUNTIME_GROUP);
    let broken = json!({ "dotnet": { "breaking": ["System.Exception System.IO.IOException", 7, "System.FormatException"] } });
    let repaired: ExceptionChoices = serde_json::from_value(broken).expect("it can be read");

    // Assert
    assert_eq!(listed.types.len(), RUNTIME_GROUP.types.len() + 1, "no type is there twice");
    assert_eq!(listed.breaks().thrown, ExceptionSelection::Only(vec!["System.Exception".to_owned()]));
    assert_eq!(repaired.listed(RUNTIME_GROUP).breaks().thrown, ExceptionSelection::Only(vec!["System.FormatException".to_owned()]));
}

proptest! {
    /// Whatever the user does, the settings file brings the same back (DEBUGRUN-068).
    #[test]
    fn exception_choices_when_written_and_read_should_stay_the_same(steps in any_list((0..4_u8, 0..6_usize, any::<bool>()), 0..20)) {
        let names = ["Shop.App.A", "Shop.App.B", "System.Exception", "System.FormatException", "System.IO.IOException", "Shop.App.Wrapped`1"];
        let mut choices = ExceptionChoices::default();
        for (action, index, is_on) in steps {
            let Some(chosen) = names.get(index).copied() else { continue };
            match action {
                0 => choices.add(RUNTIME_GROUP, name(chosen)).expect("there is room"),
                1 => choices.delete(RUNTIME_GROUP, name(chosen)),
                2 => choices.choose(&runtime_type(chosen), ExceptionChoice::Break, is_on),
                _ => choices.choose(&runtime_type(chosen), ExceptionChoice::Continue, is_on),
            }
        }
        let read: ExceptionChoices = serde_json::from_value(kept(&choices)).expect("what was written can be read");
        assert_eq!(read, choices);
    }
}
