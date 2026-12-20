//! Integration tests for saves that were cut off, in the [`Workbench`]: what is finished when a solution or a file is opened, and where that is told
//! (FILECMD-042), wherever the temporary files are (FILECMD-044).

use std::{
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_platform::{
    SavesFolder, UnfinishedSave,
    fixtures::{SaveStep, start_whole_file, start_whole_file_through},
    is_same_path,
};
use rustide_user_interface::{CommandDispatcher, SettingsRegistry};
use rustide_workspace::fixtures::FakeHostProgram;
use serde_json::Value;
use tempfile::TempDir;

use crate::workbench::{git_that_reads_nothing, open_solution_as_a_person, read_state, run_command, tree_row_key, wait_until_loaded};

/// The state that tells what became of the saves that were cut off.
pub(crate) const UNFINISHED_SAVES: &str = "files.unfinished-saves";

/// The output that names them.
const FILES: &str = "Files";

/// How long the tests wait for what comes from a thread before they give up. It decides nothing else.
const PATIENCE: Duration = Duration::from_secs(20);

/// The steps at which the new text is complete.
const COMPLETE_STEPS: [SaveStep; 3] = [SaveStep::Written, SaveStep::MarkedComplete, SaveStep::NameMissing];

/// The files of a solution `Work/Shop.slnx` with the project `App`, a folder `Elsewhere` beside it and one for the settings, which no Rustide has opened yet.
pub(crate) struct Desk {
    /// The temporary folder.
    pub(crate) folder: TempDir,
}

/// Every file of the solution and beside it, written with `/`.
const FILES_ON_THE_DESK: [&str; 5] =
    ["Work/App/App.csproj", "Work/App/Shelf.cs", "Work/App/Drawer.cs", "Work/App/Deep/Down/Cupboard.cs", "Elsewhere/notes.txt"];

impl Desk {
    /// Writes the files, each of which holds "old".
    ///
    /// # Errors
    ///
    /// Returns why they could not be written.
    pub(crate) fn new() -> io::Result<Self> {
        let desk = Self { folder: tempfile::tempdir()? };
        fs::create_dir_all(desk.path("Settings"))?;
        for name in FILES_ON_THE_DESK {
            let path = desk.path(name);
            fs::create_dir_all(path.parent().unwrap_or(&path))?;
            fs::write(path, "old")?;
        }
        fs::write(desk.path("Work/Shop.slnx"), "<Solution><Project Path=\"App/App.csproj\" /></Solution>")?;
        Ok(desk)
    }

    /// Returns the path of `name`, which is written with `/`.
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        path_below(self.folder.path(), name)
    }

    /// Saves "new" to the file `name`, is cut off after the step `until`, and returns where the temporary file is.
    ///
    /// # Errors
    ///
    /// Returns why the save could not come that far.
    pub(crate) fn cut_off(&self, name: &str, until: SaveStep) -> io::Result<PathBuf> {
        start_whole_file(&self.path(name), b"new", until).map(|held| held.temporary_path().to_path_buf())
    }

    /// Does what [`Desk::cut_off`] does with the temporary file in `.rt/saves` of the solution.
    ///
    /// # Errors
    ///
    /// Returns why the save could not come that far.
    pub(crate) fn cut_off_in_saves(&self, name: &str, until: SaveStep) -> io::Result<PathBuf> {
        let saves = SavesFolder::new(&self.path("Work"), &self.path("Work/.rt/saves"));
        start_whole_file_through(&saves, &self.path(name), b"new", until).map(|held| held.temporary_path().to_path_buf())
    }

    /// Returns the names in the folder `name`, or none when it cannot be read.
    pub(crate) fn names_in(&self, name: &str) -> Vec<String> {
        let entries = fs::read_dir(self.path(name)).into_iter().flatten().flatten();
        let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }
}

/// Returns the path of `name`, which is written with `/`, below `folder`.
fn path_below(folder: &Path, name: &str) -> PathBuf {
    name.split('/').fold(folder.to_path_buf(), |path, part| path.join(part))
}

/// The workbench with the solution of a [`Desk`] open.
pub(crate) struct Session {
    /// The application.
    pub(crate) context: TestAppContext,
    /// What the window shows.
    pub(crate) workbench: Workbench,
    /// The language host that reports the project.
    _host: FakeHostProgram,
}

impl Session {
    /// Opens the solution below `desk` as a person does, whose project holds `files`, and waits until it is there.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be made or the solution not be opened.
    pub(crate) fn open(desk: &Path, files: &[PathBuf]) -> Result<Self, Box<dyn Error>> {
        let project = path_below(desk, "Work/App/App.csproj");
        let host = FakeHostProgram::reporting(&[(&project, files.iter().map(PathBuf::as_path).collect())])?;
        let context = TestAppContext::single();
        context.update(|app| SettingsRegistry::start(app, Some(desk.join("Settings"))));
        let workbench = context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing()))?;
        let opened = open_solution_as_a_person(&context, &path_below(desk, "Work/Shop.slnx"));
        if opened != CommandOutcome::Completed {
            return Err(format!("the solution did not open: {opened:?}").into());
        }
        wait_until_loaded(&context, &workbench);
        context.run_until_parked();
        Ok(Self { context, workbench, _host: host })
    }

    /// Runs the command `id` with the arguments `pairs` for `origin`, and lets what it started settle.
    pub(crate) fn run(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome =
            self.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app)));
        self.context.run_until_parked();
        outcome
    }

    /// Opens the file at `path` as a person does.
    pub(crate) fn open_file(&self, path: &Path) -> CommandOutcome {
        self.run(CommandOrigin::User, "file.open-file", &[("path", &path.to_string_lossy())])
    }

    /// Returns the text of the document of the file at `path`, as an agent reads it, or `None` when it is not open or has no text.
    pub(crate) fn text_of(&self, path: &Path) -> Option<String> {
        let state = read_state(&self.context, "shell.documents");
        let documents = state.get("documents").and_then(Value::as_array)?;
        let document =
            documents.iter().find(|document| document.get("path").and_then(Value::as_str).is_some_and(|known| is_same_path(Path::new(known), path)))?;
        document.pointer("/state/text").and_then(Value::as_str).map(str::to_owned)
    }

    /// Returns what became of the save of the file at `path` and where its temporary file is or was, as an agent reads it, for each entry about that file.
    pub(crate) fn results_for(&self, path: &Path) -> Vec<(String, PathBuf)> {
        let state = read_state(&self.context, UNFINISHED_SAVES);
        let text = |entry: &Value, name: &str| entry.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        let entries = state.as_array().cloned().unwrap_or_default();
        let of_file = entries.iter().filter(|entry| is_same_path(Path::new(&text(entry, "path")), path));
        of_file.map(|entry| (text(entry, "result"), PathBuf::from(text(entry, "temporaryPath")))).collect()
    }

    /// Returns what `read` finds once that is something, or nothing after [`PATIENCE`]. A save beside its file is found by a thread that looks through the
    /// folders when the solution is loaded already, and the Output window shows what is written to it a moment later.
    pub(crate) fn wait_for<Found>(&self, read: impl Fn(&Self) -> Vec<Found>) -> Vec<Found> {
        let start = Instant::now();
        loop {
            self.context.executor().advance_clock(Duration::from_secs(1));
            self.context.run_until_parked();
            let found = read(self);
            if !found.is_empty() || start.elapsed() > PATIENCE {
                return found;
            }
            thread::yield_now();
        }
    }

    /// Returns what [`Session::results_for`] does once there is something.
    pub(crate) fn wait_for_results(&self, path: &Path) -> Vec<(String, PathBuf)> {
        self.wait_for(|session| session.results_for(path))
    }

    /// Returns what the pane "Files" of the Output window says about the file at `path`, once it says something.
    pub(crate) fn output_about(&self, path: &Path) -> Vec<String> {
        self.wait_for(|session| session.shown_output_about(path))
    }

    /// Returns what the pane "Files" of the Output window says about the file at `path` now.
    fn shown_output_about(&self, path: &Path) -> Vec<String> {
        self.run(CommandOrigin::User, "output.select-source", &[("name", FILES)]);
        let state = read_state(&self.context, "output.text");
        if state.get("selected").and_then(Value::as_str) != Some(FILES) {
            return Vec::new();
        }
        let lines = state.get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
        let name = path.display().to_string();
        lines.iter().filter_map(|line| line.get("text")?.as_str()).filter(|text| text.contains(&name)).map(str::to_owned).collect()
    }

    /// Returns every entry of the state of unfinished saves as what became of the save and where its temporary file is or was.
    fn all_results(&self) -> Vec<(String, PathBuf)> {
        let state = read_state(&self.context, UNFINISHED_SAVES);
        let text = |entry: &Value, name: &str| entry.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        state.as_array().into_iter().flatten().map(|entry| (text(entry, "result"), PathBuf::from(text(entry, "temporaryPath")))).collect()
    }

    /// Returns whether the pane "Files" of the Output window names the file at `path`.
    fn is_named_in_output(&self, path: &Path) -> bool {
        !self.output_about(path).is_empty()
    }
}

/// Covers FILECMD-042: opening a solution finishes what was cut off in it, tells the user and agents what became of each file, and asks nothing.
#[test]
fn open_project_solution_when_saves_were_cut_off_should_finish_and_name_them() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let solution = desk.path("Work/Shop.slnx");
    let text = fs::read(&solution).expect("the solution file is there");
    drop(start_whole_file(&solution, &text, SaveStep::NameMissing).expect("the save starts"));
    let expected = [("Work/App/App.csproj", SaveStep::Written, "finished"), ("Work/App/Drawer.cs", SaveStep::PartlyWritten, "incomplete")];
    let temporaries = expected.map(|(name, step, _)| desk.cut_off(name, step).expect("the save starts"));
    let changed = desk.path("Work/App/Shelf.cs");
    let changed_temporary = desk.cut_off("Work/App/Shelf.cs", SaveStep::MarkedComplete).expect("the save starts");
    fs::write(&changed, "somebody else's").expect("the file can be written");

    // Act
    let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");

    // Assert
    let solution_results: Vec<String> = session.results_for(&solution).into_iter().map(|(result, _)| result).collect();
    assert_eq!(solution_results, ["finished"]);
    for ((name, _, result), temporary) in expected.iter().zip(&temporaries) {
        let path = desk.path(name);
        assert_eq!(session.wait_for_results(&path), [((*result).to_owned(), temporary.clone())], "{name}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some(if *result == "finished" { "new" } else { "old" }), "{name}");
        assert_eq!(temporary.exists(), *result != "finished", "{name}");
        assert!(session.is_named_in_output(&path), "{name}");
    }
    assert_eq!(session.wait_for_results(&changed), [("changed".to_owned(), changed_temporary.clone())]);
    assert_eq!(fs::read_to_string(&changed).ok().as_deref(), Some("somebody else's"));
    assert_eq!(fs::read_to_string(&changed_temporary).ok().as_deref(), Some("new"));
    assert!(session.is_named_in_output(&changed) && session.is_named_in_output(&solution));
}

/// Covers FILECMD-042: without anything to finish nothing is told.
#[test]
fn open_project_solution_when_every_save_was_finished_should_tell_nothing() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");

    // Act
    let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");

    // Assert
    assert_eq!(read_state(&session.context, UNFINISHED_SAVES), Value::Array(Vec::new()));
    let outputs = read_state(&session.context, "output.text").get("outputs").and_then(Value::as_array).cloned();
    assert!(outputs.as_ref().is_some_and(|names| !names.contains(&Value::from(FILES))), "{outputs:?}");
}

/// Covers FILECMD-044: saves in `.rt/saves` of the solution are finished and told like those beside their files, however deep in the solution a file is.
#[test]
fn open_project_solution_when_there_are_saves_in_the_folder_for_them_should_finish_and_name_them() {
    for step in COMPLETE_STEPS {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        let names = ["Work/App/App.csproj", "Work/App/Shelf.cs", "Work/App/Deep/Down/Cupboard.cs"];
        let temporaries = names.map(|name| desk.cut_off_in_saves(name, step).expect("the save starts"));

        // Act
        let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");

        // Assert
        for (name, temporary) in names.iter().zip(temporaries) {
            let path = desk.path(name);
            assert_eq!(session.results_for(&path), [("finished".to_owned(), temporary)], "{step:?}: {name}");
            assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"), "{step:?}: {name}");
            assert!(session.is_named_in_output(&path), "{step:?}: {name}");
        }
        assert!(desk.names_in("Work/.rt/saves").is_empty(), "{step:?}");
    }
}

/// Covers FILECMD-044: a save that names a file elsewhere or one that Git reads is refused, and named in the pane "Files" by its own path.
#[test]
fn open_project_solution_when_a_save_is_forged_should_tell_it_as_failed_and_leave_it_alone() {
    for place in ["..%2FElsewhere%2Fnew.txt", ".git%2Fhooks%2Fpost-checkout", ".rt%2Fnew.txt"] {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        fs::create_dir_all(desk.path("Work/.git/hooks")).expect("the folder can be created");
        let temporary = desk.cut_off_in_saves("Work/new.txt", SaveStep::MarkedComplete).expect("the save starts");
        let name = temporary.file_name().map_or_default(|known| known.to_string_lossy().replace("new.txt.tmp", &format!("{place}.tmp")));
        let forged = temporary.with_file_name(name);
        fs::rename(&temporary, &forged).expect("the file can be renamed");

        // Act
        let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");

        // Assert
        assert_eq!(session.all_results(), [("failed".to_owned(), forged.clone())], "{place}");
        assert!(session.is_named_in_output(&forged), "{place}");
        assert!(forged.exists(), "{place}");
        assert_eq!(desk.names_in("Elsewhere"), ["notes.txt"], "{place}");
        assert!(desk.names_in("Work/.git/hooks").is_empty() && !desk.path("Work/.rt/new.txt").exists(), "{place}");
    }
}

/// Covers FILECMD-044: saving a document makes `.rt/saves` beside the solution and leaves nothing there, and nothing beside the file. A document elsewhere is
/// saved as well.
#[test]
fn save_when_a_solution_is_open_should_leave_no_temporary_file_anywhere() {
    for (id, names) in
        [("file.save", ["Work/App/Shelf.cs"].as_slice()), ("file.save-all", &["Work/App/Shelf.cs", "Work/App/Deep/Down/Cupboard.cs", "Elsewhere/notes.txt"])]
    {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");
        let is_there_before = desk.path("Work/.rt/saves").exists();
        let folders = ["Work/App", "Work/App/Deep/Down", "Elsewhere"];
        let before = folders.map(|name| desk.names_in(name));
        for name in names {
            session.open_file(&desk.path(name));
            session.run(CommandOrigin::User, "editor.insert-text", &[("text", "even ")]);
        }

        // Act
        session.run(CommandOrigin::User, id, &[]);

        // Assert
        for name in names {
            assert_eq!(fs::read_to_string(desk.path(name)).ok().as_deref(), Some("even old"), "{id}: {name}");
        }
        assert!(!is_there_before, "{id}: opening the solution made the folder");
        assert!(desk.path("Work/.rt/saves").is_dir() && desk.names_in("Work/.rt/saves").is_empty(), "{id}: {:?}", desk.names_in("Work/.rt/saves"));
        assert_eq!(folders.map(|name| desk.names_in(name)), before, "{id}");
        assert_eq!(read_state(&session.context, UNFINISHED_SAVES), Value::Array(Vec::new()), "{id}");
    }
}

/// Covers FILECMD-042: a temporary file that stays, because the user has to decide, is no file of the project, although MSBuild lists it as one.
#[test]
fn expand_node_when_an_unfinished_save_stays_should_not_show_its_temporary_file() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let changed = desk.path("Work/App/Shelf.cs");
    let temporary = desk.cut_off("Work/App/Shelf.cs", SaveStep::MarkedComplete).expect("the save starts");
    fs::write(&changed, "somebody else's").expect("the file can be written");
    let session = Session::open(desk.folder.path(), &[changed, temporary.clone()]).expect("the solution opens");
    let key = tree_row_key(&read_state(&session.context, "solution-explorer.tree"), "App");

    // Act
    run_command(&session.context, "solution-explorer.expand-node", &[("node", &key)]);

    // Assert
    let tree = read_state(&session.context, "solution-explorer.tree").to_string();
    let name = temporary.file_name().map(|known| known.to_string_lossy().into_owned()).expect("the file has a name");
    assert!(tree.contains("\"Shelf.cs\""), "{tree}");
    assert!(!tree.contains(&name), "{tree}");
}

/// Covers FILECMD-042: a file that is opened by itself, in no solution, gets its new text first, also when it was missing.
#[test]
fn open_file_when_its_save_was_cut_off_should_show_the_new_text() {
    for step in COMPLETE_STEPS {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");
        let path = desk.path("Elsewhere/notes.txt");
        let temporary = desk.cut_off("Elsewhere/notes.txt", step).expect("the save starts");

        // Act
        let opened = session.open_file(&path);

        // Assert
        assert_eq!(opened, CommandOutcome::Completed, "{step:?}");
        assert_eq!(session.text_of(&path).as_deref(), Some("new"), "{step:?}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"), "{step:?}");
        assert_eq!(session.results_for(&path), [("finished".to_owned(), temporary)], "{step:?}");
        assert!(session.is_named_in_output(&path), "{step:?}");
    }
}

/// Covers FILECMD-044: a file of another solution, which is not open, gets its text from the nearest `.rt/saves` above it. The saves of other files there stay.
#[test]
fn open_file_when_its_save_is_in_a_folder_above_it_should_finish_that_one_alone() {
    for step in COMPLETE_STEPS {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");
        let root = desk.path("Elsewhere");
        let saves = SavesFolder::new(&root, &root.join(".rt").join("saves"));
        let [path, other] = ["Elsewhere/Deep/Down/notes.txt", "Elsewhere/Deep/Down/other.txt"].map(|name| desk.path(name));
        fs::create_dir_all(desk.path("Elsewhere/Deep/Down")).expect("the folder can be created");
        let [temporary, other_temporary] = [&path, &other].map(|target| {
            fs::write(target, "old").expect("the file can be written");
            let held = start_whole_file_through(&saves, target, b"new", step).expect("the save starts");
            held.temporary_path().to_path_buf()
        });

        // Act
        let opened = session.open_file(&path);

        // Assert
        assert_eq!(opened, CommandOutcome::Completed, "{step:?}");
        assert_eq!(session.text_of(&path).as_deref(), Some("new"), "{step:?}");
        assert_eq!(session.all_results(), [("finished".to_owned(), temporary)], "{step:?}");
        assert_eq!(fs::read_to_string(&other_temporary).ok().as_deref(), Some("new"), "{step:?}");
    }
}

/// Covers FILECMD-042: a file whose new text is not complete, or that somebody has changed since, opens as it is, and the new text stays beside it.
#[test]
fn open_file_when_its_save_cannot_be_finished_should_show_the_file_as_it_is() {
    for (step, current, result) in
        [(SaveStep::Created, "old", "incomplete"), (SaveStep::PartlyWritten, "old", "incomplete"), (SaveStep::Written, "somebody else's", "changed")]
    {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");
        let path = desk.path("Elsewhere/notes.txt");
        let temporary = desk.cut_off("Elsewhere/notes.txt", step).expect("the save starts");
        let kept = fs::read(&temporary).expect("the temporary file is there");
        fs::write(&path, current).expect("the file can be written");

        // Act
        let opened = session.open_file(&path);

        // Assert
        assert_eq!(opened, CommandOutcome::Completed, "{step:?}");
        assert_eq!(session.text_of(&path).as_deref(), Some(current), "{step:?}");
        assert_eq!(session.results_for(&path), [(result.to_owned(), temporary.clone())], "{step:?}");
        assert_eq!(fs::read(&temporary).ok(), Some(kept), "{step:?}");
        assert!(session.is_named_in_output(&path), "{step:?}");
    }
}

/// Lets nobody write the file of `desk` at `path` any more, or again, and returns why its unfinished save cannot be finished then, if so.
///
/// # Errors
///
/// Returns why that did not work.
fn protect(desk: &Desk, path: &Path, is_protected: bool) -> io::Result<Option<String>> {
    let mut permissions = fs::metadata(path)?.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        permissions.set_mode(if is_protected { 0o444 } else { 0o644 });
    }
    #[cfg(windows)]
    permissions.set_readonly(is_protected);
    fs::set_permissions(path, permissions)?;
    if !is_protected {
        return Ok(None);
    }
    let mut saves = UnfinishedSave::of_file(path)?;
    saves.extend(UnfinishedSave::in_saves_folder(&SavesFolder::new(&desk.path("Work"), &desk.path("Work/.rt/saves")))?);
    Ok(saves.iter().find_map(|save| save.finish().err()).map(|error| error.to_string()))
}

/// Covers FILECMD-042: a complete text that cannot become the file, here because the file is protected against writing, is told as failed with the reason. Both
/// files stay, the solution opens all the same, and the save is finished the next time when nothing is in the way any more.
#[test]
fn open_project_solution_when_a_save_cannot_be_finished_should_say_why_and_try_again_the_next_time() {
    for (step, is_in_saves) in [SaveStep::Written, SaveStep::MarkedComplete].iter().flat_map(|step| [(*step, true), (*step, false)]) {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        let path = desk.path("Work/App/Shelf.cs");
        let name = "Work/App/Shelf.cs";
        let temporary = if is_in_saves { desk.cut_off_in_saves(name, step) } else { desk.cut_off(name, step) }.expect("the save starts");
        let reason = protect(&desk, &path, true).expect("the file can be protected").expect("a protected file is not written");

        // Act
        let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");

        // Assert
        let results = session.wait_for_results(&path);
        let told = session.output_about(&path);
        let contents = (fs::read_to_string(&path).ok(), fs::read_to_string(&temporary).ok());
        protect(&desk, &path, false).expect("the protection can be taken away");
        assert_eq!(results, [("failed".to_owned(), temporary.clone())], "{step:?}, in .rt/saves: {is_in_saves}");
        assert!(told.iter().any(|line| line.contains(&reason)), "{step:?}, in .rt/saves: {is_in_saves}: {reason}: {told:?}");
        assert_eq!(contents, (Some("old".to_owned()), Some("new".to_owned())), "{step:?}, in .rt/saves: {is_in_saves}");
        drop(session);
        let again = Session::open(desk.folder.path(), &[]).expect("the solution opens");
        assert_eq!(again.wait_for_results(&path), [("finished".to_owned(), temporary)], "{step:?}, in .rt/saves: {is_in_saves}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new"), "{step:?}, in .rt/saves: {is_in_saves}");
    }
}

/// Covers FILECMD-042 for a file that is opened by itself: it opens as it is.
#[test]
fn open_file_when_its_save_cannot_be_finished_for_now_should_say_why_and_show_the_file_as_it_is() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");
    let path = desk.path("Elsewhere/notes.txt");
    let temporary = desk.cut_off("Elsewhere/notes.txt", SaveStep::MarkedComplete).expect("the save starts");
    let reason = protect(&desk, &path, true).expect("the file can be protected").expect("a protected file is not written");

    // Act
    let opened = session.open_file(&path);

    // Assert
    let told = session.output_about(&path);
    let contents = (fs::read_to_string(&path).ok(), fs::read_to_string(&temporary).ok());
    protect(&desk, &path, false).expect("the protection can be taken away");
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(session.text_of(&path).as_deref(), Some("old"));
    assert_eq!(session.results_for(&path), [("failed".to_owned(), temporary)]);
    assert!(told.iter().any(|line| line.contains(&reason)), "{reason}: {told:?}");
    assert_eq!(contents, (Some("old".to_owned()), Some("new".to_owned())));
}

/// Covers FILECMD-042 and FILECMD-043: an agent sees that the user has to decide, and whatever it does with the file, the text that was being saved stays.
#[test]
fn save_all_when_an_agent_works_on_a_changed_file_should_give_up_neither_version() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let path = desk.path("Work/App/Shelf.cs");
    let temporary = desk.cut_off_in_saves("Work/App/Shelf.cs", SaveStep::MarkedComplete).expect("the save starts");
    fs::write(&path, "somebody else's").expect("the file can be written");
    let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");
    let agent = || CommandOrigin::Agent(None);
    session.run(agent(), "file.open-file", &[("path", &path.to_string_lossy())]);
    session.run(agent(), "editor.insert-text", &[("text", "the agent's, not ")]);

    // Act
    session.run(agent(), "file.save-all", &[]);

    // Assert
    session.run(agent(), "file.open-file", &[("path", &path.to_string_lossy())]);
    assert_eq!(session.results_for(&path), [("changed".to_owned(), temporary.clone())]);
    assert_eq!(fs::read_to_string(&temporary).ok().as_deref(), Some("new"));
    assert!(fs::read_to_string(&path).is_ok_and(|text| text.ends_with("somebody else's")));
}
