//! Integration tests for what [`SettingsFile`] and [`SolutionLoad`] do about saves that were cut off (FILECMD-042), wherever the temporary file is
//! (FILECMD-044).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_platform::{
    SaveRecovery, SavedVersion, SavesFolder,
    fixtures::{SaveStep, start_whole_file, start_whole_file_through},
    is_same_path,
};
use rustide_testkit::link_folder;
use rustide_workspace::{
    HostLaunchOptions, SettingsFile, SolutionLoad, SolutionLoadEvent, WorkspaceError,
    fixtures::{FakeHostProgram, persons_clearance},
};
use serde_json::{Map, Value, json};
use tempfile::TempDir;

/// The steps at which the new text is complete.
const COMPLETE_STEPS: [SaveStep; 3] = [SaveStep::Written, SaveStep::MarkedComplete, SaveStep::NameMissing];

/// Saves `content` to the file at `path`, is cut off after the step `until`, and returns where the temporary file is.
///
/// # Errors
///
/// Returns why the save could not come that far.
fn cut_off(path: &Path, content: &str, until: SaveStep) -> io::Result<PathBuf> {
    start_whole_file(path, content.as_bytes(), until).map(|held| held.temporary_path().to_path_buf())
}

/// Saves `content` to the file at `path` below `root` with the temporary file in `.rt/saves` there, is cut off after the step `until`, and returns where the
/// temporary file is.
///
/// # Errors
///
/// Returns why the save could not come that far.
fn cut_off_in_saves(root: &Path, path: &Path, content: &str, until: SaveStep) -> io::Result<PathBuf> {
    let saves = SavesFolder::new(root, &root.join(".rt").join("saves"));
    start_whole_file_through(&saves, path, content.as_bytes(), until).map(|held| held.temporary_path().to_path_buf())
}

/// Returns `value`, which is an object, as the names and values of a settings file.
fn settings(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// Returns a folder and the settings file in it, which switches MCP on.
///
/// # Errors
///
/// Returns why they could not be made.
fn folder_with_settings() -> io::Result<(TempDir, SettingsFile)> {
    let folder = tempfile::tempdir()?;
    let file = SettingsFile::new(folder.path());
    fs::write(file.path(), "{\"mcp.enabled\": true}")?;
    Ok((folder, file))
}

/// Covers RECENTSLN-010 with FILECMD-042: a solution file that is missing or damaged because its save was cut off can be opened all the same, wherever the
/// temporary file is, and looking at it changes nothing. A save of another file does not help.
#[test]
fn check_when_a_save_of_the_solution_file_was_cut_off_should_find_that_it_can_be_opened() {
    for (is_in_saves, name, can_be_opened) in [(true, "Sample.slnx", true), (false, "Sample.slnx", true), (true, "Other.slnx", false)] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let (path, saved) = (folder.path().join("Sample.slnx"), folder.path().join(name));
        let content = "<Solution />";
        let started = if is_in_saves {
            cut_off_in_saves(folder.path(), &saved, content, SaveStep::MarkedComplete)
        } else {
            cut_off(&saved, content, SaveStep::MarkedComplete)
        };
        let temporary = started.expect("the save starts");

        // Act
        let checked = SolutionLoad::check(&path);

        // Assert
        assert_eq!(checked.is_ok(), can_be_opened, "in the folder for saves: {is_in_saves}, {name}: {checked:?}");
        assert!(temporary.exists() && !path.exists(), "in the folder for saves: {is_in_saves}, {name}");
    }
}

/// Covers FILECMD-042: the settings of a save that was cut off are there when they are read the next time.
#[test]
fn read_when_a_save_was_cut_off_should_give_the_new_settings() {
    for step in COMPLETE_STEPS {
        // Arrange
        let (folder, file) = folder_with_settings().expect("the file can be written");
        cut_off(file.path(), "{\"mcp.enabled\": false}", step).expect("the save starts");

        // Act
        let read = file.read();

        // Assert
        assert_eq!(read, Ok(settings(&json!({ "mcp.enabled": false }))), "{step:?}");
        assert_eq!(fs::read_to_string(file.path()).ok().as_deref(), Some("{\"mcp.enabled\": false}"), "{step:?}");
        assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1), "{step:?}");
    }
}

/// Covers FILECMD-042: new settings that are not complete change nothing, and are not deleted.
#[test]
fn read_when_the_new_settings_are_not_complete_should_give_the_old_ones() {
    for step in [SaveStep::Created, SaveStep::PartlyWritten] {
        // Arrange
        let (_folder, file) = folder_with_settings().expect("the file can be written");
        let temporary = cut_off(file.path(), "{\"mcp.enabled\": false}", step).expect("the save starts");

        // Act
        let read = file.read();

        // Assert
        assert_eq!(read, Ok(settings(&json!({ "mcp.enabled": true }))), "{step:?}");
        assert!(temporary.exists(), "{step:?}");
    }
}

/// Covers FILECMD-042: settings that somebody has changed since the crash count as they are, and the others wait for the user to decide.
#[test]
fn read_when_the_settings_were_changed_since_should_give_those_and_keep_both() {
    for step in COMPLETE_STEPS {
        // Arrange
        let (_folder, file) = folder_with_settings().expect("the file can be written");
        let temporary = cut_off(file.path(), "{\"mcp.enabled\": false}", step).expect("the save starts");
        fs::write(file.path(), "{\"explorer.is-on\": true}").expect("the file can be written");

        // Act
        let read = file.read();

        // Assert
        assert_eq!(read, Ok(settings(&json!({ "explorer.is-on": true }))), "{step:?}");
        assert_eq!(fs::read_to_string(&temporary).ok().as_deref(), Some("{\"mcp.enabled\": false}"), "{step:?}");
    }
}

/// Covers FILECMD-042: one changed setting is added to those of the save that was cut off, and takes none of them away.
#[test]
fn write_when_a_save_was_cut_off_should_keep_its_settings() {
    for step in COMPLETE_STEPS {
        // Arrange
        let (folder, file) = folder_with_settings().expect("the file can be written");
        cut_off(file.path(), "{\"mcp.enabled\": false, \"unknown.name\": [1]}", step).expect("the save starts");

        // Act
        let written = file.write(&settings(&json!({ "explorer.is-on": true })));

        // Assert
        assert_eq!(written, Ok(()), "{step:?}");
        assert_eq!(file.read(), Ok(settings(&json!({ "mcp.enabled": false, "unknown.name": [1], "explorer.is-on": true }))), "{step:?}");
        assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1), "{step:?}");
    }
}

/// Covers FILECMD-042: there were settings, and what is left of them is not complete. They are not taken for empty, and the reason names the file to look at.
#[test]
fn read_when_the_settings_are_missing_and_the_new_ones_damaged_should_fail_and_change_nothing() {
    // Arrange
    let (folder, file) = folder_with_settings().expect("the file can be written");
    let temporary = cut_off(file.path(), "{\"mcp.enabled\": false}", SaveStep::NameMissing).expect("the save starts");
    fs::write(&temporary, "{\"mcp.en").expect("the temporary file can be written");

    // Act
    let read = file.read();

    // Assert
    let error = read.expect_err("the settings are lost for now").to_string();
    assert!(error.contains(&temporary.display().to_string()), "{error}");
    assert_eq!(fs::read_to_string(&temporary).ok().as_deref(), Some("{\"mcp.en"));
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1));
}

/// Covers FILECMD-042: one changed setting does not become the only one while the others can still be rescued.
#[test]
fn write_when_the_settings_are_missing_and_the_new_ones_damaged_should_fail_and_change_nothing() {
    // Arrange
    let (folder, file) = folder_with_settings().expect("the file can be written");
    let temporary = cut_off(file.path(), "{\"mcp.enabled\": false}", SaveStep::NameMissing).expect("the save starts");
    fs::write(&temporary, "{\"mcp.en").expect("the temporary file can be written");

    // Act
    let written = file.write(&settings(&json!({ "explorer.is-on": true })));

    // Assert
    let error = written.expect_err("the settings are lost for now").to_string();
    assert!(error.contains(&temporary.display().to_string()), "{error}");
    assert_eq!(fs::read_to_string(&temporary).ok().as_deref(), Some("{\"mcp.en"));
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1));
}

/// Covers FILECMD-042: a crash during the very first save leaves no settings behind, and does not keep the user from having any.
#[test]
fn write_when_the_very_first_save_was_cut_off_should_start_the_settings() {
    for step in [SaveStep::Created, SaveStep::PartlyWritten] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = SettingsFile::new(folder.path());
        cut_off(file.path(), "{\"mcp.enabled\": true}", step).expect("the save starts");
        let before = file.read();

        // Act
        let written = file.write(&settings(&json!({ "explorer.is-on": true })));

        // Assert
        assert_eq!((before, written), (Ok(Map::new()), Ok(())), "{step:?}");
        assert_eq!(file.read(), Ok(settings(&json!({ "explorer.is-on": true }))), "{step:?}");
    }
}

/// Covers FILECMD-042: a look at the settings changes nothing on the disk. While the file is missing in the middle of a save nobody learns that there are no
/// settings, which would mean the default of each of them.
#[test]
fn peek_when_a_save_was_cut_off_should_never_take_the_settings_for_empty() {
    for step in SaveStep::ALL {
        // Arrange
        let (_folder, file) = folder_with_settings().expect("the file can be written");
        let temporary = cut_off(file.path(), "{\"mcp.enabled\": false}", step).expect("the save starts");

        // Act
        let peeked = file.peek();

        // Assert
        let expected = if step == SaveStep::NameMissing { None } else { Some(settings(&json!({ "mcp.enabled": true }))) };
        assert_eq!(peeked, expected, "{step:?}");
        assert!(temporary.exists(), "{step:?}");
        assert_eq!(file.path().exists(), step != SaveStep::NameMissing, "{step:?}");
    }
}

/// A folder with the solution `Shop.slnx`, whose one project `App` has a document in its folder and another one deep below it.
struct Shop {
    /// The temporary folder.
    folder: TempDir,
    /// The language host that reports the project.
    host: FakeHostProgram,
}

impl Shop {
    /// Writes the files.
    ///
    /// # Errors
    ///
    /// Returns why they could not be written.
    fn new() -> io::Result<Self> {
        let folder = tempfile::tempdir()?;
        let project = folder.path().join("App").join("App.csproj");
        for name in ["App/App.csproj", "App/Shelf.cs", "App/Deep/Down/Drawer.cs", "App/node_modules/tool/index.js", ".git/config"] {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap_or_else(|| folder.path()))?;
            fs::write(path, "old")?;
        }
        fs::write(folder.path().join("Shop.slnx"), "<Solution><Project Path=\"App/App.csproj\" /></Solution>")?;
        let host = FakeHostProgram::reporting(&[(&project, Vec::new())])?;
        Ok(Self { folder, host })
    }

    /// Returns the path of `name`, which is written with `/`.
    fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.folder.path().to_path_buf(), |path, part| path.join(part))
    }

    /// Saves `content` to the file `name`, is cut off after the step `until`, and returns where the temporary file is: in `.rt/saves`, or beside the file.
    ///
    /// # Errors
    ///
    /// Returns why the save could not come that far.
    fn cut_off(&self, name: &str, content: &str, until: SaveStep, is_in_saves: bool) -> io::Result<PathBuf> {
        let path = self.path(name);
        if is_in_saves { cut_off_in_saves(self.folder.path(), &path, content, until) } else { cut_off(&path, content, until) }
    }

    /// Starts loading the solution.
    fn load(&self) -> SolutionLoad {
        SolutionLoad::start(self.path("Shop.slnx"), self.host.launch_options(), persons_clearance())
    }
}

/// Returns every event of `load` until no more can come.
fn all_events(load: &SolutionLoad) -> Vec<SolutionLoadEvent> {
    let mut events = Vec::new();
    while let Ok(event) = load.events().recv_blocking() {
        events.push(event);
    }
    events
}

/// Returns at which place in `events` it is told that the save of the file at `path` came to `expected`, when that is told exactly once.
fn place_of_recovery(events: &[SolutionLoadEvent], path: &Path, expected: &SaveRecovery) -> Option<usize> {
    let mut places = events.iter().enumerate().filter_map(|(place, event)| {
        let SolutionLoadEvent::SaveRecovered { target, recovery, .. } = event else { return None };
        is_same_path(target, path).then_some((place, recovery))
    });
    let (place, recovery) = places.next()?;
    (places.next().is_none() && recovery == expected).then_some(place)
}

/// Returns at which place in `events` the first project is reported.
fn place_of_project(events: &[SolutionLoadEvent]) -> Option<usize> {
    events.iter().position(|event| matches!(event, SolutionLoadEvent::ProjectEvaluated { .. }))
}

/// Returns at which place in `events` the solution file is reported as read.
fn place_of_solution(events: &[SolutionLoadEvent]) -> Option<usize> {
    events.iter().position(|event| matches!(event, SolutionLoadEvent::SolutionRead(_)))
}

/// Covers FILECMD-042 and FILECMD-044: the solution file, whose save was cut off, is whole again before it is read, also when it was missing, and wherever the
/// temporary file is.
#[test]
fn start_when_the_save_of_the_solution_file_was_cut_off_should_read_the_new_one() {
    for (step, is_in_saves) in COMPLETE_STEPS.iter().flat_map(|step| [(*step, true), (*step, false)]) {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Shop.slnx");
        fs::write(&path, "<Solution />").expect("the solution file can be written");
        let text = "<Solution><Project Path=\"New/New.csproj\" /></Solution>";
        let saved = if is_in_saves { cut_off_in_saves(folder.path(), &path, text, step) } else { cut_off(&path, text, step) };
        let temporary = saved.expect("the save starts");
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));

        // Act
        let load = SolutionLoad::start(path.clone(), options, persons_clearance());

        // Assert
        let events = all_events(&load);
        let [
            SolutionLoadEvent::SaveRecovered { target, temporary_path, recovery },
            SolutionLoadEvent::SolutionRead(solution),
            SolutionLoadEvent::Failed(failure),
        ] = events.as_slice()
        else {
            panic!("{step:?}, in .rt/saves: {is_in_saves}: {events:?}")
        };
        assert!(is_same_path(target, &path) && is_same_path(temporary_path, &temporary), "{step:?}, in .rt/saves: {is_in_saves}: {events:?}");
        assert_eq!(recovery, &SaveRecovery::Finished, "{step:?}, in .rt/saves: {is_in_saves}");
        assert_eq!(solution.project_paths(), [folder.path().join("New").join("New.csproj")], "{step:?}, in .rt/saves: {is_in_saves}");
        assert!(matches!(failure, WorkspaceError::HostStartFailed { .. }), "{step:?}, in .rt/saves: {is_in_saves}: {failure:?}");
    }
}

/// Covers FILECMD-044: every save in `.rt/saves` is finished before anything is read, wherever in the solution its file is.
#[test]
fn start_when_there_are_saves_in_the_folder_for_them_should_finish_them_before_anything_is_read() {
    for step in COMPLETE_STEPS {
        // Arrange
        let shop = Shop::new().expect("the files can be written");
        let names = ["App/App.csproj", "App/Shelf.cs", "App/Deep/Down/Drawer.cs"];
        let temporaries = names.map(|name| shop.cut_off(name, "new", step, true).expect("the save starts"));

        // Act
        let load = shop.load();

        // Assert
        let events = all_events(&load);
        let read = place_of_solution(&events).unwrap_or_else(|| panic!("{step:?}: the solution was not read: {events:?}"));
        for name in names {
            let place = place_of_recovery(&events, &shop.path(name), &SaveRecovery::Finished);
            assert!(place.is_some_and(|known| known < read), "{step:?}: {name}: {events:?}");
            assert_eq!(fs::read_to_string(shop.path(name)).ok().as_deref(), Some("new"), "{step:?}: {name}");
        }
        assert!(temporaries.iter().all(|path| !path.exists()), "{step:?}");
        assert_eq!(fs::read_dir(shop.path(".rt/saves")).map(Iterator::count).ok(), Some(0), "{step:?}: something is left");
        assert!(events.contains(&SolutionLoadEvent::Finished), "{step:?}: {events:?}");
    }
}

/// Covers FILECMD-042 and FILECMD-044: a temporary file that could only be beside its file is found at any time, and does not hold up the projects.
#[test]
fn start_when_saves_beside_the_files_were_cut_off_should_finish_them() {
    for step in COMPLETE_STEPS {
        // Arrange
        let shop = Shop::new().expect("the files can be written");
        let names = ["App/App.csproj", "App/Shelf.cs", "App/Deep/Down/Drawer.cs"];
        for name in names {
            shop.cut_off(name, "new", step, false).expect("the save starts");
        }

        // Act
        let load = shop.load();

        // Assert
        let events = all_events(&load);
        for name in names {
            assert!(place_of_recovery(&events, &shop.path(name), &SaveRecovery::Finished).is_some(), "{step:?}: {name}: {events:?}");
            assert_eq!(fs::read_to_string(shop.path(name)).ok().as_deref(), Some("new"), "{step:?}: {name}");
        }
        assert!(place_of_project(&events).is_some() && events.contains(&SolutionLoadEvent::Finished), "{step:?}: {events:?}");
    }
}

/// Covers FILECMD-044: a project file that is missing is not read, and so not reported as missing, before its own folder was looked at for its save.
#[test]
fn start_when_a_project_file_is_missing_should_finish_the_save_beside_it_first() {
    // Arrange
    let shop = Shop::new().expect("the files can be written");
    let project = shop.path("App/App.csproj");
    shop.cut_off("App/App.csproj", "new", SaveStep::NameMissing, false).expect("the save starts");
    let was_missing = !project.exists();

    // Act
    let load = shop.load();

    // Assert
    let events = all_events(&load);
    let recovered = place_of_recovery(&events, &project, &SaveRecovery::Finished);
    assert!(was_missing);
    assert!(recovered.is_some() && recovered < place_of_project(&events), "{events:?}");
    assert_eq!(fs::read_to_string(&project).ok().as_deref(), Some("new"));
}

/// Covers FILECMD-044: saves that a solution from somebody else brings for a file elsewhere, or for one that Git reads, are told as failed. The solution opens
/// all the same.
#[test]
fn start_when_a_save_is_forged_should_tell_it_and_leave_it_alone() {
    for place in ["..%2Fnotes.txt", "%2Fnotes.txt", ".git%2Fhooks%2Fpost-checkout", ".rt%2Fnotes.txt", "out%2Fnotes.txt"] {
        // Arrange
        let outside = tempfile::tempdir().expect("a temporary folder can be created");
        let shop = Shop::new().expect("the files can be written");
        link_folder(outside.path(), &shop.path("out")).expect("a link can be made");
        let temporary = shop.cut_off("notes.txt", "new", SaveStep::MarkedComplete, true).expect("the save starts");
        let name = temporary.file_name().map_or_default(|known| known.to_string_lossy().replace("notes.txt.tmp", &format!("{place}.tmp")));
        let forged = temporary.with_file_name(name);
        fs::rename(&temporary, &forged).expect("the file can be renamed");

        // Act
        let load = shop.load();

        // Assert
        let events = all_events(&load);
        let told: Vec<_> = events
            .iter()
            .filter_map(
                |event| if let SolutionLoadEvent::SaveRecovered { temporary_path, recovery, .. } = event { Some((temporary_path, recovery)) } else { None },
            )
            .collect();
        assert!(
            matches!(told.as_slice(), [(path, SaveRecovery::Failed { reason })] if is_same_path(path, &forged) && !reason.is_empty()),
            "{place}: {events:?}"
        );
        assert!(forged.exists() && events.contains(&SolutionLoadEvent::Finished), "{place}: {events:?}");
        assert_eq!(fs::read_dir(outside.path()).map(Iterator::count).ok(), Some(0), "{place}");
        assert!(!shop.path(".git/hooks/post-checkout").exists() && !shop.path(".rt/notes.txt").exists(), "{place}");
    }
}

/// Covers FILECMD-042: folders that hold no work of the user are not looked through, however many files they have.
#[test]
fn start_when_saves_in_folders_of_tools_were_cut_off_should_leave_them() {
    // Arrange
    let shop = Shop::new().expect("the files can be written");
    let temporaries =
        ["App/node_modules/tool/index.js", ".git/config"].map(|name| cut_off(&shop.path(name), "new", SaveStep::Written).expect("the save starts"));

    // Act
    let load = shop.load();

    // Assert
    let events = all_events(&load);
    assert!(!events.iter().any(|event| matches!(event, SolutionLoadEvent::SaveRecovered { .. })), "{events:?}");
    assert!(events.contains(&SolutionLoadEvent::Finished), "{events:?}");
    assert!(temporaries.iter().all(|path| path.exists()));
}

/// Covers FILECMD-042: what cannot be finished without the user, or at all, is told and stays as it is. The solution opens all the same.
#[test]
fn start_when_a_save_cannot_be_finished_should_tell_it_and_keep_everything() {
    for is_in_saves in [true, false] {
        // Arrange
        let shop = Shop::new().expect("the files can be written");
        let (changed, incomplete) = (shop.path("App/Shelf.cs"), shop.path("App/Deep/Down/Drawer.cs"));
        let changed_temporary = shop.cut_off("App/Shelf.cs", "new", SaveStep::MarkedComplete, is_in_saves).expect("the save starts");
        fs::write(&changed, "somebody else's").expect("the file can be written");
        let incomplete_temporary = shop.cut_off("App/Deep/Down/Drawer.cs", "new", SaveStep::PartlyWritten, is_in_saves).expect("the save starts");

        // Act
        let load = shop.load();

        // Assert
        let events = all_events(&load);
        assert!(place_of_recovery(&events, &incomplete, &SaveRecovery::Incomplete).is_some(), "{events:?}");
        let versions = events.iter().find_map(|event| {
            let SolutionLoadEvent::SaveRecovered { target, recovery: SaveRecovery::Changed(versions), .. } = event else { return None };
            is_same_path(target, &changed).then_some(versions)
        });
        let contents = versions.map(|known| [SavedVersion::Current, SavedVersion::New].map(|version| known.version(version).content().to_vec()));
        assert_eq!(contents, Some([b"somebody else's".to_vec(), b"new".to_vec()]), "{events:?}");
        assert_eq!(fs::read_to_string(&changed).ok().as_deref(), Some("somebody else's"));
        assert_eq!(fs::read_to_string(&incomplete).ok().as_deref(), Some("old"));
        assert!(changed_temporary.exists() && incomplete_temporary.exists());
        assert!(events.contains(&SolutionLoadEvent::Finished), "{events:?}");
    }
}

/// Covers FILECMD-042: another Rustide that is just saving the solution file is waited for. When it crashes meanwhile its save is finished.
#[test]
fn start_when_the_solution_file_is_being_saved_should_wait_for_the_save() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Shop.slnx");
    fs::write(&path, "broken").expect("the solution file can be written");
    let saves = SavesFolder::new(folder.path(), &folder.path().join(".rt").join("saves"));
    let held = start_whole_file_through(&saves, &path, b"<Solution />", SaveStep::NameMissing).expect("the save starts");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));

    // Act
    let load = SolutionLoad::start(path.clone(), options, persons_clearance());
    drop(held);

    // Assert
    let events = all_events(&load);
    let recovered = place_of_recovery(&events, &path, &SaveRecovery::Finished);
    assert!(recovered.is_some() && recovered < place_of_solution(&events), "{events:?}");
}

/// Covers FILECMD-042: a save that goes on running is left alone and told in the end, and the projects do not wait for it.
#[test]
fn start_when_a_save_goes_on_running_should_tell_it_and_leave_it_alone() {
    // Arrange
    let shop = Shop::new().expect("the files can be written");
    let path = shop.path("App/Deep/Down/Drawer.cs");
    let held = start_whole_file(&path, b"new", SaveStep::MarkedComplete).expect("the save starts");

    // Act
    let load = shop.load();

    // Assert
    let events = all_events(&load);
    let told = place_of_recovery(&events, &path, &SaveRecovery::StillRunning);
    let finished = events.iter().position(|event| event == &SolutionLoadEvent::Finished);
    assert!(finished.is_some() && finished < told, "{events:?}");
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("old"));
    assert!(held.temporary_path().exists());
}
