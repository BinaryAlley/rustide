//! Tests of the check boxes in the box for the new name of a symbol, and of the arrow that folds them away (specs/editor/rename.md, RENAME-006 to RENAME-010,
//! RENAME-024 and RENAME-036).

use std::fs;

use gpui::Modifiers;
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_language::{RenameConflict, RenameOverloads, RenameTarget, Utf16Place};
use rustide_text::ByteOffset;
use serde_json::{Value, json};

use crate::{
    quick_action_menu::status_bar,
    rename::{CART, SHELF},
    rename_box::RenameShell,
    rename_for_agents::{AGENT, end_of, let_agent_in},
};

/// The debug selector of the box.
const BOX: &str = "rename-box";

/// The debug selector of the arrow that folds the check boxes away.
const ARROW: &str = "rename-box-arrow";

/// The debug selector of Include overload(s).
const OVERLOADS: &str = "rename-box-overloads";

/// The debug selector of Include comments.
const COMMENTS: &str = "rename-box-comments";

/// The debug selector of Include strings.
const STRINGS: &str = "rename-box-strings";

/// The command that changes check boxes.
const SET_OPTIONS: &str = "edit.set-rename-options";

/// The command that is the arrow.
const TOGGLE_OPTIONS: &str = "edit.toggle-rename-options";

/// The arguments of a command.
type Arguments = &'static [(&'static str, &'static str)];

/// What the state says about overloads, comments, strings and whether the check boxes are shown.
const SWITCHES: [&str; 4] = ["includeOverloads", "includeComments", "includeStrings", "areOptionsShown"];

impl RenameShell {
    /// Opens the window and the file, presses F2, and lets the language find all places of a name with `overloads`.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written or opened.
    fn with_overloads(overloads: RenameOverloads) -> Result<Self, String> {
        let mut shell = Self::new()?;
        shell.press("f2");
        shell.answer_with(0, overloads);
        Ok(shell)
    }

    /// Answers the call `call` for the places with all of them, for a name with `overloads`.
    fn answer_with(&mut self, call: usize, overloads: RenameOverloads) {
        self.renaming.answer_all_places_with(call, overloads);
        self.draw();
    }

    /// Clicks the element `selector`.
    #[expect(clippy::expect_used, reason = "a box without the element must fail the test")]
    fn click(&mut self, selector: &'static str) {
        let place = self.place(selector).expect("the element is drawn");
        self.window.simulate_click(place.center(), Modifiers::none());
        self.draw();
    }

    /// Returns what the state tells `origin` about the check boxes.
    fn switches_for(&mut self, origin: CommandOrigin) -> [Value; 4] {
        let state = self.state_for(origin);
        SWITCHES.map(|name| state.get(name).cloned().unwrap_or_default())
    }

    /// Returns what the state tells a person about the check boxes.
    fn switches(&mut self) -> [Value; 4] {
        self.switches_for(CommandOrigin::User)
    }

    /// Returns the value `name` of the state.
    fn value(&mut self, name: &str) -> Value {
        self.state().get(name).cloned().unwrap_or_default()
    }

    /// Returns what the places were asked for with, in the order of the calls: overloads, comments and strings.
    fn asked(&self) -> Vec<[bool; 3]> {
        let calls = self.renaming.service.rename_places_calls();
        calls.iter().map(|(_, target)| [target.has_overloads, target.has_comments, target.has_strings]).collect()
    }

    /// Returns which of the check boxes are drawn: overloads, comments and strings.
    fn drawn_boxes(&mut self) -> [bool; 3] {
        [OVERLOADS, COMMENTS, STRINGS].map(|selector| self.place(selector).is_some())
    }

    /// Gives the open rename up and starts another one for `origin`.
    fn start_again(&mut self, origin: CommandOrigin, arguments: &[(&str, &str)]) -> CommandOutcome {
        self.run_for(CommandOrigin::User, "edit.cancel-rename", &[]);
        self.run_for(origin, "edit.rename", arguments)
    }
}

/// Returns `values` as the state writes them.
fn switched(values: [bool; 4]) -> [Value; 4] {
    values.map(Value::Bool)
}

/// Covers RENAME-006, RENAME-008 and RENAME-036: the check boxes are between the number and the keys, all off at first, and the one for overloads is there only
/// once the answer says that there are some.
#[test]
fn rename_when_the_box_opens_should_show_the_check_boxes_that_fit() {
    for (overloads, name, is_shown) in
        [(RenameOverloads::None, "none", false), (RenameOverloads::Optional, "optional", true), (RenameOverloads::Always, "always", true)]
    {
        // Arrange
        let mut shell = RenameShell::new().expect("the file opens");

        // Act
        shell.press("f2");
        let searching = (shell.drawn_boxes(), shell.value("overloads"));
        shell.answer_with(0, overloads);

        // Assert
        assert_eq!(searching, ([false, true, true], Value::Null));
        assert_eq!((shell.drawn_boxes(), shell.value("overloads")), ([is_shown, true, true], json!(name)));
        assert_eq!(shell.switches(), switched([name == "always", false, false, true]));
        assert_eq!(shell.place("rename-box-overloads-check").is_some(), name == "always", "{name}");
        let rows = ["rename-box-field", "rename-box-count", OVERLOADS, COMMENTS, STRINGS, "rename-box-keys"].map(|selector| shell.place(selector));
        let rows: Vec<_> = rows.into_iter().flatten().collect();
        assert!(rows.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()), "{rows:?}");
        let (field, arrow, whole) = (shell.place("rename-box-field"), shell.place(ARROW), shell.place(BOX));
        assert!(field.zip(arrow).zip(whole).is_some_and(|((field, arrow), whole)| field.right() <= arrow.left() && arrow.right() < whole.right()));
    }
}

/// Covers RENAME-008, RENAME-010 and RENAME-036: a click changes a check box, asks for the places at once, and leaves the marks, the new name and the keyboard
/// as they are.
#[test]
fn rename_when_a_check_box_is_clicked_should_ask_again_and_leave_the_rest() {
    let cases = [(OVERLOADS, [true, false, false]), (COMMENTS, [false, true, false]), (STRINGS, [false, false, true])];
    for (selector, expected) in cases {
        // Arrange
        let mut shell = RenameShell::with_overloads(RenameOverloads::Optional).expect("the file opens");
        shell.type_text("Ham");
        let drawn = ["drawnName", "marks", "drawnIn"].map(|name| shell.value(name));

        // Act
        shell.click(selector);

        // Assert
        assert_eq!(shell.asked(), [[false; 3], expected]);
        assert_eq!([shell.value("isSearching"), shell.value("referenceCount"), shell.value("overloads")], [json!(true), Value::Null, Value::Null]);
        assert_eq!(["drawnName", "marks", "drawnIn"].map(|name| shell.value(name)), drawn, "what is drawn stays");
        assert_eq!(shell.drawn_boxes(), [true; 3], "no box goes away while the places are searched");
        shell.type_text("per");
        assert_eq!(shell.value("newName"), json!("Hamper"), "the keyboard is in the field");
        shell.answer_with(1, RenameOverloads::Optional);
        assert_eq!((shell.value("isSearching"), shell.value("referenceCount")), (json!(false), json!(3)));
        let [overloads, comments, strings] = expected;
        assert_eq!(shell.switches(), switched([overloads, comments, strings, true]));
        shell.click(selector);
        assert_eq!(shell.asked().last(), Some(&[false; 3]), "a second click takes it back");
    }
}

/// Covers RENAME-036: the edits are asked for with the same check boxes, and an Enter that waits renames with the new answers.
#[test]
fn rename_when_a_check_box_changes_while_enter_waits_should_rename_with_the_new_answers() {
    // Arrange
    let mut shell = RenameShell::with_overloads(RenameOverloads::None).expect("the file opens");
    shell.type_text("Hamper");
    shell.press("enter");

    // Act
    shell.click(COMMENTS);
    shell.answer(0, "Hamper", Vec::new());
    let is_waiting = shell.renaming.is_untouched();
    shell.answer(1, "Hamper", Vec::new());
    let is_waiting_for_places = shell.renaming.is_untouched();
    shell.answer_with(1, RenameOverloads::None);

    // Assert
    let expected = RenameTarget { position: ByteOffset::new(8), has_comments: true, ..RenameTarget::default() };
    assert_eq!(shell.renaming.service.rename_calls().last().map(|(_, target, _)| *target), Some(expected));
    assert!(is_waiting && is_waiting_for_places);
    assert_eq!(shell.renaming.cart_document(), Some((CART.replace("Cart", "Hamper"), true)));
    assert_eq!(shell.state(), Value::Null);
}

/// Covers RENAME-036: the frames of conflicts stay too until the new places are there.
#[test]
fn rename_when_a_check_box_changes_should_leave_the_conflicts_drawn() {
    // Arrange
    let mut shell = RenameShell::with_overloads(RenameOverloads::None).expect("the file opens");
    shell.type_text("Hamper");
    shell.rest();
    let conflict = RenameConflict { path: shell.renaming.cart.clone(), range: Utf16Place::new(0)..Utf16Place::new(5) };
    shell.answer(0, "Hamper", vec![conflict]);
    let drawn = shell.value("drawnIn");

    // Act
    shell.click(STRINGS);

    // Assert
    assert_eq!(drawn.pointer("/0/conflictCount"), Some(&json!(1)));
    assert_eq!((shell.value("drawnIn"), shell.value("conflictCount")), (drawn, Value::Null));
}

/// Covers RENAME-010 and RENAME-036: Tab and Shift+Tab go around the field, the arrow and the check boxes that can be used, and Space changes the one with the
/// keyboard.
#[test]
fn rename_when_tab_and_space_are_pressed_should_go_around_and_change_the_boxes() {
    let cases: [(RenameOverloads, &str, [bool; 4]); 7] = [
        (RenameOverloads::Optional, "tab space", [false, false, false, false]),
        (RenameOverloads::Optional, "tab tab space", [true, false, false, true]),
        (RenameOverloads::Optional, "tab tab tab space", [false, true, false, true]),
        (RenameOverloads::Optional, "shift-tab space", [false, false, true, true]),
        (RenameOverloads::Optional, "shift-tab shift-tab space space", [false, false, false, true]),
        (RenameOverloads::Always, "tab tab space", [true, true, false, true]),
        (RenameOverloads::None, "tab tab space", [false, true, false, true]),
    ];
    for (overloads, keys, expected) in cases {
        // Arrange
        let mut shell = RenameShell::with_overloads(overloads).expect("the file opens");

        // Act
        shell.press(keys);
        if shell.asked().len() > 1 {
            shell.answer_with(shell.asked().len() - 1, overloads);
        }

        // Assert
        assert_eq!(shell.switches(), switched(expected), "{overloads:?} {keys}");
        assert_eq!(shell.value("newName"), json!("Cart"), "no space is typed");
    }

    // Arrange
    let mut shell = RenameShell::with_overloads(RenameOverloads::None).expect("the file opens");

    // Act
    shell.press("tab tab tab tab");
    shell.type_text("Crate");

    // Assert
    assert_eq!(shell.value("newName"), json!("Crate"), "the field comes after the last box, with its name still selected");
}

/// Covers RENAME-010: Enter renames and Esc gives up wherever the keyboard is in the box, and it goes back to the text.
#[test]
fn rename_when_enter_or_escape_is_pressed_at_a_check_box_should_act_as_in_the_field() {
    for (keys, last_key) in [("tab", "enter"), ("shift-tab", "enter"), ("tab", "escape"), ("shift-tab", "escape")] {
        // Arrange
        let mut shell = RenameShell::with_overloads(RenameOverloads::None).expect("the file opens");
        shell.type_text("Hamper");
        shell.rest();
        shell.answer(0, "Hamper", Vec::new());
        shell.press(keys);

        // Act
        shell.press(last_key);

        // Assert
        let name = if last_key == "enter" { "Hamper" } else { "Cart" };
        assert_eq!((shell.place(BOX), shell.state()), (None, Value::Null), "{keys} {last_key}");
        assert_eq!(shell.renaming.cart_document().map(|(text, _)| text), Some(CART.replace("Cart", name)));
        shell.type_text("x");
        assert!(shell.renaming.fixture.text().contains('x'), "the keyboard is in the text");
    }
}

/// Covers RENAME-007 and RENAME-036: the arrow folds the check boxes away and shows them again, by click and by command. The other rows stay, and the keyboard
/// goes to the field when the box that had it is gone.
#[test]
fn toggle_rename_options_when_run_should_fold_the_check_boxes_away_and_show_them() {
    for is_click in [true, false] {
        // Arrange
        let mut shell = RenameShell::with_overloads(RenameOverloads::Optional).expect("the file opens");
        shell.press("shift-tab");
        let toggle = |toggled: &mut RenameShell| {
            if is_click { toggled.click(ARROW) } else { drop(toggled.run_for(CommandOrigin::User, TOGGLE_OPTIONS, &[])) }
        };

        // Act
        toggle(&mut shell);
        let folded = (shell.drawn_boxes(), shell.value("areOptionsShown"));
        let others = ["rename-box-field", ARROW, "rename-box-count", "rename-box-keys"].map(|selector| shell.place(selector).is_some());
        shell.type_text("Hamper");
        let typed = shell.value("newName");
        toggle(&mut shell);

        // Assert
        assert_eq!((folded, others), (([false; 3], json!(false)), [true; 4]));
        assert!(typed.as_str().is_some_and(|name| name.contains("Hamper")), "the keyboard is in the field: {typed}");
        assert_eq!((shell.drawn_boxes(), shell.value("areOptionsShown")), ([true; 3], json!(true)));
        assert_eq!(shell.asked().len(), 1, "nothing else is renamed for it");
    }
}

/// Covers RENAME-007, RENAME-008, RENAME-024 and RENAME-036: what a person changes is there at the next rename, except the overloads. The arguments of a rename
/// count for that one alone.
#[test]
fn rename_when_a_person_has_changed_the_boxes_should_start_as_they_were_left() {
    // Arrange
    let mut shell = RenameShell::with_overloads(RenameOverloads::Optional).expect("the file opens");
    for selector in [OVERLOADS, COMMENTS, STRINGS, ARROW] {
        shell.click(selector);
    }

    // Act
    shell.start_again(CommandOrigin::User, &[]);
    let next = (shell.switches(), shell.asked().last().copied());
    shell.start_again(CommandOrigin::User, &[("includeComments", "false"), ("includeOverloads", "true")]);
    let with_arguments = shell.asked().last().copied();
    shell.start_again(CommandOrigin::User, &[]);

    // Assert
    assert_eq!(next, (switched([false, true, true, false]), Some([false, true, true])));
    assert_eq!(with_arguments, Some([true, false, true]));
    assert_eq!(shell.asked().last(), Some(&[false, true, true]), "the arguments were not kept");
}

/// Covers RENAME-024 and RENAME-036: an agent's rename starts with all check boxes off, and nothing that it changes, in its own rename or in a person's, is
/// kept.
#[test]
fn set_rename_options_when_an_agent_runs_it_should_not_be_kept() {
    // Arrange
    let mut shell = RenameShell::with_overloads(RenameOverloads::Optional).expect("the file opens");
    let_agent_in(&shell.renaming);
    shell.click(STRINGS);

    // Act
    let of_person = shell.run_for(AGENT, SET_OPTIONS, &[("includeComments", "true"), ("includeStrings", "false")]);
    shell.run_for(AGENT, TOGGLE_OPTIONS, &[]);
    let changed = shell.switches_for(AGENT);
    let opened = shell.start_again(AGENT, &[]);
    let at_start = shell.asked().last().copied();
    let of_agent = shell.run_for(AGENT, SET_OPTIONS, &[("includeComments", "true")]);
    let asked = shell.asked().last().copied();
    shell.answer_with(shell.asked().len() - 1, RenameOverloads::None);
    shell.start_again(CommandOrigin::User, &[]);

    // Assert
    assert_eq!((of_person, of_agent), (CommandOutcome::Completed, CommandOutcome::Completed), "no permission is needed");
    assert_eq!(changed, switched([false, true, false, false]));
    assert_eq!((at_start, asked), (Some([false; 3]), Some([false, true, false])));
    assert_eq!(end_of(&shell.renaming, &opened).1, "", "the rename of the agent was opened, with the last answer");
    assert_eq!(shell.switches(), switched([false, false, true, true]), "only what the person clicked is kept");
}

/// Covers RENAME-023 and RENAME-036: the command says what is wrong and changes nothing then.
#[test]
fn set_rename_options_when_it_cannot_be_done_should_say_why_and_change_nothing() {
    let cases: [(RenameOverloads, Arguments, &str); 5] = [
        (RenameOverloads::Optional, &[], "Say which check box to change: includeOverloads, includeComments, includeStrings or renameFile."),
        (RenameOverloads::Optional, &[("includeComments", "true"), ("includeStrings", "yes")], "includeStrings must be true or false, not \"yes\"."),
        (RenameOverloads::None, &[("includeComments", "true"), ("includeOverloads", "true")], "The name has no overloads."),
        (RenameOverloads::Always, &[("includeOverloads", "false")], "The name stands for all overloads here, so they are always renamed."),
        (RenameOverloads::Always, &[("includeOverloads", "true")], "The name stands for all overloads here, so they are always renamed."),
    ];
    for (overloads, arguments, expected) in cases {
        // Arrange
        let mut shell = RenameShell::with_overloads(overloads).expect("the file opens");
        let before = shell.switches();

        // Act
        let outcome = shell.run_for(CommandOrigin::User, SET_OPTIONS, arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Failed { message: expected.to_owned() });
        assert_eq!(status_bar(&shell.renaming.fixture), expected);
        assert_eq!((shell.switches(), shell.asked().len()), (before, 1));
    }

    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    shell.press("f2");

    // Act
    let while_searching = shell.run_for(CommandOrigin::User, SET_OPTIONS, &[("includeOverloads", "true")]);
    shell.press("escape");
    let without_box = [(SET_OPTIONS, "includeComments"), (TOGGLE_OPTIONS, "")].map(|(id, name)| {
        let arguments = [(name, "true")];
        shell.run_for(CommandOrigin::User, id, if name.is_empty() { &[] } else { &arguments })
    });

    // Assert
    assert_eq!(while_searching, CommandOutcome::Failed { message: "It is not known yet whether the name has overloads.".to_owned() });
    assert_eq!(without_box, [(); 2].map(|()| CommandOutcome::Failed { message: "No rename is open.".to_owned() }));
}

/// Covers RENAME-036: a check box that is set to what it is asks for nothing, and one that is always on does nothing when it is clicked.
#[test]
fn rename_when_no_check_box_changes_should_not_ask_again() {
    // Arrange
    let mut shell = RenameShell::with_overloads(RenameOverloads::Always).expect("the file opens");

    // Act
    let outcome = shell.run_for(CommandOrigin::User, SET_OPTIONS, &[("includeComments", "false")]);
    shell.click(OVERLOADS);

    // Assert
    assert_eq!((outcome, shell.asked().len()), (CommandOutcome::Completed, 1));
    assert_eq!(shell.switches(), switched([true, false, false, true]));
    assert_eq!(fs::read_to_string(&shell.renaming.shelf).ok().as_deref(), Some(SHELF));
}
