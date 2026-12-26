//! [`ComparedVersionsShell`]: the workbench of [`ComparedCommitsShell`] whose files are staged, committed, stashed and brought into conflict, for the tests of
//! what an AI agent may see and do when versions that Git keeps are compared.

use std::error::Error;

use rustide_automation::{AutomationResponse, RunOutcome};
use rustide_commands::CommandOutcome;
use rustide_user_interface::OUTSIDE_REFUSAL;
use serde_json::{Value, json};

use crate::{
    compared_commits_shell::{BASE, COMPARED, ComparedCommitsShell, DifferingFile},
    comparison_for_agents::ACTIVE,
};

/// The command that compares a file as a section of the Git Changes window has it.
pub(crate) const COMPARE_IN_SECTION: &str = "git.compare-with-unmodified";

/// The command that compares a file of a commit with the version before it.
pub(crate) const COMPARE_WITH_PREVIOUS: &str = "git.compare-with-previous";

/// The command that compares the versions of a file in conflict.
pub(crate) const COMPARE_CONFLICT: &str = "git.compare-conflict";

/// The values of the argument `sides` of [`COMPARE_CONFLICT`], each with the words that begin the changed line at the left and at the right.
pub(crate) const SIDES: [(&str, [&str; 2]); 3] =
    [("currentAndIncoming", ["after", "other"]), ("current", ["before", "after"]), ("incoming", ["before", "other"])];

/// The values of the argument `section` of [`COMPARE_IN_SECTION`], each with the words that begin the changed line at the left and at the right.
pub(crate) const SECTIONS: [(&str, [&str; 2]); 2] = [("staged", ["after", "staged"]), ("changes", ["staged", "working"])];

/// The words that begin the changed line in one of the versions of a file.
const VERSIONS: [&str; 5] = ["before", "after", "staged", "working", "other"];

/// The workbench with the repository. The solution lies in `App`.
pub(crate) struct ComparedVersionsShell {
    /// The workbench, the repository and a folder outside of it.
    pub(crate) compared: ComparedCommitsShell,
}

impl ComparedVersionsShell {
    /// Creates the repository, in which nothing is changed since the last commit.
    ///
    /// # Errors
    ///
    /// Returns what could not be made.
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        Ok(Self { compared: ComparedCommitsShell::new()? })
    }

    /// Creates the repository with each of `files` staged and changed again since, so that both sections have it.
    ///
    /// # Errors
    ///
    /// Returns what could not be made.
    pub(crate) fn with_sections(files: &[DifferingFile]) -> Result<Self, Box<dyn Error>> {
        let versions = Self::new()?;
        for file in files {
            versions.stage(*file, "staged")?;
        }
        for file in files {
            versions.compared.repository.write(file.path, &text_of(*file, "working"))?;
        }
        versions.refresh();
        versions.compared.wait_until("the changed files are read", |waiting| {
            let changed = waiting.shell().state("git.changed-files").to_string();
            files.iter().all(|file| changed.contains(file.path))
        });
        Ok(versions)
    }

    /// Creates the repository with each of `files` in conflict while a branch is merged that changed the same line.
    ///
    /// # Errors
    ///
    /// Returns what could not be made, also that there is no conflict.
    pub(crate) fn with_conflicts(files: &[DifferingFile]) -> Result<Self, Box<dyn Error>> {
        let versions = Self::new()?;
        let repository = &versions.compared.repository;
        repository.git(["checkout", "--quiet", "-b", "topic", BASE])?;
        for file in files {
            versions.stage(*file, "other")?;
        }
        repository.git(["commit", "--quiet", "--message", "Another way"])?;
        repository.git(["checkout", "--quiet", COMPARED])?;
        // Git ends with an error because of the conflicts.
        drop(repository.git(["merge", "--quiet", "topic"]));
        let unmerged = repository.git(["ls-files", "--unmerged"])?;
        if let Some(file) = files.iter().find(|file| !unmerged.contains(file.path)) {
            return Err(format!("{} is not in conflict: {unmerged}", file.path).into());
        }
        versions.refresh();
        versions.compared.wait_until("the conflicts are read", |waiting| {
            let changed = waiting.shell().state("git.changed-files").to_string();
            files.iter().all(|file| changed.contains(file.path))
        });
        Ok(versions)
    }

    /// Stages `file` with the changed line beginning with `version`.
    ///
    /// # Errors
    ///
    /// Returns why that failed.
    pub(crate) fn stage(&self, file: DifferingFile, version: &str) -> Result<(), Box<dyn Error>> {
        self.compared.repository.write(file.path, &text_of(file, version))?;
        self.compared.repository.git(["add", "--force", "--", file.path])?;
        Ok(())
    }

    /// Commits `file` alone, with the changed line beginning with `version`, and returns the id of the commit.
    ///
    /// # Errors
    ///
    /// Returns why that failed.
    pub(crate) fn commit(&self, file: DifferingFile, version: &str) -> Result<String, Box<dyn Error>> {
        self.stage(file, version)?;
        self.compared.repository.git(["commit", "--quiet", "--message", "One file"])?;
        let id = self.compared.repository.git(["rev-parse", "HEAD"])?.trim().to_owned();
        self.refresh();
        let short = id.chars().take(8).collect::<String>();
        self.compared.wait_until("the new commit is read", |waiting| waiting.shell().state("git.repository").to_string().contains(&short));
        Ok(id)
    }

    /// Lets Rustide read the repository again, as a person asks for it.
    pub(crate) fn refresh(&self) {
        self.compared.shell().run("git.refresh", &[]);
    }

    /// Returns the whole path of `path`, which is given below the top folder.
    pub(crate) fn named(&self, path: &str) -> String {
        self.compared.repository.path(path).to_string_lossy().into_owned()
    }

    /// Returns the comparison that is shown, as a person reads it.
    pub(crate) fn seen(&self) -> Value {
        self.compared.shell().state(ACTIVE)
    }

    /// Returns the comparison that is shown, as a connected agent reads it.
    pub(crate) fn read_by_an_agent(&self) -> Value {
        self.compared.read_prepared(ACTIVE)
    }

    /// Waits until the comparison of the versions `words` of `file` is shown and its differences are found.
    pub(crate) fn wait_for(&self, file: DifferingFile, words: [&str; 2]) {
        let lines = words.map(|word| line_of(file, word));
        self.compared.wait_until(&format!("the comparison of {lines:?}"), |waiting| {
            let seen = waiting.shell().state(ACTIVE);
            let told = seen.to_string();
            seen.get("isComputing") == Some(&json!(false)) && lines.iter().all(|line| told.contains(line))
        });
    }

    /// Runs the command `id` for `file` as a person, with `pairs` beside the path, and waits for the comparison of its versions `words`.
    ///
    /// # Errors
    ///
    /// Returns what the command answered when it did not complete.
    pub(crate) fn compare_as_a_person(&self, id: &'static str, file: DifferingFile, pairs: &[(&str, &str)], words: [&str; 2]) -> Result<(), String> {
        let path = self.named(file.path);
        let arguments: Vec<(&str, &str)> = [("path", path.as_str())].into_iter().chain(pairs.iter().copied()).collect();
        let outcome = self.compared.shell().run(id, &arguments);
        if outcome != CommandOutcome::Completed {
            return Err(format!("{outcome:?}"));
        }
        self.wait_for(file, words);
        Ok(())
    }

    /// Closes the comparison in the active tab as a person.
    ///
    /// # Panics
    ///
    /// Panics when it is still there, or when another one is behind it.
    pub(crate) fn close(&self) {
        let outcome = self.compared.shell().run("window.close-document", &[]);
        self.compared.shell().settle();
        assert_eq!(self.seen(), Value::Null, "the comparison is closed: {outcome:?}");
    }

    /// Runs the command `id` for the whole path `path` as an agent, with `pairs` beside the path.
    pub(crate) fn compare_as_an_agent(&self, id: &str, path: &str, pairs: &[(&str, &str)]) -> AutomationResponse {
        let arguments: Vec<(&str, &str)> = [("path", path)].into_iter().chain(pairs.iter().copied()).collect();
        self.compared.comparison.run_as_an_agent(id, &arguments)
    }

    /// Waits until `answer`, or what is found out after it, says that a path leads outside, or until a comparison is shown. Returns whether it was refused.
    pub(crate) fn is_refused_in_the_end(&self, answer: &AutomationResponse) -> bool {
        let is_told = |waiting: &ComparedCommitsShell| {
            let told = ["shell.status-bar", "git.repository"].map(|state| waiting.shell().state(state).to_string());
            format!("{answer:?}").contains(OUTSIDE_REFUSAL) || told.iter().any(|state| state.contains(OUTSIDE_REFUSAL))
        };
        self.compared.wait_until("a refusal or a comparison", |waiting| is_told(waiting) || !waiting.shell().state(ACTIVE).is_null());
        is_told(&self.compared) && self.seen().is_null()
    }

    /// Selects and copies the whole text of each side of the comparison as a person, and then copies as an agent. Returns for each side what the person copied,
    /// and what was on the clipboard after the agent copied, or `None` when that left it alone.
    pub(crate) fn copies_at_each_side(&self) -> [(String, Option<String>); 2] {
        [(), ()].map(|()| {
            let shell = self.compared.shell();
            shell.run("edit.select-all", &[]);
            shell.run("edit.copy", &[]);
            let by_a_person = shell.clipboard().unwrap_or_default();
            shell.copy_to_clipboard("kept");
            self.compared.comparison.run_as_an_agent("edit.copy", &[]);
            let by_an_agent = shell.clipboard().filter(|text| text != "kept");
            shell.run("comparison.switch-side", &[]);
            (by_a_person, by_an_agent)
        })
    }
}

/// Returns the text of `file` whose changed line begins with `version`.
pub(crate) fn text_of(file: DifferingFile, version: &str) -> String {
    file.old_text().replace("before", version)
}

/// Returns the changed line of `file` that begins with `version`.
pub(crate) fn line_of(file: DifferingFile, version: &str) -> String {
    format!("{version} {}", file.word)
}

/// Returns the changed line of `file` in each of its versions.
pub(crate) fn lines_of(file: DifferingFile) -> Vec<String> {
    VERSIONS.iter().map(|version| line_of(file, version)).collect()
}

/// Returns each of `told` that holds one of `lines`, as the name of the state and the line.
pub(crate) fn telling_lines(told: &[(String, String)], lines: &[String]) -> Vec<String> {
    told.iter().flat_map(|(id, value)| lines.iter().filter(|line| value.contains(*line)).map(move |line| format!("{id}: {line}"))).collect()
}

/// Returns the message with which a command failed, or `None` when it did not fail.
pub(crate) fn failure(answer: &AutomationResponse) -> Option<&str> {
    if let AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } = answer { Some(message) } else { None }
}
