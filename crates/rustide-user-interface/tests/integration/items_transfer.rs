//! Integration tests for [`transfer_items`]: files and folders that are copied and moved into a project (specs/solution-explorer/file-operations.md,
//! FILEOP-002, FILEOP-035, FILEOP-091 and FILEOP-122 to FILEOP-125, FILEOP-210 to FILEOP-212). Everything is in the folder of the test, and so is the recycle
//! bin.

use std::{
    cell::{Cell, RefCell},
    fs,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_platform::fixtures::recycle_bin_in;
use rustide_testkit::link_folder;
use rustide_text::EncodingDetection;
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, FileAccess, FileChangesError, FilesToTransfer, FolderPlace, GIT_FOLDER_REFUSAL,
    InOwnFolder, OUTSIDE_REFUSAL, RENAME_AND_MOVE_FILES, RecycleBinInUse, TransferConsent, TransferError, TransferKind, TransferOutcome, TransferProgress,
    WantedTransfer,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
    permission_refusal, transfer_items,
};
use rustide_workspace::{SolutionFile, SolutionSession};
use tempfile::TempDir;

use crate::{agent_loss::AgentLoss, global_shell::GlobalShell};

/// How long the clock goes on at a time while a transfer waits.
const CLOCK_STEP: Duration = Duration::from_millis(100);

/// How often the clock goes on before a test gives up.
const MOST_CLOCK_STEPS: usize = 100;

/// The project file, which lists the files.
const PROJECT_TEXT: &str = "<Project>\n  <ItemGroup>\n    <None Include=\"a.txt\" />\n    <None Include=\"data\\c.txt\" />\n  </ItemGroup>\n</Project>\n";

/// The connection of the agent.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(7);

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
            assembly_name: None,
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

    /// Starts to do what [`Self::transfer_watched`] does, and returns where its outcome will be.
    fn start(
        &self,
        origin: CommandOrigin,
        files: FilesToTransfer,
        consent: TransferConsent,
        watching: (Arc<AtomicBool>, TransferProgress),
    ) -> Rc<RefCell<Option<Outcome>>> {
        let ended: Rc<RefCell<Option<Outcome>>> = Rc::default();
        let sink = Rc::clone(&ended);
        self.shell.context.update(|app| {
            let transferring = CommandDispatcher::run_for(app, origin, |origin_app| transfer_items(origin_app, files, consent, watching));
            app.spawn(async move |_| {
                *sink.borrow_mut() = Some(transferring.await);
            })
            .detach();
        });
        ended
    }

    /// Transfers `files` for `origin` with `consent`, to the end. It is stopped after `most_steps` steps, if there are so many.
    fn transfer(&self, origin: CommandOrigin, files: FilesToTransfer, consent: TransferConsent, most_steps: usize) -> Outcome {
        let stop: Arc<AtomicBool> = Arc::default();
        let stopping = Arc::clone(&stop);
        let progress = Rc::new(move |done: usize, _: usize, _: &mut App| {
            if done >= most_steps {
                stopping.store(true, Ordering::Relaxed);
            }
        });
        self.transfer_watched(origin, files, consent, (stop, progress))
    }

    /// Transfers `files` for `origin` with `consent`, to the end. `after_first` runs once, right after the first step.
    fn transfer_with(&self, origin: CommandOrigin, files: FilesToTransfer, consent: TransferConsent, after_first: impl Fn(&mut App) + 'static) -> Outcome {
        let has_run = Cell::new(false);
        let progress = Rc::new(move |done: usize, _: usize, app: &mut App| {
            if done >= 1 && !has_run.replace(true) {
                after_first(app);
            }
        });
        self.transfer_watched(origin, files, consent, (Arc::default(), progress))
    }

    /// Transfers `files` for `origin` with `consent`, to the end or until the flag of `watching` is set. Its other part hears of each step.
    ///
    /// # Panics
    ///
    /// Panics when it does not end, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a transfer that never ends must fail the test")]
    fn transfer_watched(
        &self,
        origin: CommandOrigin,
        files: FilesToTransfer,
        consent: TransferConsent,
        watching: (Arc<AtomicBool>, TransferProgress),
    ) -> Outcome {
        let ended = self.start(origin, files, consent, watching);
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
    #[expect(clippy::expect_used, clippy::unwrap_in_result, reason = "files that cannot be read must fail the test")]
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

    /// Puts another file with `text` in the place of the file `name`.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    #[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
    fn put_another(&self, name: &str, text: &str) {
        self.write("another.txt", text);
        fs::remove_file(self.path(name)).expect("the file can be removed");
        fs::rename(self.path("another.txt"), self.path(name)).expect("the file can be renamed");
    }

    /// Returns the texts of the files in the recycle bin.
    fn binned(&self) -> Vec<String> {
        let entries = fs::read_dir(self.bin_folder.path().join("Trash").join("files")).into_iter().flatten().filter_map(Result::ok);
        entries.filter_map(|entry| fs::read_to_string(entry.path()).ok()).collect()
    }

    /// Returns an agent that has all permissions which a transfer can need, but no folder yet.
    fn agent(&self) -> CommandOrigin {
        self.shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[RENAME_AND_MOVE_FILES.name, DELETE_FILES.name, DISCARD_UNSAVED_WORK.name]);
        });
        CommandOrigin::Agent(Some(CONNECTION))
    }

    /// Gives the agent of [`Self::agent`] the folder `name`, once: a connection keeps the folders that it was given first.
    fn allow(&self, name: &str) {
        let place = FolderPlace::new(self.path(name)).follow();
        self.shell.context.update(|app| AgentFolders::give(app, CONNECTION, vec![place]));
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

/// Covers FILEOP-002, FILEOP-003 and FILEOP-122 where a careless look would miss it: between the question and the work something else has come in the place of
/// a file, or into a folder. Nothing of it is replaced or lost, and the outcome says that not everything came.
#[test]
fn transfer_items_when_something_else_is_there_since_the_question_should_leave_it() {
    type Change = fn(&Desk);
    let cases: [(&str, &str, &str, Change); 6] = [
        ("another original of the same length", "b.txt", "b.txt", |desk| desk.put_another("b.txt", "other")),
        ("another file of the same length to replace", "b.txt", "target/b.txt", |desk| desk.put_another("target/b.txt", "other")),
        ("a folder in the place of the original", "b.txt", "b.txt/kept.txt", |desk| {
            fs::remove_file(desk.path("b.txt")).expect("the file can be removed");
            desk.write("b.txt/kept.txt", "other");
        }),
        ("a folder in the place of the file to replace", "b.txt", "target/b.txt/kept.txt", |desk| {
            fs::remove_file(desk.path("target/b.txt")).expect("the file can be removed");
            desk.write("target/b.txt/kept.txt", "other");
        }),
        ("another text in the folder", "data", "data/c.txt", |desk| desk.write("data/c.txt", "other")),
        ("a file at the target that the folder brings too", "data", "target/data/c.txt", |desk| desk.write("target/data/c.txt", "other")),
    ];
    for (case, name, kept, change) in cases {
        for kind in [TransferKind::Copy, TransferKind::Move] {
            // Arrange
            let desk = Desk::new();
            desk.write("b.txt", "first");
            desk.write("target/b.txt", "older");
            let files = desk.look(CommandOrigin::User, (&[name], kind), "target").expect("the files can be read");
            change(&desk);

            // Act
            let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent { replaces: true, ..TransferConsent::default() }, usize::MAX);

            // Assert
            let has_told = outcome.as_ref().map_or(true, |ended| !ended.failed.is_empty());
            assert!(has_told, "case: {case}, {kind:?}: {outcome:?}");
            assert_eq!(fs::read_to_string(desk.path(kept)).ok().as_deref(), Some("other"), "case: {case}, {kind:?}: {outcome:?}");
            assert!(!desk.shell.on_disk("Shop.csproj").contains("target\\data\\c.txt"), "case: {case}, {kind:?}: nothing has come");
        }
    }
}

/// Covers FILEOP-002 and FILEOP-124: a file that another program puts into a folder after Rustide has looked at it is not lost when the folder moves.
#[test]
fn transfer_items_when_a_moved_folder_has_got_a_file_should_not_lose_it() {
    for has_target in [false, true] {
        // Arrange
        let desk = Desk::new();
        if has_target {
            desk.write("target/data/other.txt", "other");
        }
        let files = desk.look(CommandOrigin::User, (&["data"], TransferKind::Move), "target").expect("the files can be read");
        desk.write("data/late.txt", "late");

        // Act
        let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent::default(), usize::MAX);

        // Assert
        for (name, text) in [("late.txt", "late"), ("c.txt", "c")] {
            let places = [format!("data/{name}"), format!("target/data/{name}")];
            let texts: Vec<String> = places.iter().filter_map(|place| fs::read_to_string(desk.path(place)).ok()).collect();
            assert_eq!(texts, [text], "{name}, with a target: {has_target}: {outcome:?}");
        }
    }
}

/// Covers FILEOP-002, FILEOP-003 and FILEOP-143: each file is looked at right before it is touched, so one that changes while an earlier one moves stays, with
/// what it would have replaced.
#[test]
fn transfer_items_when_a_later_file_changes_during_the_transfer_should_leave_that_one() {
    for (changed, other, text) in [("b.txt", "target/b.txt", "old"), ("target/b.txt", "b.txt", "b")] {
        // Arrange
        let desk = Desk::new();
        desk.write("b.txt", "b");
        desk.write("target/b.txt", "old");
        let files = desk.look(CommandOrigin::User, (&["a.txt", "b.txt"], TransferKind::Move), "target").expect("the files can be read");
        let written = desk.path(changed);
        let after_first = move |_: &mut App| fs::write(&written, "what another program wrote").expect("the file can be written");

        // Act
        let outcome = desk.transfer_with(CommandOrigin::User, files, TransferConsent { replaces: true, ..TransferConsent::default() }, after_first);

        // Assert
        let ended = outcome.expect("everything is tried");
        assert_eq!((ended.arrived, ended.failed.len()), (vec![desk.path("target/a.txt")], 1), "changed: {changed}: {:?}", ended.failed);
        assert_eq!([desk.shell.on_disk(changed), desk.shell.on_disk(other)], ["what another program wrote", text], "changed: {changed}");
        assert_eq!(desk.binned(), Vec::<String>::new(), "changed: {changed}");
    }
}

/// Covers FILEOP-002, FILEOP-095 and FILEOP-122: when the project file can no longer be written once the files have come, no file is lost, and the outcome does
/// not look like a success.
#[test]
fn transfer_items_when_the_project_file_gets_write_protected_meanwhile_should_say_so_and_lose_nothing() {
    for kind in [TransferKind::Copy, TransferKind::Move] {
        // Arrange
        let desk = Desk::new();
        let files = desk.look(CommandOrigin::User, (&["a.txt", "data"], kind), "target").expect("the files can be read");
        let project = desk.path("Shop.csproj");
        let before = fs::metadata(&project).expect("the file is there").permissions();
        let mut protected = before.clone();
        protected.set_readonly(true);
        let protected_file = project.clone();
        let after_first = move |_: &mut App| fs::set_permissions(&protected_file, protected.clone()).expect("the file can be protected");

        // Act
        let outcome = desk.transfer_with(CommandOrigin::User, files, TransferConsent::default(), after_first);
        fs::set_permissions(&project, before).expect("the protection can be taken away");

        // Assert
        let has_told = outcome.as_ref().map_or(true, |ended| !ended.failed.is_empty());
        assert!(has_told, "{kind:?}: {outcome:?}");
        for (places, text) in [(["a.txt", "target/a.txt"], "a"), (["data/c.txt", "target/data/c.txt"], "c")] {
            let is_kept = places.iter().any(|place| fs::read_to_string(desk.path(place)).is_ok_and(|kept| kept == text));
            assert!(is_kept, "{kind:?}: {places:?}: {outcome:?}");
        }
        assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT, "{kind:?}");
    }
}

/// Covers FILEOP-094 and FILEOP-095: a project file that is write-protected or has unsaved edits stops everything before the first file is touched.
#[test]
fn transfer_items_when_the_project_file_is_in_the_way_should_do_nothing() {
    for (is_protected, kind) in [(true, TransferKind::Copy), (true, TransferKind::Move), (false, TransferKind::Copy), (false, TransferKind::Move)] {
        // Arrange
        let desk = Desk::new();
        let files = desk.look(CommandOrigin::User, (&["a.txt", "data"], kind), "target").expect("the files can be read");
        let project = desk.path("Shop.csproj");
        let before = fs::metadata(&project).expect("the file is there").permissions();
        if is_protected {
            let mut protected = before.clone();
            protected.set_readonly(true);
            fs::set_permissions(&project, protected).expect("the file can be protected");
        } else {
            desk.shell.open("Shop.csproj");
            desk.shell.type_at_start("Shop.csproj", " ");
        }

        // Act
        let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent::default(), usize::MAX);
        fs::set_permissions(&project, before).expect("the protection can be taken away");

        // Assert
        let case = format!("write-protected: {is_protected}, {kind:?}");
        assert!(outcome.is_err(), "case: {case}: {outcome:?}");
        assert_eq!(desk.are_there(["a.txt", "data/c.txt", "target/a.txt", "target/data"]), [true, true, false, false], "case: {case}");
        assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT, "case: {case}");
    }
}

/// Covers FILEOP-090 and FILEOP-095: what another program writes into the project file before the files come or meanwhile stays in it.
#[test]
fn transfer_items_when_another_program_writes_the_project_file_should_keep_what_it_wrote() {
    for is_before in [true, false] {
        // Arrange
        let desk = Desk::new();
        let files = desk.look(CommandOrigin::User, (&["a.txt"], TransferKind::Move), "target").expect("the files can be read");
        let text = PROJECT_TEXT.replace("</Project>", "  <!-- from another program -->\n</Project>");
        let project = desk.path("Shop.csproj");
        if is_before {
            fs::write(&project, &text).expect("the file can be written");
        }
        let after_first = move |_: &mut App| {
            if !is_before {
                fs::write(&project, &text).expect("the file can be written");
            }
        };

        // Act
        let outcome = desk.transfer_with(CommandOrigin::User, files, TransferConsent::default(), after_first);

        // Assert
        let entries = desk.shell.on_disk("Shop.csproj");
        let is_moved = desk.are_there(["target/a.txt"]) == [true];
        assert!(entries.contains("<!-- from another program -->"), "before: {is_before}: {outcome:?}: {entries}");
        assert_ne!(desk.are_there(["a.txt"]), [is_moved], "before: {is_before}: {outcome:?}: the file is there once");
        assert_eq!(entries.contains("target\\a.txt"), is_moved, "before: {is_before}: {outcome:?}: {entries}");
    }
}

/// Covers FILEOP-004 and FILEOP-122: a transfer that is stopped after the first of two files that are replaced leaves the other one with its original.
#[test]
fn transfer_items_when_it_is_stopped_while_replacing_should_keep_the_rest() {
    for kind in [TransferKind::Copy, TransferKind::Move] {
        // Arrange
        let desk = Desk::new();
        for (name, text) in [("b.txt", "b"), ("target/a.txt", "old a"), ("target/b.txt", "old b")] {
            desk.write(name, text);
        }
        let files = desk.look(CommandOrigin::User, (&["a.txt", "b.txt"], kind), "target").expect("the files can be read");

        // Act
        let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent { replaces: true, ..TransferConsent::default() }, 1);

        // Assert
        assert!(outcome.as_ref().is_ok_and(|ended| ended.is_stopped && ended.failed.is_empty()), "{kind:?}: {outcome:?}");
        assert_eq!(["target/a.txt", "b.txt", "target/b.txt"].map(|name| desk.shell.on_disk(name)), ["a", "b", "old b"], "{kind:?}");
        assert_eq!((desk.are_there(["a.txt"]), desk.binned()), ([kind == TransferKind::Copy], vec!["old a".to_owned()]), "{kind:?}");
    }
}

/// Covers FILEOP-004 and FILEOP-124: when a folder that is merged with another one is stopped in the middle, each file is in one of the two.
#[test]
fn transfer_items_when_a_merged_folder_is_stopped_should_keep_each_file_once() {
    // Arrange
    let desk = Desk::new();
    desk.write("data/deep/d.txt", "d");
    desk.write("target/data/other.txt", "other");
    let files = desk.look(CommandOrigin::User, (&["data"], TransferKind::Move), "target").expect("the files can be read");

    // Act
    let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent::default(), 1);

    // Assert
    assert!(outcome.as_ref().is_ok_and(|ended| ended.is_stopped), "{outcome:?}");
    for name in ["c.txt", "deep/d.txt"] {
        let [is_left, is_moved] = desk.are_there([&format!("data/{name}"), &format!("target/data/{name}")]);
        assert_ne!(is_left, is_moved, "{name} is there once");
    }
    assert_eq!(desk.shell.on_disk("target/data/other.txt"), "other");
}

/// Covers FILEOP-053, FILEOP-122 and FILEOP-143: the recycle bin refuses one of two files that would be replaced. It stays with its original, and the other one
/// comes.
#[test]
fn transfer_items_when_the_bin_refuses_a_replaced_file_should_leave_both() {
    for kind in [TransferKind::Copy, TransferKind::Move] {
        // Arrange
        let desk = Desk::new();
        for (name, text) in [("b.txt", "b"), ("target/a.txt", "too large"), ("target/b.txt", "o")] {
            desk.write(name, text);
        }
        let bin = recycle_bin_in(&desk.bin_folder.path().join("Trash"), Some(1));
        desk.shell.context.update(|app| RecycleBinInUse::set(app, bin));
        let files = desk.look(CommandOrigin::User, (&["a.txt", "b.txt"], kind), "target").expect("the files can be read");

        // Act
        let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent { replaces: true, ..TransferConsent::default() }, usize::MAX);

        // Assert
        let ended = outcome.expect("everything is tried");
        assert!(matches!(ended.failed.as_slice(), [(path, TransferError::NotReplaced(_))] if *path == desk.path("a.txt")), "{kind:?}: {:?}", ended.failed);
        assert_eq!(["a.txt", "target/a.txt", "target/b.txt"].map(|name| desk.shell.on_disk(name)), ["a", "too large", "b"], "{kind:?}");
        assert_eq!(desk.binned(), ["o"], "{kind:?}");
        assert_eq!(fs::read_dir(desk.path("target")).into_iter().flatten().count(), 3, "{kind:?}: nothing is left beside them");
    }
}

/// Covers FILEOP-124: a folder goes neither into itself nor below itself, also when the target is reached through a link, and nothing changes.
#[test]
fn look_when_a_link_leads_into_the_folder_itself_should_refuse() {
    // Arrange
    let desk = Desk::new();
    desk.write("data/deep/d.txt", "d");
    link_folder(&desk.path("data"), &desk.path("around")).expect("a link can be made");
    for (target, kind) in ["around", "around/deep"].into_iter().flat_map(|target| [(target, TransferKind::Copy), (target, TransferKind::Move)]) {
        // Act
        let refusal = desk.look(CommandOrigin::User, (&["data"], kind), target).err();

        // Assert
        assert!(matches!(&refusal, Some(FileChangesError::File { reason, .. }) if reason.contains("into itself")), "{target}, {kind:?}: {refusal:?}");
    }
    assert_eq!(desk.are_there(["data/c.txt", "data/deep/d.txt", "data/data", "data/deep/data"]), [true, true, false, false]);
}

/// Covers FILEOP-124: two chosen items with one name are refused, since one of them would replace the other.
#[test]
fn look_when_two_items_have_one_name_should_refuse() {
    for (names, kind) in
        [["a.txt", "other/a.txt"], ["data", "other/data"]].into_iter().flat_map(|names| [(names, TransferKind::Copy), (names, TransferKind::Move)])
    {
        // Arrange
        let desk = Desk::new();
        desk.write("other/a.txt", "other");
        desk.write("other/data/c.txt", "other");

        // Act
        let looked = desk.look(CommandOrigin::User, (&names, kind), "target");

        // Assert
        assert!(looked.is_err(), "{names:?}, {kind:?}");
    }
}

/// Covers FILEOP-002 and FILEOP-124: names that differ only in the case of their letters are one name on some disks. Whatever becomes of the two files, both
/// texts are there afterwards.
#[test]
fn transfer_items_when_two_names_differ_only_in_case_should_lose_neither() {
    for kind in [TransferKind::Copy, TransferKind::Move] {
        // Arrange
        let desk = Desk::new();
        desk.write("other/A.txt", "other");
        let consent = TransferConsent { replaces: true, ..TransferConsent::default() };

        // Act
        let looked = desk.look(CommandOrigin::User, (&["a.txt", "other/A.txt"], kind), "target");
        let outcome = looked.and_then(|files| desk.transfer(CommandOrigin::User, files, consent, usize::MAX));

        // Assert
        for (places, text) in [(["a.txt", "target/a.txt"], "a"), (["other/A.txt", "target/A.txt"], "other")] {
            let is_kept = places.iter().any(|place| fs::read_to_string(desk.path(place)).is_ok_and(|kept| kept == text));
            assert!(is_kept, "{kind:?}: {places:?}: {outcome:?}");
        }
    }
}

/// Covers FILEOP-002, FILEOP-078 and FILEOP-125: the documents below a moved folder go along with their unsaved edits. When a file cannot move, its document
/// stays with them under its old path.
#[test]
fn transfer_items_when_moved_files_have_unsaved_edits_should_keep_these() {
    for appears in [false, true] {
        // Arrange
        let desk = Desk::new();
        desk.shell.open("data/c.txt");
        desk.shell.type_at_start("data/c.txt", "unsaved ");
        desk.shell.context.run_until_parked();
        let files = desk.look(CommandOrigin::User, (&["data"], TransferKind::Move), "target").expect("the files can be read");
        if appears {
            desk.write("target/data/c.txt", "appeared");
        }

        // Act
        let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent::default(), usize::MAX);

        // Assert
        let place = if appears { "data/c.txt" } else { "target/data/c.txt" };
        let entry = desk.shell.entry(place);
        let is_dirty = entry.is_some_and(|document| desk.shell.context.read(|app| document.is_dirty(app)));
        assert!(is_dirty, "appears: {appears}: {outcome:?}: {:?}", desk.shell.open_names());
        assert_eq!(desk.shell.on_disk(place), "c", "appears: {appears}: the edits are not saved");
    }
}

/// Covers FILEOP-002 and FILEOP-181: another program holds one of two moved files, or the file that it would replace. That one stays as it is, and nothing is
/// left beside it.
#[cfg(windows)]
#[test]
fn transfer_items_when_a_program_holds_a_file_should_leave_that_one() {
    use std::os::windows::fs::OpenOptionsExt as _;

    for held_name in ["b.txt", "target/b.txt"] {
        // Arrange
        let desk = Desk::new();
        desk.write("b.txt", "b");
        desk.write("target/b.txt", "old");
        let files = desk.look(CommandOrigin::User, (&["b.txt", "a.txt"], TransferKind::Move), "target").expect("the files can be read");
        let held = fs::File::options().read(true).share_mode(3).open(desk.path(held_name)).expect("the file can be opened");

        // Act
        let outcome = desk.transfer(CommandOrigin::User, files, TransferConsent { replaces: true, ..TransferConsent::default() }, usize::MAX);

        // Assert
        drop(held);
        let ended = outcome.expect("everything is tried");
        let failed: Vec<&PathBuf> = ended.failed.iter().map(|(path, _)| path).collect();
        assert_eq!((failed, &ended.arrived), (vec![&desk.path("b.txt")], &vec![desk.path("target/a.txt")]), "held: {held_name}");
        assert_eq!(["b.txt", "target/b.txt"].map(|name| desk.shell.on_disk(name)), ["b", "old"], "held: {held_name}");
        assert_eq!(fs::read_dir(desk.path("target")).into_iter().flatten().count(), 3, "held: {held_name}: nothing is left beside them");
    }
}

/// Covers FILEOP-210, FILEOP-215 and MCPOPTIONS-041: an agent that lacks one of the permissions when the work begins changes nothing, and is told which one.
#[test]
fn transfer_items_when_an_agent_lacks_a_permission_should_name_it_and_do_nothing() {
    for missing in [&RENAME_AND_MOVE_FILES, &DELETE_FILES, &DISCARD_UNSAVED_WORK] {
        // Arrange
        let desk = Desk::new();
        desk.write("target/a.txt", "old");
        desk.shell.open("target/a.txt");
        desk.shell.type_at_start("target/a.txt", "unsaved ");
        desk.shell.context.run_until_parked();
        let agent = desk.agent();
        desk.allow("");
        let files = desk.look(agent, (&["a.txt", "data"], TransferKind::Move), "target").expect("the files are in the folder of the agent");
        desk.shell.context.update(|app| switch_agent_permissions_off(app, &[missing.name]));
        let consent = TransferConsent { replaces: true, unsaved: vec![desk.path("target/a.txt")], is_for_good: false };

        // Act
        let outcome = desk.transfer(agent, files, consent, usize::MAX);

        // Assert
        assert_eq!(outcome, Err(FileChangesError::Refused { refusal: permission_refusal(missing) }), "missing: {}", missing.name);
        assert_eq!(desk.are_there(["a.txt", "data/c.txt", "target/data"]), [true, true, false], "missing: {}", missing.name);
        assert_eq!((desk.shell.on_disk("target/a.txt"), desk.binned().len()), ("old".to_owned(), 0), "missing: {}", missing.name);
        assert_eq!(desk.shell.open_names().len(), 1, "missing: {}: the document stays open", missing.name);
    }
}

/// Covers MCPOPTIONS-041: what has begun goes on when the permission is switched off, so that nothing is left half done.
#[test]
fn transfer_items_when_the_permission_goes_after_the_first_file_should_go_on() {
    // Arrange
    let desk = Desk::new();
    let agent = desk.agent();
    desk.allow("");
    let files = desk.look(agent, (&["a.txt", "data"], TransferKind::Move), "target").expect("the files are in the folder of the agent");
    let after_first = |app: &mut App| switch_agent_permissions_off(app, &[RENAME_AND_MOVE_FILES.name]);

    // Act
    let outcome = desk.transfer_with(agent, files, TransferConsent::default(), after_first);

    // Assert
    assert!(outcome.as_ref().is_ok_and(|ended| ended.failed.is_empty() && !ended.is_stopped), "{outcome:?}");
    assert_eq!(desk.are_there(["a.txt", "data", "target/a.txt", "target/data/c.txt"]), [false, false, true, true]);
}

/// Covers FILEOP-212 and MCPOPTIONS-059: the folders of an agent count when the work begins, not only when it looked at the files. The folder of the open
/// solution is one of them only until the user opens another solution. Then the agent has only the one that it was given.
#[test]
fn transfer_items_when_a_place_is_no_longer_in_the_folders_of_the_agent_should_do_nothing() {
    for allowed in ["target", "data"] {
        // Arrange
        let desk = Desk::new();
        let elsewhere = TempDir::new().expect("a folder can be made");
        let agent = desk.agent();
        desk.shell.open_solution_in(&desk.path(""));
        desk.allow(allowed);
        let files = desk.look(agent, (&["data"], TransferKind::Copy), "target").expect("the files are in the folders of the agent");
        desk.shell.open_solution_in(elsewhere.path());

        // Act
        let outcome = desk.transfer(agent, files, TransferConsent::default(), usize::MAX);

        // Assert
        assert_eq!(outcome, Err(FileChangesError::Refused { refusal: OUTSIDE_REFUSAL.to_owned() }), "allowed: {allowed}");
        assert_eq!((desk.are_there(["target/data"]), desk.shell.on_disk("Shop.csproj")), ([false], PROJECT_TEXT.to_owned()), "allowed: {allowed}");
    }
}

/// Covers FILEOP-212: a source, a target or a file to replace that lies outside of the agent's folders, by its name or by a link, or one of several that does,
/// refuses all of it before anything is told. So does the data of Git.
#[test]
fn look_when_an_agent_may_not_use_one_of_the_places_should_refuse_all_of_it() {
    // Arrange
    let desk = Desk::new();
    let elsewhere = TempDir::new().expect("a folder can be made");
    fs::write(elsewhere.path().join("c.txt"), "secret").expect("the file can be written");
    for link in ["linked", "target/data"] {
        link_folder(elsewhere.path(), &desk.path(link)).expect("a link can be made");
    }
    desk.write(".git/config", "");
    let agent = desk.agent();
    desk.allow("");
    let outside = elsewhere.path().join("c.txt").to_string_lossy().into_owned();
    let outside_folder = elsewhere.path().to_string_lossy().into_owned();
    let cases: [(&str, &[&str], &str, &str); 8] = [
        ("a source outside", &[&outside], "target", OUTSIDE_REFUSAL),
        ("a folder outside", &[&outside_folder], "target", OUTSIDE_REFUSAL),
        ("one of several outside", &["a.txt", &outside], "target", OUTSIDE_REFUSAL),
        ("a source behind a link", &["linked/c.txt"], "target", OUTSIDE_REFUSAL),
        ("a target outside", &["a.txt"], &outside_folder, OUTSIDE_REFUSAL),
        ("a target behind a link", &["a.txt"], "linked", OUTSIDE_REFUSAL),
        ("a file to replace behind a link", &["data"], "target", OUTSIDE_REFUSAL),
        ("the data of Git", &["a.txt"], ".git", GIT_FOLDER_REFUSAL),
    ];
    for (case, names, target, reason) in cases {
        for kind in [TransferKind::Copy, TransferKind::Move] {
            // Act
            let refusal = desk.look(agent, (names, kind), target).err();

            // Assert
            assert_eq!(refusal, Some(FileChangesError::Refused { refusal: reason.to_owned() }), "case: {case}, {kind:?}");
        }
    }
}

/// Covers FILEOP-212 and FILEOP-218: what the agent loses while nothing has come yet keeps everything where it is, however long the first step waits for its
/// turn, and the project file stays as it is.
#[test]
fn transfer_items_when_an_agent_loses_something_before_the_first_file_should_do_nothing() {
    for loss in AgentLoss::ALL {
        let mut stopped_count = 0;
        for step_count in 0..500 {
            // Arrange
            let desk = Desk::new();
            let agent = desk.agent();
            desk.allow("");
            let files = desk.look(agent, (&["a.txt"], TransferKind::Move), "target").expect("the file is in the folder of the agent");
            let (names, before) = (["a.txt", "target/a.txt"], desk.shell.on_disk("Shop.csproj"));
            let ended = desk.start(agent, files, TransferConsent::default(), (Arc::default(), Rc::new(|_, _, _| ())));
            (0..step_count).all(|_| desk.shell.context.executor().tick());
            if desk.are_there(names) != [true, false] {
                break;
            }

            // Act
            loss.happen(&desk.shell, CONNECTION, &RENAME_AND_MOVE_FILES);
            desk.shell.context.run_until_parked();

            // Assert
            let (case, outcome) = (format!("{loss:?}, after {step_count} steps"), ended.take());
            let is_told = match &outcome {
                Some(Err(error)) => loss.is_told_by(error, &RENAME_AND_MOVE_FILES),
                Some(Ok(moved)) => moved.is_stopped && moved.arrived.is_empty(),
                None => false,
            };
            assert!(is_told, "{case}: {outcome:?}");
            assert_eq!((desk.are_there(names), desk.shell.on_disk("Shop.csproj")), ([true, false], before), "{case}");
            stopped_count += 1;
        }
        assert!(stopped_count > 1, "it was never stopped after the work had begun");
    }
}
