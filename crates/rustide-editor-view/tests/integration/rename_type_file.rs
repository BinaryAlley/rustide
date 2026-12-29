//! Tests of the check box that renames the file of a type with it, and of the same by command (specs/editor/rename.md, RENAME-008, RENAME-021 to RENAME-023,
//! RENAME-034 and RENAME-037).

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui::Modifiers;
use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_language::{RenameOverloads, RenameTypeFile};
use rustide_testkit::link_folder;
use rustide_user_interface::{
    AgentFolders, CHANGE_CLOSED_FILES, FolderPlace, OUTSIDE_REFUSAL, RENAME_AND_MOVE_FILES, SolutionService,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::fixtures::one_project_load;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    quick_action_menu::{open_document, status_bar},
    rename::{CART, Renaming, SHELF, renamed},
    rename_box::RenameShell,
    rename_for_agents::{AGENT, end_of, let_agent_in},
};

/// The debug selector of the check box.
const FILE: &str = "rename-box-file";

/// The command that changes check boxes.
const SET_OPTIONS: &str = "edit.set-rename-options";

/// The arguments that rename the class.
const TO_HAMPER: (&str, &str) = ("newName", "Hamper");

/// The answer that the file has the name of the type.
const SAME: Option<RenameTypeFile> = Some(RenameTypeFile::Same);

/// The answer that it has another name.
const DIFFERENT: Option<RenameTypeFile> = Some(RenameTypeFile::Different);

impl RenameShell {
    /// Opens the window and the file, presses F2, and lets the language find all places of a type whose file is as `type_file` says.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written or opened.
    pub(crate) fn with_type_file(type_file: Option<RenameTypeFile>) -> Result<Self, String> {
        let mut shell = Self::new()?;
        shell.press("f2");
        shell.answer_type(type_file);
        Ok(shell)
    }

    /// Answers the last call for the places with all of them, for a type whose file is as `type_file` says.
    fn answer_type(&mut self, type_file: Option<RenameTypeFile>) {
        let call = self.renaming.service.rename_places_calls().len().saturating_sub(1);
        self.renaming.answer_all_places_of(call, RenameOverloads::None, type_file);
        self.draw();
    }

    /// Types `name`, and lets the language answer with the edits for it.
    pub(crate) fn type_name(&mut self, name: &str) {
        self.type_text(name);
        self.rest();
        self.answer(self.renaming.service.rename_calls().len().saturating_sub(1), name, Vec::new());
    }

    /// Returns `renameFile` of the state as `origin` reads it: kind, isOn, isEnabled and the name in newPath.
    fn file_state(&mut self, origin: CommandOrigin) -> [Value; 4] {
        let state = self.state_for(origin);
        let value = |name: &str| state.pointer(&format!("/renameFile/{name}")).cloned().unwrap_or_else(|| json!("missing"));
        let new_name = value("newPath").as_str().map_or(Value::Null, |path| json!(Path::new(path).file_name().map(|name| name.to_string_lossy())));
        [value("kind"), value("isOn"), value("isEnabled"), new_name]
    }

    /// Returns the file with the class once it is called `name`.
    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.renaming.cart.with_file_name(name)
    }

    /// Clicks the check box.
    #[expect(clippy::expect_used, reason = "a box without the element must fail the test")]
    fn click_file(&mut self) {
        let place = self.place(FILE).expect("the check box is drawn");
        self.window.simulate_click(place.center(), Modifiers::none());
        self.draw();
    }
}

/// Returns `renameFile` of the state for a type with the name of its file, with the check box as `is_on` and `is_enabled` say.
fn same(is_on: bool, is_enabled: bool, new_name: &str) -> [Value; 4] {
    [json!("same"), json!(is_on), json!(is_enabled), json!(new_name)]
}

/// Returns the text of the class with the name `Hamper` in the open document of `name`, and whether it is unsaved.
fn hamper_in(renaming: &Renaming, name: &str) -> bool {
    open_document(&renaming.fixture, name) == Some((CART.replace("Cart", "Hamper"), true))
}

/// Starts `edit.rename` to `Hamper` for `origin` with `renameFile` as `rename_file` says, of a type whose file is as `type_file` says, and answers everything.
fn rename_at_once(renaming: &Renaming, origin: CommandOrigin, rename_file: Option<&str>, type_file: Option<RenameTypeFile>) -> CommandOutcome {
    let arguments: Vec<_> = [TO_HAMPER].into_iter().chain(rename_file.map(|value| ("renameFile", value))).collect();
    let outcome = renaming.run_for(origin, &arguments);
    renaming.answer_all_places_of(0, RenameOverloads::None, type_file);
    if !renaming.service.rename_calls().is_empty() {
        renaming.answer_edits(0, renamed(vec![renaming.cart_edits(0, "Hamper")]));
    }
    outcome
}

/// Covers RENAME-008 and RENAME-037: the check box is there for a type only, on when the file has its name, and otherwise off and disabled with other words.
#[test]
fn rename_when_the_box_opens_should_show_the_check_box_of_the_file_that_fits() {
    // Act
    let mut shells = [None, SAME, DIFFERENT].map(|type_file| RenameShell::with_type_file(type_file).expect("the file opens"));

    // Assert
    let states = shells.each_mut().map(|shell| shell.file_state(CommandOrigin::User));
    let none = |kind: &str| [json!(kind), json!(false), json!(false), Value::Null];
    assert_eq!(states, [none("none"), same(true, true, "Cart.cs"), none("different")]);
    let [no_type, same_name, other_name] = shells.each_mut().map(|shell| shell.place(FILE));
    assert_eq!(no_type, None);
    assert!(same_name.zip(other_name).is_some_and(|(same_name, other_name)| same_name.size.width < other_name.size.width), "the words are others");
    let is_checked = shells.each_mut().map(|shell| shell.place("rename-box-file-check").is_some());
    assert_eq!(is_checked, [false, true, false]);
}

/// Covers RENAME-037: nothing is told about the file while it is not known what is renamed.
#[test]
fn rename_when_the_places_are_searched_should_not_show_the_check_box_of_the_file() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");

    // Act
    shell.press("f2");

    // Assert
    assert_eq!((shell.place(FILE), shell.file_state(CommandOrigin::User)), (None, [const { Value::Null }; 4]));
}

/// Covers RENAME-021, RENAME-022 and RENAME-037: Enter renames the file with the texts, its tab stays, and one Undo and one Redo go through all of it.
#[test]
fn rename_when_enter_is_pressed_should_rename_the_file_with_the_type() {
    // Arrange
    let mut shell = RenameShell::with_type_file(SAME).expect("the file opens");
    shell.type_name("Hamper");
    let before = shell.file_state(CommandOrigin::User);

    // Act
    shell.press("enter");

    // Assert
    let (cart, hamper) = (shell.file("Cart.cs"), shell.file("Hamper.cs"));
    assert_eq!(before, same(true, true, "Hamper.cs"));
    assert_eq!((cart.exists(), fs::read_to_string(&hamper).ok().as_deref()), (false, Some(CART)), "the document is not saved");
    assert!(hamper_in(&shell.renaming, "Hamper.cs") && shell.state().is_null());
    assert_eq!(shell.renaming.fixture.selection(), (12, 12), "the caret is behind the new name");
    shell.press("ctrl-z");
    assert_eq!((cart.exists(), hamper.exists(), shell.renaming.is_untouched()), (true, false, true), "{}", status_bar(&shell.renaming.fixture));
    shell.press("ctrl-y");
    assert_eq!((cart.exists(), hamper.exists()), (false, true), "{}", status_bar(&shell.renaming.fixture));
    assert!(hamper_in(&shell.renaming, "Hamper.cs"));
}

/// Covers RENAME-004 and RENAME-037: an Enter before anything is known waits until it is known too whether the file can have the name.
#[test]
fn rename_when_enter_comes_before_the_answers_should_rename_the_file_too() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    shell.press("f2");
    shell.type_text("Hamper");

    // Act
    shell.press("enter");
    shell.answer(0, "Hamper", Vec::new());
    shell.answer_type(SAME);

    // Assert
    assert_eq!((shell.file("Cart.cs").exists(), shell.file("Hamper.cs").exists()), (false, true));
}

/// Covers RENAME-010, RENAME-036 and RENAME-037: a click, and Space after Tab, take the check box away and bring it back without asking for the places again,
/// and Enter leaves the name of the file when it is off.
#[test]
fn rename_when_the_check_box_is_switched_off_should_leave_the_name_of_the_file() {
    for is_click in [true, false] {
        // Arrange
        let mut shell = RenameShell::with_type_file(SAME).expect("the file opens");
        shell.type_name("Hamper");
        let press = |pressed: &mut RenameShell, keys: &str| if is_click { pressed.click_file() } else { pressed.press(keys) };

        // Act
        press(&mut shell, "shift-tab space");
        let off = shell.file_state(CommandOrigin::User);
        press(&mut shell, "space");
        let on = shell.file_state(CommandOrigin::User);
        press(&mut shell, "space");
        shell.press("enter");

        // Assert
        assert_eq!((off, on), (same(false, true, "Hamper.cs"), same(true, true, "Hamper.cs")), "is click: {is_click}");
        assert_eq!(shell.renaming.service.rename_places_calls().len(), 1, "is click: {is_click}");
        assert_eq!((shell.file("Cart.cs").exists(), shell.file("Hamper.cs").exists()), (true, false), "is click: {is_click}");
        assert!(hamper_in(&shell.renaming, "Cart.cs"), "is click: {is_click}");
    }
}

/// Covers RENAME-021 and RENAME-037: the check box is off and disabled for each name that the file cannot have, only for as long as that name is there, and is
/// then as the user left it. Enter renames the type alone meanwhile.
#[test]
fn rename_when_the_file_cannot_have_the_name_should_disable_the_check_box() {
    for is_left_on in [true, false] {
        // Arrange
        let mut shell = RenameShell::with_type_file(SAME).expect("the file opens");
        fs::write(shell.file("Hamper.cs"), "theirs").expect("the file can be written");
        fs::create_dir_all(shell.file("Crate.cs")).expect("the folder can be made");
        if !is_left_on {
            shell.click_file();
        }

        // Act
        let states = ["Hamper", "Crate", "Con", "cart", "Box"].map(|name| {
            shell.run_for(CommandOrigin::User, "edit.set-new-name", &[("name", name)]);
            shell.file_state(CommandOrigin::User)
        });
        shell.run_for(CommandOrigin::User, "edit.set-new-name", &[("name", "Hamper")]);
        shell.rest();
        shell.answer(shell.renaming.service.rename_calls().len().saturating_sub(1), "Hamper", Vec::new());
        shell.click_file();
        shell.press("enter");

        // Assert
        let taken = |name: &str| same(false, false, name);
        let free = |name: &str| same(is_left_on, true, name);
        assert_eq!(states, [taken("Hamper.cs"), taken("Crate.cs"), taken("Con.cs"), free("cart.cs"), free("Box.cs")], "is left on: {is_left_on}");
        assert_eq!(fs::read_to_string(shell.file("Hamper.cs")).ok().as_deref(), Some("theirs"));
        assert!(hamper_in(&shell.renaming, "Cart.cs"), "is left on: {is_left_on}: {}", status_bar(&shell.renaming.fixture));
    }
}

/// Covers RENAME-032 and RENAME-037: what has come in the way since the name was looked at stops all of it, the box stays with the check box off, and the next
/// Enter renames the type alone.
#[test]
fn rename_when_the_name_is_taken_since_should_change_nothing_and_say_so() {
    // Arrange
    let mut shell = RenameShell::with_type_file(SAME).expect("the file opens");
    shell.type_name("Hamper");
    fs::write(shell.file("Hamper.cs"), "theirs").expect("the file can be written");

    // Act
    shell.press("enter");
    let (status, is_untouched) = (status_bar(&shell.renaming.fixture), shell.renaming.is_untouched());
    shell.answer_type(SAME);
    let after = shell.file_state(CommandOrigin::User);
    shell.press("enter");
    shell.answer(1, "Hamper", Vec::new());

    // Assert
    assert_eq!((status.as_str(), is_untouched), ("Nothing was renamed: 'Hamper.cs' already exists.", true));
    assert_eq!(after, same(false, false, "Hamper.cs"));
    assert_eq!(fs::read_to_string(shell.file("Hamper.cs")).ok().as_deref(), Some("theirs"));
    assert!(hamper_in(&shell.renaming, "Cart.cs"));
}

/// Covers RENAME-037 and FILEOP-091: a project that names the file in an entry of its own keeps the name, in the box and for a command that insists.
#[test]
fn rename_when_a_project_names_the_file_should_leave_its_name() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    let folder = shell.renaming.cart.parent().expect("the file is in a folder").to_path_buf();
    let load = one_project_load(&folder, &["Cart.cs"]);
    let entry = r#"<Project Sdk="Microsoft.NET.Sdk"><ItemGroup><Compile Update="Cart.cs" Link="Shown.cs" /></ItemGroup></Project>"#;
    fs::write(shell.file("Shop.csproj"), entry).expect("the project can be written");
    shell.renaming.fixture.context.update(|app| {
        let solution = SolutionService::main(app).expect("the shell has a solution service");
        solution.update(app, |service, context| service.open_load(load, context));
    });
    shell.draw();

    // Act
    shell.press("f2");
    shell.answer_type(SAME);
    let state = shell.file_state(CommandOrigin::User);
    let outcome = shell.run_for(CommandOrigin::User, SET_OPTIONS, &[("renameFile", "true")]);

    // Assert
    let message = "A project names 'Cart.cs' in an entry of its own, which Rustide cannot change yet.".to_owned();
    assert_eq!((state, outcome), (same(false, false, "Cart.cs"), CommandOutcome::Failed { message }));
}

/// Covers RENAME-023 and RENAME-037: without `renameFile` the file is renamed where the check box would be on, `false` leaves it, and `true` fails with the
/// reason where the box would be disabled, and nothing is renamed.
#[test]
fn rename_when_a_name_is_given_should_rename_the_file_as_the_argument_says() {
    let cases = [
        (None, SAME, false, Ok("Hamper.cs")),
        (Some("true"), SAME, false, Ok("Hamper.cs")),
        (Some("false"), SAME, false, Ok("Cart.cs")),
        (None, SAME, true, Ok("Cart.cs")),
        (None, DIFFERENT, false, Ok("Cart.cs")),
        (None, None, false, Ok("Cart.cs")),
        (Some("false"), None, false, Ok("Cart.cs")),
        (Some("true"), SAME, true, Err("Nothing was renamed: 'Hamper.cs' already exists.")),
        (Some("true"), DIFFERENT, false, Err("Nothing was renamed: the file has another name than the type.")),
        (Some("true"), None, false, Err("Nothing was renamed: only a type has a file that is renamed with it.")),
    ];
    for (rename_file, type_file, is_taken, expected) in cases {
        // Arrange
        let renaming = Renaming::new().expect("the file opens");
        let hamper = renaming.cart.with_file_name("Hamper.cs");
        if is_taken {
            fs::write(&hamper, "theirs").expect("the file can be written");
        }

        // Act
        rename_at_once(&renaming, CommandOrigin::User, rename_file, type_file);

        // Assert
        let case = format!("{rename_file:?} {type_file:?} {is_taken}");
        match expected {
            Ok(name) => {
                assert!(hamper_in(&renaming, name), "{case}: {}", status_bar(&renaming.fixture));
                assert_eq!((renaming.cart.exists(), hamper.exists()), (name == "Cart.cs", name == "Hamper.cs" || is_taken), "{case}");
            }
            Err(message) => {
                assert_eq!((status_bar(&renaming.fixture).as_str(), renaming.is_untouched()), (message, true), "{case}");
            }
        }
    }
}

/// Covers RENAME-037: `renameFile` for the box, when it opens and afterwards, with the reason where the check box is disabled. `false` can always be said.
#[test]
fn set_rename_options_when_the_file_is_given_should_change_the_check_box_or_say_why_not() {
    // Arrange
    let mut shell = RenameShell::with_type_file(SAME).expect("the file opens");
    fs::write(shell.file("Hamper.cs"), "theirs").expect("the file can be written");
    let run = |ran: &mut RenameShell, value: &'static str| ran.run_for(CommandOrigin::User, SET_OPTIONS, &[("renameFile", value)]);

    // Act
    let off = (run(&mut shell, "false"), shell.file_state(CommandOrigin::User));
    let on = (run(&mut shell, "true"), shell.file_state(CommandOrigin::User));
    shell.type_text("Hamper");
    let taken = run(&mut shell, "true");
    let left = run(&mut shell, "false");
    shell.run_for(CommandOrigin::User, "edit.cancel-rename", &[]);
    shell.run_for(CommandOrigin::User, "edit.rename", &[("renameFile", "false")]);
    shell.answer_type(SAME);
    let opened_off = shell.file_state(CommandOrigin::User);
    shell.run_for(CommandOrigin::User, "edit.cancel-rename", &[]);
    shell.run_for(CommandOrigin::User, "edit.rename", &[]);
    shell.answer_type(DIFFERENT);
    let different = run(&mut shell, "true");

    // Assert
    let failed = |message: &str| CommandOutcome::Failed { message: message.to_owned() };
    assert_eq!(off, (CommandOutcome::Completed, same(false, true, "Cart.cs")));
    assert_eq!(on, (CommandOutcome::Completed, same(true, true, "Cart.cs")));
    assert_eq!((taken, left), (failed("'Hamper.cs' already exists."), CommandOutcome::Completed));
    assert_eq!(opened_off, same(false, true, "Cart.cs"));
    assert_eq!(different, failed("The file has another name than the type."));
}

/// Covers RENAME-034, RENAME-037 and FILEOP-211: an agent needs Rename and Move Files only when the file would really be renamed, and hears how to do without.
#[test]
fn rename_when_an_agent_would_rename_the_file_should_need_the_permission() {
    let missing = "With renameFile false the file keeps its name.";
    let cases = [
        ("without", None, false, false, None),
        ("with it", None, true, false, Some("Hamper.cs")),
        ("leaving the file", Some("false"), false, false, Some("Cart.cs")),
        ("where the name is taken", None, false, true, Some("Cart.cs")),
        ("insisting", Some("true"), false, false, None),
    ];
    for (case, rename_file, is_permitted, is_taken, expected) in cases {
        // Arrange
        let renaming = Renaming::new().expect("the file opens");
        let_agent_in(&renaming);
        if is_permitted {
            renaming.fixture.context.update(|app| switch_agent_permissions_on(app, &[RENAME_AND_MOVE_FILES.name]));
        }
        if is_taken {
            fs::write(renaming.cart.with_file_name("Hamper.cs"), "theirs").expect("the file can be written");
        }

        // Act
        let outcome = rename_at_once(&renaming, AGENT, rename_file, SAME);

        // Assert
        let (_, message) = end_of(&renaming, &outcome);
        if let Some(name) = expected {
            assert_eq!((message.as_str(), hamper_in(&renaming, name)), ("", true), "{case}");
        } else {
            assert!(message.contains(RENAME_AND_MOVE_FILES.name) && message.ends_with(missing), "{case}: {message}");
            assert!(renaming.is_untouched(), "{case}");
        }
    }
}

/// Covers RENAME-034 and RENAME-037: a document that a person has open outside the folders of the agent can be read by it, but nothing tells it whether a file
/// of the new name is there: not the state, not the command for the check box, and not a rename, whatever it is permitted.
#[test]
fn rename_when_the_file_is_outside_the_folders_of_an_agent_should_not_tell_whether_the_name_is_taken() {
    let mut told = Vec::new();
    for is_taken in [true, false] {
        // Arrange
        let mut shell = RenameShell::with_type_file(SAME).expect("the file opens");
        let other = TempDir::new().expect("a folder can be made");
        shell.renaming.fixture.context.update(|app| {
            switch_mcp(app, true);
            AgentFolders::give(app, AgentConnectionId::new(1), vec![FolderPlace::new(other.path()).follow()]);
            switch_agent_permissions_on(app, &[CHANGE_CLOSED_FILES.name, RENAME_AND_MOVE_FILES.name]);
        });
        if is_taken {
            fs::write(shell.file("Hamper.cs"), "theirs").expect("the file can be written");
        }
        shell.type_name("Hamper");

        // Act
        let state = shell.file_state(AGENT);
        let outcome = shell.run_for(AGENT, SET_OPTIONS, &[("renameFile", "true")]);
        let applied = shell.run_for(AGENT, "edit.apply-rename", &[]);

        // Assert
        assert_eq!(state, [json!("same"), Value::Null, Value::Null, Value::Null], "is taken: {is_taken}");
        assert!(shell.renaming.is_untouched());
        assert_eq!(fs::read_to_string(&shell.renaming.shelf).ok().as_deref(), Some(SHELF));
        told.push([outcome, applied]);
    }
    let refused = CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() };
    assert_eq!(told, [[refused.clone(), refused.clone()], [refused.clone(), refused]]);
}

/// Covers RENAME-034 and RENAME-037: where the new path leads out of the folders of the agent, it is not told so by the state, the check box cannot be turned
/// on, and a rename is refused as one of a file outside. A person is told that the name is taken.
#[test]
fn rename_when_the_new_path_leads_outside_should_be_refused_for_an_agent() {
    // Arrange
    let outside = TempDir::new().expect("a folder can be made");
    let mut shell = RenameShell::with_type_file(SAME).expect("the file opens");
    let_agent_in(&shell.renaming);
    link_folder(outside.path(), &shell.file("Hamper.cs")).expect("the link can be made");
    shell.type_name("Hamper");

    // Act
    let states = [CommandOrigin::User, AGENT].map(|origin| shell.file_state(origin));
    let outcomes = [CommandOrigin::User, AGENT].map(|origin| shell.run_for(origin, SET_OPTIONS, &[("renameFile", "true")]));
    let renaming = Renaming::new().expect("the file opens");
    let_agent_in(&renaming);
    link_folder(outside.path(), &renaming.cart.with_file_name("Hamper.cs")).expect("the link can be made");
    let refused = rename_at_once(&renaming, AGENT, None, SAME);

    // Assert
    let failed = |message: &str| CommandOutcome::Failed { message: message.to_owned() };
    assert_eq!(states, [same(false, false, "Hamper.cs"), [json!("same"), Value::Null, Value::Null, Value::Null]]);
    assert_eq!(outcomes, [failed("'Hamper.cs' already exists."), failed(OUTSIDE_REFUSAL)]);
    let (_, message) = end_of(&renaming, &refused);
    assert_eq!(message, "Nothing was renamed: 1 file that would change is outside the folders AI agents may use, or closed to them.");
    assert!(renaming.is_untouched());
}
