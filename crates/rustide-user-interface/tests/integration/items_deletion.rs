//! Integration tests for [`delete_items`]: files and folders of the solution that are deleted (specs/solution-explorer/file-operations.md, FILEOP-002,
//! FILEOP-051 to FILEOP-056, FILEOP-091, FILEOP-098, FILEOP-143, FILEOP-181 to FILEOP-183 and FILEOP-210 to FILEOP-212). Everything is deleted from the folder
//! of the test, into a recycle bin in another folder of its own.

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
use rustide_platform::{
    RecycleBin,
    fixtures::{recycle_bin_in, recycle_bin_that_only_says_so},
};
use rustide_testkit::link_folder;
use rustide_text::EncodingDetection;
use rustide_user_interface::{
    AgentConnections, AgentFolders, CommandDispatcher, DELETE_FILES, DeletionConsent, DeletionError, DeletionOutcome, DeletionProgress, FileAccess,
    FileChangesError, FolderPlace, FoundItem, ItemsToDelete, OUTSIDE_REFUSAL, RecycleBinInUse, delete_items,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
    permission_refusal,
};
use rustide_workspace::{DeletionPlan, SolutionFile, SolutionSession};
use tempfile::TempDir;

use crate::{agent_loss::AgentLoss, global_shell::GlobalShell};

/// The text of each file at first.
const BEFORE: &str = "old text";

/// How long the clock goes on at a time while a deletion waits.
const CLOCK_STEP: Duration = Duration::from_millis(100);

/// How often the clock goes on before a test gives up: for much longer than Rustide tries.
const MOST_CLOCK_STEPS: usize = 100;

/// The project file, which lists the files.
const PROJECT_TEXT: &str = r#"<Project>
  <ItemGroup>
    <None Include="a.txt" />
    <None Include="a.more.txt">
      <DependentUpon>a.txt</DependentUpon>
    </None>
    <None Include="b.txt" />
    <None Include="data\c.txt" />
  </ItemGroup>
</Project>
"#;

/// The files of a project, and a recycle bin.
struct Desk {
    /// The shell with the files.
    shell: GlobalShell,
    /// The folder with the recycle bin.
    bin_folder: TempDir,
}

/// How a deletion ended.
type Outcome = Result<DeletionOutcome, FileChangesError>;

impl Desk {
    /// Creates the files, and a recycle bin that takes nothing larger than `largest_item` bytes.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    #[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
    fn new(largest_item: Option<u64>) -> Self {
        let files = [("a.txt", BEFORE), ("a.more.txt", BEFORE), ("b.txt", BEFORE), ("data/c.txt", BEFORE), ("data/deep/d.txt", BEFORE)];
        let shell = GlobalShell::new(&files.into_iter().chain([("Shop.csproj", PROJECT_TEXT)]).collect::<Vec<_>>()).expect("the shell can be set up");
        let bin_folder = TempDir::new().expect("a folder can be made");
        let bin = recycle_bin_in(&bin_folder.path().join("Trash"), largest_item);
        shell.context.update(|app| RecycleBinInUse::set(app, bin));
        Self { shell, bin_folder }
    }

    /// Returns `names` as they are looked at before the question, for `origin`.
    fn look(&self, origin: CommandOrigin, names: &[&str]) -> Result<ItemsToDelete, FileChangesError> {
        let (access, bin) = self.shell.context.update(|app| (FileAccess::of(app, origin), RecycleBinInUse::of(app)));
        ItemsToDelete::look(self.plan(names), &access, &bin, &AtomicBool::new(false))
    }

    /// Returns the plan that deletes `names`.
    ///
    /// # Panics
    ///
    /// Panics when there is none, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a plan that cannot be made must fail the test")]
    fn plan(&self, names: &[&str]) -> DeletionPlan {
        let solution = SolutionFile::parse(&self.shell.path("Shop.slnx"), r#"<Solution><Project Path="Shop.csproj" /></Solution>"#).expect("it is valid");
        let mut session = SolutionSession::new(solution);
        let item = |(name, tie): (&str, Option<&str>)| {
            let path = self.shell.path(name).to_string_lossy().into_owned();
            ProjectItem { item_type: "None".to_owned(), path, link: None, dependent_upon: tie.map(str::to_owned) }
        };
        let items = [("a.txt", None), ("a.more.txt", Some("a.txt")), ("b.txt", None), ("data/c.txt", None)].into_iter().map(item).collect();
        let project = Box::new(EvaluatedProject {
            is_web_project: false,
            is_test_project: false,
            is_sdk_style: false,
            properties_folder: None,
            target_frameworks: Vec::new(),
            root_namespace: None,
            language_version: None,
            item_patterns: Vec::new(),
            items,
            package_references: Vec::new(),
            project_references: Vec::new(),
            framework_references: Vec::new(),
            analyzers: Vec::new(),
            start_target: None,
            restore: None,
            input_files: None,
            assembly_name: None,
        });
        session.apply_project_outcome(&self.shell.path("Shop.csproj"), ProjectEvaluationOutcome::Evaluated { project });
        let chosen: Vec<_> = names.iter().map(|name| (self.shell.path(name), self.shell.path(name).is_dir())).collect();
        DeletionPlan::new(&session, &chosen, EncodingDetection::default()).expect("nothing is in the way")
    }

    /// Starts to do what [`Self::delete_watched`] does, and returns where its outcome will be.
    fn start(
        &self,
        origin: CommandOrigin,
        items: ItemsToDelete,
        consent: DeletionConsent,
        watching: (Arc<AtomicBool>, DeletionProgress),
    ) -> Rc<RefCell<Option<Outcome>>> {
        let ended: Rc<RefCell<Option<Outcome>>> = Rc::default();
        let sink = Rc::clone(&ended);
        self.shell.context.update(|app| {
            let deleting = CommandDispatcher::run_for(app, origin, |origin_app| delete_items(origin_app, items, consent, watching));
            app.spawn(async move |_| {
                *sink.borrow_mut() = Some(deleting.await);
            })
            .detach();
        });
        ended
    }

    /// Deletes `items` for `origin` with `consent`, to the end.
    fn delete_looked_at(&self, origin: CommandOrigin, items: ItemsToDelete, consent: DeletionConsent) -> Outcome {
        self.delete_watched(origin, items, consent, (Arc::default(), Rc::new(|_, _| ())))
    }

    /// Deletes `items` for `origin` with `consent`, to the end, unless the first of `watching` is set. The second one hears of each item that was tried.
    ///
    /// # Panics
    ///
    /// Panics when it does not end, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a deletion that never ends must fail the test")]
    fn delete_watched(&self, origin: CommandOrigin, items: ItemsToDelete, consent: DeletionConsent, watching: (Arc<AtomicBool>, DeletionProgress)) -> Outcome {
        let ended = self.start(origin, items, consent, watching);
        self.shell.context.run_until_parked();
        for _ in 0..MOST_CLOCK_STEPS {
            if ended.borrow().is_some() {
                break;
            }
            self.shell.context.executor().advance_clock(CLOCK_STEP);
            self.shell.context.run_until_parked();
        }
        ended.take().expect("the deletion ends")
    }

    /// Deletes `names` for a person who was told of no unsaved edits, to the end.
    ///
    /// # Panics
    ///
    /// Panics when they cannot be looked at, which makes the test fail.
    #[expect(clippy::expect_used, clippy::unwrap_in_result, reason = "files that cannot be read must fail the test")]
    fn delete(&self, names: &[&str]) -> Outcome {
        self.delete_looked_at(CommandOrigin::User, self.look(CommandOrigin::User, names).expect("the files can be read"), DeletionConsent::default())
    }

    /// Returns which of the files and folders at `names` are there.
    fn are_there<const COUNT: usize>(&self, names: [&str; COUNT]) -> [bool; COUNT] {
        names.map(|name| fs::symlink_metadata(self.shell.path(name)).is_ok())
    }

    /// Returns the names of what lies in the recycle bin, sorted.
    fn binned(&self) -> Vec<String> {
        let entries = fs::read_dir(self.bin_folder.path().join("Trash").join("files")).into_iter().flatten().filter_map(Result::ok);
        let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        names.sort_unstable();
        names
    }

    /// Returns the path of the file `name`.
    fn path(&self, name: &str) -> PathBuf {
        self.shell.path(name)
    }
}

/// Covers FILEOP-052, FILEOP-055, FILEOP-091 and FILEOP-098: a file goes to the recycle bin with the file that is tied to it, and so do their entries.
#[test]
fn delete_items_when_a_file_has_tied_files_should_move_all_to_the_bin() {
    // Arrange
    let desk = Desk::new(None);

    // Act
    let outcome = desk.delete(&["a.txt"]);

    // Assert
    assert_eq!(outcome, Ok(DeletionOutcome { deleted_count: 1, ..DeletionOutcome::default() }));
    assert_eq!(desk.are_there(["a.txt", "a.more.txt", "b.txt", "data"]), [false, false, true, true]);
    assert_eq!(desk.binned(), ["a.more.txt", "a.txt"]);
    let entries = "<Project>\n  <ItemGroup>\n    <None Include=\"b.txt\" />\n    <None Include=\"data\\c.txt\" />\n  </ItemGroup>\n</Project>\n";
    assert_eq!(desk.shell.on_disk("Shop.csproj"), entries);
}

/// Covers FILEOP-052: a folder goes as one item, with files that the project does not have.
#[test]
fn delete_items_when_a_folder_is_deleted_should_move_it_as_one_item() {
    // Arrange
    let desk = Desk::new(None);

    // Act
    let outcome = desk.delete(&["data"]);

    // Assert
    assert_eq!(outcome.map(|ended| (ended.deleted_count, ended.failed.len())), Ok((1, 0)));
    assert_eq!((desk.are_there(["data", "a.txt"]), desk.binned()), ([false, true], vec!["data".to_owned()]));
}

/// Covers FILEOP-053: a program that was handed no recycle bin deletes nothing, not even for good, and leaves the project file as it was.
#[test]
fn delete_items_when_no_bin_was_handed_in_should_delete_nothing() {
    for is_for_good in [false, true] {
        // Arrange
        let files = [("a.txt", BEFORE), ("a.more.txt", BEFORE), ("b.txt", BEFORE), ("data/c.txt", BEFORE), ("Shop.csproj", PROJECT_TEXT)];
        let desk = Desk { shell: GlobalShell::new(&files).expect("the shell can be set up"), bin_folder: TempDir::new().expect("a folder can be made") };
        let items = desk.look(CommandOrigin::User, &["a.txt", "data"]).expect("the files can be read");
        let has_bin = items.has_bin_for_all();

        // Act
        let outcome = desk.delete_looked_at(CommandOrigin::User, items, DeletionConsent { is_for_good, ..DeletionConsent::default() });

        // Assert
        let ended = outcome.expect("the deletion begins");
        assert_eq!((has_bin, ended.deleted_count, ended.failed.len()), (false, 0, 2), "for good: {is_for_good}");
        assert_eq!(desk.are_there(["a.txt", "a.more.txt", "data/c.txt"]), [true; 3], "for good: {is_for_good}");
        assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT, "for good: {is_for_good}");
    }
}

/// Covers FILEOP-053 and FILEOP-143: what the bin refuses stays with its entry until somebody agrees to delete it for good, and the others go.
#[test]
fn delete_items_when_the_bin_refuses_should_leave_the_file_until_it_was_agreed_to() {
    // Arrange
    let desk = Desk::new(Some(20));
    fs::write(desk.path("b.txt"), "a text that is too long for the bin").expect("the file can be written");

    // Act
    let refused = desk.delete(&["b.txt", "a.txt"]).expect("the deletion begins");
    let (is_left, entries) = (desk.are_there(["b.txt", "a.txt"]), desk.shell.on_disk("Shop.csproj"));
    let again = desk.look(CommandOrigin::User, &["b.txt"]).expect("the file can be read").without_bin();
    let agreed = desk.delete_looked_at(CommandOrigin::User, again, DeletionConsent { is_for_good: true, ..DeletionConsent::default() });

    // Assert
    assert!(matches!(refused.failed.as_slice(), [(path, DeletionError::NotTaken { .. })] if *path == desk.path("b.txt")), "outcome: {refused:?}");
    assert_eq!((refused.deleted_count, is_left), (1, [true, false]));
    assert!(entries.contains(r#"<None Include="b.txt" />"#) && !entries.contains("a.txt"), "entries: {entries}");
    assert_eq!(agreed.map(|ended| (ended.deleted_count, ended.failed)), Ok((1, Vec::new())));
    assert_eq!((desk.are_there(["b.txt"]), desk.binned().contains(&"b.txt".to_owned())), ([false], false));
}

/// Covers FILEOP-057: nothing is deleted that is not what the question showed. A file with another text, a folder with a new file, and a folder that
/// became a link all stay, with what the link leads to.
#[test]
fn delete_items_when_something_changed_since_the_question_should_leave_it() {
    type Change = fn(&Desk);
    let cases: [(&str, &str, Change); 3] = [
        ("another text", "b.txt", |desk| fs::write(desk.path("b.txt"), "a longer text than before").expect("the file can be written")),
        ("a new file", "data", |desk| fs::write(desk.path("data/deep/new.txt"), "new").expect("the file can be written")),
        ("a link", "data", |desk| {
            fs::rename(desk.path("data"), desk.path("elsewhere")).expect("the folder can be renamed");
            link_folder(&desk.path("elsewhere"), &desk.path("data")).expect("a link can be made");
        }),
    ];
    for (case, name, change) in cases {
        // Arrange
        let desk = Desk::new(None);
        let items = desk.look(CommandOrigin::User, &[name]).expect("the files can be read");
        change(&desk);

        // Act
        let outcome = desk.delete_looked_at(CommandOrigin::User, items, DeletionConsent::default()).expect(case);

        // Assert
        assert_eq!(outcome.failed, [(desk.path(name), DeletionError::Changed)], "case: {case}");
        assert_eq!((desk.are_there([name, "a.txt"]), desk.binned().len()), ([true; 2], 0), "case: {case}");
        assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT, "case: {case}");
    }
}

/// Covers FILEOP-056: a link to a folder goes as the link, into the bin and for good, and what it leads to stays.
#[test]
fn delete_items_when_the_item_is_a_link_should_leave_what_it_leads_to() {
    for is_for_good in [false, true] {
        // Arrange
        let desk = Desk::new(None);
        link_folder(&desk.path("data"), &desk.path("link")).expect("a link can be made");
        let looked = desk.look(CommandOrigin::User, &["link"]).expect("the link can be read");
        let items = if is_for_good { looked.without_bin() } else { looked };
        let file_count = items.found().flat_map(FoundItem::files).count();

        // Act
        let outcome = desk.delete_looked_at(CommandOrigin::User, items, DeletionConsent { is_for_good, ..DeletionConsent::default() });

        // Assert
        assert_eq!((outcome.map(|ended| ended.deleted_count), file_count), (Ok(1), 1), "for good: {is_for_good}");
        assert_eq!(desk.are_there(["link", "data/c.txt", "data/deep/d.txt"]), [false, true, true], "for good: {is_for_good}");
    }
}

/// Covers FILEOP-182: what is gone already counts as deleted, with its entry.
#[test]
fn delete_items_when_the_file_is_gone_should_take_its_entry_out() {
    // Arrange
    let desk = Desk::new(None);
    let items = desk.look(CommandOrigin::User, &["b.txt"]).expect("the file can be read");
    fs::remove_file(desk.path("b.txt")).expect("the file of the test can be removed");

    // Act
    let outcome = desk.delete_looked_at(CommandOrigin::User, items, DeletionConsent::default());

    // Assert
    assert_eq!(outcome.map(|ended| (ended.deleted_count, ended.failed)), Ok((1, Vec::new())));
    assert!(!desk.shell.on_disk("Shop.csproj").contains("b.txt"));
}

/// Covers FILEOP-051 and FILEOP-054: documents of deleted files are closed without a question. Unsaved edits that the question did not name are in the way.
#[test]
fn delete_items_when_documents_are_open_should_close_them_unless_edits_are_unknown() {
    // Arrange
    let desk = Desk::new(None);
    for name in ["data/c.txt", "data/deep/d.txt", "b.txt"] {
        desk.shell.open(name);
    }
    desk.shell.type_at_start("data/c.txt", "typed ");
    let look = || desk.look(CommandOrigin::User, &["data"]).expect("the files can be read");
    let looked = look();
    let unsaved: Vec<PathBuf> = desk.shell.context.update(|app| looked.documents(app).iter().map(|entry| entry.path().to_path_buf()).collect());

    // Act
    let refused = desk.delete_looked_at(CommandOrigin::User, look(), DeletionConsent::default());
    let is_left = desk.are_there(["data/c.txt"]);
    let deleted = desk.delete_looked_at(CommandOrigin::User, look(), DeletionConsent { unsaved, ..DeletionConsent::default() });

    // Assert
    let in_the_way = FileChangesError::File { path: desk.path("data/c.txt"), reason: "has unsaved edits by now".to_owned() };
    assert_eq!((refused, is_left), (Err(in_the_way), [true]));
    assert_eq!(deleted.map(|ended| ended.deleted_count), Ok(1));
    assert_eq!((desk.shell.open_names(), desk.shell.question()), (vec!["b.txt".to_owned()], None));
}

/// Covers FILEOP-094 and FILEOP-095: a project file with unsaved edits, or one that changed since the plan was made, stops everything before anything goes.
#[test]
fn delete_items_when_the_project_file_is_in_the_way_should_delete_nothing() {
    // Arrange
    let (unsaved, outdated) = (Desk::new(None), Desk::new(None));
    unsaved.shell.open("Shop.csproj");
    unsaved.shell.type_at_start("Shop.csproj", " ");
    let items = outdated.look(CommandOrigin::User, &["b.txt"]).expect("the file can be read");
    fs::write(outdated.path("Shop.csproj"), "<Project />").expect("the file can be written");

    // Act
    let refused = unsaved.delete(&["b.txt"]);
    let planned_anew = outdated.delete_looked_at(CommandOrigin::User, items, DeletionConsent::default());

    // Assert
    assert_eq!(refused, Err(FileChangesError::File { path: unsaved.path("Shop.csproj"), reason: "has unsaved edits".to_owned() }));
    assert_eq!(planned_anew, Err(FileChangesError::Outdated { path: outdated.path("Shop.csproj") }));
    assert_eq!((unsaved.are_there(["b.txt"]), outdated.are_there(["b.txt"])), ([true], [true]));
}

/// Covers FILEOP-004: setting the stop before the first item leaves everything, with the entries.
#[test]
fn delete_items_when_it_was_stopped_should_leave_everything() {
    // Arrange
    let desk = Desk::new(None);
    let items = desk.look(CommandOrigin::User, &["b.txt"]).expect("the file can be read");
    let ended: Rc<RefCell<Option<Outcome>>> = Rc::default();
    let sink = Rc::clone(&ended);

    // Act
    desk.shell.context.update(|app| {
        let deleting = delete_items(app, items, DeletionConsent::default(), (Arc::new(AtomicBool::new(true)), Rc::new(|_, _| ())));
        app.spawn(async move |_| {
            *sink.borrow_mut() = Some(deleting.await);
        })
        .detach();
    });
    desk.shell.context.run_until_parked();

    // Assert
    let outcome = ended.take().expect("the deletion ends");
    assert!(matches!(&outcome, Err(FileChangesError::GivenUp)) || outcome.as_ref().is_ok_and(|end| end.is_stopped), "outcome: {outcome:?}");
    assert_eq!((desk.are_there(["b.txt"]), desk.shell.on_disk("Shop.csproj")), ([true], PROJECT_TEXT.to_owned()));
}

/// Covers FILEOP-210 and FILEOP-212: an agent deletes nothing without the permission, and hears nothing of what lies outside its folders or of the data of Git.
#[test]
fn delete_items_when_an_agent_may_not_should_delete_nothing() {
    // Arrange
    let desk = Desk::new(None);
    // A connection keeps the folders that it was given first, so the one that may use less is another one.
    let [everywhere, narrow] = [7, 8].map(AgentConnectionId::new);
    let agent = CommandOrigin::Agent(Some(everywhere));
    let allow = |connection: AgentConnectionId, folder: &str, permissions: &[&str]| {
        desk.shell.context.update(|app| {
            AgentFolders::give(app, connection, vec![FolderPlace::new(desk.path(folder)).follow()]);
            switch_mcp(app, true);
            switch_agent_permissions_on(app, permissions);
        });
    };
    let items = desk.look(CommandOrigin::User, &["b.txt"]).expect("the file can be read");

    // Act
    allow(everywhere, "", &[]);
    let without_permission = desk.delete_looked_at(agent, items, DeletionConsent::default());
    fs::create_dir_all(desk.path("data/deep/.git")).expect("a folder can be made");
    allow(everywhere, "", &[DELETE_FILES.name]);
    let with_git = desk.look(agent, &["data"]).map(drop);
    allow(narrow, "data", &[DELETE_FILES.name]);
    let outside = desk.look(CommandOrigin::Agent(Some(narrow)), &["b.txt"]).map(drop);

    // Assert
    assert_eq!(without_permission, Err(FileChangesError::Refused { refusal: permission_refusal(&DELETE_FILES) }));
    assert!(matches!(with_git, Err(FileChangesError::Refused { .. })), "outcome: {with_git:?}");
    assert_eq!(outside, Err(FileChangesError::Refused { refusal: OUTSIDE_REFUSAL.to_owned() }));
    assert_eq!(desk.are_there(["b.txt", "data"]), [true; 2]);
}

/// Covers FILEOP-053: the recycle bin of a program that hands none in takes nothing.
#[test]
fn of_when_no_bin_was_handed_in_should_return_one_that_takes_nothing() {
    // Arrange
    let shell = GlobalShell::new(&[("a.txt", BEFORE)]).expect("the shell can be set up");

    // Act
    let bin: RecycleBin = shell.context.update(|app| RecycleBinInUse::of(app));

    // Assert
    let file = shell.path("a.txt");
    assert!(bin.serves(&file).is_ok_and(|serves| !serves));
    assert!(bin.take(&file).is_err() && bin.delete_for_good(&file).is_err());
    assert_eq!(shell.on_disk("a.txt"), BEFORE);
}

/// Covers FILEOP-057 where a careless look would miss it: another file of the same length under the same name, a folder with a file fewer or with another text
/// in one of its files, and a folder in the place of the file. Nothing of it goes.
#[test]
fn delete_items_when_something_else_is_there_since_the_question_should_leave_it() {
    type Change = fn(&Desk);
    let cases: [(&str, &str, Change); 4] = [
        ("another file of the same length", "b.txt", |desk| {
            fs::write(desk.path("other.txt"), "new text").expect("the file can be written");
            fs::remove_file(desk.path("b.txt")).expect("the file can be removed");
            fs::rename(desk.path("other.txt"), desk.path("b.txt")).expect("the file can be renamed");
        }),
        ("a file fewer", "data", |desk| fs::remove_file(desk.path("data/deep/d.txt")).expect("the file can be removed")),
        ("another text in a file of the folder", "data", |desk| fs::write(desk.path("data/deep/d.txt"), "a longer text").expect("the file can be written")),
        ("a folder in its place", "b.txt", |desk| {
            fs::remove_file(desk.path("b.txt")).expect("the file can be removed");
            fs::create_dir(desk.path("b.txt")).expect("the folder can be made");
            fs::write(desk.path("b.txt/kept.txt"), "kept").expect("the file can be written");
        }),
    ];
    for (case, name, change) in cases {
        for is_for_good in [false, true] {
            // Arrange
            let desk = Desk::new(None);
            let looked = desk.look(CommandOrigin::User, &[name]).expect("the files can be read");
            let items = if is_for_good { looked.without_bin() } else { looked };
            change(&desk);

            // Act
            let outcome = desk.delete_looked_at(CommandOrigin::User, items, DeletionConsent { is_for_good, ..DeletionConsent::default() }).expect(case);

            // Assert
            assert_eq!(outcome.failed, [(desk.path(name), DeletionError::Changed)], "case: {case}, for good: {is_for_good}");
            assert_eq!((desk.are_there([name]), desk.binned().len()), ([true], 0), "case: {case}, for good: {is_for_good}");
            assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT, "case: {case}, for good: {is_for_good}");
        }
    }
}

/// Covers FILEOP-055, FILEOP-057 and FILEOP-098: a tied file that was changed since the question stays with its entry and is told by its own name. When the
/// file that it is tied to was changed, both stay.
#[test]
fn delete_items_when_one_of_two_tied_files_changed_should_keep_what_changed() {
    for (changed, are_left) in [("a.more.txt", [false, true]), ("a.txt", [true, true])] {
        // Arrange
        let desk = Desk::new(None);
        let items = desk.look(CommandOrigin::User, &["a.txt"]).expect("the files can be read");
        fs::write(desk.path(changed), "a longer text than before").expect("the file can be written");

        // Act
        let outcome = desk.delete_looked_at(CommandOrigin::User, items, DeletionConsent::default()).expect("the deletion begins");

        // Assert
        assert_eq!(outcome.failed, [(desk.path(changed), DeletionError::Changed)], "changed: {changed}");
        assert_eq!(desk.are_there(["a.txt", "a.more.txt"]), are_left, "changed: {changed}");
        let entries = desk.shell.on_disk("Shop.csproj");
        assert!(entries.contains(r#"Include="a.more.txt""#), "changed: {changed}: {entries}");
        assert_eq!(entries.contains(r#"Include="a.txt""#), are_left[0], "changed: {changed}: {entries}");
    }
}

/// Covers FILEOP-004, FILEOP-098 and FILEOP-143: a deletion that is stopped after the first of three items leaves the others, and their entries are there
/// again.
#[test]
fn delete_items_when_it_is_stopped_after_the_first_item_should_keep_the_others_with_their_entries() {
    // Arrange
    let desk = Desk::new(None);
    let items = desk.look(CommandOrigin::User, &["a.txt", "b.txt", "data"]).expect("the files can be read");
    let stop: Arc<AtomicBool> = Arc::default();
    let stopping = Arc::clone(&stop);
    let progress: DeletionProgress = Rc::new(move |_, _| stopping.store(true, Ordering::Relaxed));

    // Act
    let outcome = desk.delete_watched(CommandOrigin::User, items, DeletionConsent::default(), (stop, progress)).expect("the deletion begins");

    // Assert
    assert_eq!((outcome.deleted_count, outcome.failed.len(), outcome.is_stopped), (1, 0, true));
    assert_eq!(desk.are_there(["a.txt", "b.txt", "data/c.txt", "data/deep/d.txt"]), [false, true, true, true]);
    let entries = desk.shell.on_disk("Shop.csproj");
    assert!(!entries.contains("a.txt") && entries.contains(r#"Include="b.txt""#) && entries.contains(r#"Include="data\c.txt""#), "entries: {entries}");
}

/// Covers FILEOP-057 and FILEOP-143: each item is looked at right before it goes, so one that changes while an earlier one is deleted stays, with its entry.
#[test]
fn delete_items_when_a_later_item_changes_during_the_deletion_should_leave_that_one() {
    for (name, changed, entry) in [("b.txt", "b.txt", r#"Include="b.txt""#), ("data", "data/new.txt", r#"Include="data\c.txt""#)] {
        // Arrange
        let desk = Desk::new(None);
        let items = desk.look(CommandOrigin::User, &["a.txt", name]).expect("the files can be read");
        let written = desk.path(changed);
        let progress: DeletionProgress = Rc::new(move |tried_count, _| {
            if tried_count == 1 {
                fs::write(&written, "what another program wrote").expect("the file can be written");
            }
        });

        // Act
        let outcome = desk.delete_watched(CommandOrigin::User, items, DeletionConsent::default(), (Arc::default(), progress)).expect("the deletion begins");

        // Assert
        assert_eq!((outcome.deleted_count, outcome.failed), (1, vec![(desk.path(name), DeletionError::Changed)]), "changed: {changed}");
        assert_eq!(fs::read_to_string(desk.path(changed)).ok().as_deref(), Some("what another program wrote"), "changed: {changed}");
        let entries = desk.shell.on_disk("Shop.csproj");
        assert!(entries.contains(entry) && !entries.contains("a.txt"), "changed: {changed}: {entries}");
    }
}

/// Covers FILEOP-002, FILEOP-095 and FILEOP-098: when the project file cannot be written, not one of the files goes, also not one that it does not name.
#[test]
fn delete_items_when_the_project_file_is_write_protected_should_delete_nothing() {
    // Arrange
    let desk = Desk::new(None);
    let items = desk.look(CommandOrigin::User, &["data/deep", "a.txt", "b.txt"]).expect("the files can be read");
    let project = desk.path("Shop.csproj");
    let before = fs::metadata(&project).expect("the file is there").permissions();
    let mut protected = before.clone();
    protected.set_readonly(true);
    fs::set_permissions(&project, protected).expect("the file can be protected");

    // Act
    let outcome = desk.delete_looked_at(CommandOrigin::User, items, DeletionConsent::default());
    fs::set_permissions(&project, before).expect("the protection can be taken away");

    // Assert
    assert!(outcome.is_err(), "outcome: {outcome:?}");
    assert_eq!((desk.are_there(["a.txt", "a.more.txt", "b.txt", "data/deep/d.txt"]), desk.binned().len()), ([true; 4], 0));
    assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT);
}

/// Covers FILEOP-056: links below a deleted folder go as links, into the bin and for good. The folder elsewhere that one leads to stays with everything in it,
/// and so does the folder around the deleted one, to which another link leads back.
#[test]
fn delete_items_when_links_are_in_the_folder_should_leave_what_they_lead_to() {
    for is_for_good in [false, true] {
        // Arrange
        let desk = Desk::new(None);
        let elsewhere = TempDir::new().expect("a folder can be made");
        fs::create_dir(elsewhere.path().join("below")).expect("the folder can be made");
        let kept = elsewhere.path().join("below").join("kept.txt");
        fs::write(&kept, "kept").expect("the file can be written");
        link_folder(elsewhere.path(), &desk.path("data/deep/out")).expect("a link can be made");
        link_folder(&desk.path(""), &desk.path("data/around")).expect("a link can be made");
        let looked = desk.look(CommandOrigin::User, &["data"]).expect("the folder can be read");
        let items = if is_for_good { looked.without_bin() } else { looked };

        // Act
        let outcome = desk.delete_looked_at(CommandOrigin::User, items, DeletionConsent { is_for_good, ..DeletionConsent::default() });

        // Assert
        assert_eq!(outcome.map(|ended| (ended.deleted_count, ended.failed)), Ok((1, Vec::new())), "for good: {is_for_good}");
        assert_eq!(fs::read_to_string(&kept).ok().as_deref(), Some("kept"), "for good: {is_for_good}");
        assert_eq!(desk.are_there(["data", "a.txt", "a.more.txt", "b.txt", "Shop.csproj"]), [false, true, true, true, true], "for good: {is_for_good}");
    }
}

/// Covers FILEOP-212 and MCPOPTIONS-059: the folders of an agent count when the deletion begins, not only when it looked at the files. The folder of the open
/// solution is one of them only until the user opens another solution, and the folders that the agent was given end with its connection.
#[test]
fn delete_items_when_the_file_is_no_longer_in_the_folders_of_the_agent_should_delete_nothing() {
    for (case, given) in [("another solution was opened", "data"), ("the connection has ended", "")] {
        // Arrange
        let desk = Desk::new(None);
        let elsewhere = TempDir::new().expect("a folder can be made");
        let connection = AgentConnectionId::new(7);
        let agent = CommandOrigin::Agent(Some(connection));
        let is_in_solution = given == "data";
        if is_in_solution {
            desk.shell.open_solution_in(&desk.path(""));
        }
        desk.shell.context.update(|app| {
            AgentFolders::give(app, connection, vec![FolderPlace::new(desk.path(given)).follow()]);
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[DELETE_FILES.name]);
        });
        let items = desk.look(agent, &["b.txt"]).expect("the file is in a folder of the agent");
        if is_in_solution {
            desk.shell.open_solution_in(elsewhere.path());
        } else {
            desk.shell.context.update(|app| AgentConnections::end(app, connection));
        }

        // Act
        let outcome = desk.delete_looked_at(agent, items, DeletionConsent::default());

        // Assert
        assert_eq!(outcome, Err(FileChangesError::Refused { refusal: OUTSIDE_REFUSAL.to_owned() }), "case: {case}");
        let left = (desk.are_there(["b.txt"]), desk.binned().len(), desk.shell.on_disk("Shop.csproj"));
        assert_eq!(left, ([true], 0, PROJECT_TEXT.to_owned()), "case: {case}");
    }
}

/// Covers FILEOP-053 and FILEOP-057: a recycle bin that says that it has taken a file and leaves it has not taken it. The file, its entry in the project file
/// and its document stay.
#[test]
fn delete_items_when_the_bin_only_says_that_it_took_the_file_should_keep_its_entry() {
    // Arrange
    let desk = Desk::new(None);
    desk.shell.context.update(|app| RecycleBinInUse::set(app, recycle_bin_that_only_says_so()));

    // Act
    let outcome = desk.delete(&["b.txt"]).expect("the file is tried");

    // Assert
    assert_eq!(outcome.deleted_count, 0);
    assert!(matches!(outcome.failed.as_slice(), [(path, DeletionError::NotTaken { .. })] if *path == desk.shell.path("b.txt")), "{:?}", outcome.failed);
    assert_eq!((desk.are_there(["b.txt"]), desk.shell.on_disk("Shop.csproj")), ([true], PROJECT_TEXT.to_owned()));
}

/// Covers FILEOP-210 and MCPOPTIONS-041: once the first item is gone, the deletion goes on when the permission is switched off.
#[test]
fn delete_items_when_the_permission_goes_after_the_first_item_should_go_on() {
    // Arrange
    let desk = Desk::new(None);
    let agent = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));
    desk.shell.context.update(|app| {
        AgentFolders::give(app, AgentConnectionId::new(7), vec![FolderPlace::new(desk.shell.path("")).follow()]);
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[DELETE_FILES.name]);
    });
    let items = desk.look(agent, &["b.txt", "data"]).expect("the files are in the folder of the agent");
    let after_first: DeletionProgress = Rc::new(|_, app| switch_agent_permissions_off(app, &[DELETE_FILES.name]));

    // Act
    let outcome = desk.delete_watched(agent, items, DeletionConsent::default(), (Arc::default(), after_first));

    // Assert
    assert!(outcome.as_ref().is_ok_and(|ended| ended.deleted_count == 2 && ended.failed.is_empty()), "{outcome:?}");
    assert_eq!(desk.are_there(["b.txt", "data"]), [false; 2]);
}

/// Covers FILEOP-218: what the agent loses while the file is still there keeps it there, however long the deletion waits for its turn. When the project file
/// was written already, its entry comes back.
#[test]
fn delete_items_when_an_agent_loses_something_before_the_file_goes_should_keep_it() {
    for loss in AgentLoss::ALL {
        let mut returned_count = 0;
        for step_count in 0..500 {
            // Arrange
            let desk = Desk::new(None);
            let connection = AgentConnectionId::new(7);
            let agent = CommandOrigin::Agent(Some(connection));
            desk.shell.context.update(|app| {
                AgentFolders::give(app, connection, vec![FolderPlace::new(desk.path("")).follow()]);
                switch_mcp(app, true);
                switch_agent_permissions_on(app, &[DELETE_FILES.name]);
            });
            let items = desk.look(agent, &["b.txt"]).expect("the file is in the folder of the agent");
            let ended = desk.start(agent, items, DeletionConsent::default(), (Arc::default(), Rc::new(|_, _| ())));
            (0..step_count).all(|_| desk.shell.context.executor().tick());
            if desk.are_there(["b.txt"]) == [false] {
                break;
            }
            let was_written = desk.shell.on_disk("Shop.csproj") != PROJECT_TEXT;

            // Act
            loss.happen(&desk.shell, connection, &DELETE_FILES);
            desk.shell.context.run_until_parked();

            // Assert
            let (case, outcome) = (format!("{loss:?}, after {step_count} steps"), ended.take());
            let is_told = match &outcome {
                Some(Err(error)) => loss.is_told_by(error, &DELETE_FILES),
                Some(Ok(deleted)) => deleted.deleted_count == 0 && matches!(deleted.failed.as_slice(), [(_, DeletionError::NotAllowed), ..]),
                None => false,
            };
            assert!(is_told, "{case}: {outcome:?}");
            assert_eq!((desk.are_there(["b.txt"]), desk.binned().len()), ([true], 0), "{case}");
            // The folders that the agent was given end with its connection, so nothing of it is written any more, as when it has begun.
            if loss != AgentLoss::Connection {
                assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT, "{case}");
            }
            returned_count += usize::from(was_written);
        }
        assert!(returned_count > 0, "{loss:?}: it was never lost between the project file and the file");
    }
}
