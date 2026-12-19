//! [`FindShell`]: the shell with Find in Files and the text editor, for the tests of specs/search/find-in-files.md. Nothing has a window.
//!
//! What the spec leaves open and the tests had to settle is named here, so that a decision changes one place:
//!
//! - The commands and states below, with their arguments and fields.
//! - A **result** is a matching line: one item of the list however many matches the line has, as a row is (FINDFILES-033).
//! - Lines count from 1. Columns count from 1 in UTF-16 units, as those of the Error List do (ERRORLIST-033), and from the start of the line in the file.
//! - `highlights` are byte offsets in the result's `text`, as those of Solution Explorer are.
//! - An option that a command leaves out stays as it was chosen last, because all choices are kept (FINDFILES-007).

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{AppContext as _, Entity, TestAppContext, TestDispatcher, WeakEntity};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_find_in_files::FindInFiles;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentWell, Setting, SettingsRegistry, SolutionService, StatePart, StateRegistry, StatusMessage, register_shell_commands,
    register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::Value;

/// Starts a search for every match: Find All (FINDFILES-020). It and the other commands that search take `text`, `matchCase`, `matchWholeWord` and
/// `useRegularExpressions`, each `true` or `false`, and `lookIn`, `fileTypes` and `includeMiscellaneousFiles` (FINDFILES-078).
pub(crate) const FIND_ALL: &str = "find-in-files.find-all";

/// Stops what runs (FINDFILES-021).
pub(crate) const STOP: &str = "find-in-files.stop";

/// Runs the search of the results again (FINDFILES-038).
pub(crate) const REFRESH: &str = "find-in-files.refresh";

/// Goes to the result whose id is the argument `result` (FINDFILES-034).
pub(crate) const GO_TO_RESULT: &str = "find-in-files.go-to-result";

/// Goes to the next result (FINDFILES-035).
pub(crate) const NEXT_RESULT: &str = "find-in-files.next-result";

/// Goes to the previous result (FINDFILES-035).
pub(crate) const PREVIOUS_RESULT: &str = "find-in-files.previous-result";

/// Goes to the next match (FINDFILES-023).
pub(crate) const FIND_NEXT: &str = "find-in-files.find-next";

/// Goes to the previous match (FINDFILES-023).
pub(crate) const FIND_PREVIOUS: &str = "find-in-files.find-previous";

/// Goes to the first match in the next file (FINDFILES-023).
pub(crate) const SKIP_FILE: &str = "find-in-files.skip-file";

/// The long state of the results (FINDFILES-062): `results` from `firstResult` on out of `resultCount`; `search`, the search they belong to, with its
/// `operation`, `status`, `text`, `matchCase`, `matchWholeWord`, `useRegularExpressions`, `lookIn`, `fileTypes` and `includeMiscellaneousFiles`, or null before
/// the first; `counts` of `matchingLines`, `matchingFiles`, `searchedFiles` and `unreadFiles`; `unreadFiles`, each with its `path` and the `reason`; and
/// `hasLeftOutResults`. A result has an `id`, a `path`, a `line`, a `column`, a `text`, whether it `isCut` and `isSelected`, and its `highlights`.
pub(crate) const RESULTS: &str = "find-in-files.results";

/// The state of what the next search does (FINDFILES-003, FINDFILES-007): `text`, `earlierTexts`, `matchCase`, `matchWholeWord`, `useRegularExpressions`,
/// `lookIn`, `fileTypes`, `earlierFileTypes`, `includeMiscellaneousFiles`, and `lookInChoices`, each with its `id`, its `label` and whether it `isAvailable`;
/// and `fileTypeChoices`, the list of File types, each with its `text` and whether it `isChosen`. Its `step` is the last Find Next, Find Previous or Skip File,
/// with its `operation`, its `status`, the `path`, `line` and `column` it found and whether it `hasBegunAgain`, or null.
pub(crate) const SEARCH: &str = "find-in-files.search";

/// The options of a search for a plain text in the whole solution, which [`FindShell::find`] starts from.
const PLAIN: [(&str, &str); 4] = [("matchCase", "false"), ("matchWholeWord", "false"), ("useRegularExpressions", "false"), ("lookIn", "entire-solution")];

/// More steps than any search of the tests takes.
const MANY_STEPS: usize = 1_000_000;

/// The shell with Find in Files and the text editor.
pub(crate) struct FindShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// Find in Files, which its commands and states keep.
    pub(crate) service: WeakEntity<FindInFiles>,
}

impl FindShell {
    /// Sets up the shell with the solution `files` open.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new(files: &SolutionOnDisk) -> Result<Self, String> {
        let shell = Self::with_settings(None, 0)?;
        shell.open_solution(files);
        Ok(shell)
    }

    /// Sets up the shell with nothing open and the settings file in `settings_folder`, if there is one. Work that waits at the same time runs in an order that
    /// depends on `seed`.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_settings(settings_folder: Option<&Path>, seed: u64) -> Result<Self, String> {
        let context = TestAppContext::build(TestDispatcher::new(seed), None);
        let options = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
        let (solution, documents, service) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            if let Some(folder) = settings_folder {
                SettingsRegistry::start(app, Some(folder.to_path_buf()));
            }
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_text_editor(app).map_err(|error| error.to_string())?;
            // Whoever creates the feature need not keep it: its commands and states do.
            let service = FindInFiles::create(&solution, &documents, app).map_err(|error| error.to_string())?.downgrade();
            Ok::<_, String>((solution, documents, service))
        })?;
        let shell = Self { context, solution, documents, service };
        shell.settle();
        Ok(shell)
    }

    /// Opens the solution `files` and waits until it has loaded.
    pub(crate) fn open_solution(&self, files: &SolutionOnDisk) {
        let load = files.load();
        self.context.update(|app| self.solution.update(app, |service, context| service.open_load(load, context)));
        self.settle();
    }

    /// Closes the open solution. What that starts has not run yet.
    pub(crate) fn close_solution(&self) {
        self.context.update(|app| self.solution.update(app, SolutionService::close));
    }

    /// Runs the command `id` with the arguments `pairs` of names and values. What it starts in the background has not run yet.
    pub(crate) fn start(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Runs the command `id` as [`Self::start`] does, and lets everything it started come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start(id, pairs);
        self.settle();
        outcome
    }

    /// Starts searching for `text` in the whole solution, ignoring case, or as `options` say instead.
    pub(crate) fn start_finding(&self, text: &str, options: &[(&str, &str)]) -> CommandOutcome {
        // A later value for the same name takes the place of an earlier one.
        self.start(FIND_ALL, &[&[("text", text)], &PLAIN[..], options].concat())
    }

    /// Searches as [`Self::start_finding`] says, to the end, and returns the first results.
    pub(crate) fn find(&self, text: &str, options: &[(&str, &str)]) -> Value {
        let outcome = self.start_finding(text, options);
        self.settle();
        let results = self.results();
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "no search for {text:?} with {options:?} started: {outcome:?}");
        assert_eq!(value_at(&results, "/search/status"), "finished", "the search for {text:?} with {options:?} did not end: {results}");
        results
    }

    /// Lets everything that waits happen, also what waits for a moment, such as the results following an edit.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(2));
        self.context.run_until_parked();
    }

    /// Runs one piece of the work that waits, and returns whether there was any.
    pub(crate) fn step(&self) -> bool {
        self.context.executor().tick()
    }

    /// Returns whether the command `id` is enabled.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Returns whether something waits for a time to pass, and lets it pass.
    pub(crate) fn waits_for_a_time(&self) -> bool {
        self.context.dispatcher.advance_clock_to_next_timer()
    }

    /// Runs the work that waits piece by piece until the search runs and has found something, and returns the results then, or those at the end of the search
    /// when it showed nothing before.
    pub(crate) fn run_until_something_is_found(&self) -> Value {
        for _ in 0..MANY_STEPS {
            let results = self.results();
            if value_at(&results, "/resultCount") != 0 || !self.step() {
                return results;
            }
        }
        self.results()
    }

    /// Gives the setting `name` the value `value`, as the user chose it.
    pub(crate) fn choose_setting(&self, name: &'static str, value: Value) {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.context.update(|app| SettingsRegistry::set(app, &setting, value));
        self.settle();
    }

    /// Returns the value of the state `state`, or null when there is none.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the state of the results with as many results as an answer holds at most.
    pub(crate) fn results(&self) -> Value {
        self.results_part(0, StatePart::MAXIMUM_COUNT)
    }

    /// Returns the state of the results with up to `count` results from the one at `start` on, or null when there is no such long state.
    pub(crate) fn results_part(&self, start: usize, count: usize) -> Value {
        self.context.read(|app| StateRegistry::read_part(app, RESULTS, StatePart::new(Some(start), Some(count)))).unwrap_or_default()
    }

    /// Opens the file at `path` in the text editor and waits until it was read.
    pub(crate) fn open(&self, path: &Path) {
        self.run("file.open-file", &[("path", &path.to_string_lossy())]);
    }

    /// Opens the file at `path` as [`Self::open`] does, but lets what runs go on only until the document has its text.
    pub(crate) fn open_meanwhile(&self, path: &Path) {
        self.start("file.open-file", &[("path", &path.to_string_lossy())]);
        self.step_until("the document has its text", || value_at(&self.active_document(), "/text").is_string());
    }

    /// Saves the active document, whose file is at `path`, but lets what runs go on only until the file has the text.
    pub(crate) fn save_meanwhile(&self, path: &Path) {
        let text = value_at(&self.active_document(), "/text").as_str().unwrap_or_default().to_owned();
        self.start("file.save", &[]);
        self.step_until("the file has the text", || fs::read_to_string(path).is_ok_and(|saved| saved == text));
    }

    /// Runs the work that waits piece by piece until `is_reached`, which the words `aim` name.
    fn step_until(&self, aim: &str, is_reached: impl Fn() -> bool) {
        while !is_reached() {
            assert!(self.step(), "nothing is left to do before {aim}");
        }
    }

    /// Replaces the bytes from `start` to `end` of the open document at `path` by `text`, as typing does. What follows the edit has not run yet.
    pub(crate) fn edit(&self, path: &Path, (start, end): (usize, usize), text: &str) {
        let path = path.to_string_lossy();
        let selected = self.start("editor.set-selection", &[("path", &path), ("anchor", &start.to_string()), ("head", &end.to_string())]);
        let typed = self.start("editor.insert-text", &[("path", &path), ("text", text)]);
        assert_eq!((selected, typed), (CommandOutcome::Completed, CommandOutcome::Completed), "{path} cannot be edited");
    }

    /// Returns the editor's state of the active document, or null when no document is open.
    pub(crate) fn active_document(&self) -> Value {
        let documents = self.state("shell.documents");
        value_at(&documents, "/documents")
            .as_array()
            .and_then(|all| all.iter().find(|document| document["isActive"] == true))
            .map_or(Value::Null, |active| active["state"].clone())
    }

    /// Returns the text selected in the active document; empty when there is only a caret.
    pub(crate) fn selected_text(&self) -> String {
        let document = self.active_document();
        let offset = |end: &str| value_at(&document, end).as_u64().and_then(|offset| usize::try_from(offset).ok()).unwrap_or_default();
        let (anchor, head) = (offset("/selection/anchor"), offset("/selection/head"));
        value_at(&document, "/text").as_str().and_then(|text| text.get(anchor.min(head)..anchor.max(head))).unwrap_or_default().to_owned()
    }
}

/// Returns a solution that has a file for every way in which a file can belong to it, each holding the word `Total` once, in line 1:
///
/// ```text
/// Outside/Shared.cs            linked by both projects
/// Outside/Loose.txt            in no project
/// Shop/App/Cart.cs             in the project App
/// Shop/App/Models/Item.cs      in the project App
/// Shop/App/Unlisted.txt        in the folder of App, but in no project
/// Shop/Library/Open.txt        in the project Library
/// Shop/Library/Price.cs        in the project Library
/// Shop/docs/readme.md          in a solution folder
/// ```
pub(crate) fn shop() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    for file in [
        "Outside/Shared.cs",
        "Outside/Loose.txt",
        "Shop/App/Cart.cs",
        "Shop/App/Models/Item.cs",
        "Shop/App/Unlisted.txt",
        "Shop/Library/Open.txt",
        "Shop/Library/Price.cs",
        "Shop/docs/readme.md",
    ] {
        files.write(file, "one Total here\n");
    }
    files.add_project("App", &["Shop/App/Cart.cs", "Shop/App/Models/Item.cs", "Outside/Shared.cs"]);
    files.add_project("Library", &["Shop/Library/Open.txt", "Shop/Library/Price.cs", "Outside/Shared.cs"]);
    files.add_solution_item("Shop/docs/readme.md");
    files
}

/// Returns a solution with one project of `count` files named `File000.txt` and so on, each with the lines `Total`, `Price` and `Total Total`.
pub(crate) fn many_files(count: usize) -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    let names: Vec<String> = (0..count).map(|index| format!("Shop/App/File{index:03}.txt")).collect();
    for name in &names {
        files.write(name, "Total\nPrice\nTotal Total\n");
    }
    files.add_project("App", &names.iter().map(String::as_str).collect::<Vec<_>>());
    files
}

/// Returns a solution with one project of a hundred files without the word `Needle`, and the path of the file `Last.txt`, which comes after all of them and is
/// nothing but that word.
pub(crate) fn needle_in_the_last_file() -> (SolutionOnDisk, PathBuf) {
    let mut files = SolutionOnDisk::new();
    let mut names: Vec<String> = (0..100).map(|index| format!("Shop/App/File{index:03}.txt")).collect();
    for name in &names {
        files.write(name, "hay\n");
    }
    let last = files.write("Shop/App/Last.txt", "Needle\n");
    names.push("Shop/App/Last.txt".to_owned());
    files.add_project("App", &names.iter().map(String::as_str).collect::<Vec<_>>());
    (files, last)
}

/// Returns what `value` holds at `path`, such as `/search/status`, or null when there is nothing.
pub(crate) fn value_at<'value>(value: &'value Value, path: &str) -> &'value Value {
    value.pointer(path).unwrap_or(&Value::Null)
}

/// Returns the items of the list in `results`.
pub(crate) fn items(results: &Value) -> &[Value] {
    results["results"].as_array().map_or(&[], Vec::as_slice)
}

/// Returns the name of the file of `item`, which has a `path`.
pub(crate) fn file_name(item: &Value) -> String {
    Path::new(item["path"].as_str().unwrap_or_default()).file_name().map_or_default(|name| name.to_string_lossy().into_owned())
}

/// Returns the names of the files that have results in `results`, once for each result, sorted.
pub(crate) fn found_files(results: &Value) -> Vec<String> {
    let mut names: Vec<String> = items(results).iter().map(file_name).collect();
    names.sort();
    names
}

/// Returns the file, the line and the column of each result in `results`, in their order.
pub(crate) fn places(results: &Value) -> Vec<(String, u64, u64)> {
    items(results).iter().map(|item| (file_name(item), item["line"].as_u64().unwrap_or_default(), item["column"].as_u64().unwrap_or_default())).collect()
}

/// Returns the highlighted parts of the text of `item`; `None` for one that is not a part of the text.
pub(crate) fn highlights(item: &Value) -> Vec<Option<&str>> {
    let offset = |highlight: &Value, end: &str| highlight[end].as_u64().and_then(|offset| usize::try_from(offset).ok());
    let part = |highlight: &Value| item["text"].as_str()?.get(offset(highlight, "start")?..offset(highlight, "end")?);
    item["highlights"].as_array().map_or_else(Vec::new, |all| all.iter().map(part).collect())
}

/// Returns the ids of the results in `results`, as the argument `result` takes them.
pub(crate) fn ids(results: &Value) -> Vec<String> {
    items(results).iter().map(|item| item["id"].to_string()).collect()
}

/// Returns the number of the operation that `outcome` started, or `None` when it started none.
pub(crate) fn operation(outcome: &CommandOutcome) -> Option<u64> {
    match outcome {
        CommandOutcome::Started { operation } => Some(*operation),
        CommandOutcome::Completed
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Failed { .. }
        | CommandOutcome::Unknown => None,
    }
}

/// Returns why the command that ended with `outcome` did not run, or `None` when it did.
pub(crate) fn refusal(outcome: &CommandOutcome) -> Option<&str> {
    match outcome {
        CommandOutcome::Failed { message } => Some(message),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => None,
    }
}
