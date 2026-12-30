//! [`PeekedDifferenceShell`]: the workbench of [`ComparedPartsShell`] with a comparison between the lines of a document, for the tests of what an AI agent may
//! see and do there (specs/editor/comparison.md: COMPARE-087, COMPARE-104 and COMPARE-105).

use std::{collections::BTreeMap, error::Error, fs};

use rustide_automation::AutomationResponse;
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    compared_commits_shell::DifferingFile,
    compared_parts_shell::{ComparedPartsShell, EVERY, STAGE, text_with},
    compared_versions_shell::failure,
};

/// The command that opens the comparison between the lines.
pub(crate) const PEEK: &str = "git.peek-difference";

/// The line of the right text at which the difference `ADDED` begins, where the tests open the view.
pub(crate) const LINE: &str = "5";

/// The state with the open documents, of which each tells its comparison between the lines.
const DOCUMENTS: &str = "shell.documents";

/// What the status bar says until a command of an agent says something.
const NOTHING_YET: &str = "nothing yet";

/// The words that begin the lines which only the text of the last commit has.
const COMMITTED_WORDS: [&str; 4] = ["two", "seven", "eight", "ten"];

/// The words that begin the lines which only the document has.
const DOCUMENT_WORDS: [&str; 4] = ["second", "inserted", "added", "tenth"];

/// The workbench with the repository. The solution lies in `App`.
pub(crate) struct PeekedDifferenceShell {
    /// The workbench and the repository, whose files differ from the last commit.
    pub(crate) parts: ComparedPartsShell,
}

impl PeekedDifferenceShell {
    /// Creates the repository, in which each of `files` differs from the last commit in four places. MCP is on, and every permission for agents is off.
    ///
    /// # Errors
    ///
    /// Returns what could not be made.
    pub(crate) fn new(files: &[DifferingFile]) -> Result<Self, Box<dyn Error>> {
        Ok(Self { parts: ComparedPartsShell::new(STAGE, files)? })
    }

    /// Creates what [`PeekedDifferenceShell::new`] does for `file` alone, and opens the view in it as a person.
    ///
    /// # Errors
    ///
    /// Returns what could not be made, or why the view did not open.
    pub(crate) fn peeking(file: DifferingFile) -> Result<Self, Box<dyn Error>> {
        let shell = Self::new(&[file])?;
        shell.open(file)?;
        shell.peek(file)?;
        Ok(shell)
    }

    /// Opens `file` in the text editor as a person.
    ///
    /// # Errors
    ///
    /// Returns what the command answered when the document is not there.
    pub(crate) fn open(&self, file: DifferingFile) -> Result<(), String> {
        let shell = self.parts.versions.compared.shell();
        let outcome = shell.run("file.open-file", &[("path", &self.parts.versions.named(file.path))]);
        shell.settle();
        if shell.text() == text_with(file, &EVERY) { Ok(()) } else { Err(format!("{outcome:?}: {}", shell.state(DOCUMENTS))) }
    }

    /// Opens the view at [`LINE`] of `file`, which is open, as a person, and waits for its differences.
    ///
    /// # Errors
    ///
    /// Returns what was said when no view opened.
    pub(crate) fn peek(&self, file: DifferingFile) -> Result<(), String> {
        let versions = &self.parts.versions;
        let outcome = versions.compared.shell().run(PEEK, &[("path", &versions.named(file.path)), ("line", LINE)]);
        if outcome != CommandOutcome::Completed {
            return Err(format!("{outcome:?}"));
        }
        versions.wait_for(file, ["two", "second"]);
        if self.view().is_null() { Err("a comparison is shown, but not between the lines".to_owned()) } else { Ok(()) }
    }

    /// Returns the view in the active document as a person reads it, or null without one.
    pub(crate) fn view(&self) -> Value {
        view_in(&self.parts.versions.compared.shell().state(DOCUMENTS))
    }

    /// Returns the view in the active document as a connected agent reads it, or null without one.
    pub(crate) fn view_for_an_agent(&self) -> Value {
        view_in(&self.parts.versions.compared.read_prepared(DOCUMENTS))
    }

    /// Runs [`PEEK`] with `pairs` as an agent, waits until it is refused or the view is open, and returns the answer.
    pub(crate) fn peek_as_an_agent(&self, pairs: &[(&str, &str)]) -> AutomationResponse {
        let answer = self.parts.start_as_an_agent(PEEK, &arguments(pairs));
        self.parts.versions.compared.wait_until("a refusal or the view", |waiting| {
            let is_told = !waiting.shell().state("shell.status-bar").to_string().contains(NOTHING_YET);
            failure(&answer).is_some() || is_told || !view_in(&waiting.shell().state(DOCUMENTS)).is_null()
        });
        self.parts.versions.compared.shell().settle();
        answer
    }

    /// Returns everything that was said of `answer`: itself, and what the status bar says.
    pub(crate) fn said(&self, answer: &AutomationResponse) -> String {
        format!("{answer:?} {}", self.parts.versions.compared.shell().state("shell.status-bar"))
    }

    /// Runs the command `id` with `pairs` as an agent, waits for its end, and returns everything that was said of it.
    pub(crate) fn run_as_an_agent(&self, id: &str, pairs: &[(&str, &str)]) -> String {
        self.parts.run_as_an_agent(id, &arguments(pairs))
    }

    /// Returns what a command for the view could change: the view, the comparison in it, the text of the document, the tabs, what is staged and the open
    /// question.
    pub(crate) fn facts(&self) -> [String; 5] {
        let shell = self.parts.versions.compared.shell();
        let staged = self.parts.versions.compared.repository.git(["ls-files", "--stage"]).unwrap_or_default();
        [self.view().to_string(), self.parts.versions.seen().to_string(), shell.state(DOCUMENTS).to_string(), staged, self.parts.question().to_string()]
    }

    /// Leads the folder of the file `App/Lane/Tapir.cs` out of the repository, where the file has the same text.
    ///
    /// # Errors
    ///
    /// Returns why the link or the file could not be made.
    pub(crate) fn lead_outside(&self, file: DifferingFile) -> Result<(), Box<dyn Error>> {
        self.parts.versions.compared.lead_lane_outside()?;
        fs::write(self.parts.versions.compared.outside().join("Tapir.cs"), text_with(file, &EVERY))?;
        Ok(())
    }
}

/// Returns the comparison between the lines of the active one of `documents`, or null without one.
fn view_in(documents: &Value) -> Value {
    let listed = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let active = listed.into_iter().find(|document| document.get("path") == documents.get("active")).unwrap_or_default();
    active.pointer("/state/peekDifference").cloned().unwrap_or_default()
}

/// Returns `pairs` as the arguments of a command.
fn arguments(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

/// Returns the lines of `file` that only the last commit has.
pub(crate) fn committed_lines(file: DifferingFile) -> Vec<String> {
    COMMITTED_WORDS.iter().map(|word| format!("{word} {}", file.word)).collect()
}

/// Returns the lines of `file` that only the document has.
pub(crate) fn document_lines(file: DifferingFile) -> Vec<String> {
    DOCUMENT_WORDS.iter().map(|word| format!("{word} {}", file.word)).collect()
}

/// Returns how the view reads for an agent that may not read the comparison in it.
pub(crate) fn withheld_view() -> Value {
    json!({ "withheld": true })
}
