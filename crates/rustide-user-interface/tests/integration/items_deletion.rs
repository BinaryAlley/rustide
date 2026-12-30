//! Integration tests for [`delete_items`]: files and folders of the solution that are deleted (specs/solution-explorer/file-operations.md, FILEOP-002,
//! FILEOP-051 to FILEOP-056, FILEOP-091, FILEOP-098, FILEOP-143, FILEOP-181 to FILEOP-183 and FILEOP-210 to FILEOP-212). Everything is deleted from the folder
//! of the test, into a recycle bin in another folder of its own.

use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_platform::{RecycleBin, fixtures::recycle_bin_in};
use rustide_testkit::link_folder;
use rustide_text::EncodingDetection;
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, DELETE_FILES, DeletionConsent, DeletionError, DeletionOutcome, FileAccess, FileChangesError, FolderPlace, ItemsToDelete,
    OUTSIDE_REFUSAL, RecycleBinInUse, delete_items,
    fixtures::{switch_agent_permissions_on, switch_mcp},
    permission_refusal,
};
use rustide_workspace::{DeletionPlan, SolutionFile, SolutionSession};
use tempfile::TempDir;

use crate::global_shell::GlobalShell;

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
        });
        session.apply_project_outcome(&self.shell.path("Shop.csproj"), ProjectEvaluationOutcome::Evaluated { project });
        let chosen: Vec<_> = names.iter().map(|name| (self.shell.path(name), self.shell.path(name).is_dir())).collect();
        DeletionPlan::new(&session, &chosen, EncodingDetection::default()).expect("nothing is in the way")
    }

    /// Deletes `items` for `origin` with `consent`, to the end.
    ///
    /// # Panics
    ///
    /// Panics when it does not end, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a deletion that never ends must fail the test")]
    fn delete_looked_at(&self, origin: CommandOrigin, items: ItemsToDelete, consent: DeletionConsent) -> Outcome {
        let ended: Rc<RefCell<Option<Outcome>>> = Rc::default();
        let sink = Rc::clone(&ended);
        self.shell.context.update(|app| {
            let deleting = CommandDispatcher::run_for(app, origin, |origin_app| delete_items(origin_app, items, consent, (Arc::default(), Rc::new(|_, _| ()))));
            app.spawn(async move |_| {
                *sink.borrow_mut() = Some(deleting.await);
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
        ended.take().expect("the deletion ends")
    }

    /// Deletes `names` for a person who was told of no unsaved edits, to the end.
    ///
    /// # Panics
    ///
    /// Panics when they cannot be looked at, which makes the test fail.
    #[expect(clippy::expect_used, reason = "files that cannot be read must fail the test")]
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
        let file_count = items.found().flat_map(|found| found.files()).count();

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
    let unsaved: Vec<PathBuf> = desk.shell.context.update(|app| look().documents(app).iter().map(|entry| entry.path().to_path_buf()).collect());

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
    let connection = AgentConnectionId::new(7);
    let agent = CommandOrigin::Agent(Some(connection));
    let allow = |folder: &str, permissions: &[&str]| {
        desk.shell.context.update(|app| {
            AgentFolders::give(app, connection, vec![FolderPlace::new(desk.path(folder)).follow()]);
            switch_mcp(app, true);
            switch_agent_permissions_on(app, permissions);
        });
    };
    let items = desk.look(CommandOrigin::User, &["b.txt"]).expect("the file can be read");

    // Act
    allow("", &[]);
    let without_permission = desk.delete_looked_at(agent, items, DeletionConsent::default());
    fs::create_dir_all(desk.path("data/deep/.git")).expect("a folder can be made");
    allow("", &[DELETE_FILES.name]);
    let with_git = desk.look(agent, &["data"]).map(drop);
    allow("data", &[DELETE_FILES.name]);
    let outside = desk.look(agent, &["b.txt"]).map(drop);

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
