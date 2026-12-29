//! Tests of the box in which a person types the new name of a symbol (specs/editor/rename.md).

use std::{fs, path::PathBuf};

use gpui::{Bounds, Modifiers, Pixels, VisualTestContext, point, px};
use rustide_commands::{CommandArguments, CommandAvailability, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{LanguageServiceError, RenameChanges, RenameConflict, RenameObstacle, RenameOverloads, RenamePlaces, RenamedSymbol, Utf16Place};
use rustide_text::ByteOffset;
use rustide_user_interface::{CommandDispatcher, LanguageHostStops, LanguageKnowledge, StateRegistry};
use serde_json::{Value, json};

use crate::{
    quick_action_menu::status_bar,
    quick_actions::{select, wait},
    rename::{CART, Renaming, SHELF, renamed},
};

/// The debug selector of the box.
const BOX: &str = "rename-box";

/// What is said when there is no open rename.
const NONE_OPEN: &str = "No rename is open.";

/// The main window with a class that is being renamed in the box.
pub(crate) struct RenameShell {
    /// The files, the editor and the language.
    pub(crate) renaming: Renaming,
    /// The window.
    pub(crate) window: VisualTestContext,
}

impl RenameShell {
    /// Opens the window and the file, with the caret in the name of the class, and no box yet.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written or opened.
    pub(crate) fn new() -> Result<Self, String> {
        let (renaming, window) = Renaming::in_window()?;
        let mut shell = Self { renaming, window };
        shell.draw();
        Ok(shell)
    }

    /// Does what [`Self::new`] does, presses F2 and lets the language find all places.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written or opened.
    pub(crate) fn with_open_box() -> Result<Self, String> {
        let mut shell = Self::new()?;
        shell.press("f2");
        shell.renaming.answer_all_places(0);
        shell.draw();
        Ok(shell)
    }

    /// Lets everything that waits happen, and draws.
    pub(crate) fn draw(&mut self) {
        self.window.run_until_parked();
        self.window.update(|drawn, _| drawn.refresh());
        self.window.run_until_parked();
    }

    /// Presses `keys`.
    pub(crate) fn press(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
        self.draw();
    }

    /// Types `text` where the keyboard is.
    pub(crate) fn type_text(&mut self, text: &str) {
        self.window.simulate_input(text);
        self.draw();
    }

    /// Clicks into the text, behind the end of the first line.
    #[expect(clippy::expect_used, reason = "a window without the text must fail the test")]
    fn click_first_line(&mut self) {
        let area = self.place("editor-text-area").expect("the text is drawn");
        self.window.simulate_click(point(area.right() - px(200.0), area.top() + px(3.0)), Modifiers::none());
        self.draw();
    }

    /// Lets the keys rest long enough for the name to be asked about.
    pub(crate) fn rest(&mut self) {
        wait(&self.renaming.fixture, 250);
        self.draw();
    }

    /// Answers the call `call` for the edits with those that write `name` in both files and collide at `conflicts`.
    pub(crate) fn answer(&mut self, call: usize, name: &str, conflicts: Vec<RenameConflict>) {
        let files = vec![self.renaming.cart_edits(call, name), self.renaming.shelf_edits(name)];
        self.renaming.answer_edits(call, RenameChanges::Renamed { files, conflicts, has_more_conflicts: false });
        self.draw();
    }

    /// Runs the command `id` for `origin`.
    pub(crate) fn run_for(&mut self, origin: CommandOrigin, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let run = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
        let outcome = self.renaming.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, run));
        self.draw();
        outcome
    }

    /// Returns the open rename as `origin` reads it, after what is prepared for that.
    pub(crate) fn state_for(&mut self, origin: CommandOrigin) -> Value {
        let context = &self.renaming.fixture.context;
        context.update(|app| CommandDispatcher::run_for(app, origin, |prepared| StateRegistry::prepare(prepared, "editor.rename")).detach());
        context.run_until_parked();
        context.update(|app| CommandDispatcher::run_for(app, origin, |read| StateRegistry::read(read, "editor.rename"))).unwrap_or_default()
    }

    /// Returns the open rename as a person sees it.
    pub(crate) fn state(&mut self) -> Value {
        self.state_for(CommandOrigin::User)
    }

    /// Returns the values of the state called `names`.
    fn values(&mut self, names: &[&str]) -> Vec<Value> {
        let state = self.state();
        names.iter().map(|name| state.get(*name).cloned().unwrap_or_default()).collect()
    }

    /// Returns where the element `selector` is drawn, if it is.
    pub(crate) fn place(&mut self, selector: &'static str) -> Option<Bounds<Pixels>> {
        self.window.debug_bounds(selector)
    }

    /// Returns whether both files have `name` for the class.
    fn has_name(&self, name: &str) -> bool {
        let on_disk = fs::read_to_string(&self.renaming.shelf).ok();
        self.renaming.cart_document().map(|(text, _)| text) == Some(CART.replace("Cart", name)) && on_disk == Some(SHELF.replace("Cart", name))
    }
}

/// Returns a conflict in the file at `path`.
fn conflict_in(path: PathBuf) -> RenameConflict {
    RenameConflict { path, range: Utf16Place::new(0)..Utf16Place::new(1) }
}

/// Covers RENAME-001, RENAME-004 and RENAME-006: F2 opens the box at once with the name selected and the keyboard in it, and it says how much will change as
/// soon as that is known.
#[test]
fn rename_when_f2_is_pressed_should_open_the_box_with_the_name_selected() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    let command = shell.renaming.fixture.command("edit.rename").expect("the command is registered");

    // Act
    shell.press("f2");
    let searching = shell.values(&["oldName", "newName", "isSearching", "referenceCount"]);
    let is_drawn = shell.place(BOX).is_some();
    shell.renaming.answer_all_places(0);
    shell.draw();
    let found = shell.values(&["isSearching", "referenceCount", "fileCount", "isValid"]);
    shell.type_text("Hamper");

    // Assert
    assert_eq!((command.shortcut, command.availability), (Some("F2"), CommandAvailability::Available));
    assert!(is_drawn);
    assert_eq!(searching, [json!("Cart"), json!("Cart"), json!(true), Value::Null]);
    assert_eq!(found, [json!(false), json!(3), json!(2), json!(true)]);
    assert_eq!(shell.values(&["newName"]), [json!("Hamper")], "typing replaces the selected name");
    assert!(shell.renaming.is_untouched());
}

/// Covers RENAME-004, RENAME-010, RENAME-019 and RENAME-022: Enter changes all files, closes the box and gives the keyboard back to the text behind the name;
/// one Undo takes it back.
#[test]
fn rename_when_enter_is_pressed_should_rename_and_give_the_keyboard_back() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");
    shell.type_text(" Hamper ");
    shell.rest();
    shell.answer(0, "Hamper", Vec::new());

    // Act
    shell.press("enter");

    // Assert
    assert_eq!(shell.renaming.service.rename_calls().len(), 1, "the answer for this name is there already");
    assert!(shell.has_name("Hamper"));
    assert_eq!((shell.state(), shell.place(BOX)), (Value::Null, None));
    assert_eq!(shell.renaming.fixture.selection(), (12, 12));
    shell.press("ctrl-z");
    assert!(shell.renaming.is_untouched(), "the keyboard is in the text, and one Undo takes everything back");
}

/// Covers RENAME-004: Enter before anything is known renames as soon as it is, and asks at once.
#[test]
fn rename_when_enter_is_pressed_before_the_answers_should_rename_once_they_are_there() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    shell.press("f2");
    shell.type_text("Hamper");

    // Act
    shell.press("enter");
    let calls = shell.renaming.service.rename_calls().len();
    shell.answer(0, "Hamper", Vec::new());
    let is_waiting = shell.renaming.is_untouched();
    shell.renaming.answer_all_places(0);
    shell.draw();

    // Assert
    assert_eq!(calls, 1);
    assert!(is_waiting, "the places are not known yet");
    assert!(shell.has_name("Hamper"));
    assert_eq!(shell.state(), Value::Null);
}

/// Covers RENAME-028, RENAME-033 and RENAME-035: a name is asked about after a rest of the keys, the next one cancels that, and drops an Enter that waits.
#[test]
fn rename_when_typing_goes_on_should_ask_only_about_the_last_name() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");

    // Act
    shell.type_text("Ham");
    let before_rest = shell.renaming.service.rename_calls().len();
    shell.rest();
    shell.press("enter");
    shell.type_text("per");
    shell.answer(0, "Ham", Vec::new());
    shell.rest();

    // Assert
    let names: Vec<String> = shell.renaming.service.rename_calls().into_iter().map(|(.., name)| name).collect();
    assert_eq!(before_rest, 0);
    assert_eq!(names, ["Ham", "Hamper"]);
    assert_eq!([0, 1].map(|call| shell.renaming.service.is_rename_cancelled(call)), [true, false]);
    assert!(shell.renaming.is_untouched());
    assert!(shell.place(BOX).is_some());
}

/// Covers RENAME-013 and RENAME-029: a name that is not valid is told, by its form at once and otherwise by the language, and Enter does nothing with it.
#[test]
fn rename_when_the_name_is_not_valid_should_say_so_and_stay_open() {
    for (name, is_asked) in [("1a", false), ("a b", false), ("a-b", false), ("var", true)] {
        // Arrange
        let mut shell = RenameShell::with_open_box().expect("the file opens");
        shell.type_text(name);
        shell.rest();
        if is_asked {
            shell.renaming.answer_edits(0, RenameChanges::InvalidName);
            shell.draw();
        }

        // Act
        shell.press("enter");

        // Assert
        assert_eq!(shell.renaming.service.rename_calls().len(), usize::from(is_asked), "{name}");
        assert_eq!(shell.values(&["newName", "isValid"]), [json!(name), json!(false)]);
        assert!(shell.place("rename-box-invalid").is_some(), "{name}");
        assert!(shell.renaming.is_untouched());
    }
}

/// Covers RENAME-016: a name that is taken is told in the box, and Enter renames all the same.
#[test]
fn rename_when_the_name_is_taken_should_warn_and_rename_at_enter() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");
    shell.type_text("Hamper");
    shell.rest();
    let conflict = conflict_in(shell.renaming.shelf.clone());
    shell.answer(0, "Hamper", vec![conflict]);
    let told = (shell.values(&["isValid", "conflictCount"]), shell.place("rename-box-taken").is_some());

    // Act
    shell.press("enter");

    // Assert
    assert_eq!(told, (vec![json!(true), json!(1)], true));
    assert!(shell.has_name("Hamper"));
}

/// Covers RENAME-010, RENAME-015, RENAME-019 and RENAME-038: Esc, and Enter with an empty or the old name, close the box and change nothing; Shift+Enter with
/// such a name leaves it open.
#[test]
fn rename_when_there_is_nothing_to_rename_should_only_close() {
    for (keys, last_key, is_closed) in [("H a m", "escape", true), ("delete", "enter", true), ("C a r t", "enter", true), ("delete", "shift-enter", false)] {
        // Arrange
        let mut shell = RenameShell::with_open_box().expect("the file opens");
        shell.press(keys);

        // Act
        shell.press(last_key);

        // Assert
        assert_eq!(shell.place(BOX).is_none(), is_closed, "{keys} {last_key}");
        assert_eq!(shell.renaming.service.rename_calls().len(), 0);
        assert!(shell.renaming.is_untouched());
        if is_closed {
            shell.type_text("x");
            assert_eq!(shell.renaming.fixture.text(), CART.replacen("Cart", "Caxrt", 1), "the keyboard is in the text");
        }
    }
}

/// Covers RENAME-018: a click into the text moves the caret and leaves the box, and Enter and Esc still work for it there.
#[test]
fn rename_when_the_text_is_clicked_should_stay_open_and_follow_enter_and_escape() {
    for key in ["enter", "escape"] {
        // Arrange
        let mut shell = RenameShell::with_open_box().expect("the file opens");
        shell.type_text("Hamper");
        shell.rest();
        shell.answer(0, "Hamper", Vec::new());

        // Act
        shell.click_first_line();
        let is_open = shell.place(BOX).is_some();
        let caret = shell.renaming.fixture.selection();
        shell.press(key);

        // Assert
        assert!(is_open);
        assert_eq!(caret, (10, 10), "the click is behind the first line");
        assert_eq!(shell.place(BOX), None);
        assert_eq!(shell.has_name("Hamper"), key == "enter");
        assert_eq!(shell.renaming.is_untouched(), key == "escape");
    }
}

/// Covers RENAME-004, RENAME-018, RENAME-033 and RENAME-035: what gives the rename up.
#[test]
fn rename_when_its_text_or_the_language_goes_should_be_given_up() {
    type Act = fn(&mut RenameShell);
    let cases: [(&str, Act, &str); 5] = [
        ("an edit", |shell| drop(shell.run_for(CommandOrigin::User, "editor.insert-text", &[("text", "x")])), ""),
        ("another document", |shell| drop(shell.renaming.fixture.open("Other.txt", "x\n")), ""),
        (
            "the end of the host",
            |shell| shell.renaming.fixture.context.update(LanguageHostStops::mark_stopped),
            "Nothing was renamed: the language host has stopped.",
        ),
        (
            "a solution that loads",
            |shell| shell.renaming.fixture.context.update(|app| LanguageKnowledge::set_loading(app, true)),
            "The solution is still loading. Rename when it is there.",
        ),
        ("a rename by command", |shell| drop(shell.run_for(CommandOrigin::User, "edit.rename", &[("newName", "Crate")])), ""),
    ];
    for (what, act, message) in cases {
        // Arrange
        let mut shell = RenameShell::with_open_box().expect("the file opens");
        shell.type_text("Hamper");
        shell.rest();

        // Act
        act(&mut shell);
        shell.draw();

        // Assert
        assert_eq!((shell.state(), shell.place(BOX)), (Value::Null, None), "{what}");
        assert!(shell.renaming.service.is_rename_cancelled(0), "{what}");
        if !message.is_empty() {
            assert_eq!(status_bar(&shell.renaming.fixture), message, "{what}");
        }
    }
}

/// Covers RENAME-018 and RENAME-035: the first Undo in the text only gives the rename up.
#[test]
fn undo_when_a_rename_is_open_should_only_give_it_up() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    shell.renaming.fixture.run("editor.insert-text", &[("text", "x")]);
    let text = shell.renaming.fixture.text();
    shell.press("f2");
    shell.click_first_line();

    // Act
    shell.press("ctrl-z");
    let after_first = (shell.state(), shell.renaming.fixture.text());
    shell.press("ctrl-z");

    // Assert
    assert_eq!(after_first, (Value::Null, text));
    assert_eq!(shell.renaming.fixture.text(), CART);
}

/// Covers RENAME-003, RENAME-027 and RENAME-033: an answer without places closes the box and says why, and without a word no box opens.
#[test]
fn rename_when_there_is_nothing_to_rename_should_close_the_box_and_say_why() {
    let no_name = "There is no name to rename here.";
    let cases = [
        (Ok(RenamePlaces::NotRenamable(RenameObstacle::NoName)), no_name),
        (Ok(RenamePlaces::NotRenamable(RenameObstacle::Library("Trim".to_owned()))), "'Trim' comes from a library and cannot be renamed."),
        (Ok(RenamePlaces::TooMany), "Too many places to rename at once."),
        (Err(LanguageServiceError::Failed { message: "broken".to_owned() }), "The rename could not be worked out."),
    ];
    for (answer, expected) in cases {
        // Arrange
        let mut shell = RenameShell::new().expect("the file opens");
        shell.press("f2");

        // Act
        shell.renaming.service.answer_rename_places_with(0, answer);
        shell.draw();

        // Assert
        assert_eq!((shell.state(), shell.place(BOX)), (Value::Null, None));
        assert_eq!(status_bar(&shell.renaming.fixture), expected);
    }

    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    select(&shell.renaming.fixture, 12, 12);

    // Act
    shell.press("f2");

    // Assert
    assert_eq!((shell.place(BOX), status_bar(&shell.renaming.fixture)), (None, no_name.to_owned()));
    assert_eq!(shell.renaming.service.rename_places_calls().len(), 0);
}

/// Covers RENAME-032: a rename that stops leaves the box open with the new name, says why, and asks for the places again.
#[test]
fn rename_when_a_file_has_changed_should_keep_the_box_and_ask_again() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");
    shell.type_text("Hamper");
    shell.rest();
    shell.answer(0, "Hamper", Vec::new());
    fs::write(&shell.renaming.shelf, "class Other { }\n").expect("the file is written");

    // Act
    shell.press("enter");

    // Assert
    assert_eq!(status_bar(&shell.renaming.fixture), "Nothing was renamed: 'Shelf.cs' has changed since it was searched.");
    assert_eq!(shell.values(&["newName", "isSearching", "isBeingMade"]), [json!("Hamper"), json!(true), json!(false)]);
    assert_eq!(shell.renaming.service.rename_places_calls().len(), 2);
    assert_eq!(shell.renaming.cart_document(), Some((CART.to_owned(), false)));
}

/// Covers RENAME-035: when the language services know something else, the places and the edits are asked for again.
#[test]
fn rename_when_something_else_is_known_should_ask_again() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");
    shell.type_text("Hamper");
    shell.rest();
    shell.answer(0, "Hamper", Vec::new());

    // Act
    shell.renaming.fixture.context.update(LanguageKnowledge::mark_changed);
    shell.draw();
    let is_searching = shell.values(&["isSearching"]);
    shell.rest();

    // Assert
    assert_eq!(is_searching, [json!(true)]);
    assert_eq!((shell.renaming.service.rename_places_calls().len(), shell.renaming.service.rename_calls().len()), (2, 2));
}

/// Covers RENAME-027 and RENAME-035: the field takes the name that the language gives, unless something was typed.
#[test]
fn rename_when_the_language_names_it_otherwise_should_take_that_unless_typed() {
    for (typed, expected) in [("", "CartAttribute"), ("Ham", "Ham")] {
        // Arrange
        let mut shell = RenameShell::new().expect("the file opens");
        shell.press("f2");
        shell.type_text(typed);

        // Act
        let symbol = RenamedSymbol {
            name: "CartAttribute".to_owned(),
            range: ByteOffset::new(6)..ByteOffset::new(10),
            overloads: RenameOverloads::None,
            type_file: None,
            files: Vec::new(),
        };
        shell.renaming.service.answer_rename_places_with(0, Ok(RenamePlaces::Found(symbol)));
        shell.draw();

        // Assert
        assert_eq!(shell.values(&["oldName", "newName"]), [json!("CartAttribute"), json!(expected)]);
    }
}

/// Covers RENAME-005: the box is below the line of the name with its left edge at it, and ends at the lower edge of the text area where there is no room.
#[test]
fn rename_when_the_box_opens_should_lie_below_the_name_inside_the_text_area() {
    // Arrange
    let mut boxes = Vec::new();
    let long_text = format!("{}    Cart other;\n", "\n".repeat(400));
    for (text, caret, scrolls_to_end) in [(CART, 8, false), (CART, 18, false), (long_text.as_str(), 406, true)] {
        let mut shell = RenameShell::new().expect("the file opens");
        shell.renaming.fixture.open("Place.cs", text).expect("the file opens");
        select(&shell.renaming.fixture, caret, caret);
        if scrolls_to_end {
            shell.run_for(CommandOrigin::User, "editor.scroll-line-up", &[]);
        }
        shell.draw();
        let scrolled = shell.renaming.fixture.state().get("firstVisibleLine").cloned();

        // Act
        shell.press("f2");

        // Assert
        let (area, place) = (shell.place("editor-text-area").expect("the text"), shell.place(BOX).expect("the box"));
        assert!(place.top() >= area.top() && place.bottom() <= area.bottom() && place.left() >= area.left(), "{place:?} in {area:?}");
        assert_eq!(shell.renaming.fixture.state().get("firstVisibleLine").cloned(), scrolled, "the view does not scroll");
        boxes.push((place, area));
    }
    let [(first, _), (second, _), (last, area)] = <[_; 3]>::try_from(boxes).expect("there are three");
    assert!(second.top() > first.top() && first.top() > px(0.0), "the box of the third line is lower");
    assert!(second.left() < first.left(), "the name in the third line is more to the left");
    assert!(last.bottom() <= area.bottom() && last.bottom() > area.bottom() - px(60.0), "it is at the lower edge");
}

/// Covers RENAME-001 and RENAME-035: of several carets or a selection the main caret counts, which may stand directly before or behind the name.
#[test]
fn rename_when_something_is_selected_should_take_the_name_at_the_main_caret() {
    for (anchor, head, has_second_caret) in [(0, 6, false), (12, 21, false), (17, 17, true)] {
        // Arrange
        let mut shell = RenameShell::new().expect("the file opens");
        select(&shell.renaming.fixture, anchor, head);
        if has_second_caret {
            shell.renaming.fixture.run("edit.insert-next-matching-caret", &[]);
        }

        // Act
        shell.press("f2");

        // Assert
        assert_eq!(shell.values(&["oldName"]), [json!("Cart")], "{anchor} to {head}");
        assert_eq!(shell.renaming.service.rename_places_calls().len(), 1);
    }
}

/// Covers RENAME-035: a document that is not on the screen gets no box.
#[test]
fn rename_when_the_document_is_hidden_should_say_so() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    let path = shell.renaming.cart.to_string_lossy().into_owned();
    shell.renaming.fixture.open("Other.txt", "x\n").expect("the other file opens");

    // Act
    let outcome = shell.run_for(CommandOrigin::User, "edit.rename", &[("path", &path)]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Failed { message: "The document is not on the screen.".to_owned() });
    assert_eq!((shell.state(), shell.renaming.service.rename_places_calls().len()), (Value::Null, 0));
}

/// Covers RENAME-035: a command without an open rename says so.
#[test]
fn commands_of_the_box_when_no_rename_is_open_should_fail() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");

    let cases: [(&str, &[(&str, &str)]); 3] = [("edit.set-new-name", &[("name", "x")]), ("edit.apply-rename", &[]), ("edit.cancel-rename", &[])];
    for (id, arguments) in cases {
        // Act
        let outcome = shell.run_for(CommandOrigin::User, id, arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Failed { message: NONE_OPEN.to_owned() }, "{id}");
    }
}

/// Covers RENAME-018 and RENAME-033: a second F2 gives up the first rename, and the box is where the caret is then.
#[test]
fn rename_when_run_again_should_begin_anew() {
    // Arrange
    let mut shell = RenameShell::with_open_box().expect("the file opens");
    shell.type_text("Hamper");
    shell.rest();

    // Act
    shell.run_for(CommandOrigin::User, "edit.rename", &[]);

    // Assert
    assert_eq!(shell.values(&["newName", "isSearching"]), [json!("Cart"), json!(true)]);
    assert!(shell.renaming.service.is_rename_cancelled(0));
    shell.renaming.answer_all_places(1);
    shell.type_text("Crate");
    shell.press("enter");
    shell.renaming.answer_edits(1, renamed(vec![shell.renaming.cart_edits(1, "Crate"), shell.renaming.shelf_edits("Crate")]));
    assert!(shell.has_name("Crate"));
}
