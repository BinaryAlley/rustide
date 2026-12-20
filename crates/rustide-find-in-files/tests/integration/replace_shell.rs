//! What the tests for replacing in files add to [`FindShell`] (specs/search/find-in-files.md, stage 3, and the global actions of specs/shell/undo-redo.md).
//!
//! What the specs leave open and the tests had to settle is named here: the commands below, the fields that the states have more than for a search, and that a
//! replacement without the argument `newText` is refused, because an empty new text deletes what is found.

use std::{
    fs::{self, File, Permissions},
    iter,
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime},
};

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StatusMessage};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::find_shell::{FindShell, value_at};

/// Replaces every match: Replace All (FINDFILES-051). It and [`REPLACE_NEXT`] take what Find All takes, and `newText` and `preserveCase`, `true` or `false`.
///
/// Afterwards the state of the results also has `newText` and `preserveCase` in `search`, `replacements` and `unwrittenFiles` in `counts`, and the list
/// `unwrittenFiles`, each with its `path` and the `reason` (FINDFILES-055). After a search it has none of them.
pub(crate) const REPLACE_ALL: &str = "find-in-files.replace-all";

/// Replaces the selected match and goes to the next one (FINDFILES-050).
pub(crate) const REPLACE_NEXT: &str = "find-in-files.replace-next";

/// Takes back the last step of the active document, or of the one that the argument `path` names.
pub(crate) const UNDO: &str = "edit.undo";

/// Makes the step again that was taken back last.
pub(crate) const REDO: &str = "edit.redo";

/// Takes back the last global action (UNDOREDO-048).
pub(crate) const UNDO_GLOBAL: &str = "edit.undo-last-global-action";

/// Makes the global action again that was taken back last (UNDOREDO-048).
pub(crate) const REDO_GLOBAL: &str = "edit.redo-last-global-action";

/// The question that the shell asks (UNDOREDO-050).
pub(crate) const QUESTION: &str = "shell.question";

/// The steps that Undo can take back in the active document.
pub(crate) const UNDO_STEPS: &str = "shell.undo-steps";

/// The steps that Redo can make again in the active document.
pub(crate) const REDO_STEPS: &str = "shell.redo-steps";

/// What each file of [`three_files`] holds at first.
pub(crate) const BEFORE: &str = "one Total here\n";

/// What each file of [`three_files`] holds after `Total` was replaced by `Sum`.
pub(crate) const AFTER: &str = "one Sum here\n";

/// The options of a replacement of a plain text in the whole solution.
const PLAIN: [(&str, &str); 5] =
    [("matchCase", "false"), ("matchWholeWord", "false"), ("useRegularExpressions", "false"), ("preserveCase", "false"), ("lookIn", "entire-solution")];

/// More pieces of work than any replacement of the tests takes.
const MANY_MOMENTS: usize = 100_000;

/// How many moments [`at_every_moment`] goes through at the same time. Most of the time of each is spent waiting for the disk.
const MOMENTS_AT_ONCE: usize = 8;

impl FindShell {
    /// Runs the command `id`, [`REPLACE_ALL`] or [`REPLACE_NEXT`], for `text` and `new_text` in the whole solution, ignoring case, or as `options` say
    /// instead. What it starts in the background has not run yet.
    pub(crate) fn start_replacing(&self, id: &'static str, (text, new_text): (&str, &str), options: &[(&str, &str)]) -> CommandOutcome {
        self.start(id, &[&[("text", text), ("newText", new_text)], &PLAIN[..], options].concat())
    }

    /// Replaces every match of `text` by `new_text` as [`Self::start_replacing`] says, to the end, and returns the first results.
    pub(crate) fn replace(&self, text: &str, new_text: &str, options: &[(&str, &str)]) -> Value {
        let outcome = self.start_replacing(REPLACE_ALL, (text, new_text), options);
        self.settle();
        let results = self.results();
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "replacing {text:?} by {new_text:?} with {options:?} did not start: {outcome:?}");
        assert_eq!(value_at(&results, "/search/status"), "finished", "replacing {text:?} by {new_text:?} with {options:?} did not end: {results}");
        results
    }

    /// Runs `count` pieces of the work that waits, and lets time pass where it waits for that. Returns whether there was that much to do.
    pub(crate) fn go_on(&self, count: usize) -> bool {
        (0..count).all(|_| self.step() || self.waits_for_a_time())
    }

    /// Returns what the state says of the open document at `path`, or null when it is not open.
    pub(crate) fn document(&self, path: &Path) -> Value {
        let documents = self.state("shell.documents");
        let all = value_at(&documents, "/documents").as_array().cloned().unwrap_or_default();
        all.into_iter().find(|document| value_at(document, "/path") == path.to_string_lossy().as_ref()).unwrap_or_default()
    }

    /// Returns the text of the open document at `path`, or `None` when it is not open.
    pub(crate) fn text_in_editor(&self, path: &Path) -> Option<String> {
        value_at(&self.document(path), "/state/text").as_str().map(str::to_owned)
    }

    /// Returns the text that a person sees in the file at `path`: that of the editor while it is open, and otherwise that on disk.
    pub(crate) fn text_of(&self, path: &Path) -> String {
        self.text_in_editor(path).unwrap_or_else(|| on_disk(path))
    }

    /// Returns whether the document at `path` is open with changes that are not saved.
    pub(crate) fn is_unsaved(&self, path: &Path) -> bool {
        value_at(&self.document(path), "/isDirty") == true
    }

    /// Puts `text` at the beginning of the open document at `path`, as typing does.
    pub(crate) fn type_at_start(&self, path: &Path, text: &str) {
        self.edit(path, (0, 0), text);
    }

    /// Saves the open document at `path`.
    pub(crate) fn save(&self, path: &Path) {
        self.activate(path);
        self.run("file.save", &[]);
        assert!(!self.is_unsaved(path), "{} was not saved", path.display());
    }

    /// Makes the open document at `path` the active one.
    pub(crate) fn activate(&self, path: &Path) {
        self.run("window.activate-document", &[("path", &path.to_string_lossy())]);
    }

    /// Closes the open document at `path`, without saving it when Rustide asks.
    pub(crate) fn close(&self, path: &Path) {
        self.run("window.close-document", &[("path", &path.to_string_lossy())]);
        if self.is_asking() {
            self.run("window.answer-question", &[("question", &self.question_number()), ("answer", "dont-save")]);
        }
        assert_eq!(self.document(path), Value::Null, "{} is still open", path.display());
    }

    /// Returns whether a question is open.
    pub(crate) fn is_asking(&self) -> bool {
        !value_at(&self.state(QUESTION), "/id").is_null()
    }

    /// Returns the number of the open question, as the command that answers it takes it.
    fn question_number(&self) -> String {
        value_at(&self.state(QUESTION), "/id").to_string()
    }

    /// Returns what the buttons of the open question say.
    pub(crate) fn answers(&self) -> Vec<String> {
        let question = self.state(QUESTION);
        value_at(&question, "/answers").as_array().into_iter().flatten().filter_map(|answer| value_at(answer, "/label").as_str()).map(str::to_owned).collect()
    }

    /// Gives the open question the answer whose button says `label`.
    pub(crate) fn answer(&self, label: &str) -> CommandOutcome {
        let question = self.state(QUESTION);
        let answers = value_at(&question, "/answers").as_array().cloned().unwrap_or_default();
        let id = answers.iter().find(|answer| value_at(answer, "/label") == label).and_then(|answer| value_at(answer, "/id").as_str()).unwrap_or_default();
        assert!(!id.is_empty(), "no button says {label:?}: {question}");
        self.run("window.answer-question", &[("question", &self.question_number()), ("answer", id)])
    }

    /// Makes the document at `path` the active one and returns the names of its steps that the state `state`, [`UNDO_STEPS`] or [`REDO_STEPS`], lists.
    pub(crate) fn steps(&self, state: &str, path: &Path) -> Vec<String> {
        self.activate(path);
        let steps = self.state(state);
        value_at(&steps, "/steps").as_array().into_iter().flatten().filter_map(|step| value_at(step, "/name").as_str()).map(str::to_owned).collect()
    }

    /// Returns the text in the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns what the menu row of the command `id` says.
    pub(crate) fn label(&self, id: &'static str) -> String {
        self.context.read(|app| CommandDispatcher::label(app, CommandId::new(id)).to_string())
    }

    /// Returns whether Undo Last Global Action and Redo Last Global Action are enabled.
    pub(crate) fn global_enabled(&self) -> (bool, bool) {
        (self.is_enabled(UNDO_GLOBAL), self.is_enabled(REDO_GLOBAL))
    }
}

/// A file that cannot be written as long as this value lives.
#[derive(Debug)]
pub(crate) struct ReadOnlyFile {
    /// The file.
    path: PathBuf,
    /// What everybody may do with it otherwise.
    permissions: Permissions,
}

impl ReadOnlyFile {
    /// Protects the file at `path`.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be protected.
    pub(crate) fn new(path: &Path) -> Result<Self, String> {
        let permissions = fs::metadata(path).map_err(|error| error.to_string())?.permissions();
        let mut protected = permissions.clone();
        protected.set_readonly(true);
        fs::set_permissions(path, protected).map_err(|error| error.to_string())?;
        Ok(Self { path: path.to_path_buf(), permissions })
    }
}

impl Drop for ReadOnlyFile {
    fn drop(&mut self) {
        // The temporary folder cannot be deleted with such a file in it. When this fails, only the folder is left behind.
        drop(fs::set_permissions(&self.path, self.permissions.clone()));
    }
}

/// Returns whether `outcome` says that the command did something, or that it asks or goes on in the background.
pub(crate) const fn has_run(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. })
}

/// Returns the moments at which something else happens while a replacement runs, as numbers of pieces of work before it: each of the first ones, and later
/// ones further apart. A test goes through them until one comes after the end.
pub(crate) fn moments() -> impl Iterator<Item = usize> {
    iter::successors(Some(0), |moment: &usize| Some(moment + 1 + moment / 16)).take_while(|moment| *moment < MANY_MOMENTS)
}

/// Does `work` at each of the [`moments`], several at the same time, each with files and a shell of its own. `work` returns whether the replacement still ran
/// at its moment. All moments before the end are gone through, and a few after it.
pub(crate) fn at_every_moment(work: impl Fn(usize) -> bool + Sync) {
    thread::scope(|scope| {
        for first in 0..MOMENTS_AT_ONCE {
            let work = &work;
            scope.spawn(move || moments().skip(first).step_by(MOMENTS_AT_ONCE).take_while(|moment| work(*moment)).for_each(drop));
        }
    });
}

/// Returns the text of the file at `path`, or an empty text when it cannot be read.
pub(crate) fn on_disk(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Returns a solution with the files `One.txt`, `Two.txt` and `Three.txt` in one project, each with the text [`BEFORE`], and their paths in this order. A
/// search meets `Three.txt` between the others.
pub(crate) fn three_files() -> (SolutionOnDisk, [PathBuf; 3]) {
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/One.txt", "Shop/App/Two.txt", "Shop/App/Three.txt"];
    let paths = names.map(|name| files.write(name, BEFORE));
    files.add_project("App", &names);
    (files, paths)
}

/// Returns the name of every file in `folder`, sorted.
pub(crate) fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// Makes the file at `path` look as if it was written an hour ago, and returns that time, so that writing it again shows.
///
/// # Errors
///
/// Returns why the time could not be set.
pub(crate) fn make_old(path: &Path) -> Result<SystemTime, String> {
    let file = File::options().write(true).open(path).map_err(|error| error.to_string())?;
    let time = SystemTime::now().checked_sub(Duration::from_hours(1)).ok_or("there is no such time")?;
    file.set_modified(time).map_err(|error| error.to_string())?;
    written_at(path)
}

/// Returns when the file at `path` was written last.
///
/// # Errors
///
/// Returns why the time could not be read.
pub(crate) fn written_at(path: &Path) -> Result<SystemTime, String> {
    fs::metadata(path).and_then(|metadata| metadata.modified()).map_err(|error| error.to_string())
}
