//! Integration tests for the limits of Delete and Remove (specs/solution-explorer/file-operations.md, FILEOP-056, FILEOP-057, FILEOP-170 and FILEOP-210 to
//! FILEOP-217, with ADR 0006): what an agent may delete and answer, what it reads of files outside of its folders, and that nothing goes that the question did
//! not show. Everything is deleted from temporary folders of the test, into a recycle bin in another one.

use std::{fs, io, path::PathBuf};

use rustide_commands::CommandOutcome;
use rustide_platform::{RecycleBin, fixtures::recycle_bin_in};
use rustide_testkit::link_folder;
use rustide_user_interface::{
    DELETE_FILES, DISCARD_UNSAVED_WORK, GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL, RecycleBinInUse, StateRegistry,
    fixtures::{switch_agent_permissions_off, switch_mcp},
    register_shell_states,
};
use serde_json::Value;
use tempfile::TempDir;

use crate::{
    deleting_items::{answer, question},
    file_shell::FileShell,
    reference_shell::{REMOVE, ReferenceShell, failed_message},
};

/// The command that deletes.
const DELETE: &str = "solution-explorer.delete";

/// The command that answers a question.
pub(crate) const ANSWER_QUESTION: &str = "window.answer-question";

/// The name of the project outside of the agent's folders. No sentence of Rustide has this word in it.
pub(crate) const SECRET: &str = "Zanzibar";

/// The beginning of the names of the file and the folder in that project. No sentence of Rustide has this word in it either.
const ITEM: &str = "Quagga";

/// The file in the project outside.
pub(crate) const SECRET_FILE: &str = "Zanzibar/Quagga.cs";

/// The folder in the project outside, with one file in it.
pub(crate) const SECRET_FOLDER: &str = "Zanzibar/Quaggas";

/// A file in the folder of the solution.
pub(crate) const CUSTOMER: &str = "Sample.Library/Models/Customer.cs";

/// A folder in the folder of the solution, which leads to another one by a link.
pub(crate) const LINKED: &str = "Sample.Library/Linked";

/// The file that is reached through [`LINKED`].
pub(crate) const LINKED_FILE: &str = "Sample.Library/Linked/Behind.cs";

/// A folder that has the data of Git somewhere below it.
const WITH_GIT: &str = "Sample.Library/Services";

/// A project in the folder of the solution that lists its files.
pub(crate) const LISTING: &str = "Sample.Listing";

/// Both permissions that deleting can need.
const ALL_PERMISSIONS: [&str; 2] = [DELETE_FILES.name, DISCARD_UNSAVED_WORK.name];

/// The states that tell of an operation when it is over.
pub(crate) const STATES: [&str; 2] = ["solution-explorer.file-operations", "shell.status-bar"];

/// The solution on the disk with the project [`SECRET`] outside of its folder, a link that leads outside, and a recycle bin of its own.
pub(crate) struct Desk {
    /// The shell with the files.
    pub(crate) shell: ReferenceShell,
    /// The folder with what lies outside of the solution's folder.
    pub(crate) elsewhere: TempDir,
    /// The folder with the recycle bin.
    pub(crate) bin_folder: TempDir,
}

impl Desk {
    /// Sets everything up. The projects [`LISTING`] and [`SECRET`] each link to a file of the other one's side, `Inward.cs` and `Outward.cs`.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the files could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let files = FileShell::loading(0)?;
        let elsewhere = TempDir::new().map_err(|error| error.to_string())?;
        let bin_folder = TempDir::new().map_err(|error| error.to_string())?;
        let desk = Self { shell: ReferenceShell { files }, elsewhere, bin_folder };
        desk.write_files().map_err(|error| error.to_string())?;
        let files = &desk.shell.files;
        files.files.read_solution();
        for project in ["Sample.Library", "Sample.Standard"] {
            files.files.evaluate_project(project);
        }
        files.files.evaluate_project_at(&files.files.project_path(LISTING), &[&desk.outward()]);
        files.files.evaluate_project_at(&desk.secret_project(), &[&desk.inward()]);
        files.files.finish();
        files.shell.context.run_until_parked();
        let solution = files.shell.solution.clone();
        files.shell.context.update(|app| register_shell_states(app, &solution)).map_err(str::to_owned)?;
        desk.use_bin(recycle_bin_in(&desk.bin_folder.path().join("Trash"), None));
        Ok(desk)
    }

    /// Writes the files, the link and the solution file.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    fn write_files(&self) -> io::Result<()> {
        let files = &self.shell.files.files;
        let outside = self.elsewhere.path();
        for folder in [outside.join(SECRET_FOLDER), outside.join("Behind"), files.path("shared"), files.path(WITH_GIT).join("Deep").join(".git")] {
            fs::create_dir_all(folder)?;
        }
        fs::write(outside.join(SECRET_FILE), "class Quagga;\n")?;
        fs::write(outside.join(SECRET_FOLDER).join("QuaggaInside.cs"), "")?;
        fs::write(outside.join("Behind").join("Behind.cs"), "class Behind;\n")?;
        fs::write(files.path(WITH_GIT).join("Deep").join(".git").join("config"), "")?;
        fs::write(self.outward(), "")?;
        fs::write(self.inward(), "")?;
        link_folder(&outside.join("Behind"), &files.path(LINKED))?;
        let project = |linked: PathBuf, others: &str| {
            format!("<Project>\n  <ItemGroup>\n    <Compile Include=\"{}\" />\n{others}  </ItemGroup>\n</Project>\n", linked.to_string_lossy())
        };
        fs::write(files.project_path(LISTING), project(self.outward(), "    <Compile Include=\"Program.cs\" />\n"))?;
        fs::write(self.secret_project(), project(self.inward(), ""))?;
        let paths = ["Sample.Library", LISTING, "Sample.Standard"].map(|name| files.project_path(name)).into_iter().chain([self.secret_project()]);
        let elements: String = paths.map(|path| format!("<Project Path=\"{}\" />", path.to_string_lossy())).collect();
        fs::write(files.path("SampleSolution.slnx"), format!("<Solution>{elements}</Solution>"))
    }

    /// Lets everything that is deleted from now on go to `bin`.
    fn use_bin(&self, bin: RecycleBin) {
        self.shell.files.shell.context.update(|app| RecycleBinInUse::set(app, bin));
    }

    /// Returns the path of the file of the project [`SECRET`].
    fn secret_project(&self) -> PathBuf {
        self.elsewhere.path().join(SECRET).join(format!("{SECRET}.csproj"))
    }

    /// Returns the path of the file outside to which [`LISTING`] links.
    fn outward(&self) -> PathBuf {
        self.elsewhere.path().join("Outward.cs")
    }

    /// Returns the path of the file in the folder of the solution to which [`SECRET`] links.
    fn inward(&self) -> PathBuf {
        self.shell.files.files.path("shared").join("Inward.cs")
    }

    /// Returns the keys of the nodes of `places`, as the commands take them.
    pub(crate) fn keys(&self, places: &[&str]) -> String {
        let project = format!("project|{}", self.secret_project().to_string_lossy());
        let key = |place: &&str| place.strip_prefix(SECRET).map_or_else(|| self.shell.files.key(place), |below| format!("{project}{below}"));
        places.iter().map(key).collect::<Vec<_>>().join(";")
    }

    /// Runs Delete for `places` as a person, up to the question.
    fn delete(&self, places: &[&str]) -> CommandOutcome {
        self.shell.run(DELETE, &[("nodes", &self.keys(places))])
    }

    /// Runs Delete for `places` as an agent, up to the question. The permissions `names` are on until then.
    fn delete_as_an_agent(&self, names: &[&'static str], places: &[&str]) -> CommandOutcome {
        self.shell.run_as_an_agent_with(names, DELETE, &[("nodes", &self.keys(places))])
    }

    /// Gives the open question the answer `answer` as an agent, and lets what follows finish. The permissions `names` are on until then.
    fn answer_as_an_agent(&self, names: &[&'static str], answer: &str) -> CommandOutcome {
        self.shell.run_as_an_agent_with(names, ANSWER_QUESTION, &[("question", &self.number()), ("answer", answer)])
    }

    /// Returns the number of the open question, or an empty text when there is none.
    pub(crate) fn number(&self) -> String {
        question(&self.shell.files).get("id").and_then(Value::as_u64).map_or_default(|number| number.to_string())
    }

    /// Opens the file at `place` in the folder of the solution, and gives it an edit that is not saved.
    pub(crate) fn edit(&self, place: &str) {
        let path = self.shell.files.files.path(place).to_string_lossy().into_owned();
        self.shell.run("file.open-file", &[("path", &path)]);
        self.shell.files.shell.edit(&path, "edited");
    }

    /// Returns every file that a test could lose, inside and outside of the solution's folder, and what lies in the recycle bin.
    fn everything(&self) -> (Vec<String>, Vec<bool>, usize) {
        let outside = [SECRET_FILE, SECRET_FOLDER, "Zanzibar/Quaggas/QuaggaInside.cs", "Behind/Behind.cs", "Outward.cs"];
        let are_there = outside.iter().map(|name| self.elsewhere.path().join(name).exists()).collect();
        let binned = fs::read_dir(self.bin_folder.path().join("Trash").join("files")).into_iter().flatten().count();
        (self.shell.files.everything_on_disk(), are_there, binned)
    }

    /// Returns the state `name` as a person reads it.
    pub(crate) fn state(&self, name: &str) -> Value {
        self.shell.files.shell.context.read(|app| StateRegistry::read(app, name)).unwrap_or_default()
    }
}

/// Returns whether `state` names anything of the project outside.
pub(crate) fn tells_a_secret(state: &Value) -> bool {
    let text = state.to_string();
    text.contains(SECRET) || text.contains(ITEM)
}

/// Covers FILEOP-215, QUESTION-062 and MCPOPTIONS-043: an agent that lacks a permission for the answer to a person's question is told which one, nothing is
/// deleted, and the question stays for the person, whose answer counts.
#[test]
fn answer_question_when_an_agent_lacks_a_permission_should_leave_the_question_to_the_person() {
    let (delete, discard) = (DELETE_FILES.name, DISCARD_UNSAVED_WORK.name);
    let cases: [(&str, &[&'static str], &[&str]); 4] = [
        ("delete", &[], &[delete]),
        ("delete-unsaved", &[delete], &[discard]),
        ("delete-unsaved", &[discard], &[delete]),
        ("delete-unsaved", &[], &[delete, discard]),
    ];
    for (given, granted, missing) in cases {
        // Arrange
        let case = format!("{given} with {granted:?}");
        let desk = Desk::new().expect("the shell can be set up");
        if given == "delete-unsaved" {
            desk.edit(CUSTOMER);
        }
        desk.delete(&[CUSTOMER]);
        let (asked, before) = (desk.number(), desk.everything());

        // Act
        let refused = desk.answer_as_an_agent(granted, given);

        // Assert
        let message = failed_message(&refused);
        assert!(missing.iter().all(|name| message.contains(name)) && !granted.iter().any(|name| message.contains(name)), "case: {case}: {refused:?}");
        assert!(!asked.is_empty(), "case: {case}: the person was asked");
        assert_eq!((desk.number(), desk.everything()), (asked, before), "case: {case}");
        answer(&desk.shell.files, given);
        assert!(!desk.shell.files.path_exists(CUSTOMER), "case: {case}: the answer of the person counts");
    }
}

/// Covers FILEOP-211, QUESTION-062 and MCPOPTIONS-041: Delete Files was on when an agent asked, and is off when the question is answered. The agent's answer is
/// refused and leaves the question open, and the answer of a person lends the agent nothing. Either way nothing is deleted.
#[test]
fn answer_question_when_the_permission_of_the_agent_was_taken_away_should_delete_nothing() {
    for is_answered_by_the_agent in [true, false] {
        // Arrange
        let desk = Desk::new().expect("the shell can be set up");
        let before = desk.everything();
        desk.delete_as_an_agent(&[DELETE_FILES.name], &[CUSTOMER]);
        let asked = desk.number();

        // Act
        let outcome = if is_answered_by_the_agent { desk.answer_as_an_agent(&[], "delete") } else { answer(&desk.shell.files, "delete") };

        // Assert
        assert!(!asked.is_empty(), "the agent's command asked");
        assert_eq!(desk.everything(), before, "answered by the agent: {is_answered_by_the_agent}: {outcome:?}");
        if is_answered_by_the_agent {
            assert!(failed_message(&outcome).contains(DELETE_FILES.name), "{outcome:?}");
            assert_eq!(desk.number(), asked, "the question stays");
        }
    }
}

/// Covers FILEOP-211 and MCPOPTIONS-041: Delete Files, or MCP itself, is switched off right after the agent's command or its answer, before anything was
/// looked at or deleted. The operation fails with the reason, nothing is deleted, and no question is open.
#[test]
fn delete_when_the_permission_goes_before_the_work_begins_should_fail_and_delete_nothing() {
    for (is_answer, is_mcp) in [(false, false), (false, true), (true, false), (true, true)] {
        // Arrange
        let case = format!("after the answer: {is_answer}, MCP itself: {is_mcp}");
        let desk = Desk::new().expect("the shell can be set up");
        let before = desk.everything();
        desk.shell.switch_on(&[DELETE_FILES.name]);
        let keys = desk.keys(&[CUSTOMER]);
        if is_answer {
            desk.shell.run_as_an_agent(DELETE, &[("nodes", &keys)]);
        }
        let number = desk.number();

        // Act
        let outcome = if is_answer {
            desk.shell.start_as_an_agent(ANSWER_QUESTION, &[("question", &number), ("answer", "delete")])
        } else {
            desk.shell.start_as_an_agent(DELETE, &[("nodes", &keys)])
        };
        let context = &desk.shell.files.shell.context;
        context.update(|app| if is_mcp { switch_mcp(app, false) } else { switch_agent_permissions_off(app, &[DELETE_FILES.name]) });
        context.run_until_parked();

        // Assert
        let reason = if is_mcp { "MCP was switched off meanwhile" } else { DELETE_FILES.name };
        assert_eq!(number.is_empty(), !is_answer, "case: {case}");
        assert_eq!((desk.everything(), question(&desk.shell.files)), (before, Value::Null), "case: {case}: {outcome:?}");
        assert_eq!(desk.shell.files.results(), ["failed"], "case: {case}: {outcome:?}");
        assert!(desk.shell.failure().contains(reason), "case: {case}: {}", desk.shell.failure());
    }
}

/// Covers FILEOP-053, FILEOP-215 and QUESTION-061: when the recycle bin refuses, the second question is one of its own. The number of the first one does not
/// answer it, and without Delete Files the agent does not either.
#[test]
fn answer_question_when_the_bin_has_refused_should_need_the_permission_once_more() {
    // Arrange
    let desk = Desk::new().expect("the shell can be set up");
    desk.use_bin(recycle_bin_in(&desk.bin_folder.path().join("Trash"), Some(1)));
    let before = desk.everything();
    desk.delete_as_an_agent(&[DELETE_FILES.name], &[CUSTOMER]);
    let first = desk.number();
    desk.answer_as_an_agent(&[DELETE_FILES.name], "delete");
    let second = desk.number();

    // Act
    let with_the_first_number = desk.shell.run_as_an_agent_with(&[DELETE_FILES.name], ANSWER_QUESTION, &[("question", &first), ("answer", "delete")]);
    let without_the_permission = desk.answer_as_an_agent(&[], "delete");

    // Assert
    assert!(!first.is_empty() && !second.is_empty() && first != second, "first: {first}, second: {second}");
    assert!(!failed_message(&with_the_first_number).is_empty(), "{with_the_first_number:?}");
    assert!(failed_message(&without_the_permission).contains(DELETE_FILES.name), "{without_the_permission:?}");
    assert_eq!((desk.number(), desk.everything()), (second, before));
}

/// Covers FILEOP-212: when one of the items lies outside of the agent's folders by its name, the command itself refuses, nobody is asked and nothing goes, also
/// not the items inside.
#[test]
fn delete_when_an_agent_names_what_lies_outside_should_refuse_all_of_it() {
    let cases: [&[&str]; 4] = [&[SECRET_FILE], &[SECRET_FOLDER], &[CUSTOMER, SECRET_FILE], &[SECRET_FOLDER, CUSTOMER]];
    let desk = Desk::new().expect("the shell can be set up");
    let before = desk.everything();
    for places in cases {
        // Act
        let outcome = desk.delete_as_an_agent(&ALL_PERMISSIONS, places);

        // Assert
        assert_eq!(failed_message(&outcome), OUTSIDE_REFUSAL, "case: {places:?}: {outcome:?}");
        assert_eq!((question(&desk.shell.files), desk.everything()), (Value::Null, before.clone()), "case: {places:?}");
    }
}

/// Covers FILEOP-057 and FILEOP-212: what only the disk knows ends the operation as failed with the reason, before anybody is asked: a file that a link leads
/// to outside, one of several of that kind, and a folder with the data of Git somewhere in it.
#[test]
fn delete_when_the_disk_shows_that_an_agent_may_not_should_fail_and_delete_nothing() {
    let cases: [(&[&str], &str); 4] = [
        (&[LINKED_FILE], OUTSIDE_REFUSAL),
        (&[CUSTOMER, LINKED_FILE], OUTSIDE_REFUSAL),
        (&[WITH_GIT], GIT_FOLDER_REFUSAL),
        (&[CUSTOMER, WITH_GIT], GIT_FOLDER_REFUSAL),
    ];
    for (places, reason) in cases {
        // Arrange
        let desk = Desk::new().expect("the shell can be set up");
        let before = desk.everything();

        // Act
        let outcome = desk.delete_as_an_agent(&ALL_PERMISSIONS, places);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "case: {places:?}: {outcome:?}");
        assert_eq!((desk.shell.files.results(), desk.shell.failure().as_str()), (vec!["failed".to_owned()], reason), "case: {places:?}");
        assert_eq!((question(&desk.shell.files), desk.everything()), (Value::Null, before), "case: {places:?}");
    }
}

/// Covers FILEOP-212 and QUESTION-070: a person is asked about what an agent may not delete. The agent's answer is refused with the reason, whatever its
/// permissions, and the question stays open under its number for the person, whose answer counts.
#[test]
fn answer_question_when_an_agent_answers_about_what_it_may_not_use_should_leave_the_question_to_the_person() {
    let cases: [(&[&str], &str); 5] = [
        (&[SECRET_FILE], OUTSIDE_REFUSAL),
        (&[SECRET_FOLDER], OUTSIDE_REFUSAL),
        (&[CUSTOMER, SECRET_FILE], OUTSIDE_REFUSAL),
        (&[LINKED_FILE], OUTSIDE_REFUSAL),
        (&[WITH_GIT], GIT_FOLDER_REFUSAL),
    ];
    for (places, reason) in cases {
        // Arrange
        let desk = Desk::new().expect("the shell can be set up");
        desk.delete(places);
        let (asked, before) = (desk.number(), desk.everything());

        // Act
        let refused = desk.answer_as_an_agent(&ALL_PERMISSIONS, "delete");

        // Assert
        assert!(!asked.is_empty(), "case: {places:?}: the person was asked");
        assert_eq!(failed_message(&refused), reason, "case: {places:?}: {refused:?}");
        assert_eq!((desk.number(), desk.everything()), (asked, before.clone()), "case: {places:?}");
        answer(&desk.shell.files, "delete");
        assert_ne!(desk.everything(), before, "case: {places:?}: the answer of the person counts");
    }
}

/// Covers FILEOP-056 and FILEOP-212: whatever becomes of a link in the agent's folder that leads outside, the folder that it leads to keeps everything, and the
/// link is gone only when the operation says so.
#[test]
fn delete_when_an_agent_deletes_a_link_that_leads_outside_should_not_touch_what_it_leads_to() {
    // Arrange
    let desk = Desk::new().expect("the shell can be set up");
    desk.delete_as_an_agent(&[DELETE_FILES.name], &[LINKED]);

    // Act
    desk.answer_as_an_agent(&[DELETE_FILES.name], "delete");

    // Assert
    let is_link_gone = fs::symlink_metadata(desk.shell.files.files.path(LINKED)).is_err();
    assert_eq!(fs::read_to_string(desk.elsewhere.path().join("Behind").join("Behind.cs")).ok().as_deref(), Some("class Behind;\n"));
    assert_eq!(desk.shell.files.results(), [if is_link_gone { "succeeded" } else { "failed" }], "the link is gone: {is_link_gone}");
}

/// Covers FILEOP-170 and FILEOP-212: an agent takes no link out of a project outside of its folders, whose file it would change, also when the link leads into
/// them.
#[test]
fn remove_when_the_project_of_the_link_lies_outside_should_refuse_an_agent() {
    // Arrange
    let desk = Desk::new().expect("the shell can be set up");
    desk.shell.files.shell.run_on("solution-explorer.expand-node", SECRET);
    let link = desk.shell.files.shell.key("Inward.cs");
    let texts = || (fs::read_to_string(desk.secret_project()).ok(), desk.everything());
    let before = texts();

    // Act
    let outcome = desk.shell.run_as_an_agent_with(&ALL_PERMISSIONS, REMOVE, &[("node", &link)]);

    // Assert
    assert!(!link.is_empty(), "the tree has the link");
    assert_eq!(failed_message(&outcome), OUTSIDE_REFUSAL, "{outcome:?}");
    assert_eq!(texts(), before);
}

/// Covers FILEOP-170 and FILEOP-212: when an agent removes a link of a project in its folders to a file outside, that file stays, and the entry is gone only
/// when the operation says so.
#[test]
fn remove_when_the_link_leads_outside_should_not_touch_the_file() {
    // Arrange
    let desk = Desk::new().expect("the shell can be set up");
    desk.shell.files.shell.run_on("solution-explorer.expand-node", LISTING);
    let link = desk.shell.files.shell.key("Outward.cs");
    let before = desk.everything();

    // Act
    let outcome = desk.shell.run_as_an_agent_with(&[DELETE_FILES.name], REMOVE, &[("node", &link)]);

    // Assert
    let is_entry_gone = !desk.shell.text(LISTING).contains("Outward.cs");
    let has_succeeded = desk.shell.files.results().last().is_some_and(|result| result == "succeeded");
    assert!(!link.is_empty(), "the tree has the link");
    assert_eq!(desk.everything(), before, "{outcome:?}");
    assert_eq!(is_entry_gone, has_succeeded, "{outcome:?}");
}

/// Covers FILEOP-212 and FILEOP-217 with QUESTION-060: a person deletes files, which works, or fails because nothing takes them. While the question is open and
/// afterwards, an agent reads that there is a question or an operation and how it ended, but no name and no path of what lies outside of its folders. A person
/// reads the names, and the agent does when everything lies in its folders.
#[test]
fn delete_when_a_person_deletes_outside_should_not_name_it_to_an_agent() {
    let cases: [(&[&str], bool); 4] = [(&[SECRET_FILE], true), (&[SECRET_FOLDER], true), (&[CUSTOMER, SECRET_FILE], true), (&["Sample.Library/Models"], false)];
    for ((places, is_outside), has_bin) in cases.into_iter().flat_map(|case| [(case, true), (case, false)]) {
        // Arrange
        let case = format!("{places:?}, with a bin: {has_bin}");
        let desk = Desk::new().expect("the shell can be set up");
        if !has_bin {
            desk.use_bin(RecycleBin::that_takes_nothing());
        }

        // Act
        desk.delete(places);
        let (asked, told) = (question(&desk.shell.files), desk.shell.state_for_an_agent("shell.question"));
        answer(&desk.shell.files, "delete");

        // Assert
        assert_eq!(tells_a_secret(&asked), is_outside, "case: {case}: a person reads what it is about: {asked}");
        assert!(!tells_a_secret(&told), "case: {case}: {told}");
        assert!(
            ["id", "kind"].iter().all(|name| told.get(name).is_some_and(|value| !value.is_null() && Some(value) == asked.get(name))),
            "case: {case}: {told}"
        );
        let (operations, told_operations) = (desk.state(STATES[0]), desk.shell.state_for_an_agent(STATES[0]));
        assert_eq!(tells_a_secret(&operations), is_outside, "case: {case}: a person reads the target: {operations}");
        for name in ["number", "kind", "result", "done", "total"] {
            let pointer = format!("/operations/0/{name}");
            let value = told_operations.pointer(&pointer);
            assert!(value.is_some() && value == operations.pointer(&pointer), "case: {case}: {name}: {told_operations}");
        }
        for name in STATES {
            let told_after = desk.shell.state_for_an_agent(name);
            assert!(!tells_a_secret(&told_after), "case: {case}: {name}: {told_after}");
            assert!(is_outside || told_after == desk.state(name), "case: {case}: {name}: nothing is withheld of what the agent may use: {told_after}");
        }
        if !is_outside {
            let texts = |state: &Value| ["title", "text", "note", "items"].map(|name| state.get(name).cloned());
            assert_eq!(texts(&told), texts(&asked), "case: {case}");
        }
    }
}

/// Covers FILEOP-217 for Delete that is refused at once, before an operation begins: a person reads in the status bar which project cannot be deleted, and an
/// agent does not read its name.
#[test]
fn status_bar_when_a_delete_of_a_person_outside_is_refused_at_once_should_not_name_it_to_an_agent() {
    // Arrange
    let desk = Desk::new().expect("the shell can be set up");

    // Act
    let outcome = desk.delete(&[SECRET]);

    // Assert
    let (status, told) = (desk.state(STATES[1]), desk.shell.state_for_an_agent(STATES[1]));
    assert!(failed_message(&outcome).contains(SECRET) && tells_a_secret(&status), "a person reads the name: {outcome:?} {status}");
    assert!(!tells_a_secret(&told), "{told}");
}

/// Covers FILEOP-057 and QUESTION-022: whatever became of the file or folder while the question was open, the answer deletes nothing, and the question is asked
/// again as another one.
#[test]
fn answer_question_when_something_changed_meanwhile_should_ask_again_and_delete_nothing() {
    type Change = fn(&Desk) -> io::Result<()>;
    let cases: [(&str, &str, Change); 6] = [
        ("another file of the same length", CUSTOMER, |desk| {
            let path = desk.shell.files.files.path(CUSTOMER);
            let other = path.with_extension("other");
            fs::write(&other, "x".repeat(fs::read(&path)?.len()))?;
            fs::remove_file(&path)?;
            fs::rename(&other, &path)
        }),
        ("another text in the folder", "Sample.Library/Models", |desk| fs::write(desk.shell.files.files.path(CUSTOMER), "another text")),
        ("a file more in the folder", "Sample.Library/Models", |desk| fs::write(desk.shell.files.files.path("Sample.Library/Models/New.cs"), "new")),
        ("a file fewer in the folder", "Sample.Library/Models", |desk| fs::remove_file(desk.shell.files.files.path(CUSTOMER))),
        ("a link in the place of the folder", "Sample.Library/Models", |desk| {
            let folder = desk.shell.files.files.path("Sample.Library/Models");
            fs::rename(&folder, desk.elsewhere.path().join("Moved"))?;
            link_folder(&desk.elsewhere.path().join("Moved"), &folder)
        }),
        ("unsaved edits", CUSTOMER, |desk| {
            desk.edit(CUSTOMER);
            Ok(())
        }),
    ];
    for (case, place, change) in cases {
        // Arrange
        let desk = Desk::new().expect("the shell can be set up");
        desk.delete(&[place]);
        let first = desk.number();
        change(&desk).expect(case);
        let before = desk.everything();

        // Act
        answer(&desk.shell.files, "delete");

        // Assert
        let second = desk.number();
        assert!(!first.is_empty() && !second.is_empty() && first != second, "case: {case}: first: {first}, second: {second}");
        assert_eq!(desk.everything(), before, "case: {case}");
    }
}
