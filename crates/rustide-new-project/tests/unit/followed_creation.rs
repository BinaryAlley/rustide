//! Unit tests for [`FollowedCreation`] and [`KeptFiles`]. Links and documents are tested through the command.

use std::{
    fs, iter,
    path::{Path, PathBuf},
};

use gpui::TestAppContext;
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{CreateProjectRequest, MessageFromHost, NewSolution, ProjectCreationPlannedNotification};
use rustide_platform::PathSet;
use rustide_user_interface::FileAccess;
use rustide_workspace::ProjectCreationProgress;
use tempfile::TempDir;

use crate::{
    creation_ground::CreationGround,
    followed_creation::{FollowedCreation, KeptFiles},
    project_host::REQUEST,
    wanted_creation::{SolutionPlace, WantedCreation},
};

/// The files of the project `Gate` with the solution `River`.
const FILES: [&str; 4] = ["River/River.slnx", "River/Gate/Gate.csproj", "River/Gate/Program.cs", "River/Gate/Source/Part.cs"];

/// The folders that are made for them.
const FOLDERS: [&str; 3] = ["River", "River/Gate", "River/Gate/Source"];

/// A creation of `Gate` in a folder of its own, without a host.
struct Following {
    /// The folder, in which nothing was at the beginning.
    folder: TempDir,
    /// The creation.
    followed: FollowedCreation,
}

impl Following {
    /// Begins to follow the creation.
    ///
    /// # Errors
    ///
    /// Returns why the folder could not be used.
    fn new() -> Result<Self, String> {
        Self::with_solution_folder(false)
    }

    /// Begins to follow the creation, before which the folder of the solution was there when it `is_there`.
    ///
    /// # Errors
    ///
    /// Returns why the folder could not be used.
    fn with_solution_folder(is_there: bool) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let (solution, project) = (folder.path().join("River"), folder.path().join("River").join("Gate"));
        if is_there {
            fs::create_dir_all(&solution).map_err(|error| error.to_string())?;
        }
        let wanted = WantedCreation {
            kind: "console".to_owned(),
            language: None,
            group: None,
            framework: None,
            name: "Gate".to_owned(),
            project_folder: project.clone(),
            options: Vec::new(),
            solution: SolutionPlace::New { name: "River".to_owned(), folder: solution.clone() },
        };
        let request = CreateProjectRequest {
            request_id: REQUEST,
            cache_folder: text(folder.path()),
            user_settings_folder: None,
            group: "River.Console".to_owned(),
            language: None,
            framework: None,
            project_name: "Gate".to_owned(),
            project_folder: text(&project),
            options: Vec::new(),
            solution: Some(NewSolution { name: "River".to_owned(), folder: text(&solution) }),
        };
        let ground = CreationGround::note(&wanted, &everything())?;
        Ok(Self { followed: FollowedCreation::new(request, ground), folder })
    }

    /// Returns the path of `relative`.
    fn path(&self, relative: &str) -> PathBuf {
        relative.split('/').fold(self.folder.path().to_path_buf(), |path, part| path.join(part))
    }

    /// Takes the plan of the host and writes its files.
    ///
    /// # Errors
    ///
    /// Returns what the disk said.
    fn plan_and_write(&mut self) -> Result<ProjectCreationProgress, String> {
        let all = |names: &[&str]| names.iter().map(|name| text(&self.path(name))).collect();
        let plan = ProjectCreationPlannedNotification { request_id: REQUEST, files: all(&FILES), folders: all(&FOLDERS) };
        let progress = self.followed.take(MessageFromHost::ProjectCreationPlannedNotification(plan));
        fs::create_dir_all(self.path("River/Gate/Source")).map_err(|error| error.to_string())?;
        for name in FILES {
            fs::write(self.path(name), "theirs").map_err(|error| error.to_string())?;
        }
        Ok(progress)
    }

    /// Returns which of [`FILES`] and [`FOLDERS`] are there.
    fn remaining(&self) -> Vec<&'static str> {
        FILES.into_iter().chain(FOLDERS).filter(|name| self.path(name).exists()).collect()
    }
}

/// Returns `path` as text.
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Returns what a person may use.
fn everything() -> FileAccess {
    TestAppContext::single().update(|app| FileAccess::of(app, CommandOrigin::User))
}

/// Covers NEWPROJ-095: everything that was planned goes, before and after the host has said that it was done, and what was never planned stays.
#[test]
fn take_away_when_nobody_changed_anything_should_leave_nothing() {
    for is_marked in [false, true] {
        // Arrange
        let mut following = Following::new().expect("the folder can be used");
        let progress = following.plan_and_write().expect("the files can be written");
        if is_marked {
            following.followed.mark_files();
        }

        // Act
        let kept = following.followed.take_away(&PathSet::default(), &everything());

        // Assert
        assert_eq!(progress, ProjectCreationProgress::Nothing);
        assert_eq!((kept, following.remaining()), (KeptFiles::default(), Vec::new()), "case: marked: {is_marked}");
        assert!(following.folder.path().exists());
    }
}

/// Covers NEWPROJ-095: without a plan nobody knows whose the files are.
#[test]
fn take_away_when_there_was_no_plan_should_touch_nothing() {
    // Arrange
    let following = Following::new().expect("the folder can be used");
    fs::create_dir_all(following.path("River/Gate")).expect("the folder can be made");
    fs::write(following.path("River/River.slnx"), "somebody's").expect("the file can be written");

    // Act
    let kept = [following.followed.take_away(&PathSet::default(), &everything()), following.followed.keep_all()];

    // Assert
    assert_eq!(kept, [KeptFiles::default(), KeptFiles::default()]);
    assert_eq!(following.remaining(), ["River/River.slnx", "River", "River/Gate"]);
}

/// Covers NEWPROJ-095: once the host was done, a file of the same length that somebody changed stays, and so do one whose document is unsaved and one that
/// nobody planned, with their folders.
#[test]
fn take_away_when_files_are_somebody_elses_should_keep_and_count_them() {
    // Arrange
    let mut following = Following::new().expect("the folder can be used");
    following.plan_and_write().expect("the files can be written");
    following.followed.mark_files();
    fs::write(following.path("River/Gate/Program.cs"), "mine!!").expect("the file can be written");
    fs::write(following.path("River/Gate/Source/new.cs"), "mine").expect("the file can be written");
    let unsaved: PathSet = [following.path("River/River.slnx")].into_iter().collect();

    // Act
    let kept = following.followed.take_away(&unsaved, &everything());

    // Assert
    assert_eq!(kept, KeptFiles { paths: vec![following.path("River/River.slnx"), following.path("River/Gate/Program.cs")], count: 2 });
    assert_eq!(following.remaining(), ["River/River.slnx", "River/Gate/Program.cs", "River", "River/Gate", "River/Gate/Source"]);
    assert_eq!(fs::read_to_string(following.path("River/Gate/Program.cs")).ok().as_deref(), Some("mine!!"));
    assert!(following.path("River/Gate/Source/new.cs").exists());
}

/// Covers NEWPROJ-095: a file that another program has open cannot be removed. It is told, and everything else goes all the same.
#[cfg(windows)]
#[test]
fn take_away_when_a_file_is_open_elsewhere_should_go_on_with_the_others() {
    use std::os::windows::fs::OpenOptionsExt as _;

    // Arrange
    let mut following = Following::new().expect("the folder can be used");
    following.plan_and_write().expect("the files can be written");
    let held = following.path("River/Gate/Program.cs");
    let open = fs::OpenOptions::new().read(true).share_mode(0).open(&held).expect("the file can be opened");

    // Act
    let kept = following.followed.take_away(&PathSet::default(), &everything());
    drop(open);

    // Assert
    assert_eq!(kept, KeptFiles { paths: vec![held], count: 1 });
    assert_eq!(following.remaining(), ["River/Gate/Program.cs", "River", "River/Gate"]);
}

/// Covers NEWPROJ-095: whether the system removes a file that is only for reading or not, what is told is what is there.
#[test]
fn take_away_when_a_file_is_for_reading_only_should_tell_what_stayed() {
    // Arrange
    let mut following = Following::new().expect("the folder can be used");
    following.plan_and_write().expect("the files can be written");
    let protected = following.path("River/Gate/Program.cs");
    let mut permissions = fs::metadata(&protected).expect("the file is there").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&protected, permissions).expect("the test owns the file");

    // Act
    let kept = following.followed.take_away(&PathSet::default(), &everything());

    // Assert
    let is_kept = protected.exists();
    assert_eq!((kept.count, kept.paths.contains(&protected)), (usize::from(is_kept), is_kept));
    assert!(!following.path("River/Gate/Gate.csproj").exists() && !following.path("River/Gate/Source").exists());
}

/// Covers NEWPROJ-095: when the host could not be ended, everything that is there is told and nothing is removed.
#[test]
fn keep_all_when_files_are_there_should_name_them_and_remove_nothing() {
    // Arrange
    let mut following = Following::new().expect("the folder can be used");
    following.plan_and_write().expect("the files can be written");
    fs::remove_file(following.path("River/Gate/Program.cs")).expect("the file can be removed");

    // Act
    let kept = following.followed.keep_all();

    // Assert
    assert_eq!(kept.count, FILES.len() - 1);
    assert!(following.path("River/River.slnx").exists());
}

/// Covers NEWPROJ-095: a plan that names what was there before breaks the creation off, and that stays although it was planned.
#[test]
fn take_when_the_plan_names_what_was_there_should_break_off_and_keep_it() {
    // Arrange
    let mut following = Following::with_solution_folder(true).expect("the folder can be used");

    // Act
    let progress = following.plan_and_write().expect("the files can be written");
    let kept = following.followed.take_away(&PathSet::default(), &everything());

    // Assert
    assert!(matches!(&progress, ProjectCreationProgress::Broken { reason } if reason.contains("River")), "{progress:?}");
    assert_eq!((kept, following.remaining()), (KeptFiles::default(), vec!["River"]));
}

/// Covers NEWPROJ-093: only the first files that stayed are named, and all are counted.
#[test]
fn sentence_when_files_stayed_should_say_how_many() {
    let cases = [(0, None), (1, Some("1 file ")), (250, Some("250 files "))];
    for (count, said) in cases {
        // Arrange
        let kept = KeptFiles { paths: iter::repeat_n(PathBuf::from("a.cs"), count.min(100)).collect(), count };

        // Act
        let sentence = kept.sentence();

        // Assert
        assert_eq!(sentence.is_some(), said.is_some(), "case: {count}");
        assert!(sentence.unwrap_or_default().starts_with(said.unwrap_or_default()), "case: {count}");
    }
}
