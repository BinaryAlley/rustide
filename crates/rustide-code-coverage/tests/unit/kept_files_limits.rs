//! Unit tests for [`put_back_kept_files`] with lists, folders and links that nobody's own Rustide has made (COVERAGE-011, COVERAGE-015).

use std::{collections::BTreeMap, fs};

use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::kept_files::{
    MARK_OF_COLLECTOR, PutBack, put_back_kept_files,
    tests::{assembly, changed_assembly},
};

/// The most bytes of a list that is read, which is private to the module.
const LARGEST_LIST: usize = 16 * 1024 * 1024;

/// A build output that a collector has changed, the originals, and a folder of the user's own that nothing here may touch.
struct Disk {
    /// The files, all in the folder `disk`.
    files: SolutionOnDisk,
}

impl Disk {
    /// Creates `disk/bin` with a changed assembly and its symbols, `disk/kept/0` with their originals and the list, and `disk/mine` with files of the user.
    fn new() -> Self {
        let disk = Self { files: SolutionOnDisk::new() };
        disk.files.write("disk/bin/Shop.dll", changed_assembly());
        disk.files.write("disk/bin/Shop.pdb", "changed symbols");
        disk.keep("0", disk.usual_list().to_string());
        disk.files.write("disk/mine/Mine.dll", assembly(b"mine"));
        disk.files.write("disk/mine/Mine.pdb", "my symbols");
        disk.files.write("disk/mine/0/photo.txt", "my photo");
        disk
    }

    /// Writes the folder `folder` of originals with `list` as its list.
    fn keep(&self, folder: &str, list: impl AsRef<[u8]>) {
        self.files.write(&format!("disk/kept/{folder}/0.dll"), assembly(b"original"));
        self.files.write(&format!("disk/kept/{folder}/1.pdb"), "symbols");
        self.files.write(&format!("disk/kept/{folder}/kept.json"), list);
    }

    /// Returns the entry of a list that says that `copy` belongs to `relative`.
    fn entry(&self, relative: &str, copy: &str) -> Value {
        json!({ "path": self.files.path(relative), "copy": copy })
    }

    /// Returns the list that the host writes for the assembly and its symbols.
    fn usual_list(&self) -> Value {
        json!({ "files": [self.entry("disk/bin/Shop.dll", "0.dll"), self.entry("disk/bin/Shop.pdb", "1.pdb")] })
    }

    /// Puts back what `disk/kept` says.
    fn put_back(&self) -> PutBack {
        put_back_kept_files(&self.files.path("disk/kept"))
    }

    /// Returns everything in the folder `disk/<folder>` as it is now.
    fn content(&self, folder: &str) -> BTreeMap<String, Option<Vec<u8>>> {
        self.files.everything_below(&format!("disk/{folder}"))
    }

    /// Returns the assembly of the build output as it is now.
    fn built(&self) -> Vec<u8> {
        fs::read(self.files.path("disk/bin/Shop.dll")).unwrap_or_default()
    }
}

/// Covers COVERAGE-011, COVERAGE-015: a list that is damaged, cut off or too large changes nothing on the disk, and what cannot be put back is said.
#[test]
fn put_back_kept_files_when_the_list_is_damaged_should_change_nothing_and_say_so() {
    // Arrange
    let disk = Disk::new();
    let whole = disk.usual_list().to_string();
    let first_half = whole.split_at(whole.len() / 2).0;
    let mut too_large = whole.clone();
    too_large.push_str(&" ".repeat(LARGEST_LIST));
    let cases: [(&str, Vec<u8>); 13] = [
        ("empty", Vec::new()),
        ("cut off in the middle", first_half.as_bytes().to_vec()),
        ("without its last character", whole.trim_end_matches('}').as_bytes().to_vec()),
        ("only NUL characters, as after a loss of power", vec![0; whole.len()]),
        ("no text", vec![0xFF, 0xFE, 0x7B, 0x00]),
        ("null", b"null".to_vec()),
        ("with something behind it", format!("{whole}{{}}").into_bytes()),
        ("with files that are null", br#"{"files":null}"#.to_vec()),
        ("with a path that is a number", br#"{"files":[{"path":1,"copy":"0.dll"}]}"#.to_vec()),
        ("without a copy", json!({ "files": [{ "path": disk.files.path("disk/bin/Shop.dll") }] }).to_string().into_bytes()),
        ("without a path", br#"{"files":[{"copy":"0.dll"}]}"#.to_vec()),
        ("nested deeply", format!("{{\"files\":{}", "[".repeat(100_000)).into_bytes()),
        ("larger than any list", too_large.into_bytes()),
    ];

    for (case, list) in cases {
        disk.keep("0", list);
        let before = disk.content("");

        // Act
        let outcome = disk.put_back();

        // Assert
        assert!(outcome.restored.is_empty() && !outcome.failures.is_empty(), "case: {case}: {outcome:?}");
        assert!(disk.content("") == before, "case: {case}: something on the disk is another one");
    }
}

/// Covers COVERAGE-015: an original is only ever taken from the folder of the list, whatever the list calls it.
#[test]
fn put_back_kept_files_when_the_original_is_elsewhere_should_not_take_it() {
    // Arrange
    let disk = Disk::new();
    let absolute = disk.files.path("disk/mine/Mine.dll").to_string_lossy().into_owned();
    let copies = ["../../mine/Mine.dll", "..\\..\\mine\\Mine.dll", "./../../mine/Mine.dll", &absolute, "0.dll:stream", "", ".", "..", "missing.dll"];

    for copy in copies {
        disk.keep("0", json!({ "files": [disk.entry("disk/bin/Shop.dll", copy)] }).to_string());
        let before = disk.content("");

        // Act
        let outcome = disk.put_back();

        // Assert
        assert!(outcome.restored.is_empty() && !outcome.failures.is_empty(), "copy: {copy}: {outcome:?}");
        assert!(disk.content("") == before, "copy: {copy}: something on the disk is another one");
    }
}

/// Covers COVERAGE-011, COVERAGE-015: a file that no collector has changed stays as it is, wherever the list says that it is, also through a link.
#[test]
fn put_back_kept_files_when_no_collector_changed_the_file_should_leave_it() {
    // Arrange
    let cases = [
        ("an assembly elsewhere", "disk/mine/Mine.dll", "0.dll"),
        ("an assembly through the parent folder", "disk/bin/../mine/Mine.dll", "0.dll"),
        ("an assembly through a link", "disk/linked/Mine.dll", "0.dll"),
        ("symbols without their assembly", "disk/mine/Mine.pdb", "1.pdb"),
        ("another kind of file with the mark in it", "disk/mine/notes.json", "0.dll"),
        ("a folder", "disk/mine/0", "0.dll"),
    ];

    for (case, place, copy) in cases {
        let disk = Disk::new();
        disk.files.write("disk/mine/notes.json", MARK_OF_COLLECTOR);
        disk.files.link_folder("disk/linked", "disk/mine");
        disk.keep("0", json!({ "files": [disk.entry(place, copy)] }).to_string());
        let before = disk.content("mine");

        // Act
        let outcome = disk.put_back();

        // Assert
        assert!(outcome.restored.is_empty(), "case: {case}: {outcome:?}");
        assert!(disk.content("mine") == before, "case: {case}: a file of the user is another one");
        assert_eq!(disk.built(), changed_assembly(), "case: {case}");
    }
}

/// Covers COVERAGE-015: a text that is only called like an assembly was changed by no collector.
#[test]
fn put_back_kept_files_when_the_file_is_no_assembly_should_leave_it() {
    // Arrange
    let disk = Disk::new();
    let notes = disk.files.write("disk/mine/Notes.dll", "These are my notes, and they have never been an assembly.");
    disk.keep("0", json!({ "files": [disk.entry("disk/mine/Notes.dll", "0.dll")] }).to_string());

    // Act
    let outcome = disk.put_back();

    // Assert
    assert!(outcome.restored.is_empty(), "{outcome:?}");
    assert!(fs::read_to_string(notes).is_ok_and(|text| text.starts_with("These are my notes")));
}

/// Covers COVERAGE-011, COVERAGE-015: what is not there any more, such as after the build output was deleted, is not created.
#[test]
fn put_back_kept_files_when_the_file_is_gone_should_not_create_it() {
    // Arrange
    let disk = Disk::new();
    let list = json!({ "files": [disk.entry("disk/mine/Gone.dll", "0.dll"), disk.entry("disk/new/folder/Gone.dll", "0.dll")] });
    disk.keep("0", list.to_string());
    let before = disk.content("mine");

    // Act
    let outcome = disk.put_back();

    // Assert
    assert!(outcome.restored.is_empty(), "{outcome:?}");
    assert_eq!(disk.content("mine"), before);
    assert!(!disk.files.path("disk/new").exists());
}

/// Covers COVERAGE-011: clearing away the originals never goes through a link into a folder of the user.
#[test]
fn put_back_kept_files_when_a_link_is_among_the_originals_should_delete_nothing_behind_it() {
    // Arrange
    let disk = Disk::new();
    let before = disk.content("mine");
    // One link stands in the place of a folder of originals, the other in a folder that is done and goes away.
    disk.files.link_folder("disk/kept/1", "disk/mine");
    disk.files.link_folder("disk/kept/0/more", "disk/mine");

    // Act
    disk.put_back();

    // Assert
    assert_eq!(disk.content("mine"), before);
    assert_eq!(disk.built(), assembly(b"original"));
}

/// Covers COVERAGE-011: when the folder for all originals is a link, what is behind it stays.
#[test]
fn put_back_kept_files_when_the_folder_itself_is_a_link_should_delete_nothing_behind_it() {
    // Arrange
    let disk = Disk::new();
    let before = disk.content("mine");
    disk.files.link_folder("disk/linked", "disk/mine");

    // Act
    let outcome = put_back_kept_files(&disk.files.path("disk/linked"));

    // Assert
    assert!(outcome.restored.is_empty(), "{outcome:?}");
    assert_eq!(disk.content("mine"), before);
}

/// Covers COVERAGE-015: an original that is a link to a file elsewhere is none, and that is said.
#[test]
fn put_back_kept_files_when_the_original_is_a_link_should_not_take_what_it_leads_to() {
    // Arrange
    let disk = Disk::new();
    fs::remove_file(disk.files.path("disk/kept/0/0.dll")).expect("the original is deleted");
    if !disk.files.link_file("disk/kept/0/0.dll", "disk/mine/Mine.dll") {
        // Windows lets only some accounts make links to files.
        return;
    }
    let before = disk.content("mine");

    // Act
    let outcome = disk.put_back();

    // Assert
    assert!(!outcome.failures.is_empty(), "{outcome:?}");
    assert_eq!(disk.built(), changed_assembly());
    assert_eq!(disk.content("mine"), before);
}

/// Covers COVERAGE-015: when the place in the build output is a link by now, the file that it leads to is not written.
#[test]
fn put_back_kept_files_when_the_place_is_a_link_should_not_write_what_it_leads_to() {
    // Arrange
    let disk = Disk::new();
    disk.files.write("disk/mine/Marked.dll", changed_assembly());
    fs::remove_file(disk.files.path("disk/bin/Shop.dll")).expect("the assembly is deleted");
    if !disk.files.link_file("disk/bin/Shop.dll", "disk/mine/Marked.dll") {
        // Windows lets only some accounts make links to files.
        return;
    }
    let before = disk.content("mine");

    // Act
    disk.put_back();

    // Assert
    assert_eq!(disk.content("mine"), before);
}

/// Covers COVERAGE-011: without its original an assembly stays as it is, that is said, and the rest of the originals is kept for the next time.
#[test]
fn put_back_kept_files_when_an_original_is_missing_should_say_so_and_keep_the_others() {
    // Arrange
    let disk = Disk::new();
    fs::remove_file(disk.files.path("disk/kept/0/0.dll")).expect("the original is deleted");

    // Act
    let outcome = disk.put_back();

    // Assert
    assert!(!outcome.failures.is_empty(), "{outcome:?}");
    assert_eq!(disk.built(), changed_assembly());
    assert!(["kept.json", "1.pdb"].iter().all(|name| disk.files.path(&format!("disk/kept/0/{name}")).exists()));
}

/// Covers COVERAGE-011: a damaged list of one test project does not keep the assemblies of the others changed.
#[test]
fn put_back_kept_files_when_one_list_is_damaged_should_work_through_the_others() {
    // Arrange
    let disk = Disk::new();
    let whole = disk.usual_list().to_string();
    disk.keep("0", "{\"files\":[");
    disk.keep("1", whole);

    // Act
    let outcome = disk.put_back();

    // Assert
    assert_eq!((outcome.restored.len(), outcome.failures.len()), (2, 1), "{outcome:?}");
    assert_eq!(disk.built(), assembly(b"original"));
    assert_eq!((disk.files.path("disk/kept/0").exists(), disk.files.path("disk/kept/1").exists()), (true, false));
}

/// Covers COVERAGE-011: a list with very many files that are gone still has the one that is there put back.
#[test]
fn put_back_kept_files_when_the_list_is_long_should_put_back_what_is_there() {
    // Arrange
    let disk = Disk::new();
    let gone = (0..20_000).map(|number| disk.entry(&format!("disk/gone/{number}.dll"), "0.dll"));
    let files: Vec<Value> = gone.chain([disk.entry("disk/bin/Shop.dll", "0.dll")]).collect();
    disk.keep("0", json!({ "files": files }).to_string());

    // Act
    let outcome = disk.put_back();

    // Assert
    assert_eq!(outcome.restored, [disk.files.path("disk/bin/Shop.dll")]);
    assert_eq!(disk.built(), assembly(b"original"));
    assert!(!disk.files.path("disk/gone").exists());
}
