//! Integration tests for [`transfer_items`]: files and folders that are copied and moved into a project (specs/solution-explorer/file-operations.md,
//! FILEOP-002, FILEOP-035, FILEOP-091 and FILEOP-122 to FILEOP-125, FILEOP-210 to FILEOP-212). Everything is in the folder of the test, and so is the recycle
//! bin.

use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_platform::fixtures::recycle_bin_in;
use rustide_testkit::link_folder;
use rustide_text::EncodingDetection;
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, FileAccess, FileChangesError, FilesToTransfer, FolderPlace, InOwnFolder, OUTSIDE_REFUSAL, RENAME_AND_MOVE_FILES,
    RecycleBinInUse, TransferConsent, TransferError, TransferKind, TransferOutcome, WantedTransfer, fixtures::switch_mcp, permission_refusal, transfer_items,
};
use rustide_workspace::{SolutionFile, SolutionSession};
use tempfile::TempDir;

use crate::global_shell::GlobalShell;

/// How long the clock goes on at a time while a transfer waits.
const CLOCK_STEP: Duration = Duration::from_millis(100);

/// How often the clock goes on before a test gives up.
const MOST_CLOCK_STEPS: usize = 100;

/// The project file, which lists the files.
const PROJECT_TEXT: &str = "<Project>\n  <ItemGroup>\n    <None Include=\"a.txt\" />\n    <None Include=\"data\\c.txt\" />\n  </ItemGroup>\n</Project>\n";

/// The files of a project, and a recycle bin.
struct Desk {
    /// The shell with the files.
    shell: GlobalShell,
    /// The folder with the recycle bin.
    bin_folder: TempDir,
}

/// How a transfer ended.
type Outcome = Result<TransferOutcome, FileChangesError>;

impl Desk {
    /// Creates the files.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    #[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
    fn new() -> Self {
        let files = [("a.txt", "a"), ("data/c.txt", "c"), ("target/kept.txt", "kept"), ("Shop.csproj", PROJECT_TEXT)];
        let shell = GlobalShell::new(&files).expect("the shell can be set up");
        let bin_folder = TempDir::new().expect("a folder can be made");
        let bin = recycle_bin_in(&bin_folder.path().join("Trash"), None);
        shell.context.update(|app| RecycleBinInUse::set(app, bin));
        Self { shell, bin_folder }
    }

    /// Returns the session of the solution whose project has `a.txt` and `data/c.txt`.
    ///
    /// # Panics
    ///
    /// Panics when the solution is not valid, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a solution that cannot be read must fail the test")]
    fn session(&self) -> SolutionSession {
        let solution = SolutionFile::parse(&self.path("Shop.slnx"), r#"<Solution><Project Path="Shop.csproj" /></Solution>"#).expect("it is valid");
        let mut session = SolutionSession::new(solution);
        let item = |name: &str| {
            let path = self.path(name).to_string_lossy().into_owned();
            ProjectItem { item_type: "None".to_owned(), path, link: None, dependent_upon: None }
        };
        let project = Box::new(EvaluatedProject {
            is_web_project: false,
            is_test_project: false,
            is_sdk_style: false,
            properties_folder: None,
            target_frameworks: Vec::new(),
            root_namespace: None,
            language_version: None,
            item_patterns: Vec::new(),
            items: ["a.txt", "data/c.txt"].map(item).to_vec(),
            package_references: Vec::new(),
            project_references: Vec::new(),
            framework_references: Vec::new(),
            analyzers: Vec::new(),
            start_target: None,
            restore: None,
            input_files: None,
        });
        session.apply_project_outcome(&self.path("Shop.csproj"), ProjectEvaluationOutcome::Evaluated { project });
        session
    }

    /// Looks at what it takes to bring `names` into the folder `target` for `origin`.
    ///
    /// # Panics
    ///
    /// Panics when the project files cannot follow, which makes the test fail.
    #[expect(clippy::expect_used, reason = "entries that cannot follow must fail the test")]
    fn look(&self, origin: CommandOrigin, (names, kind): (&[&str], TransferKind), target: &str) -> Result<FilesToTransfer, FileChangesError> {
        let (access, bin) = self.shell.context.update(|app| (FileAccess::of(app, origin), RecycleBinInUse::of(app)));
        let wanted = WantedTransfer {
            project: self.path("Shop.csproj"),
            folder: self.path(target),
            items: names.iter().map(|name| (self.path(name), kind)).collect(),
            links: Vec::new(),
            in_own_folder: InOwnFolder::GetsNewName,
        };
        let looked = FilesToTransfer::look((&self.session(), EncodingDetection::default()), wanted, (&access, &bin), &AtomicBool::new(false));
        looked.map(|planned| planned.expect("the entries can follow"))
    }

    /// Transfers `files` for `origin` with `consent`, to the end. It is stopped after `most_steps` steps, if there are so many.
    ///
    /// # Panics
    ///
    /// Panics when it does not end, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a transfer that never ends must fail the test")]
    fn transfer(&self, origin: CommandOrigin, files: FilesToTransfer, consent: TransferConsent, most_steps: usize) -> Outcome {
        let ended: Rc<RefCell<Option<Outcome>>> = Rc::default();
        let sink = Rc::clone(&ended);
        let stop: Arc<AtomicBool> = Arc::default();
        let stopping = Arc::clone(&stop);
        let progress = Rc::new(move |done: usize, _: usize, _: &mut gpui::App| {
            if done >= most_steps {
                stopping.store(true, Ordering::Relaxed);
            }
        });
        self.shell.context.update(|app| {
            let transferring = CommandDispatcher::run_for(app, origin, |origin_app| transfer_items(origin_app, files, consent, (stop, progress)));
            app.spawn(async move |_| {
                *sink.borrow_mut() = Some(transferring.await);
            })
            .detach();
        });
        self.shell.context.run_until_parked();
        for _ in 0..MOST_CLOCK_STEPS {
            if ended.borrow().is_some() {
                break;
            }
            self.shell.context.executor().advance_clock(CLOCK_STEP);
            self.shell.context.run_until_parked();
        }
        ended.take().expect("the transfer ends")
    }

    /// Brings `names` into the folder `target` for a person who agrees to nothing but that, to the end.
    ///
    /// # Panics
    ///
    /// Panics when they cannot be looked at, which makes the test fail.
    #[expect(clippy::expect_used, reason = "files that cannot be read must fail the test")]
    fn bring(&self, names: &[&str], kind: TransferKind, target: &str) -> Outcome {
        let files = self.look(CommandOrigin::User, (names, kind), target).expect("the files can be read");
        self.transfer(CommandOrigin::User, files, TransferConsent::default(), usize::MAX)
    }

    /// Returns which of the files and folders at `names` are there.
    fn are_there<const COUNT: usize>(&self, names: [&str; COUNT]) -> [bool; COUNT] {
        names.map(|name| fs::symlink_metadata(self.path(name)).is_ok())
    }

    /// Writes `text` into the file `name`, with its folder.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    #[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
    fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().expect("it is in a folder")).expect("the folder can be made");
        fs::write(path, text).expect("the file can be written");
    }

    /// Returns the path of the file `name`.
    fn path(&self, name: &str) -> PathBuf {
        self.shell.path(name)
    }
}

/// Covers FILEOP-091, FILEOP-122 and FILEOP-125: a copy gets an entry, and what moves takes its entry along.
#[test]
fn transfer_items_when_a_file_comes_should_write_its_entry() {
    for (kind, entries) in [
        (TransferKind::Copy, "    <None Include=\"a.txt\" />\n    <None Include=\"data\\c.txt\" />\n    <None Include=\"target\\a.txt\" />\n"),
        (TransferKind::Move, "    <None Include=\"target\\a.txt\" />\n    <None Include=\"data\\c.txt\" />\n"),
    ] {
        // Arrange
        let desk = Desk::new();

        // Act
        let outcome = desk.bring(&["a.txt"], kind, "target");

        // Assert
        assert_eq!(outcome, Ok(TransferOutcome { arrived: vec![desk.path("target/a.txt")], ..TransferOutcome::default() }), "{kind:?}");
        assert_eq!(desk.are_there(["a.txt", "target/a.txt"]), [kind == TransferKind::Copy, true], "{kind:?}");
        assert_eq!(desk.shell.on_disk("Shop.csproj"), format!("<Project>\n  <ItemGroup>\n{entries}  </ItemGroup>\n</Project>\n"), "{kind:?}");
    }
}

/// Covers FILEOP-124: a folder goes with everything in it, is merged with one of the same name, and leaves nothing behind when it moves.
#[test]
fn transfer_items_when_a_folder_is_there_already_should_merge_them() {
    for (kind, has_target) in [(TransferKind::Copy, true), (TransferKind::Move, true), (TransferKind::Move, false)] {
        // Arrange
        let desk = Desk::new();
        desk.write("data/deep/d.txt", "d");
        if has_target {
            desk.write("target/data/other.txt", "other");
        }

        // Act
        let outcome = desk.bring(&["data"], kind, "target");

        // Assert
        assert_eq!(outcome.map(|ended| (ended.arrived, ended.failed)), Ok((vec![desk.path("target/data")], Vec::new())), "{kind:?}");
        assert_eq!(desk.are_there(["target/data/c.txt", "target/data/deep/d.txt", "target/data/other.txt"]), [true, true, has_target]);
        assert_eq!(desk.are_there(["data"]), [kind == TransferKind::Copy]);
        assert!(desk.shell.on_disk("Shop.csproj").contains("target\\data\\c.txt"), "{kind:?}");
    }
}

/// Covers FILEOP-124: what a build has made stays when the project beside it is copied, and a folder does not go into itself.
#[test]
fn look_when_a_folder_is_chosen_should_know_what_does_not_go() {
    // Arrange
    let desk = Desk::new();
    for name in ["other/Other.csproj", "other/bin/Other.dll", "other/obj/x.json", "other/src/bin/kept.txt"] {
        desk.write(name, name);
    }

    // Act
    let outcome = desk.bring(&["other"], TransferKind::Copy, "target");
    let into_itself = ["data", "data/deep"].map(|target| desk.look(CommandOrigin::User, (&["data"], TransferKind::Move), target).err());

    // Assert
    assert!(outcome.is_ok_and(|ended| ended.failed.is_empty()));
    let names = ["target/other/Other.csproj", "target/other/bin", "target/other/obj", "target/other/src/bin/kept.txt"];
    assert_eq!(desk.are_there(names), [true, false, false, true]);
    for refusal in into_itself {
        assert!(matches!(&refusal, Some(FileChangesError::File { reason, .. }) if reason.contains("into itself")), "{refusal:?}");
    }
}

/// Covers FILEOP-122: nothing is replaced that nobody agreed to, what is replaced is in the recycle bin, and without replacing only the others come.
#[test]
fn transfer_items_when_a_file_is_there_should_replace_it_only_with_consent() {
    for (has_consent, keeps) in [(false, false), (true, false), (false, true)] {
        // Arrange
        let desk = Desk::new();
        desk.write("other/a.txt", "new");
        desk.write("other/b.txt", "b");
        desk.write("target/a.txt", "old");
        let names = ["other/a.txt", "other/b.txt"];
        let files = desk.look(CommandOrigin::User, (&names, TransferKind::Move), "target").expect("the files can be read");
        let replaced: Vec<PathBuf> = files.replaced().map(|item| item.path().to_path_buf()).collect();
        let files = if keeps { files.without_replacing(EncodingDetection::default()).expect("the entries can follow") } else { files };

        // Act
        let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent { replaces: has_consent, ..TransferConsent::default() }, usize::MAX);

        // Assert
        assert_eq!(replaced, [desk.path("target/a.txt")]);
        let ended = outcome.expect("something is done");
        let is_refused = ended.failed == [(desk.path("other/a.txt"), TransferError::AlreadyExists)];
        assert_eq!((is_refused, ended.failed.len()), if has_consent || keeps { (false, 0) } else { (true, 1) }, "{has_consent} {keeps}");
        assert_eq!(desk.shell.on_disk("target/a.txt"), if has_consent { "new" } else { "old" });
        assert_eq!(desk.are_there(["other/a.txt", "other/b.txt", "target/b.txt"]), [!has_consent, false, true]);
        assert_eq!(desk.bin_folder.path().join("Trash").join("files").join("a.txt").exists(), has_consent);
    }
}

/// Covers FILEOP-002: a file that another program has changed since it was looked at stays, and one that appeared at its place is not overwritten.
#[test]
fn transfer_items_when_something_changed_meanwhile_should_leave_it() {
    // Arrange
    let desk = Desk::new();
    desk.write("b.txt", "b");
    let files = desk.look(CommandOrigin::User, (&["a.txt", "b.txt"], TransferKind::Move), "target").expect("the files can be read");
    desk.write("a.txt", "written by another program");
    desk.write("target/b.txt", "appeared");

    // Act
    let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent { replaces: true, ..TransferConsent::default() }, usize::MAX);

    // Assert
    let ended = outcome.expect("everything is tried");
    assert_eq!(ended.failed, [(desk.path("a.txt"), TransferError::Changed), (desk.path("b.txt"), TransferError::AlreadyExists)]);
    assert_eq!([desk.shell.on_disk("a.txt"), desk.shell.on_disk("b.txt"), desk.shell.on_disk("target/b.txt")], ["written by another program", "b", "appeared"]);
    assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT, "nothing has come, so no entry changes");
}

/// Covers FILEOP-123: a copy beside its original gets a name of its own, the next one a number, and what moves into its own folder stays.
#[test]
fn transfer_items_when_the_folder_is_the_own_one_should_give_the_copy_a_name() {
    // Arrange
    let desk = Desk::new();

    // Act
    let copies = ["a - Copy.txt", "a - Copy (2).txt"].map(|_| desk.bring(&["a.txt"], TransferKind::Copy, "").map(|ended| ended.arrived));
    let folder = desk.bring(&["data"], TransferKind::Copy, "").map(|ended| ended.arrived);
    let moved = desk.look(CommandOrigin::User, (&["a.txt"], TransferKind::Move), "").expect("the file can be read");

    // Assert
    assert_eq!(copies, ["a - Copy.txt", "a - Copy (2).txt"].map(|name| Ok(vec![desk.path(name)])));
    assert_eq!(folder, Ok(vec![desk.path("data - Copy")]));
    assert!(moved.is_empty());
}

/// Covers FILEOP-124: a link in a folder is not followed, and stays with the reason.
#[test]
fn transfer_items_when_a_folder_holds_a_link_should_leave_that() {
    // Arrange
    let desk = Desk::new();
    desk.write("elsewhere/secret.txt", "secret");
    link_folder(&desk.path("elsewhere"), &desk.path("data").join("link")).expect("a link can be made");

    // Act
    let outcome = desk.bring(&["data"], TransferKind::Copy, "target");

    // Assert
    assert_eq!(outcome.map(|ended| ended.failed), Ok(vec![(desk.path("data").join("link"), TransferError::Link)]));
    assert_eq!(desk.are_there(["target/data/c.txt", "target/data/link", "elsewhere/secret.txt"]), [true, false, true]);
}

/// Covers FILEOP-004 and FILEOP-216: stopping leaves what has come, with its entry, and the rest where it is.
#[test]
fn transfer_items_when_it_is_stopped_should_keep_what_is_done() {
    // Arrange
    let desk = Desk::new();
    desk.write("b.txt", "b");
    let files = desk.look(CommandOrigin::User, (&["a.txt", "b.txt"], TransferKind::Move), "target").expect("the files can be read");

    // Act
    let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent::default(), 1);

    // Assert
    assert_eq!(outcome, Ok(TransferOutcome { arrived: vec![desk.path("target/a.txt")], failed: Vec::new(), is_stopped: true }));
    assert_eq!(desk.are_there(["a.txt", "target/a.txt", "b.txt", "target/b.txt"]), [false, true, true, false]);
    assert!(desk.shell.on_disk("Shop.csproj").contains("target\\a.txt"));
}

/// Covers FILEOP-078, FILEOP-122 and FILEOP-125: the document of a moved file goes along with its unsaved edits, and that of a replaced one is closed, but only
/// when the question has named its unsaved edits.
#[test]
fn transfer_items_when_documents_are_open_should_keep_that_of_the_moved_file() {
    for knows_edits in [false, true] {
        // Arrange
        let desk = Desk::new();
        desk.write("target/a.txt", "old");
        for name in ["a.txt", "target/a.txt"] {
            desk.shell.open(name);
            desk.shell.type_at_start(name, "unsaved ");
        }
        desk.shell.context.run_until_parked();
        let files = desk.look(CommandOrigin::User, (&["a.txt"], TransferKind::Move), "target").expect("the files can be read");
        let unsaved = if knows_edits { vec![desk.path("target/a.txt")] } else { Vec::new() };

        // Act
        let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent { replaces: true, unsaved, is_for_good: false }, usize::MAX);

        // Assert
        let failed = outcome.expect("everything is tried").failed;
        assert_eq!(failed, if knows_edits { Vec::new() } else { vec![(desk.path("a.txt"), TransferError::Unsaved)] });
        assert_eq!(desk.shell.open_names().len(), if knows_edits { 1 } else { 2 });
        let moved = desk.shell.entry("target/a.txt").expect("a document has the path");
        assert!(desk.shell.context.read(|app| moved.is_dirty(app)), "no edit is lost");
        assert_eq!(desk.shell.on_disk("target/a.txt"), if knows_edits { "a" } else { "old" });
    }
}

/// Covers FILEOP-210 and FILEOP-212: an agent moves nothing without the permission, and is told nothing of a file outside its folders.
#[test]
fn transfer_items_when_an_agent_may_not_should_do_nothing() {
    // Arrange
    let desk = Desk::new();
    let connection = AgentConnectionId::new(7);
    let agent = CommandOrigin::Agent(Some(connection));
    let elsewhere = TempDir::new().expect("a folder can be made");
    let secret = elsewhere.path().join("secret.txt");
    fs::write(&secret, "secret").expect("the file can be written");
    desk.shell.context.update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(desk.path("")).follow()]);
        switch_mcp(app, true);
    });

    // Act
    let outside = desk.look(agent, (&[secret.to_string_lossy().as_ref()], TransferKind::Copy), "target").err();
    let files = desk.look(agent, (&["a.txt"], TransferKind::Move), "target").expect("the file is in the folder of the agent");
    let moved = desk.transfer(agent, files, TransferConsent::default(), usize::MAX);

    // Assert
    assert_eq!(outside, Some(FileChangesError::Refused { refusal: OUTSIDE_REFUSAL.to_owned() }));
    assert_eq!(moved, Err(FileChangesError::Refused { refusal: permission_refusal(&RENAME_AND_MOVE_FILES) }));
    assert_eq!(desk.are_there(["a.txt", "target/a.txt"]), [true, false]);
}
