//! Unit tests for [`RestoredPackages`] and [`projects_to_restore`]: whether a restore has changed anything for the language services (RESTORE-012,
//! RESTORE-054).

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rustide_host_protocol::RestoreFiles;
use serde_json::json;
use tempfile::TempDir;

use crate::restored_packages::RestoredPackages;

/// Something that happens to a project.
type Change = fn(&Restored);

/// A project in a folder of its own whose packages were restored an hour ago.
struct Restored(TempDir);

impl Restored {
    /// Writes what the restore left behind.
    fn new() -> Self {
        let restored = Self(tempfile::tempdir().expect("a temporary folder can be created"));
        fs::create_dir_all(restored.path("obj")).expect("the folder can be created");
        for name in ["obj/project.assets.json", "obj/Shop.csproj.nuget.g.props", "obj/Shop.csproj.nuget.g.targets", "package"] {
            restored.write(name, "first");
        }
        restored.write("obj/project.nuget.cache", &json!({ "success": true, "expectedPackageFiles": [restored.path("package")] }).to_string());
        restored
    }

    /// Returns the path of `name`.
    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    /// Writes `text` into the file `name`, an hour ago.
    fn write(&self, name: &str, text: &str) {
        fs::write(self.path(name), text).expect("the file can be written");
        self.set_time(name, SystemTime::now() - Duration::from_secs(3_600));
    }

    /// Makes `time` the moment when `name` was changed last.
    fn set_time(&self, name: &str, time: SystemTime) {
        let file = File::options().write(true).open(self.path(name)).expect("the file is there");
        file.set_modified(time).expect("the time can be set");
    }

    /// Returns the project as the language host tells of it.
    fn projects(&self) -> Vec<(PathBuf, RestoreFiles)> {
        let text = |path: PathBuf| path.to_string_lossy().into_owned();
        let project = self.path("Shop.csproj");
        vec![(project.clone(), RestoreFiles { folder: text(self.path("obj")), inputs: vec![text(project)], central_versions_file: None })]
    }
}

#[test]
fn of_when_something_changed_should_be_different_and_otherwise_the_same() {
    let cases: [(&str, Change, bool); 7] = [
        ("nothing", |_| {}, true),
        ("the same content again", |restored| restored.set_time("obj/project.assets.json", SystemTime::now()), true),
        ("other packages", |restored| restored.write("obj/project.assets.json", "second"), false),
        ("other properties", |restored| restored.write("obj/Shop.csproj.nuget.g.props", "second"), false),
        ("no targets", |restored| fs::remove_file(restored.path("obj/Shop.csproj.nuget.g.targets")).expect("the file is there"), false),
        ("the package is gone", |restored| fs::remove_file(restored.path("package")).expect("the file is there"), false),
        ("the note of NuGet alone", |restored| restored.set_time("obj/project.nuget.cache", SystemTime::now()), true),
    ];
    for (case, change, expected) in cases {
        // Arrange
        let restored = Restored::new();
        let before = RestoredPackages::of(&restored.projects());

        // Act
        change(&restored);

        // Assert
        assert_eq!(RestoredPackages::of(&restored.projects()) == before, expected, "{case}");
    }
}

/// What the language host says is not believed blindly: a project whose files cannot be right is left out, and nothing of it is looked at.
#[test]
fn of_when_a_path_is_not_absolute_should_leave_the_project_out() {
    // Arrange
    let restored = Restored::new();
    let relative = vec![(
        Path::new("Shop.csproj").to_path_buf(),
        RestoreFiles { folder: "obj".to_owned(), inputs: vec!["Shop.csproj".to_owned()], central_versions_file: None },
    )];

    // Act
    let found = RestoredPackages::of(&relative);

    // Assert
    assert_eq!(found, RestoredPackages::of(&[]));
    assert_ne!(found, RestoredPackages::of(&restored.projects()));
    assert!(!RestoredPackages::were_written_since(&relative, SystemTime::UNIX_EPOCH));
}

#[test]
fn were_written_since_when_one_file_is_newer_should_be_true() {
    // Arrange
    let restored = Restored::new();
    let build_start = SystemTime::now() - Duration::from_secs(60);
    let before = RestoredPackages::were_written_since(&restored.projects(), build_start);

    // Act
    restored.set_time("obj/project.nuget.cache", SystemTime::now());
    let after_note = RestoredPackages::were_written_since(&restored.projects(), build_start);
    restored.set_time("obj/Shop.csproj.nuget.g.targets", SystemTime::now());
    let after_targets = RestoredPackages::were_written_since(&restored.projects(), build_start);

    // Assert
    assert_eq!((before, after_note, after_targets), (false, false, true));
}

/// Covers RESTORE-054: a project that was known before goes by what is there, whenever that was written, and one that was not goes by the time.
#[test]
fn has_changed_when_projects_are_compared_should_go_by_what_was_known_of_each() {
    let now = SystemTime::now();
    let (before_the_load, after_the_load) = (Some(now), Some(now - Duration::from_secs(7_200)));
    let cases: [(&str, bool, Option<SystemTime>, Change, bool); 6] = [
        ("known, and written again with the same content", true, after_the_load, |_| {}, false),
        ("known, with other packages", true, before_the_load, |restored| restored.write("obj/project.assets.json", "second"), true),
        ("known, without its package", true, before_the_load, |restored| fs::remove_file(restored.path("package")).expect("the file is there"), true),
        ("new, with packages from before the load", false, before_the_load, |_| {}, false),
        ("new, with packages from after the load", false, after_the_load, |_| {}, true),
        ("new, and nothing was loaded", false, None, |_| {}, false),
    ];
    for (case, is_known, load_start, change, expected) in cases {
        // Arrange
        let restored = Restored::new();
        let before = RestoredPackages::of(if is_known { restored.projects() } else { Vec::new() }.as_slice());
        change(&restored);

        // Act
        let has_changed = before.has_changed(&restored.projects(), load_start);

        // Assert
        assert_eq!(has_changed, expected, "{case}");
    }
}

/// Covers RESTORE-054: a package that was downloaded counts too, although NuGet leaves the files of the project as they were.
#[test]
fn have_come_since_when_only_a_package_is_newer_should_be_true() {
    // Arrange
    let restored = Restored::new();
    let load_start = SystemTime::now() - Duration::from_secs(60);
    let before = RestoredPackages::have_come_since(&restored.projects(), load_start);

    // Act
    restored.set_time("package", SystemTime::now());

    // Assert
    assert_eq!((before, RestoredPackages::have_come_since(&restored.projects(), load_start)), (false, true));
}
