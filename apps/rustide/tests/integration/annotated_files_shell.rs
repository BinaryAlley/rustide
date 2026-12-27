//! [`AnnotatedFilesShell`]: the workbench of [`ComparedVersionsShell`] with the tab that shows who changed each line of a file, for the tests of what an AI
//! agent may see and do there.

use std::{error::Error, fs, io};

use rustide_automation::AutomationResponse;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_testkit::link_folder;
use rustide_user_interface::{CommandDispatcher, OUTSIDE_REFUSAL, StateRegistry};
use serde_json::{Value, json};

use crate::{
    compared_commits_shell::{ComparedCommitsShell, DifferingFile, field},
    compared_versions_shell::ComparedVersionsShell,
};

/// The command that shows who changed each line of a file, and goes to the tab that does.
pub(crate) const ANNOTATE: &str = "git.toggle-annotate";

/// The state with the notes in the active tab.
pub(crate) const ANNOTATIONS: &str = "git.annotations";

/// The state with the tabs.
pub(crate) const DOCUMENTS: &str = "shell.documents";

/// The states in which a command says why it did nothing.
const TELLING_WHY: [&str; 2] = ["shell.status-bar", "git.repository"];

/// The workbench with the repository. The solution lies in `App`.
pub(crate) struct AnnotatedFilesShell {
    /// The workbench, the repository and a folder outside of it.
    pub(crate) versions: ComparedVersionsShell,
}

impl AnnotatedFilesShell {
    /// Creates the repository, in which nothing is changed since the last commit.
    ///
    /// # Errors
    ///
    /// Returns what could not be made.
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        Ok(Self { versions: ComparedVersionsShell::new()? })
    }

    /// Creates the repository and shows the notes of `file` as a person.
    ///
    /// # Errors
    ///
    /// Returns what could not be made, or what the command answered when it did not complete.
    pub(crate) fn annotating(file: DifferingFile) -> Result<Self, Box<dyn Error>> {
        let annotated = Self::new()?;
        annotated.annotate_as_a_person(file.path)?;
        Ok(annotated)
    }

    /// Returns the workbench with the repository.
    pub(crate) const fn compared(&self) -> &ComparedCommitsShell {
        &self.versions.compared
    }

    /// Commits everything that has changed, or what is staged when `is_staged` holds, and lets Rustide read it.
    ///
    /// # Errors
    ///
    /// Returns what Git said.
    pub(crate) fn commit(&self, is_staged: bool) -> Result<(), Box<dyn Error>> {
        let repository = &self.compared().repository;
        if !is_staged {
            repository.git(["add", "--all", "--force"])?;
        }
        repository.git(["commit", "--quiet", "--message", "One more"])?;
        self.read_the_new_commit()
    }

    /// Commits everything that has changed in the name of `author`, which is all that Git keeps behind the word "author", also what Git itself would not take,
    /// with the message `message`, and lets Rustide read it. Returns the id of the commit.
    ///
    /// # Errors
    ///
    /// Returns what Git said.
    pub(crate) fn commit_in_the_name_of(&self, author: &[u8], message: &[u8]) -> Result<String, Box<dyn Error>> {
        let repository = &self.compared().repository;
        repository.git(["add", "--all", "--force"])?;
        let (tree, parent) = (repository.git(["write-tree"])?, repository.git(["rev-parse", "HEAD"])?);
        let beginning = format!("tree {}\nparent {}\nauthor ", tree.trim(), parent.trim());
        let commit = [beginning.as_bytes(), author, b"\ncommitter Ada Example <ada@example.invalid> 1700000000 +0000\n\n", message, b"\n"].concat();
        let id = repository.git_in(&repository.folder(), ["hash-object", "-t", "commit", "-w", "--stdin", "--literally"], &commit)?;
        repository.git(["update-ref", "HEAD", id.trim()])?;
        self.read_the_new_commit()?;
        Ok(id.trim().to_owned())
    }

    /// Lets Rustide read the repository, whose last commit is another one than before.
    ///
    /// # Errors
    ///
    /// Returns what Git said.
    pub(crate) fn read_the_new_commit(&self) -> Result<(), Box<dyn Error>> {
        let id = self.compared().repository.git(["rev-parse", "HEAD"])?;
        let short: String = id.chars().take(8).collect();
        self.versions.refresh();
        self.compared().wait_until("the new commit is read", |waiting| waiting.shell().state("git.repository").to_string().contains(&short));
        Ok(())
    }

    /// Shows the notes of the file at `path`, given below the top folder, as a person, and waits until Git has told of every line.
    ///
    /// # Errors
    ///
    /// Returns what the command answered when it did not complete, or what the message bar says when there are no notes.
    pub(crate) fn annotate_as_a_person(&self, path: &str) -> Result<(), String> {
        let named = self.versions.named(path);
        let outcome = self.compared().shell().run(ANNOTATE, &[("path", &named)]);
        if outcome != CommandOutcome::Completed {
            return Err(format!("{outcome:?}"));
        }
        self.compared().wait_until("the notes, or why there are none", |waiting| {
            !waiting.shell().state(ANNOTATIONS).is_null() || message_in(&waiting.shell().state("git.repository")).is_some()
        });
        if self.notes().is_null() {
            return Err(message_in(&self.compared().shell().state("git.repository")).unwrap_or_default());
        }
        self.wait_for_the_notes(path);
        Ok(())
    }

    /// Waits until the active tab has the notes of the file at `path`, given below the top folder.
    pub(crate) fn wait_for_the_notes(&self, path: &str) {
        let with_slashes = |text: &str| text.replace('\\', "/");
        let named = with_slashes(&self.versions.named(path));
        self.compared().wait_until(&format!("the notes of {path}"), |waiting| {
            let notes = waiting.shell().state(ANNOTATIONS);
            notes.get("path").and_then(Value::as_str).is_some_and(|told| with_slashes(told) == named) && notes.get("isReading") == Some(&json!(false))
        });
    }

    /// Runs the command as an agent for the whole path `path`.
    pub(crate) fn annotate_as_an_agent(&self, path: &str) -> AutomationResponse {
        self.versions.compare_as_an_agent(ANNOTATE, path, &[])
    }

    /// Runs the command as the agent of `connection` for the file at `path`, given below the top folder.
    pub(crate) fn annotate_as(&self, connection: AgentConnectionId, path: &str) -> CommandOutcome {
        let arguments = CommandArguments::default().with("path", self.versions.named(path));
        let origin = CommandOrigin::Agent(Some(connection));
        let shell = self.compared().shell();
        let outcome = shell
            .context
            .update(|app| CommandDispatcher::run_for(app, origin, |agent_app| CommandDispatcher::run(CommandId::new(ANNOTATE), &arguments, agent_app)));
        shell.settle();
        outcome
    }

    /// Returns the notes in the active tab, as a person reads them.
    pub(crate) fn notes(&self) -> Value {
        self.compared().shell().state(ANNOTATIONS)
    }

    /// Returns the notes in the active tab, as a connected agent reads them.
    pub(crate) fn notes_for_an_agent(&self) -> Value {
        self.compared().read_prepared(ANNOTATIONS)
    }

    /// Returns the notes in the active tab, as the agent of `connection` reads them once it is known where the paths lead.
    pub(crate) fn notes_for(&self, connection: AgentConnectionId) -> Value {
        let shell = self.compared().shell();
        let origin = CommandOrigin::Agent(Some(connection));
        let looking = shell.context.update(|app| CommandDispatcher::run_for(app, origin, |agent_app| StateRegistry::prepare(agent_app, ANNOTATIONS)));
        looking.detach();
        shell.settle();
        self.compared().read_as(connection, ANNOTATIONS)
    }

    /// Puts the caret into `line`, counted from 1, as a person, and returns the block there with its tooltip and its menu, once everything about it is read:
    /// first as a person reads it, then as a connected agent does.
    pub(crate) fn caret_notes_at(&self, line: &str) -> [Value; 2] {
        let shell = self.compared().shell();
        shell.run("edit.go-to-line", &[("line", line)]);
        shell.context.update(|app| StateRegistry::prepare(app, ANNOTATIONS)).detach();
        let is_read = |note: &Value| note.pointer("/tooltip").and_then(Value::as_str).is_some_and(|told| told.contains("Committer:"));
        self.compared().wait_until(&format!("the note of line {line}"), |_| is_read(&field(&self.notes(), "caretNote")));
        self.compared().wait_until(&format!("the note of line {line} for an agent"), |_| is_read(&field(&self.notes_for_an_agent(), "caretNote")));
        [self.notes(), self.notes_for_an_agent()].map(|notes| field(&notes, "caretNote"))
    }

    /// Returns the block `note` without the lines of its tooltip that name the top folder of the repository, which is closed to an agent of the solution.
    pub(crate) fn without_the_repository(&self, note: &Value) -> Value {
        let top_folder = self.compared().repository.folder().to_string_lossy().into_owned();
        let tooltip = note.get("tooltip").and_then(Value::as_str).unwrap_or_default();
        let kept: Vec<&str> = tooltip.split('\n').filter(|line| !line.contains(&top_folder)).collect();
        let mut without = note.clone();
        if let Some(told) = without.get_mut("tooltip") {
            *told = json!(kept.join("\n"));
        }
        without
    }

    /// Returns what the command could change for the person: the notes and the tabs.
    pub(crate) fn facts(&self) -> [Value; 2] {
        [self.notes(), self.compared().shell().state(DOCUMENTS)]
    }

    /// Returns everything that was said of `answer`: itself, and where a command says later why it did nothing.
    pub(crate) fn said(&self, answer: &AutomationResponse) -> String {
        let told = TELLING_WHY.map(|state| self.compared().read_prepared(state).to_string());
        format!("{answer:?} {}", told.join(" "))
    }

    /// Waits until `answer`, or what is found out after it, says that the path leads outside, or until there are notes. Returns whether it was refused.
    pub(crate) fn is_refused_in_the_end(&self, answer: &AutomationResponse) -> bool {
        let is_told = || self.said(answer).contains(OUTSIDE_REFUSAL);
        self.compared().wait_until("a refusal or the notes", |_| is_told() || !self.notes().is_null());
        self.compared().shell().settle();
        is_told()
    }

    /// Selects and copies the whole text of the tab as a person, and then as an agent. Returns what the person copied, and what the agent has put on the
    /// clipboard, or `None` when it has put nothing there.
    pub(crate) fn copies(&self) -> (String, Option<String>) {
        let shell = self.compared().shell();
        shell.run("edit.select-all", &[]);
        shell.run("edit.copy", &[]);
        let by_a_person = shell.clipboard().unwrap_or_default();
        shell.copy_to_clipboard("kept");
        self.compared().comparison.run_as_an_agent("edit.select-all", &[]);
        self.compared().comparison.run_as_an_agent("edit.copy", &[]);
        (by_a_person, shell.clipboard().filter(|text| text != "kept"))
    }

    /// Leads the folder of the file `App/Lane/Tapir.cs` out of the repository, where the file has `text`, or is not there without one.
    ///
    /// # Errors
    ///
    /// Returns why the link or the file could not be made.
    pub(crate) fn lead_lane_outside(&self, text: Option<&str>) -> io::Result<()> {
        self.compared().lead_lane_outside()?;
        text.map_or(Ok(()), |written| fs::write(self.compared().outside().join("Tapir.cs"), written))
    }

    /// Puts a link that leads out of the repository in the place of the folder `folder`, given below the top folder, whether or not it is there.
    ///
    /// # Errors
    ///
    /// Returns why that failed.
    pub(crate) fn lead_outside(&self, folder: &str) -> io::Result<()> {
        let place = self.compared().repository.path(folder);
        if place.exists() {
            fs::remove_dir_all(&place)?;
        }
        link_folder(&self.compared().outside(), &place)
    }
}

/// Returns the text of the message bar in `repository`, the state `git.repository`, or `None` without a message.
pub(crate) fn message_in(repository: &Value) -> Option<String> {
    repository.pointer("/message/text").and_then(Value::as_str).map(ToOwned::to_owned)
}

/// Returns `notes` without the block that has the caret, which moves and which an agent reads in part.
pub(crate) fn without_the_caret_note(notes: &Value) -> Value {
    let mut without = notes.clone();
    if let Some(fields) = without.as_object_mut() {
        fields.remove("caretNote");
    }
    without
}

/// Returns the field `name` of the note of each line in `notes`.
pub(crate) fn noted(notes: &Value, name: &str) -> Vec<Value> {
    notes.get("lines").and_then(Value::as_array).into_iter().flatten().map(|line| line.get(name).cloned().unwrap_or_default()).collect()
}
