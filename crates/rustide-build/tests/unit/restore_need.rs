//! Unit tests for [`restore_need`] (RESTORE-003 in specs/packages/restore-on-open.md), with files as a restore writes them.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rustide_host_protocol::RestoreFiles;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::restore_need::{RestoreNeed, RestoreReason, restore_need};

/// A change of one project, which needs a restore for the reason returned.
type Change = fn(&RestoredProject) -> io::Result<RestoreReason>;

/// A project whose packages were restored: its own files have not changed for an hour, and the restore was half an hour ago.
struct RestoredProject {
    /// The project's name.
    name: &'static str,
    /// The folder with the project, what the restore wrote and the package; removed when the project is dropped.
    folder: TempDir,
}

impl RestoredProject {
    /// Writes the project `name` with one package and everything a successful restore leaves behind.
    ///
    /// # Errors
    ///
    /// Returns why a file could not be written.
    fn new(name: &'static str) -> io::Result<Self> {
        let project = Self { name, folder: tempfile::tempdir()? };
        for input in project.files().inputs {
            write_with_age(Path::new(&input), "<Project />", hours(1.0))?;
        }
        for written in project.written_files() {
            write_with_age(&written, "{}", hours(0.5))?;
        }
        write_with_age(&project.package_file(), "a checksum", hours(0.5))?;
        project.write_results(
            &json!({ "version": 2, "dgSpecHash": "3yvgIR8hJLI=", "success": true, "expectedPackageFiles": [project.package_file()], "logs": [] }),
        )?;
        Ok(project)
    }

    /// Returns the project file.
    fn path(&self) -> PathBuf {
        self.folder.path().join(format!("{}.csproj", self.name))
    }

    /// Returns a file that the project imports.
    fn imported_file(&self) -> PathBuf {
        self.folder.path().join("Directory.Packages.props")
    }

    /// Returns the file that says that the package is complete.
    fn package_file(&self) -> PathBuf {
        self.folder.path().join("packages").join("tiny").join("1.0.0").join("tiny.1.0.0.nupkg.sha512")
    }

    /// Returns what a restore reads and where it writes to.
    fn files(&self) -> RestoreFiles {
        let inputs = [self.path(), self.imported_file(), self.folder.path().join("nuget.config")];
        RestoreFiles {
            folder: self.results_folder().to_string_lossy().into_owned(),
            inputs: inputs.map(|path| path.to_string_lossy().into_owned()).to_vec(),
            central_versions_file: None,
        }
    }

    /// Returns the folder that a restore writes to.
    fn results_folder(&self) -> PathBuf {
        self.folder.path().join("obj")
    }

    /// Returns the file that says how the last restore ended.
    fn results_file(&self) -> PathBuf {
        self.results_folder().join("project.nuget.cache")
    }

    /// Returns every file that a restore writes and a build needs.
    fn written_files(&self) -> [PathBuf; 4] {
        let imported = |extension: &str| format!("{}.csproj.nuget.g.{extension}", self.name);
        [
            self.results_folder().join("project.assets.json"),
            self.results_folder().join(imported("props")),
            self.results_folder().join(imported("targets")),
            self.results_file(),
        ]
    }

    /// Makes `results` what the last restore, half an hour ago, said about how it ended.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written.
    fn write_results(&self, results: &Value) -> io::Result<()> {
        write_with_age(&self.results_file(), &results.to_string(), hours(0.5))
    }

    /// Returns why the project needs a restore, if it does.
    fn need(&self) -> Option<RestoreNeed> {
        restore_need(&[(self.path(), self.files())])
    }
}

/// Returns `count` hours.
fn hours(count: f64) -> Duration {
    Duration::from_secs_f64(count * 3_600.0)
}

/// Writes the file at `path` with its folder, last changed `age` ago.
///
/// # Errors
///
/// Returns why it could not be written.
fn write_with_age(path: &Path, text: &str, age: Duration) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, text)?;
    set_time(path, SystemTime::now() - age)
}

/// Makes `time` the moment when the file at `path` was last changed.
///
/// # Errors
///
/// Returns why that did not work.
fn set_time(path: &Path, time: SystemTime) -> io::Result<()> {
    File::options().write(true).open(path)?.set_modified(time)
}

#[test]
fn restore_need_when_everything_was_restored_should_be_none() {
    // Arrange
    let (web, core) =
        (RestoredProject::new("Shop.Web").expect("the files can be written"), RestoredProject::new("Shop.Core").expect("the files can be written"));
    let without_packages = RestoredProject::new("Shop.Tools").expect("the files can be written");
    without_packages.write_results(&json!({ "version": 2, "success": true, "expectedPackageFiles": [] })).expect("the file can be written");

    // Act
    let needs = [web.need(), without_packages.need(), restore_need(&[(web.path(), web.files()), (core.path(), core.files())]), restore_need(&[])];

    // Assert
    assert_eq!(needs, [None, None, None, None]);
}

/// Each reason alone is enough.
#[test]
fn restore_need_when_one_thing_is_missing_or_changed_should_name_it() {
    // Arrange
    let cases: [(&str, Change); 14] = [
        ("nothing was ever restored", |project| fs::remove_dir_all(project.results_folder()).map(|()| RestoreReason::NeverRestored)),
        ("no assets file", |project| fs::remove_file(&project.written_files()[0]).map(|()| RestoreReason::NeverRestored)),
        ("no generated properties", |project| fs::remove_file(&project.written_files()[1]).map(|()| RestoreReason::NeverRestored)),
        ("no generated targets", |project| fs::remove_file(&project.written_files()[2]).map(|()| RestoreReason::NeverRestored)),
        ("no file that says how it ended", |project| fs::remove_file(project.results_file()).map(|()| RestoreReason::NeverRestored)),
        ("the last one failed", |project| {
            project.write_results(&json!({ "version": 2, "success": false, "expectedPackageFiles": [] }))?;
            Ok(RestoreReason::LastFailed)
        }),
        ("the project has changed", |project| set_time(&project.path(), SystemTime::now()).map(|()| RestoreReason::FileChanged(project.path()))),
        ("an imported file has changed", |project| {
            set_time(&project.imported_file(), SystemTime::now())?;
            Ok(RestoreReason::FileChanged(project.imported_file()))
        }),
        ("an imported file is gone", |project| fs::remove_file(project.imported_file()).map(|()| RestoreReason::FileChanged(project.imported_file()))),
        ("the package is gone", |project| fs::remove_file(project.package_file()).map(|()| RestoreReason::PackageMissing(project.package_file()))),
        ("the package folder was emptied", |project| {
            fs::remove_dir_all(project.folder.path().join("packages"))?;
            Ok(RestoreReason::PackageMissing(project.package_file()))
        }),
        ("no JSON", |project| write_with_age(&project.results_file(), "{\"success\": tr", hours(0.5)).map(|()| RestoreReason::Unreadable)),
        ("it does not say how it ended", |project| {
            project.write_results(&json!({ "version": 2, "expectedPackageFiles": [] }))?;
            Ok(RestoreReason::Unreadable)
        }),
        ("it does not say which packages", |project| project.write_results(&json!({ "version": 2, "success": true })).map(|()| RestoreReason::Unreadable)),
    ];

    for (case, change) in cases {
        let project = RestoredProject::new("Shop.Web").expect("the files can be written");
        let reason = change(&project).expect("the files can be changed");

        // Act
        let need = project.need();

        // Assert
        assert_eq!(need, Some(RestoreNeed { project: project.path(), reason }), "case: {case}");
    }
}

/// What the last restore wrote can be anything, such as the half of a file or that of another program.
#[test]
fn restore_need_when_the_results_make_no_sense_should_restore() {
    // Arrange
    let project = RestoredProject::new("Shop.Web").expect("the files can be written");
    let results = [
        json!(null),
        json!([]),
        json!("success"),
        json!({ "success": "true", "expectedPackageFiles": [] }),
        json!({ "success": true, "expectedPackageFiles": {} }),
        json!({ "success": true, "expectedPackageFiles": [1] }),
    ];

    for result in results {
        project.write_results(&result).expect("the file can be written");

        // Act
        let need = project.need();

        // Assert
        assert_eq!(need.map(|found| found.reason), Some(RestoreReason::Unreadable), "{result}");
    }
}

/// A file counts as changed only if it is newer than the restore. The host gives its results the time at which the restore started.
#[test]
fn restore_need_when_a_file_is_as_old_as_the_restore_should_be_none_until_it_is_newer() {
    // Arrange
    let project = RestoredProject::new("Shop.Web").expect("the files can be written");
    let time = SystemTime::now() - hours(0.25);
    set_time(&project.results_file(), time).expect("the time can be set");
    set_time(&project.path(), time).expect("the time can be set");

    // Act
    let as_old = project.need();
    set_time(&project.path(), time + Duration::from_secs(2)).expect("the time can be set");
    let newer = project.need();

    // Assert
    assert_eq!(as_old, None);
    assert_eq!(newer, Some(RestoreNeed { project: project.path(), reason: RestoreReason::FileChanged(project.path()) }));
}

/// NuGet writes nothing when the packages have not changed, so its other files can be older than the project. Only the time of its results counts.
#[test]
fn restore_need_when_only_the_results_are_newer_than_the_project_should_be_none() {
    // Arrange
    let project = RestoredProject::new("Shop.Web").expect("the files can be written");
    set_time(&project.path(), SystemTime::now() - hours(0.25)).expect("the time can be set");

    // Act
    set_time(&project.results_file(), SystemTime::now()).expect("the time can be set");

    // Assert
    assert_eq!(project.need(), None);
}

/// What the language host says about a project is made from what the project says. Without files that can be right nobody knows whether the packages are there,
/// so they are restored, and nothing is looked at.
#[test]
fn restore_need_when_the_files_cannot_be_right_should_restore() {
    // Arrange
    let project = RestoredProject::new("Shop.Web").expect("the files can be written");
    let right = project.files();
    let first = right.inputs.first().cloned().unwrap_or_default();
    let cases = [
        ("no files", RestoreFiles { inputs: Vec::new(), ..right.clone() }),
        ("a relative file", RestoreFiles { inputs: vec![first.clone(), "nuget.config".to_owned()], ..right.clone() }),
        ("an empty path", RestoreFiles { inputs: vec![first.clone(), String::new()], ..right.clone() }),
        ("a relative folder", RestoreFiles { folder: "obj".to_owned(), ..right.clone() }),
        ("too many files", RestoreFiles { inputs: vec![first; RestoreFiles::MAXIMUM_INPUT_COUNT + 1], ..right }),
    ];
    for (case, files) in cases {
        // Act
        let need = restore_need(&[(project.path(), files)]);

        // Assert
        assert_eq!(need, Some(RestoreNeed { project: project.path(), reason: RestoreReason::Unreadable }), "{case}");
    }
}

/// Covers RESTORE-046: a path that no file can have is not found, so the project is restored. Nothing stops because of it.
#[test]
fn restore_need_when_a_path_can_be_no_file_should_restore() {
    // Arrange
    let project = RestoredProject::new("Shop.Web").expect("the files can be written");
    let right = project.files();
    let below = |name: &str| project.folder.path().join(name).to_string_lossy().into_owned();
    let with_input = |input: String| RestoreFiles { inputs: right.inputs.iter().cloned().chain([input]).collect(), ..right.clone() };
    let cases = [
        ("a very long file", with_input(below(&"a".repeat(100_000)))),
        ("a very deep file", with_input(below(&"a/".repeat(50_000)))),
        ("a file with a null character", with_input(below("a\0b.props"))),
        ("a very long folder", RestoreFiles { folder: below(&"a".repeat(100_000)), ..right.clone() }),
        ("a folder with a null character", RestoreFiles { folder: below("a\0b"), ..right.clone() }),
        ("a file as the folder", RestoreFiles { folder: project.path().to_string_lossy().into_owned(), ..right.clone() }),
    ];
    for (case, files) in cases {
        // Act
        let need = restore_need(&[(project.path(), files)]);

        // Assert
        assert_eq!(need.map(|found| found.project), Some(project.path()), "{case}");
    }
}

/// Covers RESTORE-046 and RESTORE-053: a file that is named twice, or as often as there may be, says no more than one that is named once.
#[test]
fn restore_need_when_a_file_is_named_twice_should_be_none() {
    // Arrange
    let project = RestoredProject::new("Shop.Web").expect("the files can be written");
    let right = project.files();
    let first = right.inputs.first().cloned().unwrap_or_default();

    for count in [2, RestoreFiles::MAXIMUM_INPUT_COUNT] {
        // Act
        let need = restore_need(&[(project.path(), RestoreFiles { inputs: vec![first.clone(); count], ..right.clone() })]);

        // Assert
        assert_eq!(need, None, "{count} times");
    }
}

#[test]
fn restore_need_when_one_of_several_projects_lacks_something_should_name_that_project() {
    // Arrange
    let projects = ["Shop.Core", "Shop.Web", "Shop.Tests"].map(|name| RestoredProject::new(name).expect("the files can be written"));
    let [_, web, _] = &projects;
    fs::remove_dir_all(web.results_folder()).expect("the folder can be removed");

    // Act
    let need = restore_need(&projects.each_ref().map(|project| (project.path(), project.files())));

    // Assert
    assert_eq!(need, Some(RestoreNeed { project: web.path(), reason: RestoreReason::NeverRestored }));
}
