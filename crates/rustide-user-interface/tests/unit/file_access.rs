//! Unit tests for [`FileAccess`].

use std::{
    error::Error,
    fs, io,
    path::{Path, PathBuf},
};

use gpui::{AppContext as _, TestAppContext};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandOrigin};
use rustide_platform::PathDestination;
use rustide_testkit::link_folder;
use rustide_workspace::HostLaunchOptions;
use tempfile::TempDir;

use crate::{
    AgentFolders, ClosedFolder, ClosedFolders, CommandDispatcher, DocumentWell, FileAccess, FolderPlace, GIT_FOLDER_REFUSAL, SolutionService, StatusMessage,
    file_access::{OUTSIDE_REFUSAL, UNKNOWN_PLACE_REFUSAL},
    register_shell_commands,
    settings_registry::SETTINGS_FOLDER_REFUSAL,
};

/// What an agent is told about the closed folder of these tests.
const REFUSAL: &str = "This did not run. The folder is closed.";

/// Somebody who runs a command with a connection of their own.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(3)));

/// An application with a solution open, in whose folder a folder is closed.
struct ClosedShell {
    /// The application.
    context: TestAppContext,
    /// The solution's folder, which holds the closed one, named `closed`.
    folder: TempDir,
}

impl ClosedShell {
    /// Creates the folders, opens the solution as a person, so that agents may use its folder (MCPOPTIONS-059), and closes the one folder.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn new() -> Result<Self, Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        fs::create_dir_all(folder.path().join("closed"))?;
        let solution_file = folder.path().join("Sample.slnx");
        fs::write(&solution_file, "<Solution />")?;
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (signal, loaded) = async_channel::bounded::<()>(1);
        let _subscription = context.update(|app| {
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents)?;
            let subscription = app.observe(&solution, move |service, observer_app| {
                if service.read(observer_app).session().is_some() && !service.read(observer_app).is_loading() {
                    signal.close();
                }
            });
            solution.update(app, |service, service_context| service.open(solution_file, service_context));
            Ok::<_, Box<dyn Error>>(subscription)
        })?;
        context.executor().allow_parking();
        let _closed = context.foreground_executor().block_test(loaded.recv());
        context.update(|app| ClosedFolders::close(app, ClosedFolder::new(folder.path().join("closed"), REFUSAL)));
        Ok(Self { context, folder })
    }

    /// Returns what `origin` may use.
    fn access_of(&self, origin: CommandOrigin) -> FileAccess {
        self.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| FileAccess::now(origin_app)))
    }

    /// Returns the files of these tests: an ordinary one, one in the closed folder and one in Git's, with what an agent is told about each.
    fn files(&self) -> [(PathBuf, Result<(), String>); 3] {
        let path = |name: &str| self.folder.path().join(name);
        [
            (path("notes.txt"), Ok(())),
            (path("closed").join("new.txt"), Err(REFUSAL.to_owned())),
            (path(".git").join("config"), Err(GIT_FOLDER_REFUSAL.to_owned())),
        ]
    }
}

/// Makes the links `first` and `second` in `folder`, which lead to each other.
///
/// # Errors
///
/// Returns why one of them could not be made.
fn link_in_a_ring(folder: &Path) -> io::Result<()> {
    link_folder(&folder.join("second"), &folder.join("first"))?;
    link_folder(&folder.join("first"), &folder.join("second"))
}

/// Covers BREAKPOINT-078, MENUBAR-069 and MEMPROF-146: a person can leave the file out and take any, an agent has to name an ordinary one that it may use.
#[test]
fn path_argument_when_called_should_return_the_file_that_may_be_used() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let [(ordinary, _), (closed, _), _] = shell.files();
    let stream = PathBuf::from(format!("{}:stream", ordinary.display()));
    let cases = [
        ("no file", None, Ok(None), false),
        ("an ordinary file", Some(ordinary.clone()), Ok(Some(ordinary)), true),
        ("a file in a closed folder", Some(closed.clone()), Ok(Some(closed)), false),
        ("a relative path", Some(PathBuf::from("notes.txt")), Err("The file has to be given with its absolute path.".to_owned()), false),
        // Only Windows has streams, and elsewhere this is an ordinary name.
        ("a stream of a file", Some(stream.clone()), Ok(Some(stream)), !cfg!(windows)),
    ];
    let (person, agent) = (shell.access_of(CommandOrigin::User), shell.access_of(AGENT));

    for (case, path, expected, is_for_agents) in cases {
        let arguments = path.iter().fold(CommandArguments::default(), |arguments, given| arguments.with("file", given.to_string_lossy()));

        // Act
        let (of_person, of_agent) = (person.path_argument(&arguments, "file"), agent.path_argument(&arguments, "file"));

        // Assert
        assert_eq!(of_person, expected, "{case}");
        assert_eq!(of_agent.is_ok(), is_for_agents, "{case}: {of_agent:?}");
    }
}

/// Covers GITBASE-098 and MCPOPTIONS-054: the answer is the same on the user interface thread, by the name, and in the background, with the disk.
#[test]
fn check_when_an_agent_asks_should_refuse_closed_files_with_their_sentence() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    for origin in [AGENT, CommandOrigin::Agent(None)] {
        let access = shell.access_of(origin);

        for (path, expected) in shell.files() {
            // Act
            let answers = [access.check(&path, None), access.follow(&path).map(drop), access.check_on_disk(&path)];

            // Assert
            assert_eq!(answers, [(); 3].map(|()| expected.clone()), "case: {origin:?}, {path:?}");
        }
        assert!(!access.is_unrestricted(), "case: {origin:?}");
    }
}

/// Covers MCPOPTIONS-054 and MCPOPTIONS-059: the text of a file in a closed folder is withheld from an agent, whether its name or where that leads says so.
/// That of a file outside its folders is not, because a state holds it only while the user has it open. A person is told everything.
#[test]
fn check_text_when_an_agent_reads_should_withhold_only_what_is_in_a_closed_folder() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let (agent, person) = (shell.access_of(AGENT), shell.access_of(CommandOrigin::User));
    let [ordinary, closed, in_git] = shell.files().map(|(path, _)| path);
    let outside = PathBuf::from(if cfg!(windows) { "C:/elsewhere/notes.txt" } else { "/elsewhere/notes.txt" });
    let cases = [(&ordinary, None, true), (&closed, None, false), (&in_git, None, false), (&outside, None, true), (&ordinary, Some(&closed), false)];

    for (path, leads_to, is_told) in cases {
        let destination = leads_to.map(|target| PathDestination::by_name(target));

        // Act
        let texts = [&agent, &person].map(|access| access.check_text(path, destination.as_ref()));
        let uses = [&agent, &person].map(|access| access.check_not_closed(path, destination.as_ref()));

        // Assert
        assert_eq!(texts.each_ref().map(Result::is_ok), [is_told, true], "case: {path:?}, {leads_to:?}");
        assert_eq!(uses.each_ref().map(Result::is_ok), [is_told, true], "case: {path:?}, {leads_to:?}");
    }
    assert_eq!(agent.check_not_closed(&closed, None), Err(REFUSAL.to_owned()));
}

/// Covers MCPOPTIONS-054 for words that were taken from a file: no agent may read those from a closed folder, by the name or by where that leads, and
/// everybody those from elsewhere, also outside the folders of agents. The answer is the same whoever asks.
#[test]
fn needs_of_when_a_file_is_in_a_closed_folder_should_keep_its_words_from_agents() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let [ordinary, closed, in_git] = shell.files().map(|(path, _)| path);
    let outside = PathBuf::from(if cfg!(windows) { "C:/elsewhere/notes.txt" } else { "/elsewhere/notes.txt" });
    let cases = [(&ordinary, None, false), (&closed, None, true), (&in_git, None, true), (&outside, None, false), (&ordinary, Some(&closed), true)];

    for (path, leads_to, is_kept) in cases {
        let destination = leads_to.map(|target| PathDestination::by_name(target));
        for origin in [CommandOrigin::User, AGENT] {
            // Act
            let needs = shell.context.update(|app| CommandDispatcher::run_for(app, origin, |asked| FileAccess::needs_of(asked, path, destination.as_ref())));

            // Assert
            assert_eq!((needs.is_of_closed_file(), needs.is_empty()), (is_kept, !is_kept), "case: {path:?}, {leads_to:?}, {origin:?}");
        }
    }
}

/// Covers MCPOPTIONS-059 and GITBASE-098 for writing: an agent writes to the place that was checked, spelled as the disk has it, and a person to the name.
#[test]
fn place_to_write_when_somebody_saves_should_be_what_was_checked() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let (agent, person) = (shell.access_of(AGENT), shell.access_of(CommandOrigin::User));
    let roundabout = shell.folder.path().join("missing").join("..").join("notes.txt");

    // Act
    let places = [agent.place_to_write(&roundabout), person.place_to_write(&roundabout)];

    // Assert
    let checked = PathDestination::of(&roundabout).path().map(Path::to_path_buf).expect("the disk says where it leads");
    assert_eq!(places, [Ok(checked), Ok(roundabout)]);
    for (path, expected) in shell.files() {
        assert_eq!(agent.place_to_write(&path).map(drop), expected, "case: {path:?}");
    }
}

/// Covers MCPOPTIONS-055 and MCPOPTIONS-059 for whoever asks what somebody else may use: the answer is the one that they get themselves, with the folders of
/// their own connection, whoever is in force, and that one stays in force.
#[test]
fn of_when_somebody_else_is_in_force_should_answer_as_for_the_one_asked_about() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let given = tempfile::tempdir().expect("a folder can be made");
    let connection = AgentConnectionId::new(3);
    shell.context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(given.path())]));
    let mut files = shell.files().map(|(path, _)| path).to_vec();
    files.push(given.path().join("notes.txt"));
    let answers = |access: &FileAccess| files.iter().map(|path| access.check(path, None)).collect::<Vec<_>>();
    let origins = [AGENT, CommandOrigin::Agent(None), CommandOrigin::User, CommandOrigin::Rustide];
    for (asked_about, in_force) in origins.into_iter().flat_map(|asked_about| origins.map(|in_force| (asked_about, in_force))) {
        let expected = shell.access_of(asked_about);

        // Act
        let (access, still_in_force) = shell.context.update(|app| {
            CommandDispatcher::run_for(app, in_force, |origin_app| (FileAccess::of(origin_app, asked_about), CommandDispatcher::origin(origin_app)))
        });

        // Assert
        assert_eq!(answers(&access), answers(&expected), "case: {asked_about:?} while {in_force:?} is in force");
        assert_eq!(access.is_unrestricted(), !matches!(asked_about, CommandOrigin::Agent(_)), "case: {asked_about:?} while {in_force:?} is in force");
        assert_eq!(still_in_force, in_force);
    }
    let of_others = shell.context.read(|app| FileAccess::of(app, CommandOrigin::Agent(None)));
    let of_the_agent = shell.context.read(|app| FileAccess::of(app, AGENT));
    assert_ne!(answers(&of_others), answers(&of_the_agent), "only one of them was given the other folder");
}

/// Covers SOLSTATE-006 for every folder with the name, however it is spelled and whether or not it is there.
#[test]
fn check_when_an_agent_asks_for_a_folder_named_rt_should_refuse_it() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    fs::create_dir_all(shell.folder.path().join(".rt").join("saves")).expect("the folder can be made");
    let (agent, person) = (shell.access_of(AGENT), shell.access_of(CommandOrigin::User));
    for name in [".rt", ".rt/saves/notes.txt", ".RT/.gitignore", "missing/../.rt/saves", "deep/.rt/Other.slnx"] {
        let path = shell.folder.path().join(name);

        // Act
        let answers = [agent.check(&path, None), agent.check_on_disk(&path)];

        // Assert
        assert_eq!(answers, [(); 2].map(|()| Err(SETTINGS_FOLDER_REFUSAL.to_owned())), "case: {name}");
        assert_eq!(person.check_on_disk(&path), Ok(()), "case: {name}");
    }
    assert_eq!(agent.check_on_disk(&shell.folder.path().join(".rtf")), Ok(()));
}

/// Covers MCPOPTIONS-054 for whoever asks for many files: once the folders were followed, what lies in one is refused by the path that the disk has for it.
#[test]
fn with_followed_folders_when_a_folder_was_closed_by_another_name_should_close_it_by_its_own_too() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let path = |name: &str| shell.folder.path().join(name);
    fs::create_dir_all(path("other")).expect("the folder can be made");
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(path("named").join("..").join("other"), REFUSAL)));
    let access = shell.access_of(AGENT);
    let notes = path("notes.txt");
    let check = |asked: &FileAccess, leads_to: PathBuf| asked.check(&notes, Some(&PathDestination::of(&leads_to)));

    // Act
    let followed = access.with_followed_folders();

    // Assert
    assert_eq!(check(&access, path("other").join("new.txt")), Ok(()), "nobody knows yet where the name leads");
    assert_eq!(check(&followed, path("other").join("new.txt")), Err(REFUSAL.to_owned()));
    assert_eq!(check(&followed, notes.clone()), Ok(()));
    assert!(shell.access_of(CommandOrigin::User).with_followed_folders().is_unrestricted());
}

/// Covers GITBASE-098, "People are not affected", and what Rustide does by itself, such as when nothing runs.
#[test]
fn check_when_no_agent_asks_should_allow_every_file() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let outside_commands = shell.context.read(FileAccess::now);
    for access in [shell.access_of(CommandOrigin::User), shell.access_of(CommandOrigin::Rustide), outside_commands] {
        for (path, _) in shell.files() {
            // Act
            let answers = [access.check(&path, Some(&PathDestination::of(&path))), access.check_on_disk(&path)];
            let followed = access.follow(&path);

            // Assert
            assert_eq!(answers, [Ok(()), Ok(())], "case: {path:?}");
            assert_eq!(followed, Ok(PathDestination::of(&path)), "where it leads is needed for others: {path:?}");
        }
        assert!(access.is_unrestricted());
    }
}

/// Covers GITBASE-098 for a document that was opened through a link with an ordinary name, which only the disk could tell.
#[test]
fn check_when_the_path_was_followed_before_should_decide_by_where_it_leads() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let access = shell.access_of(AGENT);
    let [(ordinary, _), (closed, _), _] = shell.files();

    // Act
    let by_name = access.check(&ordinary, None);
    let by_destination = access.check(&ordinary, Some(&PathDestination::of(&closed)));

    // Assert
    assert_eq!(by_name, Ok(()));
    assert_eq!(by_destination, Err(REFUSAL.to_owned()));
}

/// Covers MCPOPTIONS-062: a path in the agent's folder that leads nobody knows where is refused with a sentence of its own, and one without a name, which is in
/// none of the agent's folders, like every other place outside.
#[test]
fn check_when_nobody_can_say_where_a_path_leads_should_refuse_it_to_agents() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let access = shell.access_of(AGENT);
    link_in_a_ring(shell.folder.path()).expect("the links can be made");

    // Act
    let inside = access.check_on_disk(&shell.folder.path().join("first").join("notes.txt"));
    let nameless = access.check(&PathBuf::new(), None);

    // Assert
    assert_eq!(inside, Err(UNKNOWN_PLACE_REFUSAL.to_owned()));
    assert_eq!(nameless, Err(OUTSIDE_REFUSAL.to_owned()));
}

/// Covers MCPOPTIONS-062: for every place outside the agent's folders the sentence is the same, by the name and with the disk, whatever is there, so an agent
/// cannot find out what is.
#[test]
fn check_when_the_path_is_outside_should_say_the_same_for_every_place() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let elsewhere = tempfile::tempdir().expect("a temporary folder can be created");
    let path = |name: &str| elsewhere.path().join(name);
    for folder in [".git", ".rt", "closed", "folder"] {
        fs::create_dir_all(path(folder)).expect("the folder can be made");
        fs::write(path(folder).join("config"), "text").expect("the file can be written");
    }
    link_in_a_ring(elsewhere.path()).expect("the links can be made");
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(path("closed"), REFUSAL)));
    let access = shell.access_of(AGENT);

    for name in ["folder", "folder/config", "missing/notes.txt", ".git", ".git/config", ".rt/config", "closed/config", "first/notes.txt"] {
        // Act
        let answers = [access.check(&path(name), None), access.check_on_disk(&path(name)), access.follow(&path(name)).map(drop)];

        // Assert
        assert_eq!(answers, [(); 3].map(|()| Err(OUTSIDE_REFUSAL.to_owned())), "case: {name}");
    }
}

/// Covers MCPOPTIONS-062 for links in the agent's folder that lead outside: the refusal does not tell what they lead to.
#[test]
fn check_on_disk_when_a_link_leads_outside_should_not_tell_what_is_there() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let elsewhere = tempfile::tempdir().expect("a temporary folder can be created");
    let access = shell.access_of(AGENT);

    for (name, link) in [(".git", "history"), (".rt", "kept"), ("folder", "ordinary"), ("missing", "gone")] {
        if name != "missing" {
            fs::create_dir_all(elsewhere.path().join(name)).expect("the folder can be made");
        }
        link_folder(&elsewhere.path().join(name), &shell.folder.path().join(link)).expect("the link can be made");

        // Act
        let answer = access.check_on_disk(&shell.folder.path().join(link).join("config"));

        // Assert
        assert_eq!(answer, Err(OUTSIDE_REFUSAL.to_owned()), "case: {name}");
    }
}

/// Covers MCPOPTIONS-062, "The name decides first: the disk is asked about a path only when its name lies in one of those folders". A path outside whose link
/// leads into the agent's folder can only be allowed by somebody who has asked the disk, and for a path on another computer that would contact it.
#[test]
fn check_on_disk_when_only_a_link_outside_leads_inside_should_refuse_the_path_by_its_name() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let elsewhere = tempfile::tempdir().expect("a temporary folder can be created");
    let link = elsewhere.path().join("back");
    link_folder(shell.folder.path(), &link).expect("the link can be made");
    let access = shell.access_of(AGENT);

    // Act
    let answers = [access.check_on_disk(&link.join("notes.txt")), access.follow(&link.join("notes.txt")).map(drop)];

    // Assert
    assert_eq!(answers, [(); 2].map(|()| Err(OUTSIDE_REFUSAL.to_owned())));
}

/// Covers MCPOPTIONS-062 for whoever asks for many files at once: the answer is that of [`FileAccess::follow`], also where the path leads, and a path outside
/// the folders is refused by its name although a link there leads inside.
#[test]
fn follow_in_folders_when_asked_should_answer_as_for_one_file() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let elsewhere = tempfile::tempdir().expect("a temporary folder can be created");
    let link = elsewhere.path().join("back");
    link_folder(shell.folder.path(), &link).expect("the link can be made");
    let access = shell.access_of(AGENT);
    let followed = access.with_followed_folders();
    let mut files = shell.files().to_vec();
    files.push((link.join("notes.txt"), Err(OUTSIDE_REFUSAL.to_owned())));

    for (path, expected) in files {
        // Act
        let answer = followed.follow_in_folders(&path);

        // Assert
        assert_eq!(answer, access.follow(&path), "case: {path:?}");
        assert_eq!(answer, expected.map(|()| PathDestination::of(&path)), "case: {path:?}");
    }
}

/// Covers GITBASE-098 for a folder that becomes known after an agent has begun something: whoever asks again gets the new answer.
#[test]
fn now_when_a_folder_is_closed_later_should_know_it_from_then_on() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let [(ordinary, _), ..] = shell.files();
    let before = shell.access_of(AGENT).check(&ordinary, None);

    // Act
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(shell.folder.path(), "all of it")));

    // Assert
    assert_eq!(before, Ok(()));
    assert_eq!(shell.access_of(AGENT).check(&ordinary, None), Err("all of it".to_owned()));
}

/// Covers DEBUGRUN-117: an agent is told of a file of another program only when it was found out that its path leads into a folder of the agent; its name alone
/// is not enough. A person is told of every one.
#[test]
fn check_told_file_when_nobody_found_out_where_the_path_leads_should_count_it_as_outside_for_agents() {
    // Arrange
    let context = TestAppContext::single();
    let root = tempfile::tempdir().expect("a folder can be made");
    let connection = AgentConnectionId::new(1);
    context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(root.path().join("work")).follow()]));
    let [inside, outside] = ["work/Cart.cs", "elsewhere/Cart.cs"].map(|name| root.path().join(name));
    let [leads_inside, leads_outside] = [&inside, &outside].map(|path| PathDestination::of(path));
    let cases = [(None, false), (Some(&leads_inside), true), (Some(&leads_outside), false)];

    for (known, expected) in cases {
        // Act
        let [of_agent, of_user] = [CommandOrigin::Agent(Some(connection)), CommandOrigin::User]
            .map(|origin| context.read(|app| FileAccess::of(app, origin)).check_told_file(&inside, known).is_ok());

        // Assert
        assert_eq!((of_agent, of_user), (expected, true), "{known:?}");
    }
}

/// Covers COVERAGE-120: where a path leads decides whether an agent is told of the file behind it, asked one by one or about many. A person is told of every
/// one.
#[test]
fn check_named_text_when_a_link_leads_out_should_refuse_agents_only() {
    // Arrange
    let shell = ClosedShell::new().expect("the folders can be made");
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let [inside, linked] = ["Cart.cs", "linked/Cart.cs"].map(|name| shell.folder.path().join(name));
    link_folder(elsewhere.path(), &shell.folder.path().join("linked")).expect("the link can be made");
    let closed = shell.folder.path().join("closed/Cart.cs");
    let cases = [(&inside, true), (&linked, false), (&closed, false)];

    for (path, is_open_to_agents) in cases {
        let known = PathDestination::of(path);
        for (origin, expected) in [(AGENT, is_open_to_agents), (CommandOrigin::User, true)] {
            // Act
            let access = shell.access_of(origin);
            let one = shell.context.read(|app| access.check_named_text(app, path, &known));
            let many = shell.context.read(|app| access.for_named_texts(app))(path, &known);

            // Assert
            assert_eq!(one.is_ok(), expected, "case: {path:?}, {origin:?}: {one:?}");
            assert_eq!(one, many, "case: {path:?}, {origin:?}");
        }
    }
}
