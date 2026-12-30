//! [`ComparedPartsShell`]: the workbench of [`ComparedVersionsShell`] with files that differ in four places, for the tests of what an AI agent may do with single
//! differences (specs/editor/comparison.md: COMPARE-080 to COMPARE-083, COMPARE-086 and COMPARE-103).

use std::{collections::BTreeMap, error::Error, fs, iter::repeat};

use gpui::App;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    CommandDispatcher, StatusMessage,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
};
use serde_json::{Value, json};

use crate::{
    compared_commits_shell::{DifferingFile, field},
    compared_versions_shell::{COMPARE_IN_SECTION, ComparedVersionsShell, failure},
};

/// The command that puts one difference into the next commit.
pub(crate) const STAGE: &str = "git.stage-difference";

/// The command that takes one difference out of the next commit.
pub(crate) const UNSTAGE: &str = "git.unstage-difference";

/// The command that puts the left lines of one difference in the place of the right ones.
pub(crate) const UNDO: &str = "git.undo-difference";

/// The command that answers the open question.
const ANSWER: &str = "window.answer-question";

/// The three commands.
pub(crate) const COMMANDS: [&str; 3] = [STAGE, UNSTAGE, UNDO];

/// Every number of a difference.
pub(crate) const EVERY: [usize; 4] = [0, 1, 2, 3];

/// The difference that adds the lines 5 and 6 of the right text.
pub(crate) const ADDED: usize = 1;

/// The difference that removes the lines 7 and 8 of the left text.
pub(crate) const REMOVED: usize = 2;

/// The first words of the lines that both texts have, before, between and after the differences.
const EQUAL: [&[&str]; 5] = [&["one"], &["three", "four"], &["five", "six"], &["nine"], &["eleven"]];

/// The first words of the lines of each difference, at the left and at the right.
const DIFFERENCES: [(&[&str], &[&str]); 4] = [(&["two"], &["second"]), (&[], &["inserted", "added"]), (&["seven", "eight"], &[]), (&["ten"], &["tenth"])];

/// The words that begin a line which only the left text has, and one which only the right text has.
const WORDS: [&str; 2] = ["two", "second"];

/// Everything that one of the commands could change of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Facts {
    /// What is staged, of every file.
    index: String,
    /// The file on the disk.
    disk: Option<String>,
    /// The text at the right of the comparison, which is the open document when the working file is compared.
    right_text: Option<String>,
    /// The open documents, with whether they have unsaved changes.
    documents: String,
    /// The kind of the open question, or null without one.
    question: Value,
}

/// The workbench with the repository. The solution lies in `App`.
pub(crate) struct ComparedPartsShell {
    /// The workbench and the repository.
    pub(crate) versions: ComparedVersionsShell,
}

impl ComparedPartsShell {
    /// Creates the repository, in which each of `files` differs in every place of [`EVERY`] in the section that the command `id` works on. MCP is on, and every
    /// permission for agents is off.
    ///
    /// # Errors
    ///
    /// Returns what could not be made.
    pub(crate) fn new(id: &str, files: &[DifferingFile]) -> Result<Self, Box<dyn Error>> {
        let versions = ComparedVersionsShell::new()?;
        let repository = &versions.compared.repository;
        for file in files {
            if file.old_path != file.path {
                fs::rename(repository.path(file.path), repository.path(file.old_path))?;
            }
            repository.write(file.old_path, &text_with(*file, &[]))?;
            repository.git(["add", "--all", "--force", "--", file.old_path, file.path])?;
        }
        repository.git(["commit", "--quiet", "--message", "Before the parts"])?;
        for file in files {
            if file.old_path != file.path {
                repository.git(["mv", file.old_path, file.path])?;
            }
            repository.write(file.path, &text_with(*file, &EVERY))?;
            if id == UNSTAGE {
                repository.git(["add", "--force", "--", file.path])?;
            }
        }
        versions.refresh();
        versions.compared.wait_until("the changed files are read", |waiting| {
            let changed = waiting.shell().state("git.changed-files").to_string();
            files.iter().all(|file| changed.contains(file.path))
        });
        versions.compared.shell().context.update(|app| switch_mcp(app, true));
        Ok(Self { versions })
    }

    /// Creates what [`ComparedPartsShell::new`] does for `file` alone, and opens its comparison as [`ComparedPartsShell::compare`] does.
    ///
    /// # Errors
    ///
    /// Returns what could not be made, or why the comparison did not open.
    pub(crate) fn comparing(id: &str, file: DifferingFile) -> Result<Self, Box<dyn Error>> {
        let parts = Self::new(id, &[file])?;
        parts.compare(file, Some(section_of(id)))?;
        Ok(parts)
    }

    /// Compares `file` in `section` as a person, or with the last commit without a section, and waits for the differences.
    ///
    /// # Errors
    ///
    /// Returns what the command answered when it did not complete.
    pub(crate) fn compare(&self, file: DifferingFile, section: Option<&str>) -> Result<(), String> {
        let pairs: Vec<(&str, &str)> = section.map(|section| ("section", section)).into_iter().collect();
        self.versions.compare_as_a_person(COMPARE_IN_SECTION, file, &pairs, WORDS)
    }

    /// Returns the arguments that name the difference `index` of `file` in the versions that are shown now (COMPARE-103).
    pub(crate) fn arguments(&self, file: DifferingFile, index: usize) -> BTreeMap<String, String> {
        let seen = self.versions.seen();
        let version = |side: &str| seen.pointer(&format!("/{side}/snapshotVersion")).map_or_default(Value::to_string);
        [("path", self.versions.named(file.path)), ("index", index.to_string()), ("leftVersion", version("left")), ("rightVersion", version("right"))]
            .map(|(name, value)| (name.to_owned(), value))
            .into()
    }

    /// Runs the command `id` as an agent and lets nothing go on that it left for later.
    pub(crate) fn start_as_an_agent(&self, id: &str, arguments: &BTreeMap<String, String>) -> AutomationResponse {
        let request = AutomationRequest::RunCommand { command: id.to_owned(), arguments: arguments.clone() };
        self.versions.compared.shell().context.update(|app| {
            // What an earlier command said must not be taken for what this one says.
            StatusMessage::set(app, "nothing yet");
            answer_request(request, app)
        })
    }

    /// Runs the command `id` as an agent, waits until what it started has ended, and returns everything that was said of it.
    pub(crate) fn run_as_an_agent(&self, id: &str, arguments: &BTreeMap<String, String>) -> String {
        let answer = self.start_as_an_agent(id, arguments);
        self.end_of(&answer)
    }

    /// Waits until what `answer` started has ended, and returns the answer, the problem of the operation and what the status bar says.
    pub(crate) fn end_of(&self, answer: &AutomationResponse) -> String {
        let started = if let AutomationResponse::CommandRun { outcome: RunOutcome::Started { operation } } = answer { Some(*operation) } else { None };
        self.wait_for_the_end(started);
        let problem = started.and_then(|number| self.operation(number)?.get("problem").cloned()).unwrap_or_default();
        let status = self.versions.compared.shell().context.read(StatusMessage::text).to_string();
        format!("{answer:?}; {problem}; {status}")
    }

    /// Returns whether `answer`, or the operation that it started and that has ended, says that nothing was done.
    pub(crate) fn has_failed(&self, answer: &AutomationResponse) -> bool {
        let AutomationResponse::CommandRun { outcome: RunOutcome::Started { operation } } = answer else { return failure(answer).is_some() };
        self.operation(*operation).and_then(|state| state.get("result").cloned()) == Some(json!("failed"))
    }

    /// Runs the command `id` as a person, waits until what it started has ended, and returns what it answered.
    pub(crate) fn run_as_a_person(&self, id: &'static str, arguments: &BTreeMap<String, String>) -> CommandOutcome {
        let pairs: Vec<(&str, &str)> = arguments.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
        let outcome = self.versions.compared.shell().run(id, &pairs);
        self.wait_for_the_end(if let CommandOutcome::Started { operation } = outcome { Some(operation) } else { None });
        outcome
    }

    /// Returns the open question as a person reads it. Its fields are null without one.
    pub(crate) fn question(&self) -> Value {
        self.versions.compared.shell().state("shell.question")
    }

    /// Returns whether the open question is the one before a difference is undone (COMPARE-108).
    pub(crate) fn is_asked_before_undoing(&self) -> bool {
        field(&self.question(), "kind") == UNDO
    }

    /// Returns the arguments that give the open question `answer`.
    pub(crate) fn answering(&self, answer: &str) -> BTreeMap<String, String> {
        [("question", field(&self.question(), "id").to_string()), ("answer", answer.to_owned())].map(|(name, value)| (name.to_owned(), value)).into()
    }

    /// Gives the open question `answer` as an agent, waits until what that started has ended, and returns everything that was said of it.
    pub(crate) fn answer_as_an_agent(&self, answer: &str) -> String {
        self.run_as_an_agent(ANSWER, &self.answering(answer))
    }

    /// Gives the open question `answer` as a person, and returns what came of that.
    pub(crate) fn answer_as_a_person(&self, answer: &str) -> CommandOutcome {
        self.run_as_a_person(ANSWER, &self.answering(answer))
    }

    /// Does what [`ComparedPartsShell::run_as_an_agent`] does and answers the question before a difference is undone with `undo`, as an agent as well
    /// (COMPARE-108).
    pub(crate) fn carry_out_as_an_agent(&self, id: &str, arguments: &BTreeMap<String, String>) -> String {
        let told = self.run_as_an_agent(id, arguments);
        if self.is_asked_before_undoing() { format!("{told}; the answer: {}", self.answer_as_an_agent("undo")) } else { told }
    }

    /// Does what [`ComparedPartsShell::run_as_a_person`] does and answers the question before a difference is undone with `undo`, as a person as well
    /// (COMPARE-108). Returns what came of the answer then.
    pub(crate) fn carry_out_as_a_person(&self, id: &'static str, arguments: &BTreeMap<String, String>) -> CommandOutcome {
        let outcome = self.run_as_a_person(id, arguments);
        if self.is_asked_before_undoing() { self.answer_as_a_person("undo") } else { outcome }
    }

    /// Waits until the operation `started` of Git has ended, if there is one, and lets everything else come to its end.
    fn wait_for_the_end(&self, started: Option<u64>) {
        self.versions.compared.wait_until("the operation has ended", |waiting| {
            let operation = started.and_then(|number| operation_in(&waiting.shell().state("git.repository"), number));
            let result = operation.and_then(|state| state.get("result").cloned());
            result.is_none_or(|result| [json!("succeeded"), json!("failed")].contains(&result))
        });
        self.versions.compared.shell().settle();
    }

    /// Returns the operation `number` as `git.repository` has it.
    fn operation(&self, number: u64) -> Option<Value> {
        operation_in(&self.versions.compared.shell().state("git.repository"), number)
    }

    /// Switches the permissions called `names` on for agents and every other one off.
    pub(crate) fn permit_only(&self, names: &[&str]) {
        self.versions.compared.shell().context.update(|app| {
            let every = every_permission(app);
            switch_agent_permissions_off(app, &every);
            switch_agent_permissions_on(app, names);
        });
    }

    /// Switches every permission on for agents but the ones called `names`.
    pub(crate) fn permit_all_but(&self, names: &[&str]) {
        let every = self.versions.compared.shell().context.read(every_permission);
        let others: Vec<&str> = every.into_iter().filter(|name| !names.contains(name)).collect();
        self.permit_only(&others);
    }

    /// Returns what is staged of `file`, without the end of its last line.
    pub(crate) fn staged_text(&self, file: DifferingFile) -> String {
        self.versions.compared.repository.git(["cat-file", "-p", &format!(":{}", file.path)]).unwrap_or_default()
    }

    /// Returns the text at the right of the comparison in the active tab.
    pub(crate) fn right_text(&self) -> Option<String> {
        self.versions.compared.comparison.right_text().ok()
    }

    /// Returns the file on the disk.
    pub(crate) fn disk_text(&self, file: DifferingFile) -> Option<String> {
        fs::read_to_string(self.versions.compared.repository.path(file.path)).ok()
    }

    /// Returns everything that one of the commands could change of `file`.
    pub(crate) fn facts(&self, file: DifferingFile) -> Facts {
        Facts {
            index: self.versions.compared.repository.git(["ls-files", "--stage"]).unwrap_or_default(),
            disk: self.disk_text(file),
            right_text: self.right_text(),
            documents: self.versions.compared.shell().state("shell.documents").to_string(),
            question: field(&self.question(), "kind"),
        }
    }

    /// Returns the text that the command `id` changes of `file`, without the end of its last line: what is staged, or the document that is compared.
    pub(crate) fn changed_text(&self, id: &str, file: DifferingFile) -> String {
        if id == UNDO { self.right_text().unwrap_or_default().trim_end().to_owned() } else { self.staged_text(file) }
    }
}

/// Returns the operation `number` in `repository`, the state `git.repository`.
fn operation_in(repository: &Value, number: u64) -> Option<Value> {
    repository.get("operations")?.as_array()?.iter().find(|operation| operation.get("number") == Some(&json!(number))).cloned()
}

/// Returns the names of all permissions for agents.
fn every_permission(app: &App) -> Vec<&'static str> {
    CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect()
}

/// Returns the section of the Git Changes window whose comparison the command `id` works on.
pub(crate) fn section_of(id: &str) -> &'static str {
    if id == UNSTAGE { "staged" } else { "changes" }
}

/// Returns the text of `file` in which the differences `applied` are as at the right, and the others as at the left.
pub(crate) fn text_with(file: DifferingFile, applied: &[usize]) -> String {
    let differences = DIFFERENCES.iter().enumerate().map(|(index, (left, right))| if applied.contains(&index) { *right } else { *left });
    let words = EQUAL.iter().zip(differences.chain(repeat(&[][..]))).flat_map(|(equal, different)| equal.iter().chain(different));
    words.flat_map(|word| [*word, " ", file.word, "\n"]).collect()
}

/// Returns the text that the command `id` leaves in [`ComparedPartsShell::changed_text`] when it was run for the difference `index` of `file` alone.
pub(crate) fn text_after(id: &str, file: DifferingFile, index: usize) -> String {
    let applied: Vec<usize> = EVERY.into_iter().filter(|other| (*other == index) == (id == STAGE)).collect();
    text_with(file, &applied).trim_end().to_owned()
}

/// Returns `arguments` with `pairs` in place of what they have under these names. A pair without a value takes the argument away.
pub(crate) fn changed(arguments: &BTreeMap<String, String>, pairs: &[(&str, Option<&str>)]) -> BTreeMap<String, String> {
    let mut changed = arguments.clone();
    for (name, value) in pairs {
        match value {
            Some(value) => drop(changed.insert((*name).to_owned(), (*value).to_owned())),
            None => drop(changed.remove(*name)),
        }
    }
    changed
}
