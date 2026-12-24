use super::*;
use crate::exception_group::RUNTIME_GROUP;

/// Returns the runtime's group with the types A to C, which have `flags` one after the other, and with `others` for those that are not in the list.
fn listed(others: ExceptionFlags, flags: [ExceptionFlags; 3]) -> ListedGroup {
    let names = ["Shop.App.A", "Shop.App.B", "Shop.App.C"].map(|name| TypeName::parse(name).expect("it is a name"));
    let types = names.into_iter().zip(flags).map(|(name, flags)| ListedType { name, flags, is_added: true }).collect();
    ListedGroup { group: RUNTIME_GROUP, others, types }
}

/// Returns the flags of a type at which the program `breaks` and does not continue.
const fn breaking(breaks: bool) -> ExceptionFlags {
    ExceptionFlags { breaks, continues: false }
}

/// Covers DEBUGRUN-065: the debugger is told exactly the checked types, or all but the unchecked ones when the types that are not in the list are checked.
#[test]
fn breaks_when_types_are_checked_should_name_as_few_as_say_it() {
    let names = |all: &[&str]| all.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    let cases = [
        (false, [false, false, false], ExceptionSelection::None),
        (false, [true, false, true], ExceptionSelection::Only(names(&["Shop.App.A", "Shop.App.C"]))),
        (true, [true, false, true], ExceptionSelection::AllBut(names(&["Shop.App.B"]))),
        (true, [true, true, true], ExceptionSelection::All),
    ];
    for (others, checked, expected) in cases {
        // Act
        let breaks = listed(breaking(others), checked.map(breaking)).breaks();

        // Assert
        assert_eq!(breaks, ExceptionBreaks { thrown: expected, unhandled_by_user: ExceptionSelection::All }, "{others} {checked:?}");
    }
}

/// Covers DEBUGRUN-067: the program pauses at every type that only other code handles but at those at which it is to go on.
#[test]
fn breaks_when_the_program_continues_at_types_should_leave_them_out() {
    let continuing = |continues: bool| ExceptionFlags { breaks: false, continues };
    let cases = [
        (false, [false, true, false], ExceptionSelection::AllBut(vec!["Shop.App.B".to_owned()])),
        (true, [true, false, true], ExceptionSelection::Only(vec!["Shop.App.B".to_owned()])),
        (true, [true, true, true], ExceptionSelection::None),
    ];
    for (others, types, expected) in cases {
        // Act
        let breaks = listed(continuing(others), types.map(continuing)).breaks();

        // Assert
        assert_eq!(breaks, ExceptionBreaks { thrown: ExceptionSelection::None, unhandled_by_user: expected }, "{others} {types:?}");
    }
}

/// Covers DEBUGRUN-065: the box of the group counts the types that are not in the list as one more.
#[test]
fn state_of_when_some_or_all_are_checked_should_count_the_others_too() {
    let cases = [
        (false, [false; 3], CheckState::Unchecked),
        (true, [false; 3], CheckState::Mixed),
        (false, [true; 3], CheckState::Mixed),
        (true, [true; 3], CheckState::Checked),
    ];
    for (others, checked, expected) in cases {
        // Arrange
        let group = listed(breaking(others), checked.map(breaking));

        // Act
        let state = group.state_of(|flags| flags.breaks);

        // Assert
        assert_eq!(state, expected, "{others} {checked:?}");
        let of_the_group = group.flags_of(&ExceptionTarget::Group(RUNTIME_GROUP)).map(|flags| flags.breaks);
        assert_eq!(of_the_group, Some(expected == CheckState::Checked), "a group is on when all of it is");
    }
}
