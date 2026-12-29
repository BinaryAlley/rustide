//! Hostile-input tests for the names and values with which an agent renames a type and its file (specs/editor/rename.md: RENAME-023, RENAME-035 and RENAME-037;
//! FILEOP-075 in specs/solution-explorer/file-operations.md).

use std::fs;

use serde_json::json;

use crate::{
    mcp_shell::text,
    quick_action_shell::{CART, has_failed_with_a_reason},
    rename_file_shell::{BOTH, CART_NAME, HAMPER_NAME, RenamesTypeFiles as _, SET_OPTIONS, named},
    rename_shell::{RenameBox as _, Renames as _, start_renaming},
};

/// Names that a class may have and that Windows reserves for devices, so that no file may have them.
const DEVICES: [&str; 7] = ["Con", "con", "PRN", "aux", "Nul", "COM1", "Lpt9"];

/// Has the agent rename the class to `name`, which no file may have. The class alone is renamed, which needs no permission, and `renameFile` `true` fails with
/// the reason and changes nothing.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn rename_to_a_name_for_no_file(name: &str) {
    let (shell, asking) = (start_renaming(&[]).expect("the app starts"), start_renaming(&BOTH).expect("the app starts"));
    let before = asking.untouched();

    let ending = shell.rename_type_in(true, &shell.cart(), name, &[], &[]);
    let ending_of_asking = asking.rename_type_in(true, &asking.cart(), name, &[("renameFile", "true")], &[]);

    let now = shell.now();
    assert_eq!(now.document(CART_NAME), Some((CART.replace("Cart", name).as_str(), true)), "{name}: {ending}");
    assert_eq!(named(&now, CART_NAME), Some(CART), "{name}: {ending}");
    assert!(has_failed_with_a_reason(&ending_of_asking), "{name}: {ending_of_asking}");
    assert_eq!(asking.untouched(), before, "{name}: {ending_of_asking}");
}

/// Covers RENAME-037 and FILEOP-075: a name that Windows reserves for devices renames the class alone. This test fails on purpose until that is repaired: the
/// whole rename is refused, because the path of the device counts as one that the agent may not use.
#[test]
fn rename_file_when_the_name_is_that_of_a_device_should_leave_the_file_alone_or_fail() {
    for name in DEVICES {
        rename_to_a_name_for_no_file(name);
    }
}

/// Covers RENAME-037 and FILEOP-075: a name that is too long for a file with its extension renames the class alone. This test fails on purpose until that is
/// repaired: the whole rename is refused, because a path that the disk cannot have counts as one that the agent may not use.
#[test]
fn rename_file_when_the_name_is_too_long_for_a_file_should_leave_the_file_alone_or_fail() {
    for length in [253, 512] {
        rename_to_a_name_for_no_file(&"a".repeat(length));
    }
}

/// Covers RENAME-037: in the box, a name that no file may have switches the check box off and disables it, for a person and for the agent, whose Enter then
/// needs no permission. This test fails on purpose until that is repaired: the agent reads null, and its Enter is refused, for the reason of the test above.
#[test]
fn rename_file_when_no_file_may_have_the_name_in_the_box_should_be_off_and_disabled() {
    for name in ["Con", "lpt1"] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        shell.open_type_box(true, &shell.cart(), name, &[]).expect("the box opens");

        // Act
        let boxes = [true, false].map(|is_by_the_agent| shell.file_box(is_by_the_agent));
        let switched_on = shell.ending(shell.run_for(true, SET_OPTIONS, &[("renameFile", "true")]).as_ref());
        let ending = shell.enter(true);

        // Assert
        for file_box in &boxes {
            assert_eq!((file_box.get("isOn"), file_box.get("isEnabled")), (Some(&json!(false)), Some(&json!(false))), "{name}: {boxes:?}");
        }
        assert!(has_failed_with_a_reason(&switched_on), "{name}: {switched_on}");
        assert_eq!(shell.now().document(CART_NAME), Some((CART.replace("Cart", name).as_str(), true)), "{name}: {ending}");
    }
}

/// Covers RENAME-035 and RENAME-037: what is surely no name, such as one that ends with a dot, leads to another folder or names a stream of the file, is
/// refused at once with every permission. No file is made or renamed anywhere.
#[test]
fn rename_file_when_the_text_is_no_name_should_change_nothing() {
    let names = [
        "Hamper.",
        "Hamper...",
        ".",
        "..",
        "..\\Hamper",
        "../Hamper",
        "Sub/Hamper",
        "C:\\Hamper",
        "\\\\?\\Hamper",
        "Hamper:stream",
        "Hamper::$DATA",
        "Ham per",
        "Hamper\0",
        "Ham\nper",
        "Ham\"per",
        "Ham*per",
        "Ham|per",
        "Hamper.cs",
        "",
        "@",
        "@@Hamper",
    ];
    let shell = start_renaming(&BOTH).expect("the app starts");
    let before = shell.untouched();
    for name in names.into_iter().map(str::to_owned).chain([513, 100_000].map(|length| "a".repeat(length))) {
        // Act
        let ending = shell.rename_type_in(true, &shell.cart(), &name, &[("renameFile", "true")], &[]);

        // Assert
        let case: String = name.chars().take(20).collect();
        assert!(has_failed_with_a_reason(&ending), "{case:?}: {ending}");
        assert_eq!(shell.untouched(), before, "{case:?}: {ending}");
    }
    assert_eq!(shell.service.rename_calls().len(), 0, "the language service is not asked");
}

/// Covers RENAME-037 and FILEOP-075: a name with characters that turn the direction of the text, or with letters outside the first plane, renames the class and
/// the file to just that name in the same folder, or changes nothing.
#[test]
fn rename_file_when_the_name_has_unusual_characters_should_rename_all_or_nothing() {
    for name in ["Ham\u{202E}sc", "\u{2066}Hamper\u{2069}", "Ham\u{200F}per", "Hamper\u{200B}", "H\u{e4}mper", "Ha\u{308}mper", "Ham\u{2F81A}per"] {
        // Arrange
        let shell = start_renaming(&BOTH).expect("the app starts");
        let before = shell.untouched();

        // Act
        let ending = shell.rename_type_in(true, &shell.cart(), name, &[("renameFile", "true")], &[shell.shelf_change()]);

        // Assert
        let (now, file) = (shell.now(), format!("{name}.cs"));
        let class = CART.replace("Cart", name);
        let is_renamed = now.document(&file) == Some((class.as_str(), true)) && named(&now, &file) == Some(CART) && named(&now, CART_NAME).is_none();
        if is_renamed {
            assert_eq!(now.on_disk.len(), before.0.on_disk.len(), "{name:?}: {ending}");
        } else {
            assert!(has_failed_with_a_reason(&ending), "{name:?}: {ending}");
            assert_eq!(shell.untouched(), before, "{name:?}: {ending}");
        }
    }
}

/// Covers RENAME-037 and AGENTS.md rule 30: a value of `renameFile` that is neither `true` nor `false` is refused by both commands, before anything is asked or
/// changed, and is not taken for one of the two.
#[test]
fn rename_file_when_the_value_is_neither_true_nor_false_should_be_refused() {
    // Arrange
    let long = "true".repeat(10_000);
    let (shell, with_a_box) = (start_renaming(&BOTH).expect("the app starts"), start_renaming(&BOTH).expect("the app starts"));
    with_a_box.open_type_box(true, &with_a_box.cart(), "Hamper", &[]).expect("the box opens");
    let (before, file_box) = (shell.untouched(), with_a_box.file_box(false));
    for value in ["", " ", "True", "TRUE", "FALSE", "1", "0", "yes", "no", "on", "null", " true", "false ", "true\0", "\"true\"", "tr\u{202E}ue", &long] {
        // Act
        let ending = shell.rename_cart(true, &[("renameFile", value)], &[]);
        let ending_in_the_box = with_a_box.ending(with_a_box.run_for(true, SET_OPTIONS, &[("renameFile", value)]).as_ref());

        // Assert
        let case: String = value.chars().take(20).collect();
        assert!(has_failed_with_a_reason(&ending) && has_failed_with_a_reason(&ending_in_the_box), "{case:?}: {ending}, {ending_in_the_box}");
        assert_eq!((&shell.untouched(), shell.service.rename_places_calls().len()), (&before, 0), "{case:?}: {ending}");
        assert_eq!(with_a_box.file_box(false), file_box, "{case:?}: {ending_in_the_box}");
    }
}

/// Covers RENAME-037: a file of the new name in the agent's folder is told to it. `renameFile` `true` fails and names the file, in both ways to rename, and
/// without the argument the class alone is renamed. The other file keeps its text.
#[test]
fn rename_file_when_the_name_is_taken_in_the_folder_of_the_agent_should_say_so() {
    for is_a_folder in [false, true] {
        // Arrange
        let shell = start_renaming(&BOTH).expect("the app starts");
        let taken = shell.solution_folder().join(HAMPER_NAME);
        let made = if is_a_folder { fs::create_dir_all(&taken) } else { fs::write(&taken, "class Other { }\n") };
        made.expect("the name can be taken");
        if is_a_folder {
            // A folder of this name cannot be listed as a code file.
            let ending = shell.rename_type_in(true, &shell.cart(), "Hamper", &[("renameFile", "true")], &[]);
            assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").contains(HAMPER_NAME), "{ending}");
            assert!(taken.is_dir() && shell.cart().is_file());
            continue;
        }
        let before = shell.untouched();

        // Act
        let ending = shell.rename_cart(true, &[("renameFile", "true")], &[]);
        let after = shell.untouched();
        let ending_without = shell.rename_cart(true, &[], &[]);

        // Assert
        assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").contains(HAMPER_NAME), "{ending}");
        assert_eq!(after, before, "{ending}");
        assert_eq!((shell.is_renamed().0, named(&shell.now(), HAMPER_NAME)), (true, Some("class Other { }\n")), "{ending_without}");
        assert_eq!(named(&shell.now(), CART_NAME), Some(CART), "{ending_without}");
    }
}
