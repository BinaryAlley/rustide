//! Behavior tests for the page "Configure Startup Projects", driven by commands as automation does it, and by keys and the mouse in a window that the test
//! plays (specs/solution-explorer/references.md, REFS-040 to REFS-043, REFS-062, REFS-063 and REFS-065 to REFS-072).

use std::{collections::BTreeSet, fs};

use gpui::{AnyWindowHandle, Modifiers, VisualTestContext, px, size};
use rustide_commands::{AgentPermission, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    build_shell::BuildShell,
    startup_item::{SOLUTION, path_text, projects},
    status_bar::draw_and_find,
};

/// Opens the page.
const OPEN: &str = "solution-explorer.configure-startup-projects";
/// Turns one of the three choices on.
const SET_CHOICE: &str = "debug.set-startup-page-choice";
/// Chooses the single project.
const SET_PROJECT: &str = "debug.set-startup-page-project";
/// Says how the selected profile starts a project.
const SET_ACTION: &str = "debug.set-startup-page-action";
/// Selects a row.
const SELECT_ROW: &str = "debug.select-startup-page-row";
/// Moves the selected row.
const MOVE_ROW: &str = "debug.move-startup-page-row";
/// Deletes the selected profile.
const DELETE: &str = "debug.delete-startup-page-profile";
/// OK.
const CONFIRM: &str = "debug.confirm-startup-page";
/// Apply.
const APPLY: &str = "debug.apply-startup-page";
/// Cancel.
const CANCEL: &str = "debug.cancel-startup-page";
/// The file with the user's own profiles.
const OWN_FILE: &str = "Shop.slnLaunch.user";
/// The file with the profiles that are shared.
const SHARED_FILE: &str = "Shop.slnLaunch";
/// A profile of the user that starts Alpha.
const MINE: &str = r#"[{"Name":"Mine","Projects":[{"Path":"Alpha\\Alpha.csproj","Action":"Start"}]}]"#;
/// A shared profile that starts nothing.
const TEAM: &str = r#"[{"Name":"Team","Projects":[]}]"#;

/// Sets up a shell with the library Lib and the programs Zeta and Alpha, whose files of profiles hold `own` and `shared`, waits until both are read, and opens
/// the page.
///
/// # Errors
///
/// Returns what did not work.
fn page_with(own: &str, shared: &str) -> Result<BuildShell, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    for (name, text) in [(OWN_FILE, own), (SHARED_FILE, shared)] {
        if !text.is_empty() {
            fs::write(folder.path().join(name), text).map_err(|error| error.to_string())?;
        }
    }
    let shell = BuildShell::with_programs_in(folder, SOLUTION, &projects(), |options| options)?;
    let expected = [own, shared].iter().filter(|text| text.contains("\"Name\"")).count();
    let is_read = shell.wait_until_shown(|waiting| list(&waiting.state("debug.launch-profiles"), "profiles").len() >= expected);
    if !is_read {
        return Err(format!("the profiles are not read: {}", shell.state("debug.launch-profiles")));
    }
    done(&run(&shell, OPEN, &[]))?;
    Ok(shell)
}

/// Runs the command `id` with `arguments`.
fn run(shell: &BuildShell, id: &'static str, arguments: &[(&'static str, &str)]) -> CommandOutcome {
    shell.run_with(id, &arguments.iter().fold(CommandArguments::default(), |all, &(name, value)| all.with(name, value)))
}

/// Checks that `outcome` is no failure.
///
/// # Errors
///
/// Returns the outcome if it is one.
fn done(outcome: &CommandOutcome) -> Result<(), String> {
    if matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }) { Ok(()) } else { Err(format!("{outcome:?}")) }
}

/// Returns the state of the page.
fn page(shell: &BuildShell) -> Value {
    shell.state("debug.startup-page")
}

/// Returns the entries of the list `name` of `state`.
fn list(state: &Value, name: &str) -> Vec<Value> {
    state.get(name).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the names in the list of profiles of the page.
fn names(shell: &BuildShell) -> Vec<Value> {
    list(&page(shell), "profiles").iter().map(|profile| profile["name"].clone()).collect()
}

/// Returns the names and the actions in the table.
fn table(shell: &BuildShell) -> Vec<(String, String)> {
    let text = |row: &Value, name: &str| row[name].as_str().unwrap_or_default().to_owned();
    list(&page(shell), "rows").iter().map(|row| (text(row, "name"), text(row, "action"))).collect()
}

/// Waits until the page is not being written.
fn wait_until_written(shell: &BuildShell) -> bool {
    shell.wait_until_shown(|waiting| page(waiting).get("isWriting") != Some(&json!(true)))
}

/// Returns what the file `name` in the solution's folder holds, or nothing without one.
fn file(shell: &BuildShell, name: &str) -> String {
    fs::read_to_string(shell.path_of(name)).unwrap_or_default()
}

/// Returns the path of the project `name`, as commands take it.
fn project(shell: &BuildShell, name: &str) -> String {
    shell.path_of(&format!("{name}/{name}.csproj")).to_string_lossy().into_owned()
}

/// Runs the command `id` as an agent for whom the user has turned `permissions` on.
fn run_as_agent(shell: &BuildShell, id: &'static str, permissions: &[&'static AgentPermission]) -> CommandOutcome {
    let names: BTreeSet<&'static str> = permissions.iter().map(|permission| permission.name).collect();
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names, |agent_app| {
            CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), agent_app)
        })
    });
    shell.context.run_until_parked();
    outcome
}

/// Covers REFS-040 and REFS-070: the command is implemented, but there is nothing to configure without a solution.
#[test]
fn open_when_no_solution_is_open_should_be_disabled() {
    // Arrange
    let shell = page_with("", "").expect("the page opens");
    let was_open = page(&shell).is_object();

    // Act
    shell.close_solution();

    // Assert
    assert!(was_open);
    assert_eq!(page(&shell), Value::Null, "the page closes with its solution");
    assert!(!shell.is_enabled(OPEN));
    assert!(done(&run(&shell, OPEN, &[])).is_err());
}

/// Covers REFS-041, REFS-042, REFS-068 and REFS-071: the page begins with what is started, and shows every project, those that are started first.
#[test]
fn open_when_there_are_profiles_should_show_what_is_started_and_every_project() {
    // Act
    let shell = page_with(MINE, TEAM).expect("the page opens");

    // Assert
    let state = page(&shell);
    assert_eq!((&state["choice"], &state["singleProject"]["name"]), (&json!("single"), &json!("Zeta")));
    assert_eq!((names(&shell), &state["rowCount"]), (vec![json!("Team"), json!("Mine")], &json!(3)));
    assert_eq!((&state["hasChanges"], &state["canApply"], &state["canConfirm"]), (&json!(false), &json!(false), &json!(true)));
    assert_eq!(state["notImplemented"], json!(["Debug Target"]));
    assert!(done(&run(&shell, "debug.select-startup-page-profile", &[("profile", "Mine")])).is_err(), "the parts of a choice that is off are disabled");
    done(&run(&shell, SET_CHOICE, &[("choice", "multiple")])).expect("the choice can be turned on");
    done(&run(&shell, "debug.select-startup-page-profile", &[("profile", "Mine")])).expect("the profile can be selected");
    let expected = [("Alpha", "start"), ("Lib", "none"), ("Zeta", "none")].map(|(name, action)| (name.to_owned(), action.to_owned()));
    assert_eq!(table(&shell), expected);
}

/// Covers REFS-066: nothing is written while the page is a draft, and Cancel forgets all of it.
#[test]
fn cancel_when_much_was_changed_should_leave_everything_as_it_was() {
    // Arrange
    let shell = page_with(MINE, "").expect("the page opens");
    let before = shell.state("debug.launch-profiles");
    done(&run(&shell, SET_CHOICE, &[("choice", "multiple")])).expect("the choice can be turned on");
    done(&run(&shell, "debug.new-startup-page-profile", &[])).expect("a profile can be added");
    done(&run(&shell, "debug.share-startup-page-profile", &[("isShared", "true")])).expect("it can be shared");
    let has_changes = page(&shell)["hasChanges"].clone();

    // Act
    let cancelled = run(&shell, CANCEL, &[]);

    // Assert
    assert_eq!((has_changes, cancelled, page(&shell)), (json!(true), CommandOutcome::Completed, Value::Null));
    assert_eq!((file(&shell, OWN_FILE).as_str(), file(&shell, SHARED_FILE).as_str()), (MINE, ""));
    assert_eq!(shell.state("debug.launch-profiles"), before);
}

/// Covers REFS-062, REFS-067 and REFS-068: OK writes everything, starts the profile from then on, and closes the page.
#[test]
fn confirm_when_a_profile_was_made_should_write_it_and_make_it_the_startup_choice() {
    // Arrange
    let shell = page_with("", "").expect("the page opens");
    let (alpha, zeta) = (project(&shell, "Alpha"), project(&shell, "Zeta"));
    let steps: [(&'static str, &[(&'static str, &str)]); 7] = [
        (SET_CHOICE, &[("choice", "multiple")]),
        ("debug.rename-startup-page-profile", &[("newName", "Both")]),
        ("debug.share-startup-page-profile", &[("isShared", "true")]),
        (SET_ACTION, &[("project", &zeta), ("action", "start")]),
        (SET_ACTION, &[("project", &alpha), ("action", "start-without-debugging")]),
        (SELECT_ROW, &[("project", &alpha)]),
        (MOVE_ROW, &[("direction", "up")]),
    ];
    for (command, arguments) in steps {
        done(&run(&shell, command, arguments)).expect("the draft can be changed");
    }

    // Act
    let confirmed = run(&shell, CONFIRM, &[]);
    let is_closed = shell.wait_until_shown(|waiting| page(waiting).is_null());

    // Assert
    assert!(matches!(confirmed, CommandOutcome::Started { .. }) && is_closed, "{confirmed:?} {}", page(&shell));
    let written: Value = serde_json::from_str(&file(&shell, SHARED_FILE)).expect("the file is JSON");
    let expected = json!([{ "Name": "Both", "Projects": [
        { "Path": "Alpha\\Alpha.csproj", "Action": "StartWithoutDebugging" },
        { "Path": "Zeta\\Zeta.csproj", "Action": "Start" },
    ] }]);
    assert_eq!(written, expected);
    assert!(shell.wait_until_shown(|waiting| waiting.state("debug.launch-profiles")["chosenProfile"]["name"] == json!("Both")));
}

/// Covers REFS-066, REFS-067 and STARTBAR-010: without a change of a file, Apply acts at once and the page stays open.
#[test]
fn apply_when_only_the_choice_changed_should_start_that_project_from_now_on() {
    // Arrange
    let shell = page_with(MINE, "").expect("the page opens");
    let alpha = project(&shell, "Alpha");
    done(&run(&shell, SET_PROJECT, &[("project", &alpha)])).expect("the project can be chosen");
    let could_apply = shell.is_enabled(APPLY);

    // Act
    let applied = run(&shell, APPLY, &[]);

    // Assert
    assert_eq!((could_apply, applied), (true, CommandOutcome::Completed));
    let state = page(&shell);
    assert_eq!((&state["singleProject"]["path"], &state["hasChanges"]), (&path_text(&shell, "Alpha/Alpha.csproj"), &json!(false)));
    assert!(!shell.is_enabled(APPLY));
    assert_eq!(file(&shell, OWN_FILE), MINE);
    assert!(shell.state("debug.startup-items").to_string().contains("Alpha"));
}

/// Covers REFS-062 and REFS-067: what others wrote meanwhile stays, and the page's changes are made to it.
#[test]
fn apply_when_others_added_a_profile_meanwhile_should_keep_both() {
    // Arrange
    let shell = page_with(MINE, "").expect("the page opens");
    done(&run(&shell, SET_CHOICE, &[("choice", "multiple")])).expect("the choice can be turned on");
    done(&run(&shell, SET_ACTION, &[("project", &project(&shell, "Zeta")), ("action", "start")])).expect("the action can be set");
    let theirs = MINE.replacen('[', r#"[{"Name":"Theirs","Projects":[]},"#, 1);
    fs::write(shell.path_of(OWN_FILE), theirs).expect("the file can be written");

    // Act
    done(&run(&shell, APPLY, &[])).expect("the page can be written");
    let is_written = wait_until_written(&shell);

    // Assert
    let written = file(&shell, OWN_FILE);
    assert!(is_written && written.contains("Theirs") && written.contains("Zeta"), "{written} {}", page(&shell));
    assert!(shell.wait_until_shown(|waiting| names(waiting) == [json!("Theirs"), json!("Mine")]), "{}", page(&shell));
}

/// Covers REFS-067: when a change does not fit any more, nothing is written, and the page says why and stays as it was.
#[test]
fn confirm_when_the_profile_is_gone_should_write_nothing_and_say_why() {
    // Arrange
    let shell = page_with(MINE, TEAM).expect("the page opens");
    done(&run(&shell, SET_CHOICE, &[("choice", "multiple")])).expect("the choice can be turned on");
    done(&run(&shell, "debug.rename-startup-page-profile", &[("newName", "Crew")])).expect("the shared profile can be renamed");
    done(&run(&shell, "debug.select-startup-page-profile", &[("profile", "Mine")])).expect("the profile can be selected");
    done(&run(&shell, SET_ACTION, &[("project", &project(&shell, "Zeta")), ("action", "start")])).expect("the action can be set");
    fs::write(shell.path_of(OWN_FILE), "[]").expect("the file can be written");

    // Act
    let confirmed = run(&shell, CONFIRM, &[]);
    let is_told = shell.wait_until_shown(|waiting| page(waiting)["message"].is_string() && page(waiting)["isWriting"] == json!(false));

    // Assert
    assert!(is_told, "{confirmed:?} {}", page(&shell));
    assert_eq!((file(&shell, SHARED_FILE).as_str(), file(&shell, OWN_FILE).as_str()), (TEAM, "[]"), "nothing is written, not even what fits");
    assert_eq!((names(&shell), &page(&shell)["hasChanges"]), (vec![json!("Crew"), json!("Mine")], &json!(true)));
    assert_eq!(shell.state("debug.launch-profiles")["choice"], json!("single"), "what is started did not change");
}

/// Covers REFS-061 and REFS-069: the page says which file is broken, and changes nothing in it.
#[test]
fn page_when_a_file_is_broken_should_say_so_and_leave_it_alone() {
    // Arrange
    let shell = page_with("[{", TEAM).expect("the page opens");
    done(&run(&shell, SET_CHOICE, &[("choice", "multiple")])).expect("the choice can be turned on");

    // Act
    let added = run(&shell, "debug.new-startup-page-profile", &[]);
    let renamed = run(&shell, "debug.rename-startup-page-profile", &[("newName", "Crew")]);
    done(&run(&shell, APPLY, &[])).expect("the other file can be written");
    let is_written = wait_until_written(&shell);

    // Assert
    assert!(done(&added).is_err() && done(&renamed).is_ok() && is_written, "{added:?} {renamed:?}");
    assert_eq!(list(&page(&shell), "fileProblems").len(), 1, "{}", page(&shell));
    assert!(file(&shell, SHARED_FILE).contains("Crew"));
    assert_eq!(file(&shell, OWN_FILE), "[{");
}

/// Covers REFS-065 and REFS-070: agents may work on the draft, need Run Programs to write it, and Delete Files too once a profile of a file is deleted in it.
#[test]
fn confirm_when_an_agent_lacks_a_permission_should_be_refused_with_its_name() {
    // Arrange
    let shell = page_with(MINE, "").expect("the page opens");
    let is_refused_for = |outcome: &CommandOutcome, permission: &AgentPermission| match outcome {
        CommandOutcome::Failed { message } => message.contains(permission.name),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => false,
    };
    done(&run(&shell, SET_CHOICE, &[("choice", "multiple")])).expect("the choice can be turned on");

    // Act
    let without_any = run_as_agent(&shell, CONFIRM, &[]);
    let deleted = run_as_agent(&shell, DELETE, &[]);
    done(&run(&shell, SET_CHOICE, &[("choice", "single")])).expect("the choice can be turned on");
    let without_deleting = run_as_agent(&shell, CONFIRM, &[&RUN_PROGRAMS]);
    let still_there = file(&shell, OWN_FILE);
    let with_both = run_as_agent(&shell, CONFIRM, &[&RUN_PROGRAMS, &DELETE_FILES]);

    // Assert
    assert!(is_refused_for(&without_any, &RUN_PROGRAMS), "{without_any:?}");
    assert_eq!((deleted, still_there.as_str()), (CommandOutcome::Completed, MINE));
    assert!(is_refused_for(&without_deleting, &DELETE_FILES), "{without_deleting:?}");
    assert!(matches!(with_both, CommandOutcome::Started { .. }), "{with_both:?}");
}

/// Covers REFS-069: while a build runs the draft can be changed but not written, and the page says why.
#[test]
fn confirm_when_a_build_runs_should_be_disabled_until_it_has_ended() {
    // Arrange
    let shell = page_with(MINE, "").expect("the page opens");
    let mut build = shell.start_build().expect("the build starts");

    // Act
    let changed = run(&shell, SET_CHOICE, &[("choice", "multiple")]);
    let while_building = (shell.is_enabled(CONFIRM), page(&shell)["message"].is_string());
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
    let is_over = shell.wait_until_shown(|waiting| waiting.is_enabled(CONFIRM));

    // Assert
    assert_eq!((changed, while_building, is_over), (CommandOutcome::Completed, (false, true), true));
}

/// Opens the main window and the page in it, and returns the window of the page.
///
/// # Errors
///
/// Returns that the page has none.
fn page_window(shell: &mut BuildShell) -> Result<VisualTestContext, String> {
    done(&run(shell, CANCEL, &[]))?;
    let mut main = shell.open_window();
    let main_handle: AnyWindowHandle = main.update(|window, _| window.window_handle());
    done(&run(shell, OPEN, &[]))?;
    shell.context.run_until_parked();
    let handle = shell.context.windows().into_iter().find(|handle| *handle != main_handle).ok_or_else(|| "the page has no window".to_owned())?;
    let mut window = VisualTestContext::from_window(handle, &shell.context);
    draw_and_find(&mut window, [CANCEL]);
    Ok(window)
}

/// Presses `keys` in `window`.
fn press(window: &mut VisualTestContext, keys: &str) {
    window.simulate_keystrokes(keys);
    window.run_until_parked();
    draw_and_find(window, [CANCEL]);
}

/// Presses `key` in `window`, which closes it.
fn press_to_close(window: &mut VisualTestContext, key: &str) {
    window.simulate_keystrokes(key);
    window.run_until_parked();
}

/// Covers REFS-063 and REFS-072: the page works with the keyboard alone: choosing, renaming with F2, moving a row, its action, and OK.
#[test]
fn keys_when_only_the_keyboard_is_used_should_make_a_profile_and_write_it() {
    // Arrange
    let mut shell = page_with(MINE, "").expect("the page opens");
    let mut window = page_window(&mut shell).expect("the page has a window");

    // Act
    press(&mut window, "tab tab space");
    let is_multiple = page(&shell)["choice"] == json!("multiple");
    press(&mut window, "tab tab tab tab tab f2");
    let is_renaming = page(&shell)["renaming"].is_object();
    window.simulate_input("Crew");
    press(&mut window, "enter");
    let after_renaming = (names(&shell), page(&shell)["renaming"].clone());
    press(&mut window, "tab down down alt-up space");
    let moved = table(&shell);
    press_to_close(&mut window, "enter");
    let is_closed = shell.wait_until_shown(|waiting| page(waiting).is_null());

    // Assert
    assert!(is_multiple && is_renaming, "{}", page(&shell));
    assert_eq!(after_renaming, (vec![json!("Crew")], Value::Null));
    let expected = [("Lib", "start"), ("Alpha", "start"), ("Zeta", "none")].map(|(name, action)| (name.to_owned(), action.to_owned()));
    assert_eq!(moved, expected);
    assert!(is_closed && file(&shell, OWN_FILE).contains("Crew"), "{}", file(&shell, OWN_FILE));
}

/// Covers REFS-063 and REFS-072: Esc gives only the renaming up at first, and then the page.
#[test]
fn escape_when_a_name_is_typed_should_give_the_renaming_up_before_the_page() {
    // Arrange
    let mut shell = page_with(MINE, "").expect("the page opens");
    let mut window = page_window(&mut shell).expect("the page has a window");
    done(&run(&shell, SET_CHOICE, &[("choice", "multiple")])).expect("the choice can be turned on");
    done(&run(&shell, "debug.rename-startup-page-profile", &[])).expect("the renaming begins");
    draw_and_find(&mut window, [CANCEL]);
    window.simulate_input("Crew");

    // Act
    press(&mut window, "escape");
    let after_first = (names(&shell), page(&shell)["renaming"].clone());
    press_to_close(&mut window, "escape");

    // Assert
    assert_eq!((after_first, page(&shell)), ((vec![json!("Mine")], Value::Null), Value::Null));
    assert_eq!(file(&shell, OWN_FILE), MINE);
}

/// Covers REFS-041, REFS-068 and REFS-072: the mouse turns a choice on, opens the actions of a project and chooses one; the table draws only what is shown.
#[test]
fn clicks_when_an_action_is_chosen_from_its_list_should_change_that_project() {
    // Arrange
    let mut shell = page_with(MINE, "").expect("the page opens");
    let mut window = page_window(&mut shell).expect("the page has a window");
    let mut click = |selector: &'static str| {
        let [place] = draw_and_find(&mut window, [selector]);
        if let Some(bounds) = place {
            window.simulate_click(bounds.center(), Modifiers::none());
            window.run_until_parked();
        }
        place.is_some()
    };

    // Act
    let found = [click("startup-page-multiple"), click("startup-page-action-1"), click("startup-page-choice-2")];

    // Assert
    assert_eq!(found, [true; 3]);
    assert_eq!(table(&shell).get(1), Some(&("Lib".to_owned(), "start-without-debugging".to_owned())), "{}", page(&shell));
}

/// Covers REFS-068: of a long table only the rows in view are drawn, and in the smallest window the buttons are still inside it.
#[test]
fn table_when_the_solution_has_many_projects_should_draw_only_the_rows_in_view() {
    // Arrange
    let names: Vec<String> = (0..200).map(|number| format!("P{number}/P{number}.csproj")).collect();
    let rows: Vec<String> = names.iter().map(|name| format!("  <Project Path=\"{name}\" />")).collect();
    let many: Vec<_> = names.iter().map(|name| (name.as_str(), None)).collect();
    let folder = tempfile::tempdir().expect("a folder can be made");
    let mut shell = BuildShell::with_programs_in(folder, &format!("<Solution>\n{}\n</Solution>\n", rows.join("\n")), &many, |options| options)
        .expect("the shell can be set up");
    done(&run(&shell, OPEN, &[])).expect("the page opens");
    let mut window = page_window(&mut shell).expect("the page has a window");
    shell.wait_until_shown(|waiting| done(&run(waiting, SET_CHOICE, &[("choice", "multiple")])).is_ok());

    // Act
    window.simulate_resize(size(px(560.0), px(360.0)));
    let [first, last, ok] = draw_and_find(&mut window, ["startup-page-row-0", "startup-page-row-199", "startup-page-ok"]);

    // Assert
    assert_eq!((&page(&shell)["rowCount"], first.is_some(), last.is_some()), (&json!(200), true, false));
    assert!(ok.is_some_and(|bounds| bounds.right() <= px(560.0) && bounds.bottom() <= px(360.0)), "{ok:?}");
}

/// Covers REFS-066: a page that is open when its solution is opened anew, or another one, closes instead of writing into the wrong files.
#[test]
fn page_when_its_solution_is_closed_and_opened_again_should_be_closed() {
    // Arrange
    let shell = page_with(MINE, "").expect("the page opens");
    done(&run(&shell, SET_CHOICE, &[("choice", "multiple")])).expect("the choice can be turned on");
    done(&run(&shell, DELETE, &[])).expect("the profile can be deleted");

    // Act
    shell.close_solution();
    shell.open_solution().expect("the solution opens again");

    // Assert
    assert_eq!(page(&shell), Value::Null);
    assert_eq!(file(&shell, OWN_FILE), MINE);
}
