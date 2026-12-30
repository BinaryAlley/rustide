//! Unit tests for [`put_back_kept_files`].

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::json;
use tempfile::TempDir;

use crate::{
    kept_files::{MARK_OF_COLLECTOR, PutBack, put_back_kept_files},
    sample_assembly::sample_assembly,
};

mod kept_files_limits;

/// Returns a whole assembly called `Shop` with `content` in it.
fn assembly(content: &[u8]) -> Vec<u8> {
    sample_assembly("Shop", content)
}

/// A build output with an assembly and its symbols, and the folder in which the originals are kept.
struct Output {
    /// The temporary folder.
    root: TempDir,
}

impl Output {
    /// Creates the output with `now` as the assembly and changed symbols, and with the originals and their list.
    fn new(now: &[u8]) -> Self {
        let output = Self { root: tempfile::tempdir().expect("there is a temporary folder") };
        fs::create_dir_all(output.kept().join("0")).expect("the folder is created");
        fs::write(output.path("Shop.dll"), now).expect("the assembly is written");
        fs::write(output.path("Shop.pdb"), "changed symbols").expect("the symbols are written");
        fs::write(output.kept().join("0/0.dll"), assembly(b"original")).expect("the original is written");
        fs::write(output.kept().join("0/1.pdb"), "symbols").expect("the original symbols are written");
        output.write_list(&json!({ "files": [
            { "path": output.path("Shop.dll"), "copy": "0.dll" },
            { "path": output.path("Shop.pdb"), "copy": "1.pdb" },
        ] }));
        output
    }

    /// Returns the folder with the originals.
    fn kept(&self) -> PathBuf {
        self.root.path().join("kept")
    }

    /// Returns the path of the built file `name`.
    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    /// Writes `list` as the list of what is kept.
    fn write_list(&self, list: &serde_json::Value) {
        fs::write(self.kept().join("0/kept.json"), list.to_string()).expect("the list is written");
    }

    /// Returns the assembly and the symbols as they are now.
    fn files(&self) -> [Vec<u8>; 2] {
        ["Shop.dll", "Shop.pdb"].map(|name| fs::read(self.path(name)).unwrap_or_default())
    }

    /// Returns whether the originals are still kept.
    fn is_kept(&self) -> bool {
        self.kept().join("0").exists()
    }
}

/// Returns an assembly that the collector has changed.
fn changed_assembly() -> Vec<u8> {
    assembly(&[b"code ", MARK_OF_COLLECTOR, b".Shop_1"].concat())
}

/// Covers COVERAGE-011: an assembly that the collector has changed, or that is only partly written, is put back with its symbols.
#[test]
fn put_back_kept_files_when_the_collector_has_changed_the_assembly_should_put_both_files_back() {
    // Arrange
    let half = changed_assembly().split_at(130).0.to_vec();

    for now in [changed_assembly(), half] {
        let output = Output::new(&now);

        // Act
        let outcome = put_back_kept_files(&output.kept());

        // Assert
        assert_eq!(outcome, PutBack { restored: vec![output.path("Shop.dll"), output.path("Shop.pdb")], ..PutBack::default() });
        assert_eq!(output.files(), [assembly(b"original"), b"symbols".to_vec()]);
        assert!(!output.is_kept());
    }
}

/// Covers COVERAGE-011: the time of a file that was put back is that of the original, so that a build does not take it for a new one.
#[test]
fn put_back_kept_files_when_a_file_is_put_back_should_have_the_time_of_the_original() {
    // Arrange
    let output = Output::new(&changed_assembly());
    let time_of = |path: &Path| fs::metadata(path).and_then(|metadata| metadata.modified()).ok();
    let original = time_of(&output.kept().join("0/0.dll"));

    // Act
    put_back_kept_files(&output.kept());

    // Assert
    assert_eq!(time_of(&output.path("Shop.dll")), original);
}

/// Covers COVERAGE-011, COVERAGE-015: an assembly that was built again since stays as it is, and that is said.
#[test]
fn put_back_kept_files_when_the_assembly_was_built_again_should_leave_it() {
    // Arrange
    let output = Output::new(&assembly(b"built again"));

    // Act
    let outcome = put_back_kept_files(&output.kept());

    // Assert
    assert!(outcome.restored.is_empty() && outcome.failures.is_empty(), "{outcome:?}");
    assert!(outcome.left_alone.iter().any(|sentence| sentence.contains("Shop.dll")), "{outcome:?}");
    assert_eq!(output.files(), [assembly(b"built again"), b"changed symbols".to_vec()]);
    assert!(!output.is_kept());
}

/// Covers COVERAGE-015: symbols are put back only together with their assembly, and others beside an unchanged one are named.
#[test]
fn put_back_kept_files_when_only_the_symbols_are_changed_should_leave_and_name_them() {
    // Arrange
    let output = Output::new(&assembly(b"original"));

    // Act
    let outcome = put_back_kept_files(&output.kept());

    // Assert
    assert!(outcome.restored.is_empty(), "{outcome:?}");
    assert!(outcome.left_alone.iter().any(|sentence| sentence.contains("Shop.pdb")), "{outcome:?}");
    assert_eq!(output.files(), [assembly(b"original"), b"changed symbols".to_vec()]);
}

/// Covers COVERAGE-015: a changed assembly whose original is not known to be the one of it stays as it is, that is said, and what was kept stays too.
#[test]
fn put_back_kept_files_when_the_original_is_not_that_of_the_assembly_should_leave_it_and_say_so() {
    // Arrange
    let cases = [
        ("another assembly", sample_assembly("Other", b"original")),
        ("changed too", assembly(&[b"earlier ", MARK_OF_COLLECTOR].concat())),
        ("only a part of an assembly", assembly(b"original").split_at(200).0.to_vec()),
        ("a text", b"my notes".to_vec()),
        ("nothing", Vec::new()),
    ];

    for (case, original) in cases {
        let output = Output::new(&changed_assembly());
        fs::write(output.kept().join("0/0.dll"), original).expect("the original is written");

        // Act
        let outcome = put_back_kept_files(&output.kept());

        // Assert
        assert!(outcome.restored.is_empty() && outcome.has_changed_files, "case: {case}: {outcome:?}");
        assert!(outcome.failures.iter().any(|sentence| sentence.contains("Shop.dll")), "case: {case}: {outcome:?}");
        assert_eq!(output.files(), [changed_assembly(), b"changed symbols".to_vec()], "case: {case}");
        assert!(output.is_kept(), "case: {case}");
    }
}

/// Covers COVERAGE-015: when the symbols cannot be put back, their assembly stays changed, so that the next try does both.
#[test]
fn put_back_kept_files_when_the_symbols_cannot_be_put_back_should_leave_the_assembly_too() {
    // Arrange
    let output = Output::new(&changed_assembly());
    fs::remove_file(output.kept().join("0/1.pdb")).expect("the original of the symbols is deleted");

    // Act
    let outcome = put_back_kept_files(&output.kept());

    // Assert
    assert!(outcome.restored.is_empty() && outcome.has_changed_files, "{outcome:?}");
    assert_eq!(output.files(), [changed_assembly(), b"changed symbols".to_vec()]);
}

/// Covers COVERAGE-015: below the folder of the build output nothing is put back through a link, also when a changed assembly is behind it.
#[test]
fn put_back_kept_files_when_a_folder_of_the_output_is_a_link_should_leave_what_is_behind_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    let built = files.write("disk/bin/Shop.dll", changed_assembly());
    let elsewhere = files.write("disk/mine/Shop.dll", changed_assembly());
    files.link_folder("disk/bin/more", "disk/mine");
    files.write("disk/kept/0/0.dll", assembly(b"original"));
    let list = json!({ "files": [{ "path": built, "copy": "0.dll" }, { "path": files.path("disk/bin/more/Shop.dll"), "copy": "0.dll" }] });
    files.write("disk/kept/0/kept.json", list.to_string());

    // Act
    let outcome = put_back_kept_files(&files.path("disk/kept"));

    // Assert
    assert_eq!((outcome.restored.as_slice(), outcome.failures.len()), ([built].as_slice(), 1), "{outcome:?}");
    assert!(fs::read(elsewhere).is_ok_and(|bytes| bytes == changed_assembly()));
}

/// Covers COVERAGE-015: when all files of a list lie in a folder that is itself a link, they are left too, and that is said.
#[test]
fn put_back_kept_files_when_the_folder_of_the_output_is_a_link_should_leave_what_is_behind_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    let elsewhere = files.write("disk/mine/Shop.dll", changed_assembly());
    files.link_folder("disk/bin", "disk/mine");
    files.write("disk/kept/0/0.dll", assembly(b"original"));
    files.write("disk/kept/0/kept.json", json!({ "files": [{ "path": files.path("disk/bin/Shop.dll"), "copy": "0.dll" }] }).to_string());

    // Act
    let outcome = put_back_kept_files(&files.path("disk/kept"));

    // Assert
    assert!(outcome.restored.is_empty(), "{outcome:?}");
    assert!(outcome.failures.iter().any(|sentence| sentence.contains("Shop.dll")), "{outcome:?}");
    assert!(fs::read(elsewhere).is_ok_and(|bytes| bytes == changed_assembly()));
}

/// Covers COVERAGE-015: an assembly that is gone, since somebody has cleaned the output, is named and is no obstacle for the next run.
#[test]
fn put_back_kept_files_when_the_assembly_is_gone_should_name_it_and_be_done() {
    // Arrange
    let output = Output::new(&changed_assembly());
    fs::remove_file(output.path("Shop.dll")).expect("the assembly is deleted");

    // Act
    let outcome = put_back_kept_files(&output.kept());

    // Assert
    assert!(outcome.restored.is_empty() && outcome.failures.is_empty() && !outcome.has_changed_files, "{outcome:?}");
    assert!(outcome.left_alone.iter().any(|sentence| sentence.contains("Shop.dll")), "{outcome:?}");
    assert!(!output.path("Shop.dll").exists() && !output.is_kept());
}

/// Covers COVERAGE-081: only what the host wrote goes with a folder that is done, and folders that it did not make are not looked at.
#[test]
fn put_back_kept_files_when_something_else_is_among_the_originals_should_leave_it() {
    // Arrange
    let output = Output::new(&changed_assembly());
    fs::create_dir_all(output.kept().join("album")).expect("the folder is created");
    let mine = ["0/photo.txt", "album/kept.json"].map(|name| output.kept().join(name));
    for path in &mine {
        fs::write(path, "mine").expect("the file is written");
    }

    // Act
    let outcome = put_back_kept_files(&output.kept());

    // Assert
    assert_eq!((outcome.restored.len(), outcome.failures.len()), (2, 0), "{outcome:?}");
    assert!(mine.iter().all(|path| path.exists()));
    assert!(["0/kept.json", "0/0.dll", "0/1.pdb"].iter().all(|name| !output.kept().join(name).exists()));
}

/// Covers COVERAGE-015: a list that names other places or other files than it can changes nothing.
#[test]
fn put_back_kept_files_when_the_list_is_hostile_should_change_nothing() {
    // Arrange
    let output = Output::new(&changed_assembly());
    let assembly_path = output.path("Shop.dll");
    let secret = output.path("notes.txt");
    fs::write(&secret, "mine").expect("the file is written");
    let lists = [
        json!({ "files": [{ "path": "Shop.dll", "copy": "0.dll" }] }),
        json!({ "files": [{ "path": secret, "copy": "1.pdb" }] }),
        json!({ "files": [{ "path": assembly_path, "copy": "../0/0.dll" }] }),
        json!({ "files": [{ "path": assembly_path, "copy": ".." }] }),
        json!({ "files": [{ "path": assembly_path, "copy": "0.dll", "more": 1 }] }),
        json!([]),
    ];

    for list in lists {
        output.write_list(&list);

        // Act
        let outcome = put_back_kept_files(&output.kept());

        // Assert
        assert!(outcome.restored.is_empty() && outcome.failures.len() == 1, "{list}: {outcome:?}");
        assert_eq!(output.files(), [changed_assembly(), b"changed symbols".to_vec()]);
        assert_eq!(fs::read_to_string(&secret).ok().as_deref(), Some("mine"));
        assert!(output.is_kept());
    }
}

/// Covers COVERAGE-011: without a list nothing was changed yet, and without a folder nothing was kept.
#[test]
fn put_back_kept_files_when_there_is_no_list_should_only_delete_the_folder() {
    // Arrange
    let output = Output::new(&assembly(b"built again"));
    fs::remove_file(output.kept().join("0/kept.json")).expect("the list is deleted");

    // Act
    let outcomes = [put_back_kept_files(&output.kept()), put_back_kept_files(&output.path("missing"))];

    // Assert
    assert_eq!(outcomes, [PutBack::default(), PutBack::default()]);
    assert!(!output.is_kept());
}
