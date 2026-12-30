//! Unit tests for [`put_back_kept_files`].

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::json;
use tempfile::TempDir;

use crate::kept_files::{MARK_OF_COLLECTOR, PutBack, put_back_kept_files};

mod kept_files_limits;

/// Returns the smallest assembly that is whole, with `content` in its only section.
fn assembly(content: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0_u8; 128];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60] = 64;
    bytes[64..68].copy_from_slice(b"PE\0\0");
    bytes[70] = 1;
    let length = u32::try_from(content.len()).unwrap_or(u32::MAX);
    // The table of sections begins behind the header, which has no optional part.
    bytes.resize(88 + 40, 0);
    bytes[88 + 16..88 + 20].copy_from_slice(&length.to_le_bytes());
    bytes[88 + 20] = 128;
    bytes.extend_from_slice(content);
    bytes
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
        assert_eq!(outcome, PutBack { restored: vec![output.path("Shop.dll"), output.path("Shop.pdb")], failures: Vec::new() });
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

/// Covers COVERAGE-011, COVERAGE-015: an assembly that was built again since stays as it is.
#[test]
fn put_back_kept_files_when_the_assembly_was_built_again_should_leave_it() {
    // Arrange
    let output = Output::new(&assembly(b"built again"));

    // Act
    let outcome = put_back_kept_files(&output.kept());

    // Assert
    assert_eq!(outcome, PutBack::default());
    assert_eq!(output.files(), [assembly(b"built again"), b"changed symbols".to_vec()]);
    assert!(!output.is_kept());
}

/// Covers COVERAGE-011: symbols of the collector beside an assembly that is the original again are put back.
#[test]
fn put_back_kept_files_when_only_the_symbols_are_changed_should_put_them_back() {
    // Arrange
    let output = Output::new(&assembly(b"original"));

    // Act
    let outcome = put_back_kept_files(&output.kept());

    // Assert
    assert_eq!(outcome.restored, [output.path("Shop.pdb")]);
    assert_eq!(output.files(), [assembly(b"original"), b"symbols".to_vec()]);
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
