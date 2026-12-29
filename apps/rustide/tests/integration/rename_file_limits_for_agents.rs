//! Hostile-input tests for what an agent needs to rename a file together with its type (specs/editor/rename.md: RENAME-008, RENAME-021, RENAME-034, RENAME-036
//! and RENAME-037; FILEOP-076 in specs/solution-explorer/file-operations.md).

use serde_json::json;

use crate::{
    mcp_shell::{PERMISSIONS, text},
    quick_action_shell::{CART, has_failed_with_a_reason},
    rename_file_shell::{BOTH, CART_NAME, HAMPER_NAME, RenamesTypeFiles as _, SET_OPTIONS, named},
    rename_shell::{CANCEL, CLOSED_FILES, MOVE_FILES, RenameBox as _, Renames as _, class_of, start_renaming},
};

/// Returns whether `message` says that `renameFile` `false` leaves the file alone.
fn tells_the_way_out(message: &str) -> bool {
    message.contains("renameFile") && message.contains("false")
}

/// Has the agent rename the class of `Cart.cs` with `argument` for its file, alone and with a closed file, with each set of permissions. It is refused as a
/// whole for want of each permission that it needs, and goes through with those.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn rename_with(argument: Option<&str>) {
    let all_others: Vec<&str> = PERMISSIONS.iter().map(|permission| permission.name).filter(|name| !BOTH.contains(name)).collect();
    let more: Vec<(&str, &str)> = argument.map(|value| ("renameFile", value)).into_iter().collect();
    let moves_the_file = argument != Some("false");
    for permissions in [&all_others[..], &[CLOSED_FILES], &[MOVE_FILES], &BOTH] {
        for has_shelf in [false, true] {
            let shell = start_renaming(permissions).expect("the app starts");
            let others = if has_shelf { vec![shell.shelf_change()] } else { Vec::new() };
            let before = shell.untouched();

            let ending = shell.rename_cart(true, &more, &others);

            let case = format!("{argument:?}, {permissions:?}, with a closed file: {has_shelf}: {ending}");
            let needed = [(CLOSED_FILES, has_shelf), (MOVE_FILES, moves_the_file)];
            let missing: Vec<&str> = needed.into_iter().filter(|(name, is_needed)| *is_needed && !permissions.contains(name)).map(|(name, _)| name).collect();
            if missing.is_empty() {
                let is_done = if moves_the_file {
                    shell.is_all_renamed(has_shelf)
                } else {
                    let now = shell.now();
                    shell.is_renamed() == (true, has_shelf) && named(&now, HAMPER_NAME).is_none() && named(&now, CART_NAME) == Some(CART)
                };
                assert!(is_done, "{case}, {:?}", shell.now());
            } else {
                let message = text(&ending, "message");
                assert!(has_failed_with_a_reason(&ending), "{case}");
                let named: Vec<&str> = BOTH.into_iter().filter(|name| message.contains(name)).collect();
                assert!(!named.is_empty() && named.iter().all(|name| missing.contains(name)), "it names what is missing: {case}");
                assert_eq!(tells_the_way_out(message), named.contains(&MOVE_FILES), "{case}");
                assert_eq!(shell.untouched(), before, "{case}");
            }
        }
    }
}

/// Covers MCPOPTIONS-043, "With two missing, it names both", RENAME-034 and RENAME-037: without both permissions the refusal names both, and how to leave the
/// file alone. This test fails on purpose until that is repaired: the refusal names Change Closed Files only.
#[test]
fn rename_file_when_both_permissions_are_missing_should_name_both() {
    // Arrange
    let shell = start_renaming(&[]).expect("the app starts");

    // Act
    let ending = shell.rename_cart(true, &[], &[shell.shelf_change()]);

    // Assert
    let message = text(&ending, "message");
    assert!(BOTH.iter().all(|name| message.contains(name)) && tells_the_way_out(message), "{ending}");
}

/// Covers RENAME-034 and RENAME-037: without `renameFile` the file goes along, which needs Rename and Move Files.
#[test]
fn rename_file_when_the_argument_is_left_out_should_need_the_permission() {
    rename_with(None);
}

/// Covers RENAME-034 and RENAME-037: `renameFile` `true` needs Rename and Move Files.
#[test]
fn rename_file_when_it_is_asked_for_should_need_the_permission() {
    rename_with(Some("true"));
}

/// Covers RENAME-037: `renameFile` `false` leaves the file's name alone and does not need Rename and Move Files.
#[test]
fn rename_file_when_it_is_declined_should_leave_the_file_alone_and_need_no_permission_for_it() {
    rename_with(Some("false"));
}

/// Covers RENAME-034 and RENAME-037: Enter of the agent, in its own box and in that of a person, needs the permission as long as the box for the file is on.
/// The box stays after a refusal, and once the agent has switched the file off, the same Enter goes through without any permission.
#[test]
fn rename_file_when_enter_is_pressed_in_the_box_should_need_the_permission_while_it_is_on() {
    for is_opened_by_the_agent in [true, false] {
        for permissions in [&[][..], &[CLOSED_FILES], &[MOVE_FILES]] {
            // Arrange
            let shell = start_renaming(permissions).expect("the app starts");
            shell.open_type_box(is_opened_by_the_agent, &shell.cart(), "Hamper", &[]).expect("the box opens");
            let (before, file_box) = (shell.untouched(), shell.file_box(false));

            // Act
            let ending = shell.enter(true);

            // Assert
            let case = format!("opened by the agent: {is_opened_by_the_agent}, {permissions:?}: {ending}");
            assert_eq!((file_box.get("isOn"), file_box.get("isEnabled")), (Some(&json!(true)), Some(&json!(true))), "{case}");
            if permissions.contains(&MOVE_FILES) {
                assert!(shell.is_all_renamed(false), "{case}, {:?}", shell.now());
                continue;
            }
            let message = text(&ending, "message");
            assert!(has_failed_with_a_reason(&ending) && message.contains(MOVE_FILES) && tells_the_way_out(message), "{case}");
            assert_eq!(shell.untouched(), before, "{case}");
            shell.find_type_in(&shell.cart(), &[]);
            shell.answer_type_only(&shell.cart(), "Hamper", &[]);
            shell.shell.settle();
            let declined = shell.ending(shell.run_for(true, SET_OPTIONS, &[("renameFile", "false")]).as_ref());
            let ending_without = shell.enter(true);
            assert_eq!(shell.is_renamed(), (true, false), "{case}, {declined}, {ending_without}");
            assert_eq!(named(&shell.now(), CART_NAME), Some(CART), "{case}, {declined}, {ending_without}");
        }
    }
}

/// Covers RENAME-008, RENAME-036 and RENAME-037: what an agent chooses for the file counts for that rename alone. The next box of a person has it on again.
#[test]
fn rename_file_when_an_agent_switched_it_off_should_be_on_in_the_next_box() {
    // Arrange
    let shell = start_renaming(&[]).expect("the app starts");
    shell.open_type_box(true, &shell.cart(), "Hamper", &[]).expect("the box opens");
    let declined = shell.ending(shell.run_for(true, SET_OPTIONS, &[("renameFile", "false")]).as_ref());
    let off = shell.file_box(false);
    shell.run_for(true, CANCEL, &[]);

    // Act
    shell.open_type_box(false, &shell.cart(), "Hamper", &[]).expect("the box opens");

    // Assert
    assert_eq!(off.get("isOn"), Some(&json!(false)), "{declined}");
    assert_eq!(shell.file_box(false).get("isOn"), Some(&json!(true)));
}

/// Covers RENAME-037 and FILEOP-076: a new name that differs in the letter case only is no name that is taken. Such a rename of the file needs the permission
/// too.
#[test]
fn rename_file_when_only_the_letter_case_changes_should_need_the_permission() {
    for permissions in [&[CLOSED_FILES][..], &[MOVE_FILES]] {
        // Arrange
        let shell = start_renaming(permissions).expect("the app starts");
        let before = shell.untouched();

        // Act
        let ending = shell.rename_type_in(true, &shell.cart(), "cart", &[("renameFile", "true")], &[]);

        // Assert
        if permissions.contains(&MOVE_FILES) {
            let now = shell.now();
            assert_eq!((named(&now, "cart.cs"), named(&now, CART_NAME)), (Some(CART), None), "{ending}");
            assert_eq!(now.document("cart.cs"), Some((CART.replace(&class_of(&shell.cart()), "cart").as_str(), true)), "{ending}");
        } else {
            assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").contains(MOVE_FILES), "{ending}");
            assert_eq!(shell.untouched(), before, "{ending}");
        }
    }
}
