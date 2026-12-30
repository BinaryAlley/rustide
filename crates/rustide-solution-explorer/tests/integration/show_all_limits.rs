//! Integration tests for the limits of Show All Files, Exclude From Project and Include In Project (specs/solution-explorer/toolbar.md, SETOOL-008 and
//! SETOOL-024; specs/solution-explorer/file-operations.md, FILEOP-094, FILEOP-096 and FILEOP-210 to FILEOP-217, with ADR 0006): what an agent may switch,
//! change and answer, what it reads of files outside of its folders, and that a link that leads back does not make the tree endless.

use std::{collections::BTreeMap, fs, io, path::PathBuf};

use rustide_commands::CommandOutcome;
use rustide_testkit::link_folder;
use rustide_user_interface::{
    DELETE_FILES, DISCARD_UNSAVED_WORK, OPEN_SOLUTIONS, OUTSIDE_REFUSAL, RENAME_AND_MOVE_FILES,
    fixtures::{expect_other_threads, switch_agent_permissions_off, switch_mcp},
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    deleting_items::{answer, question},
    deletion_limits::{ANSWER_QUESTION, CUSTOMER, Desk, LINKED, LINKED_FILE, SECRET, SECRET_FILE, SECRET_FOLDER, STATES, tells_a_secret},
    file_shell::FileShell,
    paste_limits::add_texts_in,
    reference_shell::{ReferenceShell, failed_message},
    search_shell::rows_of,
    selecting_several::SELECT_NODES,
    showing_all_files::SHOW_ALL_FILES,
};

/// The command that takes items out of their project.
const EXCLUDE: &str = "solution-explorer.exclude-from-project";

/// The command that brings them in again.
const INCLUDE: &str = "solution-explorer.include-in-project";

/// The command that expands a row.
const EXPAND_NODE: &str = "solution-explorer.expand-node";

/// The state of the tree.
const TREE: &str = "solution-explorer.tree";

/// The project in the folder of the solution that takes in every file of its folder.
const LIBRARY: &str = "Sample.Library";

/// The beginning of the names of everything outside of the agent's folders that no project includes. No sentence of Rustide has this word in it.
const UNLISTED: &str = "Okapi";

/// A file in the project outside that the project does not include.
const UNLISTED_FILE: &str = "Zanzibar/OkapiLoose.cs";

/// A folder there, with one file in it.
const UNLISTED_FOLDER: &str = "Zanzibar/OkapiFolder";

/// A file in the folder of [`LIBRARY`] that the project does not include.
const LOOSE: &str = "Sample.Library/Loose.cs";

/// A link in the folder of [`LIBRARY`] that the project does not include, and that leads outside.
const DETOUR: &str = "Sample.Library/Detour";

/// A project whose folder is a link in the folder of the solution that leads outside.
const TUNNEL: &str = "Tunnel";

/// Every permission that could matter here.
const ALL_PERMISSIONS: [&str; 4] = [RENAME_AND_MOVE_FILES.name, DELETE_FILES.name, DISCARD_UNSAVED_WORK.name, OPEN_SOLUTIONS.name];

/// The files of [`Desk`], inside and outside of the agent's folders, with more files that no project includes.
struct ShownDesk {
    /// The files and the shell.
    desk: Desk,
}

impl ShownDesk {
    /// Sets everything up. No project shows all files yet.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the files could not be set up.
    fn new() -> Result<Self, String> {
        let shown = Self { desk: Desk::new()? };
        // They come after the projects were read, so that these do not have them.
        shown.write_files().map_err(|error| error.to_string())?;
        // The folders of the projects are followed, which has a thread of the system.
        expect_other_threads(&shown.desk.shell.files.shell.context);
        Ok(shown)
    }

    /// Writes the files that no project includes, and the link.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    fn write_files(&self) -> io::Result<()> {
        let outside = self.desk.elsewhere.path();
        for folder in [UNLISTED_FOLDER, "OkapiPlace"] {
            fs::create_dir_all(outside.join(folder))?;
        }
        for file in [UNLISTED_FILE, "Zanzibar/OkapiFolder/OkapiInside.cs", "Behind/OkapiBehind.cs", "OkapiPlace/OkapiThere.cs"] {
            fs::write(outside.join(file), "")?;
        }
        fs::write(self.desk.shell.files.files.path(LOOSE), "")?;
        link_folder(&outside.join("OkapiPlace"), &self.desk.shell.files.files.path(DETOUR))
    }

    /// Selects the rows of `places` as a person.
    fn select(&self, places: &[&str]) {
        self.desk.shell.run(SELECT_NODES, &[("nodes", &self.desk.keys(places))]);
    }

    /// Expands the rows of `places` as a person.
    fn expand(&self, places: &[&str]) {
        for place in places {
            self.desk.shell.run(EXPAND_NODE, &[("node", &self.desk.keys(&[place]))]);
        }
    }

    /// Lets the projects `places` show all files, as a person, and expands them.
    fn show(&self, places: &[&str]) {
        self.select(places);
        self.desk.shell.run(SHOW_ALL_FILES, &[]);
        self.expand(places);
    }

    /// Runs the command `id` for `places` as a person.
    fn run(&self, id: &'static str, places: &[&str]) -> CommandOutcome {
        self.desk.shell.run(id, &[("nodes", &self.desk.keys(places))])
    }

    /// Runs the command `id` for `places` as an agent. The permissions `names` are on until it has ended.
    fn run_as_an_agent(&self, names: &[&'static str], id: &'static str, places: &[&str]) -> CommandOutcome {
        self.desk.shell.run_as_an_agent_with(names, id, &[("nodes", &self.desk.keys(places))])
    }

    /// Gives the open question the answer `save` as an agent with the permissions `names`.
    fn save_as_an_agent(&self, names: &[&'static str]) -> CommandOutcome {
        self.desk.shell.run_as_an_agent_with(names, ANSWER_QUESTION, &[("question", &self.desk.number()), ("answer", "save")])
    }

    /// Opens the project file at `path` and gives it a comment that is not saved.
    fn edit_project(&self, path: &PathBuf) {
        let text = fs::read_to_string(path).unwrap_or_default().replacen("<Project>", "<Project><!-- edited -->", 1);
        let name = path.to_string_lossy().into_owned();
        self.desk.shell.run("file.open-file", &[("path", &name)]);
        self.desk.shell.files.shell.edit(&name, &text);
    }

    /// Returns the path of the file of the project [`SECRET`].
    fn secret_project(&self) -> PathBuf {
        self.desk.elsewhere.path().join(SECRET).join("Zanzibar.csproj")
    }

    /// Returns the text of every file inside and outside of the solution's folder, by its path.
    fn texts(&self) -> BTreeMap<PathBuf, String> {
        let mut texts = BTreeMap::new();
        for folder in [self.desk.shell.files.files.path("").as_path(), self.desk.elsewhere.path()] {
            add_texts_in(folder, &mut texts);
        }
        texts
    }

    /// Returns why the command that ended with `outcome` did nothing: what it says itself, or how the operation ended that it has started.
    fn reason(&self, outcome: &CommandOutcome) -> String {
        if matches!(outcome, CommandOutcome::Started { .. }) { self.desk.shell.failure() } else { failed_message(outcome).to_owned() }
    }

    /// Checks that none of the states tells an agent anything of what lies outside.
    ///
    /// # Panics
    ///
    /// Panics when one does, which makes the test fail.
    fn assert_nothing_is_told(&self, case: &str) {
        for name in STATES {
            let told = self.desk.shell.state_for_an_agent(name);
            assert!(!tells(&told), "case: {case}: {name}: {told}");
        }
    }
}

/// Returns whether `state` names anything that lies outside, whether a project includes it or not.
fn tells(state: &Value) -> bool {
    tells_a_secret(state) || state.to_string().contains(UNLISTED)
}

/// Returns the shell with the project [`TUNNEL`], which has a file that it does not include, and the folder outside that it leads to.
///
/// # Panics
///
/// Panics when that is not possible, which makes the test fail.
#[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
fn shell_with_tunnel() -> (ReferenceShell, TempDir) {
    let elsewhere = TempDir::new().expect("a temporary folder can be made");
    let target = elsewhere.path().join("OkapiPlace");
    fs::create_dir_all(&target).expect("the folder can be made");
    fs::write(target.join("OkapiLoose.cs"), "").expect("the file can be written");
    let shell = ReferenceShell::with_projects(|files| {
        link_folder(&target, &files.path(TUNNEL))?;
        Ok(vec![(files.project_path(TUNNEL), Vec::new())])
    });
    let made = shell.expect("the shell can be set up");
    expect_other_threads(&made.files.shell.context);
    (made, elsewhere)
}

/// Covers SETOOL-024 and FILEOP-217: a person shows all files of a project outside of the agent's folders, and selects one of them. An agent reads that there
/// are rows, each withheld without its key and its text, and no name anywhere in the state.
#[test]
fn show_all_files_when_a_person_shows_what_lies_outside_should_withhold_it_from_an_agent() {
    // Arrange
    let shown = ShownDesk::new().expect("the shell can be set up");

    // Act
    shown.show(&[SECRET]);
    shown.expand(&[UNLISTED_FOLDER]);
    shown.select(&[UNLISTED_FILE]);

    // Assert
    let (state, told) = (shown.desk.state(TREE), shown.desk.shell.state_for_an_agent(TREE));
    assert!(["OkapiLoose.cs", "OkapiFolder", "OkapiInside.cs"].iter().all(|name| state.to_string().contains(name)), "a person sees them: {state}");
    assert!(!told.to_string().contains(UNLISTED), "{told}");
    let (rows, told_rows) = (rows_of(&state), rows_of(&told));
    assert_eq!(rows.len(), told_rows.len(), "{told}");
    let excluded: Vec<&Value> = rows.iter().zip(&told_rows).filter(|(row, _)| row.get("isExcluded") == Some(&json!(true))).map(|(_, told)| told).collect();
    assert_eq!(excluded.len(), 3, "{state}");
    for row in excluded {
        assert_eq!(row.get("isWithheld"), Some(&json!(true)), "{row}");
        assert!(["key", "text"].iter().all(|name| row.get(name).is_none_or(Value::is_null)), "{row}");
    }
    shown.assert_nothing_is_told("shown");
}

/// Covers SETOOL-024, FILEOP-212 and FILEOP-217: in a project that an agent may use, whoever switched it, the agent reads what the project does not include,
/// but nothing of what a link leads to outside: not what is in a folder that the project includes through a link, and not what is behind another link.
#[test]
fn show_all_files_when_a_link_leads_outside_should_not_tell_an_agent_what_is_there() {
    for is_agent in [false, true] {
        // Arrange
        let shown = ShownDesk::new().expect("the shell can be set up");
        shown.select(&[LIBRARY]);

        // Act
        let outcome = if is_agent { shown.desk.shell.run_as_an_agent_with(&[], SHOW_ALL_FILES, &[]) } else { shown.desk.shell.run(SHOW_ALL_FILES, &[]) };
        shown.expand(&[LIBRARY, LINKED, DETOUR]);

        // Assert
        let told = shown.desk.shell.state_for_an_agent(TREE);
        let loose = rows_of(&told).into_iter().find(|row| row.get("text") == Some(&json!("Loose.cs"))).unwrap_or_default();
        let detour = shown.desk.shell.files.shell.row("Detour").unwrap_or_default();
        assert_eq!(outcome, CommandOutcome::Completed, "by an agent: {is_agent}");
        assert_eq!(loose.get("isExcluded"), Some(&json!(true)), "by an agent: {is_agent}: the agent may use this one: {told}");
        assert_eq!(detour.get("expansion"), Some(&json!("none")), "by an agent: {is_agent}: a link is not opened: {detour}");
        assert!(!told.to_string().contains(UNLISTED), "by an agent: {is_agent}: {told}");
        shown.assert_nothing_is_told("behind a link");
    }
}

/// Covers SETOOL-024 and MCPOPTIONS-059: an agent switches Show All Files neither on nor off for a project outside of its folders, also when it is one of
/// several, and then for none of them.
#[test]
fn show_all_files_when_an_agent_switches_it_for_a_project_outside_should_be_refused() {
    let cases: [&[&str]; 5] = [&[SECRET], &[SECRET_FILE], &[LIBRARY, SECRET], &[SECRET, LIBRARY], &[CUSTOMER, SECRET_FOLDER]];
    for (places, is_on) in cases.into_iter().flat_map(|places| [(places, false), (places, true)]) {
        // Arrange
        let case = format!("{places:?}, on before: {is_on}");
        let shown = ShownDesk::new().expect("the shell can be set up");
        if is_on {
            shown.show(&[LIBRARY, SECRET]);
        }
        shown.expand(&[LIBRARY, SECRET]);
        shown.select(places);
        let before = shown.desk.shell.files.shell.rows();

        // Act
        let outcome = shown.desk.shell.run_as_an_agent_with(&ALL_PERMISSIONS, SHOW_ALL_FILES, &[]);

        // Assert
        assert_eq!(before.iter().any(|row| row.contains(UNLISTED)), is_on, "case: {case}: {before:?}");
        assert_eq!(failed_message(&outcome), OUTSIDE_REFUSAL, "case: {case}: {outcome:?}");
        assert_eq!(shown.desk.shell.files.shell.rows(), before, "case: {case}");
        shown.assert_nothing_is_told(&case);
    }
}

/// Covers SETOOL-024, FILEOP-096, FILEOP-212 and FILEOP-217: a project whose folder is a link that leads outside is outside, although its path is not. An
/// agent does not switch it, reads nothing of it when a person does, and includes nothing in it.
#[test]
fn commands_when_the_folder_of_the_project_leads_outside_should_do_nothing_for_an_agent() {
    // Arrange
    let (shell, elsewhere) = shell_with_tunnel();
    let project = elsewhere.path().join("OkapiPlace").join("Tunnel.csproj");
    let before = fs::read_to_string(&project).ok();
    let key = shell.files.key(TUNNEL);
    shell.run(SELECT_NODES, &[("nodes", &key)]);

    // Act
    let switched = shell.run_as_an_agent_with(&ALL_PERMISSIONS, SHOW_ALL_FILES, &[]);
    shell.run(EXPAND_NODE, &[("node", &key)]);
    let after_the_agent = shell.files.shell.row("OkapiLoose.cs");
    shell.run(SELECT_NODES, &[("nodes", &key)]);
    shell.run(SHOW_ALL_FILES, &[]);
    shell.run(EXPAND_NODE, &[("node", &key)]);
    let after_the_person = shell.files.shell.row("OkapiLoose.cs");
    let told = shell.state_for_an_agent(TREE);
    let included = shell.run_as_an_agent_with(&ALL_PERMISSIONS, INCLUDE, &[("node", &shell.files.key("Tunnel/OkapiLoose.cs"))]);

    // Assert
    assert_eq!(after_the_agent, None, "the agent has not switched it: {switched:?}");
    assert!(after_the_person.is_some(), "the person has");
    assert!(!told.to_string().contains(UNLISTED), "{told}");
    assert!(before.is_some() && fs::read_to_string(&project).ok() == before, "{included:?}");
    assert!(!shell.files.results().iter().any(|result| result == "succeeded"), "{included:?}");
    for name in STATES {
        let told_after = shell.state_for_an_agent(name);
        assert!(!told_after.to_string().contains(UNLISTED), "{name}: {told_after}");
    }
}

/// Covers FILEOP-096 and FILEOP-212: when one of the items lies outside of the agent's folders by its name, the command itself refuses, nobody is asked and no
/// project file is written, also not the one inside. The refusal names nothing.
#[test]
fn exclude_and_include_when_an_agent_names_what_lies_outside_should_refuse_all_of_it() {
    let cases: [(&'static str, &[&str]); 8] = [
        (EXCLUDE, &[SECRET_FILE]),
        (EXCLUDE, &[SECRET_FOLDER]),
        (EXCLUDE, &[CUSTOMER, SECRET_FILE]),
        (EXCLUDE, &[SECRET_FOLDER, CUSTOMER]),
        (INCLUDE, &[UNLISTED_FILE]),
        (INCLUDE, &[UNLISTED_FOLDER]),
        (INCLUDE, &[LOOSE, UNLISTED_FILE]),
        (INCLUDE, &[UNLISTED_FOLDER, LOOSE]),
    ];
    let shown = ShownDesk::new().expect("the shell can be set up");
    shown.show(&[LIBRARY, SECRET]);
    let before = shown.texts();
    for (id, places) in cases {
        // Act
        let outcome = shown.run_as_an_agent(&ALL_PERMISSIONS, id, places);

        // Assert
        let case = format!("{id} on {places:?}");
        assert_eq!(failed_message(&outcome), OUTSIDE_REFUSAL, "case: {case}: {outcome:?}");
        assert_eq!((question(&shown.desk.shell.files), shown.texts()), (Value::Null, before.clone()), "case: {case}");
        assert_eq!(shown.desk.shell.files.results(), Vec::<String>::new(), "case: {case}");
        shown.assert_nothing_is_told(&case);
    }
}

/// Covers FILEOP-096 and FILEOP-212: a file that a link leads to outside is not in the folders of the agent, which only the disk knows. The operation fails
/// with the reason, and the project file stays as it is, also when another item could be excluded.
#[test]
fn exclude_when_a_link_leads_an_agent_outside_should_fail_and_write_nothing() {
    let cases: [&[&str]; 2] = [&[LINKED_FILE], &[CUSTOMER, LINKED_FILE]];
    for places in cases {
        // Arrange
        let shown = ShownDesk::new().expect("the shell can be set up");
        let before = shown.texts();

        // Act
        let outcome = shown.run_as_an_agent(&ALL_PERMISSIONS, EXCLUDE, places);

        // Assert
        assert_eq!(shown.reason(&outcome), OUTSIDE_REFUSAL, "case: {places:?}: {outcome:?}");
        assert_eq!((question(&shown.desk.shell.files), shown.texts()), (Value::Null, before), "case: {places:?}");
    }
}

/// Covers FILEOP-210, FILEOP-211 and MCPOPTIONS-043: without Rename and Move Files an agent takes nothing out and brings nothing in, whatever else it may do,
/// and is told the name of that permission alone.
#[test]
fn exclude_and_include_when_an_agent_lacks_the_permission_should_name_it_and_write_nothing() {
    let others = [DELETE_FILES.name, DISCARD_UNSAVED_WORK.name, OPEN_SOLUTIONS.name];
    for (id, granted) in [(EXCLUDE, &[][..]), (EXCLUDE, &others[..]), (INCLUDE, &[][..]), (INCLUDE, &others[..])] {
        // Arrange
        let case = format!("{id} with {granted:?}");
        let shown = ShownDesk::new().expect("the shell can be set up");
        shown.show(&[LIBRARY]);
        if id == INCLUDE {
            shown.run(EXCLUDE, &[CUSTOMER]);
        }
        let (before, results) = (shown.texts(), shown.desk.shell.files.results());

        // Act
        let outcome = shown.run_as_an_agent(granted, id, &[CUSTOMER]);

        // Assert
        let message = failed_message(&outcome);
        assert!(message.contains(RENAME_AND_MOVE_FILES.name) && !others.iter().any(|name| message.contains(name)), "case: {case}: {outcome:?}");
        assert_eq!((shown.texts(), shown.desk.shell.files.results()), (before, results), "case: {case}");
    }
}

/// Covers FILEOP-211, FILEOP-212 and MCPOPTIONS-041: the permission, or MCP itself, is switched off right after the agent's command, before anything was done.
/// The operation fails with the reason, and the project file stays as it is.
#[test]
fn exclude_and_include_when_the_permission_goes_before_the_work_begins_should_fail_and_write_nothing() {
    for (id, is_mcp) in [(EXCLUDE, false), (EXCLUDE, true), (INCLUDE, false), (INCLUDE, true)] {
        // Arrange
        let case = format!("{id}, MCP itself: {is_mcp}");
        let shown = ShownDesk::new().expect("the shell can be set up");
        shown.show(&[LIBRARY]);
        if id == INCLUDE {
            shown.run(EXCLUDE, &[CUSTOMER]);
        }
        let before = shown.texts();
        let shell = &shown.desk.shell;
        shell.switch_on(&[RENAME_AND_MOVE_FILES.name]);

        // Act
        let outcome = shell.start_as_an_agent(id, &[("nodes", &shown.desk.keys(&[CUSTOMER]))]);
        let context = &shell.files.shell.context;
        context.update(|app| if is_mcp { switch_mcp(app, false) } else { switch_agent_permissions_off(app, &[RENAME_AND_MOVE_FILES.name]) });
        context.run_until_parked();

        // Assert
        let reason = if is_mcp { "MCP was switched off meanwhile" } else { RENAME_AND_MOVE_FILES.name };
        assert_eq!((shown.texts(), question(&shell.files)), (before, Value::Null), "case: {case}: {outcome:?}");
        assert_eq!(shell.files.results().last().map(String::as_str), Some("failed"), "case: {case}: {outcome:?}");
        assert!(shell.failure().contains(reason), "case: {case}: {}", shell.failure());
    }
}

/// Covers FILEOP-213 and FILEOP-217: a person takes a file outside of the agent's folders out of its project and brings it in again, which works, or fails
/// because the project file is write-protected. An agent reads that there was an operation and how it ended, but no name and no path. A person reads them.
#[test]
fn exclude_and_include_when_a_person_changes_a_project_outside_should_not_name_it_to_an_agent() {
    for (id, is_protected) in [(EXCLUDE, false), (EXCLUDE, true), (INCLUDE, false), (INCLUDE, true)] {
        // Arrange
        let case = format!("{id}, write-protected: {is_protected}");
        let shown = ShownDesk::new().expect("the shell can be set up");
        shown.show(&[SECRET]);
        if id == INCLUDE {
            shown.run(EXCLUDE, &[SECRET_FILE]);
        }
        let project = shown.secret_project();
        let usual = fs::metadata(&project).expect("the file is there").permissions();
        let mut protected = usual.clone();
        protected.set_readonly(is_protected);
        fs::set_permissions(&project, protected).expect("the file can be protected");

        // Act
        shown.run(id, &[SECRET_FILE]);
        fs::set_permissions(&project, usual).expect("the protection can be taken away");

        // Assert
        let (state, told) = (shown.desk.state(STATES[0]), shown.desk.shell.state_for_an_agent(STATES[0]));
        assert!(tells(&state), "case: {case}: a person reads the target: {state}");
        let last = shown.desk.shell.files.operations().len().saturating_sub(1);
        assert_eq!(shown.desk.shell.files.results().last().map(String::as_str), Some(if is_protected { "failed" } else { "succeeded" }), "case: {case}");
        for name in ["number", "kind", "result", "done", "total"] {
            let pointer = format!("/operations/{last}/{name}");
            let value = told.pointer(&pointer);
            assert!(value.is_some() && value == state.pointer(&pointer), "case: {case}: {name}: {told}");
        }
        shown.assert_nothing_is_told(&case);
    }
}

/// Covers FILEOP-217: a person's command on a file outside that does not fit it is refused at once. What the status bar says then names nothing to an agent.
#[test]
fn status_bar_when_a_command_of_a_person_outside_is_refused_at_once_should_not_name_it_to_an_agent() {
    // Arrange
    let shown = ShownDesk::new().expect("the shell can be set up");
    shown.show(&[SECRET]);
    for (id, place) in [(INCLUDE, SECRET_FILE), (EXCLUDE, UNLISTED_FILE), (EXCLUDE, SECRET)] {
        // Act
        let outcome = shown.run(id, &[place]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {id} on {place}: {outcome:?}");
        shown.assert_nothing_is_told(&format!("{id} on {place}"));
    }
}

/// Covers FILEOP-094, FILEOP-096, FILEOP-212, FILEOP-217 and QUESTION-070: a person is asked about unsaved edits in a project file outside of the agent's
/// folders. The agent reads that there is a question, but not about which file. Its answer Save is refused, whatever its permissions, and the question stays
/// for the person, whose answer counts.
#[test]
fn answer_question_when_the_project_file_with_unsaved_edits_lies_outside_should_leave_the_question_to_the_person() {
    // Arrange
    let shown = ShownDesk::new().expect("the shell can be set up");
    let project = shown.secret_project();
    shown.edit_project(&project);
    shown.run(EXCLUDE, &[SECRET_FILE]);
    let (asked, told) = (question(&shown.desk.shell.files), shown.desk.shell.state_for_an_agent("shell.question"));
    let (number, before) = (shown.desk.number(), shown.texts());

    // Act
    let refused = shown.save_as_an_agent(&ALL_PERMISSIONS);

    // Assert
    assert!(tells(&asked), "a person reads what it is about: {asked}");
    assert!(!tells(&told), "{told}");
    assert!(["id", "kind"].iter().all(|name| told.get(name).is_some_and(|value| !value.is_null() && Some(value) == asked.get(name))), "{told}");
    assert_eq!(failed_message(&refused), OUTSIDE_REFUSAL, "{refused:?}");
    assert_eq!((shown.desk.number(), shown.texts()), (number, before));
    answer(&shown.desk.shell.files, "save");
    let text = fs::read_to_string(&project).unwrap_or_default();
    assert!(text.contains("<!-- edited -->") && text.contains("Remove=\"Quagga.cs\""), "the answer of the person counts: {text}");
}

/// Covers FILEOP-096, FILEOP-211 and QUESTION-062: what follows from an answer counts too, so an agent without Rename and Move Files does not get a file out of
/// its project by answering Save to the question of a person.
#[test]
fn answer_question_when_an_agent_may_not_exclude_should_not_take_the_file_out_by_saving() {
    // Arrange
    let shown = ShownDesk::new().expect("the shell can be set up");
    let project = shown.desk.shell.files.files.project_path("Sample.Listing");
    shown.edit_project(&project);
    shown.run(EXCLUDE, &["Sample.Listing/Program.cs"]);
    let asked = shown.desk.number();

    // Act
    let outcome = shown.save_as_an_agent(&[]);

    // Assert
    let text = fs::read_to_string(&project).unwrap_or_default();
    assert!(!asked.is_empty(), "the person was asked");
    assert!(text.contains("<Compile Include=\"Program.cs\" />") && !text.contains("Remove="), "{outcome:?}: {text}");
}

/// Covers SETOOL-024: links that lead back to a folder above them, in the project's folder, in one that the project includes and in one that it does not, are
/// each one row that cannot be opened, so the tree ends.
#[test]
fn show_all_files_when_a_link_leads_back_to_a_folder_above_should_end() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    expect_other_threads(&files.shell.context);
    let links = [("Sample.Library/Loop", LIBRARY), ("Sample.Library/Models/Around", LIBRARY), ("Sample.Library/bin/Upward", "")];
    for (link, target) in links {
        link_folder(&files.files.path(target), &files.files.path(link)).expect("the link can be made");
    }
    files.shell.run(SELECT_NODES, &[("nodes", &files.key(LIBRARY))]);

    // Act
    files.shell.run(SHOW_ALL_FILES, &[]);
    files.shell.run("solution-explorer.expand-all-descendants", &[("node", &files.key(LIBRARY))]);
    for place in [LIBRARY, "Sample.Library/Models", "Sample.Library/bin", "Sample.Library/Loop", "Sample.Library/Models/Around", "Sample.Library/bin/Upward"] {
        files.shell.run(EXPAND_NODE, &[("node", &files.key(place))]);
    }

    // Assert
    let rows = files.shell.rows_in_parts_of(100);
    for name in ["Loop", "Around", "Upward"] {
        let found: Vec<&Value> = rows.iter().filter(|row| row.get("text") == Some(&json!(name))).collect();
        assert_eq!(found.len(), 1, "{name}: {rows:?}");
        assert!(found.iter().all(|row| row.get("expansion") == Some(&json!("none"))), "{name}: {found:?}");
    }
    let customers = rows.iter().filter(|row| row.get("text") == Some(&json!("Customer.cs"))).count();
    assert_eq!(customers, 1, "nothing is there a second time: {rows:?}");
}
