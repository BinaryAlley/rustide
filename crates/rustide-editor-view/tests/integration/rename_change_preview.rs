//! Tests of the preview of a rename: the dialog Preview Changes with check boxes (specs/editor/rename.md, RENAME-020 and RENAME-038).

use std::{fs, path::Path};

use gpui::VisualTestContext;
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_language::{RenameConflict, RenameTypeFile, Utf16Place};
use rustide_user_interface::{CHANGE_CLOSED_FILES, CommandDispatcher, StateRegistry, fixtures::switch_agent_permissions_on};
use serde_json::{Value, json};

use crate::{
    previewed_changes::{click, window_beside},
    quick_action_menu::status_bar,
    rename::{CART, SHELF},
    rename_box::RenameShell,
    rename_box_for_agents::opened_by_agent,
    rename_for_agents::{AGENT, end_of, let_agent_in},
};

/// The command behind Shift+Enter.
const PREVIEW: &str = "edit.preview-rename";

/// The command that ticks a row.
const TICK: &str = "edit.tick-previewed-change";

/// The command behind Apply.
const APPLY: &str = "edit.apply-previewed-changes";

/// What is said when no row is ticked.
const NOTHING_TICKED: &str = "Nothing is ticked, so nothing would change.";

/// What is said when the open rename is another one than the dialog shows.
const ANOTHER_RENAME: &str = "Nothing was renamed: the preview was for a rename that is not open like this any more.";

impl RenameShell {
    /// Opens the box, types `Hamper`, lets the language answer with `conflicts`, and presses Shift+Enter. Returns the window of the dialog too.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be opened, or that no dialog is there.
    fn with_preview(conflicts: Vec<RenameConflict>) -> Result<(Self, VisualTestContext), String> {
        let mut shell = Self::with_open_box()?;
        shell.type_text("Hamper");
        shell.rest();
        shell.answer(0, "Hamper", conflicts);
        shell.press("shift-enter");
        let dialog = shell.dialog().ok_or("the dialog has no window")?;
        Ok((shell, dialog))
    }

    /// Returns the window of the dialog, if it is open.
    fn dialog(&mut self) -> Option<VisualTestContext> {
        window_beside(&mut self.window, &self.renaming.fixture.context)
    }

    /// Returns the dialog as `origin` reads it.
    fn preview_for(&self, origin: CommandOrigin) -> Value {
        let read = |app: &mut gpui::App| StateRegistry::read(app, "editor.previewed-changes");
        self.renaming.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, read)).unwrap_or_default()
    }

    /// Returns `isTicked` of each row.
    fn ticks(&self) -> Vec<Option<bool>> {
        let rows = self.preview_for(CommandOrigin::User).get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.iter().map(|row| row.get("isTicked").and_then(Value::as_bool)).collect()
    }

    /// Returns the text of the open file and that of the closed one.
    fn texts(&self) -> (String, String) {
        (self.renaming.cart_document().unwrap_or_default().0, fs::read_to_string(&self.renaming.shelf).unwrap_or_default())
    }
}

/// Presses `keys` in `dialog`.
fn press(shell: &mut RenameShell, dialog: &mut VisualTestContext, keys: &str) {
    dialog.simulate_keystrokes(keys);
    dialog.run_until_parked();
    shell.draw();
}

/// Covers RENAME-020 and RENAME-038: Shift+Enter opens the dialog with a row for each file and each changed line, all ticked, and changes nothing.
#[test]
fn preview_when_shift_enter_is_pressed_should_show_every_changed_line_ticked() {
    // Act
    let (mut shell, mut dialog) = RenameShell::with_preview(Vec::new()).expect("the dialog opens");

    // Assert
    let path = |path: &Path| path.to_string_lossy().into_owned();
    let (cart, closed_file) = (path(&shell.renaming.cart), path(&shell.renaming.shelf));
    let rows = json!([
        { "row": 0, "depth": 0, "kind": "changes", "text": "Cart", "isFolded": false, "isTicked": true },
        { "row": 1, "depth": 1, "kind": "file", "text": "Cart.cs", "path": cart, "isFolded": false, "isTicked": true },
        { "row": 2, "depth": 2, "kind": "place", "text": "class Hamper", "firstLine": 1, "lastLine": 1, "isTicked": true },
        { "row": 3, "depth": 2, "kind": "place", "text": "Hamper other;", "firstLine": 3, "lastLine": 3, "isTicked": true },
        { "row": 4, "depth": 1, "kind": "file", "text": "Shelf.cs", "path": closed_file, "isFolded": false, "isTicked": true },
        { "row": 5, "depth": 2, "kind": "place", "text": "class Shelf { Hamper cart; }", "firstLine": 1, "lastLine": 1, "isTicked": true },
    ]);
    let state = shell.preview_for(CommandOrigin::User);
    let field = |name: &str| state.get(name).cloned().unwrap_or_else(|| json!("missing"));
    assert_eq!(field("rows"), rows);
    assert_eq!([field("title"), field("heading"), field("warning")], [json!("Preview Changes - Rename"), json!("Rename 'Cart' to 'Hamper':"), Value::Null]);
    assert_eq!(state.pointer("/code/text"), Some(&json!(CART.replace("Cart", "Hamper"))));
    assert!(dialog.debug_bounds("previewed-changes-row-5-tick-check").is_some(), "the box is drawn");
    assert!(shell.renaming.is_untouched());
    assert_eq!(shell.state().get("newName"), Some(&json!("Hamper")), "the box stays open");
}

/// The keys that are pressed, the check boxes that are clicked, and whether each row is ticked then.
type TickCase = (&'static str, &'static [&'static str], Vec<Option<bool>>);

/// Covers RENAME-020 and RENAME-038: Space ticks the selected row and a click the box under it, a row above shows that only some are ticked, and a click there
/// ticks all.
#[test]
fn tick_when_a_row_is_ticked_should_follow_above_and_below_it() {
    let all = |is_ticked: bool| vec![Some(is_ticked); 6];
    let without_first_line = vec![None, None, Some(false), Some(true), Some(true), Some(true)];
    let without_cart = vec![None, Some(false), Some(false), Some(false), Some(true), Some(true)];
    let cases: [TickCase; 6] = [
        ("space", &[], all(false)),
        ("space space", &[], all(true)),
        ("down space", &[], without_cart),
        ("", &["previewed-changes-row-2-tick"], without_first_line),
        ("", &["previewed-changes-row-2-tick", "previewed-changes-row-1-tick"], all(true)),
        ("down down space", &["previewed-changes-row-0-tick"], all(true)),
    ];
    for (keys, clicked, expected) in cases {
        // Arrange
        let (mut shell, mut dialog) = RenameShell::with_preview(Vec::new()).expect("the dialog opens");

        // Act
        if !keys.is_empty() {
            press(&mut shell, &mut dialog, keys);
        }
        for selector in clicked {
            click(&mut dialog, selector);
            shell.draw();
        }

        // Assert
        assert_eq!(shell.ticks(), expected, "{keys} {clicked:?}");
        assert!(shell.renaming.is_untouched());
    }
}

/// Covers RENAME-020, RENAME-022 and RENAME-038: Apply renames only what is ticked and closes the dialog and the box, and one Undo takes back just that.
#[test]
fn apply_when_only_some_is_ticked_should_rename_that_as_one_step() {
    let (cart, closed_file) = (CART.replace("Cart", "Hamper"), SHELF.replace("Cart", "Hamper"));
    let cases = [
        ("no row", None, (cart.clone(), closed_file.clone())),
        ("the first line", Some("2"), (CART.replace("    Cart", "    Hamper"), closed_file.clone())),
        ("the second line", Some("3"), (CART.replacen("Cart", "Hamper", 1), closed_file.clone())),
        ("the open file", Some("1"), (CART.to_owned(), closed_file)),
        ("the closed file", Some("4"), (cart, SHELF.to_owned())),
    ];
    for (what, unticked, expected) in cases {
        // Arrange
        let (mut shell, mut dialog) = RenameShell::with_preview(Vec::new()).expect("the dialog opens");
        if let Some(row) = unticked {
            shell.run_for(CommandOrigin::User, TICK, &[("row", row), ("ticked", "false")]);
        }

        // Act
        click(&mut dialog, "dialog-button-Apply");
        shell.draw();

        // Assert
        assert_eq!(shell.texts(), expected, "without {what}: {}", status_bar(&shell.renaming.fixture));
        assert_eq!((shell.preview_for(CommandOrigin::User), shell.state()), (Value::Null, Value::Null), "without {what}");
        // A rename in the open file only is an ordinary step (RENAME-022).
        let undo = if what == "the closed file" { "edit.undo" } else { "edit.undo-last-global-action" };
        shell.run_for(CommandOrigin::User, undo, &[]);
        assert_eq!(shell.texts(), (CART.to_owned(), SHELF.to_owned()), "undone without {what}");
    }
}

/// Covers RENAME-038: with nothing ticked Apply changes nothing, says so and leaves the dialog open.
#[test]
fn apply_when_nothing_is_ticked_should_say_so() {
    // Arrange
    let (mut shell, mut dialog) = RenameShell::with_preview(Vec::new()).expect("the dialog opens");
    press(&mut shell, &mut dialog, "space");

    // Act
    click(&mut dialog, "dialog-button-Apply");
    shell.draw();

    // Assert
    assert_eq!(status_bar(&shell.renaming.fixture), NOTHING_TICKED);
    assert!(shell.renaming.is_untouched() && !shell.preview_for(CommandOrigin::User).is_null());
}

/// Covers RENAME-020 and RENAME-038: Esc and Cancel go back to the box, which has the typed name and the keyboard.
#[test]
fn cancel_when_the_dialog_is_open_should_go_back_to_the_box() {
    for by_click in [false, true] {
        // Arrange
        let (mut shell, mut dialog) = RenameShell::with_preview(Vec::new()).expect("the dialog opens");

        // Act
        if by_click {
            click(&mut dialog, "dialog-button-Cancel");
        } else {
            press(&mut shell, &mut dialog, "escape");
        }
        shell.window.update(|window, _| window.activate_window());
        shell.draw();
        let is_closed = shell.preview_for(CommandOrigin::User).is_null();
        shell.type_text("s");

        // Assert
        assert!(is_closed && shell.renaming.is_untouched(), "by click: {by_click}");
        assert_eq!(shell.state().get("newName"), Some(&json!("Hampers")), "by click: {by_click}");
    }
}

/// Covers RENAME-032 and RENAME-038: nothing old is written when a file or the open rename has changed since the dialog opened, and the reason is told.
#[test]
fn apply_when_something_has_changed_should_refuse_and_say_why() {
    type Act = fn(&mut RenameShell);
    let cases: [(&str, Act, &str, bool); 4] = [
        ("the closed file", |shell| drop(fs::write(&shell.renaming.shelf, "class Shelf { }\n")), "Shelf.cs", true),
        ("the open file", |shell| drop(shell.run_for(CommandOrigin::User, "editor.insert-text", &[("text", "x")])), ANOTHER_RENAME, false),
        ("the name", |shell| drop(shell.run_for(CommandOrigin::User, "edit.set-new-name", &[("name", "Crate")])), ANOTHER_RENAME, true),
        ("the box", |shell| drop(shell.run_for(CommandOrigin::User, "edit.cancel-rename", &[])), ANOTHER_RENAME, false),
    ];
    for (what, act, expected, is_box_open) in cases {
        // Arrange
        let (mut shell, _dialog) = RenameShell::with_preview(Vec::new()).expect("the dialog opens");
        act(&mut shell);
        let before = shell.texts();

        // Act
        shell.run_for(CommandOrigin::User, APPLY, &[]);

        // Assert
        let message = status_bar(&shell.renaming.fixture);
        assert!(message.contains(expected), "{what}: {message}");
        assert_eq!(shell.texts(), before, "{what}");
        assert!(shell.preview_for(CommandOrigin::User).is_null(), "{what}");
        assert_eq!(!shell.state().is_null(), is_box_open, "{what}");
    }
}

/// Covers RENAME-021 and RENAME-038: the row of the type's file has both names, and the file is renamed if at least one of its lines is ticked.
#[test]
fn apply_when_the_file_of_the_type_goes_along_should_rename_it_with_a_ticked_line() {
    for (unticked, is_renamed) in [("2", true), ("4", true), ("1", false)] {
        // Arrange
        let mut shell = RenameShell::with_type_file(Some(RenameTypeFile::Same)).expect("the file opens");
        shell.type_name("Hamper");
        shell.press("shift-enter");
        let state = shell.preview_for(CommandOrigin::User);
        shell.run_for(CommandOrigin::User, TICK, &[("row", unticked), ("ticked", "false")]);

        // Act
        shell.run_for(CommandOrigin::User, APPLY, &[]);

        // Assert
        let (old, new) = (shell.file("Cart.cs"), shell.file("Hamper.cs"));
        assert_eq!(state.pointer("/rows/1/text"), Some(&json!("Cart.cs \u{2192} Hamper.cs")));
        assert_eq!(state.pointer("/rows/1/newPath"), Some(&json!(new.to_string_lossy())));
        assert_eq!((old.exists(), new.exists()), (!is_renamed, is_renamed), "without row {unticked}: {}", status_bar(&shell.renaming.fixture));
    }
}

/// Covers RENAME-016 and RENAME-038: the dialog warns of a name that is taken, and a person's Apply renames all the same.
#[test]
fn preview_when_the_name_is_taken_should_warn_and_rename_at_apply() {
    // Arrange
    let conflict = |path: &Path| RenameConflict { path: path.to_path_buf(), range: Utf16Place::new(0)..Utf16Place::new(1) };

    // Act
    let (mut shell, mut dialog) = RenameShell::with_preview(vec![conflict(Path::new("Shelf.cs"))]).expect("the dialog opens");

    // Assert
    let warning = shell.preview_for(CommandOrigin::User).get("warning").cloned();
    assert_eq!(warning, Some(json!("The name is already used here. Apply renames anyway.")));
    assert!(dialog.debug_bounds("previewed-changes-warning").is_some());
    shell.run_for(CommandOrigin::User, APPLY, &[]);
    assert_eq!(shell.texts(), (CART.replace("Cart", "Hamper"), SHELF.replace("Cart", "Hamper")));
}

/// Covers RENAME-013 and RENAME-038: there is no preview of a name that is empty, the old one or not valid, and the reason is told.
#[test]
fn preview_when_there_is_no_new_name_should_say_so_and_stay() {
    let nothing = "There is no new name to preview.";
    for (keys, expected) in [("delete", nothing), ("C a r t", nothing), ("1 a", "The new name is not a valid name.")] {
        // Arrange
        let mut shell = RenameShell::with_open_box().expect("the file opens");
        shell.press(keys);

        // Act
        shell.press("shift-enter");

        // Assert
        assert_eq!(status_bar(&shell.renaming.fixture), expected, "{keys}");
        assert!(shell.preview_for(CommandOrigin::User).is_null() && !shell.state().is_null(), "{keys}");
    }
}

/// Covers RENAME-038: a preview waits for the answers, and the next key or Enter takes its place.
#[test]
fn preview_when_the_answer_is_not_there_should_wait_unless_something_else_is_pressed() {
    for (key, has_dialog, is_renamed) in [("", true, false), ("s", false, false), ("enter", false, true)] {
        // Arrange
        let mut shell = RenameShell::with_open_box().expect("the file opens");
        shell.type_text("Hamper");

        // Act
        shell.press("shift-enter");
        if !key.is_empty() {
            shell.press(key);
        }
        shell.answer(0, "Hamper", Vec::new());

        // Assert
        assert_eq!(!shell.preview_for(CommandOrigin::User).is_null(), has_dialog, "{key}");
        assert_eq!(shell.texts().0 != CART, is_renamed, "{key}");
    }
}

/// Covers RENAME-034 and RENAME-038: an agent opens the preview, ticks and applies, and needs the permission only for what is ticked.
#[test]
fn preview_when_an_agent_uses_it_should_rename_what_it_may() {
    for (is_permitted, unticked, expected) in [(true, "1", ""), (false, "4", ""), (false, "1", CHANGE_CLOSED_FILES.name)] {
        // Arrange
        let (mut shell, _) = opened_by_agent();
        if is_permitted {
            shell.renaming.fixture.context.update(|app| switch_agent_permissions_on(app, &[CHANGE_CLOSED_FILES.name]));
        }
        shell.run_for(AGENT, "edit.set-new-name", &[("name", "Hamper")]);

        // Act
        let opened = shell.run_for(AGENT, PREVIEW, &[]);
        shell.answer(0, "Hamper", Vec::new());
        let row_count = shell.preview_for(AGENT).get("rowCount").cloned();
        let ticked = shell.run_for(AGENT, TICK, &[("row", unticked)]);
        let applied = shell.run_for(AGENT, APPLY, &[]);

        // Assert
        let message = end_of(&shell.renaming, &applied).1;
        assert_eq!((end_of(&shell.renaming, &opened).1, row_count, ticked), (String::new(), Some(json!(6)), CommandOutcome::Completed));
        assert_eq!(message.is_empty(), expected.is_empty(), "{message}");
        assert!(message.contains(expected), "{message}");
        assert_eq!(shell.renaming.is_untouched(), !expected.is_empty(), "without row {unticked}");
    }
}

/// Covers RENAME-034 and RENAME-038: no dialog opens for an agent when a file is outside its folders, it reads nothing of one that a person has open, and it
/// cannot tick there.
#[test]
fn preview_when_a_file_is_outside_the_folders_of_the_agent_should_tell_it_nothing() {
    for is_of_agent in [true, false] {
        // Arrange
        let mut shell = RenameShell::new().expect("the file opens");
        let_agent_in(&shell.renaming);
        let outside = tempfile::tempdir().expect("a folder is made");
        shell.renaming.shelf = outside.path().join("Shelf.cs");
        fs::write(&shell.renaming.shelf, SHELF).expect("the file is written");
        let origin = if is_of_agent { AGENT } else { CommandOrigin::User };
        shell.run_for(origin, "edit.rename", &[]);
        shell.renaming.answer_all_places(0);
        shell.run_for(origin, "edit.set-new-name", &[("name", "Hamper")]);

        // Act
        let opened = shell.run_for(origin, PREVIEW, &[]);
        shell.answer(0, "Hamper", Vec::new());
        let ticked = shell.run_for(AGENT, TICK, &[("row", "4")]);

        // Assert
        let state = shell.preview_for(AGENT);
        assert!(matches!(ticked, CommandOutcome::Failed { .. }), "{ticked:?}");
        assert!(!state.to_string().contains("Shelf"), "{state}");
        if is_of_agent {
            let message = end_of(&shell.renaming, &opened).1;
            assert!(message.contains("1 file that would change is outside") && !message.contains("Shelf"), "{message}");
            assert!(shell.preview_for(CommandOrigin::User).is_null());
        } else {
            assert_eq!(state.get("isClosedToYou"), Some(&json!(true)));
            assert_eq!(shell.ticks(), [Some(true); 6]);
        }
    }
}
