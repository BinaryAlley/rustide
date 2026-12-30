//! Integration tests for [`change_project_entries`]: a project file gets other entries, and nothing else on the disk changes
//! (specs/solution-explorer/file-operations.md, FILEOP-095, FILEOP-096, FILEOP-210 and FILEOP-212).

use std::{
    cell::RefCell,
    fs,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_testkit::link_folder;
use rustide_text::EncodingDetection;
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, FileChangesError, FolderPlace, OUTSIDE_REFUSAL, RENAME_AND_MOVE_FILES, change_project_entries,
    fixtures::{switch_agent_permissions_on, switch_mcp},
    permission_refusal,
};
use rustide_workspace::{SolutionFile, SolutionSession, TransferPlan};
use tempfile::TempDir;

use crate::{agent_loss::AgentLoss, global_shell::GlobalShell};

/// The project file, which lists the files.
const PROJECT_TEXT: &str = "<Project>\n  <ItemGroup>\n    <None Include=\"a.txt\" />\n    <None Include=\"data\\b.txt\" />\n  </ItemGroup>\n</Project>\n";

/// How long the clock goes on at a time while a change waits.
const CLOCK_STEP: Duration = Duration::from_millis(100);

/// How often the clock goes on before a test gives up: for much longer than Rustide tries.
const MOST_CLOCK_STEPS: usize = 100;

/// The files of a project.
struct Desk {
    /// The shell with the files.
    shell: GlobalShell,
}

impl Desk {
    /// Creates the files.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    #[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
    fn new() -> Self {
        let files = [("a.txt", ""), ("data/b.txt", ""), ("Shop.csproj", PROJECT_TEXT)];
        Self { shell: GlobalShell::new(&files).expect("the shell can be set up") }
    }

    /// Returns the plan that takes `a.txt` out of the project.
    ///
    /// # Panics
    ///
    /// Panics when there is none, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a plan that cannot be made must fail the test")]
    fn plan(&self) -> TransferPlan {
        let solution = SolutionFile::parse(&self.shell.path("Shop.slnx"), r#"<Solution><Project Path="Shop.csproj" /></Solution>"#).expect("it is valid");
        let mut session = SolutionSession::new(solution);
        let item = |name: &str| {
            let path = self.shell.path(name).to_string_lossy().into_owned();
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
            items: ["a.txt", "data/b.txt"].map(item).into(),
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
        let items = [(self.shell.path("a.txt"), false)];
        TransferPlan::of_exclusion(&session, &self.shell.path("Shop.csproj"), &items, EncodingDetection::default()).expect("nothing is in the way")
    }

    /// Makes the change of `plan` for `origin`, to the end, unless `stop` is set.
    ///
    /// # Panics
    ///
    /// Panics when it does not end, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a change that never ends must fail the test")]
    fn change(&self, origin: CommandOrigin, plan: TransferPlan, stop: Arc<AtomicBool>) -> Result<(), FileChangesError> {
        let ended = self.start(origin, plan, stop);
        self.shell.context.run_until_parked();
        for _ in 0..MOST_CLOCK_STEPS {
            if ended.borrow().is_some() {
                break;
            }
            self.shell.context.executor().advance_clock(CLOCK_STEP);
            self.shell.context.run_until_parked();
        }
        ended.take().expect("the change ends")
    }

    /// Starts to do what [`Self::change`] does, and returns where its outcome will be.
    fn start(&self, origin: CommandOrigin, plan: TransferPlan, stop: Arc<AtomicBool>) -> Rc<RefCell<Option<Result<(), FileChangesError>>>> {
        let ended: Rc<RefCell<Option<Result<(), FileChangesError>>>> = Rc::default();
        let sink = Rc::clone(&ended);
        let items = vec![self.shell.path("a.txt")];
        self.shell.context.update(|app| {
            let changing = CommandDispatcher::run_for(app, origin, |origin_app| change_project_entries(origin_app, plan, items, stop));
            app.spawn(async move |_| {
                *sink.borrow_mut() = Some(changing.await);
            })
            .detach();
        });
        ended
    }
}

/// Covers FILEOP-096: the entry goes, and the file stays.
#[test]
fn change_project_entries_when_nothing_is_in_the_way_should_write_the_project_file() {
    // Arrange
    let desk = Desk::new();

    // Act
    let outcome = desk.change(CommandOrigin::User, desk.plan(), Arc::default());

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT.replace("    <None Include=\"a.txt\" />\n", ""));
    assert!(desk.shell.path("a.txt").exists());
}

/// Covers FILEOP-095: a project file that has changed since the plan was made stays as it is.
#[test]
fn change_project_entries_when_the_project_file_has_changed_should_return_outdated() {
    // Arrange
    let desk = Desk::new();
    let plan = desk.plan();
    let path = desk.shell.path("Shop.csproj");
    fs::write(&path, "<Project />").expect("the file can be written");

    // Act
    let outcome = desk.change(CommandOrigin::User, plan, Arc::default());

    // Assert
    assert_eq!(outcome, Err(FileChangesError::Outdated { path }));
    assert_eq!(desk.shell.on_disk("Shop.csproj"), "<Project />");
}

/// Covers FILEOP-215: nothing is written once it is given up.
#[test]
fn change_project_entries_when_it_is_stopped_before_should_write_nothing() {
    // Arrange
    let desk = Desk::new();

    // Act
    let outcome = desk.change(CommandOrigin::User, desk.plan(), Arc::new(AtomicBool::new(true)));

    // Assert
    assert_eq!(outcome, Err(FileChangesError::GivenUp));
    assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT);
}

/// Covers FILEOP-210 and FILEOP-212: an agent changes nothing without the permission, or for a file outside its folders.
#[test]
fn change_project_entries_when_an_agent_may_not_should_write_nothing() {
    let cases = [("", None, permission_refusal(&RENAME_AND_MOVE_FILES)), ("data", Some(RENAME_AND_MOVE_FILES.name), OUTSIDE_REFUSAL.to_owned())];
    for (folder, permission, refusal) in cases {
        // Arrange
        let desk = Desk::new();
        let connection = AgentConnectionId::new(7);
        desk.shell.context.update(|app| {
            AgentFolders::give(app, connection, vec![FolderPlace::new(desk.shell.path(folder)).follow()]);
            switch_mcp(app, true);
            switch_agent_permissions_on(app, permission.as_slice());
        });

        // Act
        let outcome = desk.change(CommandOrigin::Agent(Some(connection)), desk.plan(), Arc::default());

        // Assert
        assert_eq!(outcome, Err(FileChangesError::Refused { refusal }), "case: {folder}");
        assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT, "case: {folder}");
    }
}

/// Covers FILEOP-095: a write-protected project file stays as it is, and the reason is told.
#[test]
fn change_project_entries_when_the_project_file_is_write_protected_should_write_nothing() {
    // Arrange
    let desk = Desk::new();
    let plan = desk.plan();
    let path = desk.shell.path("Shop.csproj");
    let usual = fs::metadata(&path).expect("the file is there").permissions();
    let mut protected = usual.clone();
    protected.set_readonly(true);
    fs::set_permissions(&path, protected).expect("the file can be protected");

    // Act
    let outcome = desk.change(CommandOrigin::User, plan, Arc::default());
    fs::set_permissions(&path, usual).expect("the protection can be taken away");

    // Assert
    assert_eq!(outcome, Err(FileChangesError::File { path, reason: "is write-protected".to_owned() }));
    assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT);
}

/// Covers FILEOP-218: what the agent loses while the project file is not written yet stops the change, however long the writing waits for its turn.
#[test]
fn change_project_entries_when_an_agent_loses_something_before_the_writing_should_write_nothing() {
    for loss in AgentLoss::ALL {
        let mut stopped_count = 0;
        for step_count in 0..300 {
            // Arrange
            let desk = Desk::new();
            let connection = AgentConnectionId::new(7);
            desk.shell.context.update(|app| {
                AgentFolders::give(app, connection, vec![FolderPlace::new(desk.shell.path("")).follow()]);
                switch_mcp(app, true);
                switch_agent_permissions_on(app, &[RENAME_AND_MOVE_FILES.name]);
            });
            let ended = desk.start(CommandOrigin::Agent(Some(connection)), desk.plan(), Arc::default());
            (0..step_count).all(|_| desk.shell.context.executor().tick());
            if desk.shell.on_disk("Shop.csproj") != PROJECT_TEXT {
                break;
            }

            // Act
            loss.happen(&desk.shell, connection, &RENAME_AND_MOVE_FILES);
            desk.shell.context.run_until_parked();

            // Assert
            let outcome = ended.take();
            let is_told = matches!(&outcome, Some(Err(error)) if loss.is_told_by(error, &RENAME_AND_MOVE_FILES));
            assert!(is_told, "{loss:?}, after {step_count} steps: {outcome:?}");
            assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT, "{loss:?}, after {step_count} steps");
            stopped_count += 1;
        }
        assert!(stopped_count > 1, "it was never stopped after the work had begun");
    }
}

/// Covers FILEOP-212: an item that is a link itself counts where it lies and not where it leads, since only the project file changes.
#[test]
fn change_project_entries_when_an_agent_names_a_link_that_leads_outside_should_write_the_project_file() {
    // Arrange
    let desk = Desk::new();
    let elsewhere = TempDir::new().expect("a folder can be made");
    let plan = desk.plan();
    fs::remove_file(desk.shell.path("a.txt")).expect("the file can be removed");
    link_folder(elsewhere.path(), &desk.shell.path("a.txt")).expect("a link can be made");
    let connection = AgentConnectionId::new(7);
    desk.shell.context.update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(desk.shell.path("")).follow()]);
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[RENAME_AND_MOVE_FILES.name]);
    });

    // Act
    let outcome = desk.change(CommandOrigin::Agent(Some(connection)), plan, Arc::default());

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(desk.shell.on_disk("Shop.csproj"), PROJECT_TEXT.replace("    <None Include=\"a.txt\" />\n", ""));
}
