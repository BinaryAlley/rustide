//! Integration tests for [`SolutionState`] (specs/shell/solution-folder-state.md, ADR 0007): which folder belongs to the open solution, and that agents reach
//! neither it nor the key.

use std::path::{Path, PathBuf};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, FileAccess, FolderPlace, SolutionService, SolutionState, StatusMessage, fixtures::expect_other_threads,
};
use rustide_workspace::{HostLaunchOptions, SolutionStateFolder, StateFileName, fixtures::SolutionOnDisk};

/// What an agent is told about the folders (MCPOPTIONS-054).
const REFUSAL: &str = "This did not run. AI agents cannot change Rustide's own settings files.";

/// What an agent is told about every place outside its folders, whatever is there (MCPOPTIONS-059, MCPOPTIONS-062).
const OUTSIDE: &str = "This did not run. The file is outside the folders AI agents may use.";

/// Returns an application that has a service for the open solution and remembers things with the key in `key_folder`.
fn application(key_folder: Option<PathBuf>) -> (TestAppContext, Entity<SolutionService>) {
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| {
        app.set_global(StatusMessage::default());
        SolutionState::start(app, key_folder);
        app.new(|_| SolutionService::new(options))
    });
    context.run_until_parked();
    (context, service)
}

/// Opens the solution `files` and lets it load.
fn open(context: &mut TestAppContext, service: &Entity<SolutionService>, files: &SolutionOnDisk) {
    let load = files.load();
    service.update(context, |solution, update_context| solution.open_load(load, update_context));
    context.run_until_parked();
}

/// Opens the solution at `path` as the application does, and waits until it is there.
fn open_at(context: &mut TestAppContext, service: &Entity<SolutionService>, path: PathBuf) {
    expect_other_threads(context);
    let (signal, opened) = async_channel::bounded::<()>(1);
    let _subscription = context.update(|app| {
        app.observe(service, move |changed, observer_app| {
            if changed.read(observer_app).session().is_some() {
                signal.close();
            }
        })
    });
    service.update(context, |solution, update_context| solution.open(path, update_context));
    context.executor().allow_parking();
    let _closed = context.foreground_executor().block_test(opened.recv());
    context.run_until_parked();
}

/// Returns where the folder of the open solution is, if there is one.
fn folder_path(context: &TestAppContext) -> Option<PathBuf> {
    context.read(SolutionState::folder).as_ref().map(SolutionStateFolder::path).map(Path::to_path_buf)
}

/// Returns what `origin` is told, without asking the disk and then with asking it, when it wants to use `path`.
fn answers(context: &TestAppContext, origin: CommandOrigin, path: &Path) -> [Result<(), String>; 2] {
    let access = context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| FileAccess::now(origin_app)));
    [access.check(path, None), access.check_on_disk(path)]
}

/// Returns the answer that refuses an agent one of the folders.
fn refused() -> Result<(), String> {
    Err(REFUSAL.to_owned())
}

/// Returns the answer that refuses an agent a place outside its folders.
fn outside() -> Result<(), String> {
    Err(OUTSIDE.to_owned())
}

/// Returns an agent that was given the folder around each of `solutions`, which has the solution's folder and that of the key in it.
fn agent_around(context: &TestAppContext, solutions: &[&SolutionOnDisk]) -> CommandOrigin {
    let connection = AgentConnectionId::new(1);
    let folders = solutions.iter().filter_map(|files| files.solution_folder().parent().map(FolderPlace::new)).collect();
    context.update(|app| AgentFolders::give(app, connection, folders));
    CommandOrigin::Agent(Some(connection))
}

/// Covers SOLSTATE-001 and SOLSTATE-004: the folder is that of the solution that is open now, and opening one creates nothing.
#[test]
fn folder_when_solutions_are_opened_and_closed_should_be_that_of_the_open_one() {
    // Arrange
    let (first, second) = (SolutionOnDisk::new(), SolutionOnDisk::new());
    let (mut context, service) = application(Some(first.key_folder()));
    let mut found = vec![folder_path(&context)];

    // Act
    for files in [&first, &second] {
        open(&mut context, &service, files);
        found.push(folder_path(&context));
    }
    service.update(&mut context, SolutionService::close);
    found.push(folder_path(&context));

    // Assert
    let path_of = |files: &SolutionOnDisk| Some(files.solution_folder().join(".rt").join("Shop.slnx"));
    assert_eq!(found, [None, path_of(&first), path_of(&second), None]);
    assert!(!first.path("Shop/.rt").exists() && !second.path("Shop/.rt").exists(), "nothing was to be remembered");
}

/// Covers ADR 0007: the folder uses the key of the application, so what it writes can be read after a restart.
#[test]
fn folder_when_a_feature_writes_to_it_should_mark_the_file_with_the_applications_key() {
    // Arrange
    let files = SolutionOnDisk::new();
    let (mut context, service) = application(Some(files.key_folder()));
    open(&mut context, &service, &files);
    let name = StateFileName::try_new("documents.json").expect("the name stays in the folder");
    let folder = context.read(SolutionState::folder).expect("a solution is open");

    // Act
    let written = folder.write(&name, b"{}");

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(files.state_folder().read(&name).as_deref(), Some(&b"{}"[..]));
}

/// Covers ADR 0007: whoever does not start it, as most tests do not, and a system that names no folder for the key have nothing remembered.
#[test]
fn folder_when_nothing_is_to_be_remembered_should_be_none() {
    // Arrange
    let files = SolutionOnDisk::new();
    let (mut without_key, first_service) = application(None);
    let mut never_started = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let second_service = never_started.update(|app| {
        app.set_global(StatusMessage::default());
        app.new(|_| SolutionService::new(options))
    });

    for (case, context, service) in [("no folder is known", &mut without_key, &first_service), ("never started", &mut never_started, &second_service)] {
        // Act
        open(context, service, &files);

        // Assert
        assert_eq!(folder_path(context), None, "case: {case}");
    }
}

/// Covers SOLSTATE-006 and MCPOPTIONS-054: both folders and everything in them are closed to agents, whether they exist yet or not and however the path is
/// spelled, and open to everybody else.
#[test]
fn start_when_called_should_close_both_folders_to_agents_only() {
    // Arrange
    let files = SolutionOnDisk::new();
    let (mut context, service) = application(Some(files.key_folder()));
    open(&mut context, &service, &files);
    let given = FolderPlace::new(files.path("Computer"));
    let connection = AgentConnectionId::new(1);
    context.update(|app| AgentFolders::give(app, connection, vec![given]));
    let agent = CommandOrigin::Agent(Some(connection));
    let spelled = |text: &str| PathBuf::from(format!("{}/{text}", files.path("Shop/..").display()));
    let mut closed = vec![
        files.path("Shop/.rt"),
        files.path("Shop/.rt/.gitignore"),
        files.path("Shop/.rt/Shop.slnx/documents.json"),
        files.path("Shop/.rt/Shop.slnx/builds/a.json"),
        files.path("Shop/.rt/Another.sln/documents.json"),
        files.path("Computer/Rustide"),
        files.path("Computer/Rustide/solution-folder.key"),
        spelled("Shop/App/../.rt/Shop.slnx/documents.json"),
        spelled("Shop/./.rt//Shop.slnx/documents.json"),
        spelled("Computer/missing/../Rustide/solution-folder.key"),
    ];
    if cfg!(windows) {
        closed.extend([
            spelled(r"SHOP\.RT\shop.slnx\documents.json"),
            spelled(r"Shop\.rt.\Shop.slnx\documents.json"),
            spelled(r"Shop\.rt "),
            spelled(r"computer\rustide\SOLUTION-FOLDER.KEY"),
        ]);
    }

    for exists in [false, true] {
        if exists {
            let name = StateFileName::try_new("documents.json").expect("the name stays in the folder");
            files.state_folder().write(&name, b"{}").expect("the folder is writable");
        }
        for path in &closed {
            // Act
            let told = answers(&context, agent, path);

            // Assert
            assert_eq!(told, [refused(), refused()], "path: {}, the folders exist: {exists}", path.display());
            assert_eq!(answers(&context, CommandOrigin::User, path), [Ok(()), Ok(())], "path: {}", path.display());
        }
    }
    for open_path in ["Shop/App/Cart.cs", "Shop/rt/a.txt", "Shop/.rtf/a.txt", "Shop/a.rt", "Computer/notes.txt"] {
        assert_eq!(answers(&context, agent, &files.path(open_path)), [Ok(()), Ok(())], "path: {open_path}");
    }
}

/// Covers SOLSTATE-006 for names that only the disk can tell about: a link with an ordinary name, and, on Windows, the one that names the folder as a stream
/// and the short one that some disks give it. An agent that may use only the solution's folder is told of the link that leads out of it what it is told of
/// every other place outside (MCPOPTIONS-062).
#[test]
fn start_when_another_name_leads_to_the_folders_should_refuse_agents_there() {
    // Arrange
    let files = SolutionOnDisk::new();
    let (mut context, service) = application(Some(files.key_folder()));
    open(&mut context, &service, &files);
    let name = StateFileName::try_new("documents.json").expect("the name stays in the folder");
    files.state_folder().write(&name, b"{}").expect("the folder is writable");
    files.link_folder("Shop/Way", "Shop/.rt");
    files.link_folder("Shop/Key", "Computer");
    let links = ["Shop/Way/Shop.slnx/documents.json", "Shop/Key/Rustide/solution-folder.key"].map(|path| files.path(path));
    let others = ["Shop/.rt::$INDEX_ALLOCATION/Shop.slnx/documents.json", "Shop/RT~1/Shop.slnx/documents.json"].map(|path| files.path(path));

    let given = agent_around(&context, &[&files]);

    for path in links.iter().chain(others.iter().filter(|path| path.exists())) {
        // Act
        let [with_folder, without] = [given, CommandOrigin::Agent(None)].map(|agent| answers(&context, agent, path)[1].clone());

        // Assert
        let leads_out = *path == links[1];
        assert_eq!(with_folder, refused(), "path: {}", path.display());
        assert_eq!(without, if leads_out { outside() } else { refused() }, "path: {}", path.display());
    }
}

/// Covers SOLSTATE-006 when Rustide itself knows both folders by a link, as when the user opens a solution through one: an agent that names the real folder is
/// refused there too. Neither folder exists yet when Rustide closes it. An agent that may use only the solution's folder is told that `.rt` is closed, under
/// both names of that folder. The folder of the key is a place outside for it like every other, under both names too (MCPOPTIONS-062).
#[test]
fn open_when_the_folders_are_reached_through_links_should_refuse_agents_where_they_really_are() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Shop/Shop.slnx", "<Solution />");
    files.write("Computer/notes.txt", "");
    files.link_folder("Way", "Shop");
    files.link_folder("KeyWay", "Computer");
    let (mut context, service) = application(Some(files.path("KeyWay/Rustide")));

    // Act
    open_at(&mut context, &service, files.path("Way/Shop.slnx"));

    // Assert
    let name = StateFileName::try_new("documents.json").expect("the name stays in the folder");
    files.state_folder().write(&name, b"{}").expect("the folder is writable");
    let agents = [agent_around(&context, &[&files]), CommandOrigin::Agent(None)];
    let cases = [
        ("Way/.rt/Shop.slnx/documents.json", [refused(), refused()]),
        ("Shop/.rt/Shop.slnx/documents.json", [refused(), refused()]),
        ("KeyWay/Rustide/solution-folder.key", [refused(), outside()]),
        ("Computer/Rustide/solution-folder.key", [refused(), outside()]),
        ("Computer/notes.txt", [Ok(()), outside()]),
    ];
    for (path, expected) in cases {
        assert!(files.path(path).is_file(), "path: {path}");
        let told = agents.map(|agent| answers(&context, agent, &files.path(path))[1].clone());
        assert_eq!(told, expected, "path: {path}, for an agent with the folder around both and for one without");
    }
}

/// Covers SOLSTATE-006 over time: every folder with the name `.rt` is closed to agents at every moment, whatever solution it belongs to: before a solution is
/// opened, while it opens, with another one and without any. A Rustide that opens the solution later believes what is there. The folder of the key is closed
/// from the start of the application on in the same way. An agent that may use the folders around them is told that they are closed. One that may use only the
/// folder of the open solution is told so of the `.rt` in there, and of all others that they are outside (MCPOPTIONS-062).
#[test]
fn open_when_solutions_are_opened_and_closed_should_refuse_agents_in_both_folders_at_every_moment() {
    // Arrange
    let (first, second) = (SolutionOnDisk::new(), SolutionOnDisk::new());
    let (mut context, service) = application(Some(first.key_folder()));
    let paths = [
        first.path("Shop/.rt/Shop.slnx/documents.json"),
        second.path("Shop/.rt/Shop.slnx/documents.json"),
        first.key_folder(),
        first.key_folder().join("solution-folder.key"),
    ];
    drop(first.load());
    let given = agent_around(&context, &[&first, &second]);
    let told = |current: &TestAppContext| [given, CommandOrigin::Agent(None)].map(|agent| paths.each_ref().map(|path| answers(current, agent, path)));
    let before = told(&context);

    // Act
    service.update(&mut context, |solution, update_context| solution.open(first.solution_path(), update_context));
    let while_it_opens = told(&context);
    open(&mut context, &service, &second);
    let with_another = told(&context);
    service.update(&mut context, SolutionService::close);
    let without_any = told(&context);

    // Assert
    let [closed, elsewhere] = [refused(), outside()].map(|answer| [answer.clone(), answer]);
    let nothing_inside = || [(); 4].map(|()| elsewhere.clone());
    let second_inside = [elsewhere.clone(), closed.clone(), elsewhere.clone(), elsewhere.clone()];
    let moments = [
        ("before", before, nothing_inside()),
        ("while it opens", while_it_opens, nothing_inside()),
        ("with another", with_another, second_inside),
        ("without any", without_any, nothing_inside()),
    ];
    for (moment, [with_folders, without], expected) in moments {
        assert_eq!(with_folders, [(); 4].map(|()| closed.clone()), "{moment}, with the folders around, an answer for each of {paths:?}");
        assert_eq!(without, expected, "{moment}, without them, an answer for each of {paths:?}");
    }
}
