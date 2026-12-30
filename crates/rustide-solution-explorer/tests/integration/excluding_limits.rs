//! Integration tests for what Exclude From Project and Include In Project must never lose of a project file (specs/solution-explorer/file-operations.md,
//! FILEOP-090, FILEOP-092 to FILEOP-096, FILEOP-220 and FILEOP-221): it is written once and whole or not at all, and everything else in it stays byte for byte.

use std::{fs, path::Path};

use rustide_host_protocol::ProjectEvaluationOutcome;
use rustide_user_interface::fixtures::expect_other_threads;

use crate::{
    deleting_items::{answer, question},
    file_shell::FileShell,
    selecting_several::SELECT_NODES,
    showing_all_files::SHOW_ALL_FILES,
};

/// The command that takes items out of their project.
const EXCLUDE: &str = "solution-explorer.exclude-from-project";

/// The command that brings them in again.
const INCLUDE: &str = "solution-explorer.include-in-project";

/// The project that these tests change.
const LIBRARY: &str = "Sample.Library";

/// Its file.
const LIBRARY_FILE: &str = "Sample.Library/Sample.Library.csproj";

/// A file of it.
const CUSTOMER: &str = "Sample.Library/Models/Customer.cs";

/// The folder of that file.
const MODELS: &str = "Sample.Library/Models";

/// The file of another project.
const STANDARD_FILE: &str = "Sample.Standard/Sample.Standard.csproj";

/// A group that only counts under a condition.
const CONDITIONAL_GROUP: &str =
    "  <ItemGroup Condition=\"'$(Configuration)' == 'Debug'\">\n    <Compile Remove='Fruit.cs' />   <!-- not now -->\n  </ItemGroup>\n";

/// How many files are taken out at once.
const MANY: usize = 1_000;

/// Returns a project file with all that a person can have written in one: comments, one of them with an entry in it, a condition, both kinds of quotes, odd
/// blanks and blank lines.
fn rich_text() -> String {
    let beginning =
        "<?xml version=\"1.0\"?>\n<!-- Größe: 1 & 2 -->\n<Project  Sdk='Microsoft.NET.Sdk'>\n\n  <PropertyGroup>\n    <Nullable>enable</Nullable>\n";
    let comment = "  </PropertyGroup>\n\n\n  <!-- <Compile Remove=\"Models\\Customer.cs\" /> -->\n";
    let end = "\n  <ItemGroup>\n\t<PackageReference Include=\"Sample.Package\"   Version=\"1.0.0\"/>\n  </ItemGroup>\n\n</Project>\n<!-- the end -->\n";
    [beginning, comment, CONDITIONAL_GROUP, end].concat()
}

/// Returns the shell with `content` as the file of [`LIBRARY`], which shows all files, and the empty files `further`.
///
/// # Panics
///
/// Panics when that is not possible, which makes the test fail.
#[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
fn shell_with(content: &[u8], further: &[String]) -> FileShell {
    let files = FileShell::loading(0).expect("the shell can be set up");
    fs::write(files.files.path(LIBRARY_FILE), content).expect("the file can be written");
    for name in further {
        let path = files.files.path(name);
        fs::create_dir_all(path.parent().expect("it is in a folder")).expect("the folder can be made");
        fs::write(path, "").expect("the file can be written");
    }
    files.files.finish_everything();
    files.shell.context.run_until_parked();
    show_library(&files);
    files
}

/// Lets [`LIBRARY`] show all files.
fn show_library(files: &FileShell) {
    // The folder of the project is followed, which has a thread of the system.
    expect_other_threads(&files.shell.context);
    files.shell.run(SELECT_NODES, &[("nodes", &files.key(LIBRARY))]);
    files.shell.run(SHOW_ALL_FILES, &[]);
}

/// Returns the keys of `places`, as the commands take them.
fn keys<Place: AsRef<str>>(files: &FileShell, places: &[Place]) -> String {
    places.iter().map(|place| files.key(place.as_ref())).collect::<Vec<_>>().join(";")
}

/// Returns the bytes of the file at `place`, or none when it is not there.
fn bytes(files: &FileShell, place: &str) -> Vec<u8> {
    fs::read(files.files.path(place)).unwrap_or_default()
}

/// Returns how the last operation ended.
fn last_result(files: &FileShell) -> String {
    files.results().pop().unwrap_or_default()
}

/// Returns what a person is told of the last operation: its state and the status bar.
fn told(files: &FileShell) -> String {
    let operation = files.operations().pop().unwrap_or_default();
    format!("{operation} {}", files.shell.status())
}

/// Returns whether `after` is `before` with something more at one place, so that nothing of `before` is lost or changed.
fn is_insertion(before: &[u8], after: &[u8]) -> bool {
    let from_start = before.iter().zip(after).take_while(|(old, new)| old == new).count();
    let from_end = before.iter().rev().zip(after.iter().rev()).take_while(|(old, new)| old == new).count();
    after.len() > before.len() && from_start + from_end >= before.len()
}

/// Protects the file at `path` against writing, or ends that.
///
/// # Panics
///
/// Panics when that is not possible, which makes the test fail.
#[expect(clippy::expect_used, reason = "a file that cannot be protected must fail the test")]
fn set_write_protection(path: &Path, is_protected: bool) {
    let mut permissions = fs::metadata(path).expect("the file is there").permissions();
    permissions.set_readonly(is_protected);
    fs::set_permissions(path, permissions).expect("the file can be protected");
}

/// Covers FILEOP-090, FILEOP-092, FILEOP-220 and FILEOP-221: whatever its line ends, encoding, byte order mark, comments and conditions are, the project file
/// only gets something more when an item is excluded, with the line ends that it has, and is the same byte for byte once the item is included again.
#[test]
fn exclude_and_include_when_the_project_file_is_written_in_its_own_way_should_give_it_back_byte_for_byte() {
    let text = rich_text();
    let windows = text.replace('\n', "\r\n");
    let wide = |written: &str| [vec![0xFF, 0xFE], written.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat();
    let cases: [(&str, Vec<u8>); 6] = [
        ("line feeds", text.clone().into_bytes()),
        ("both signs at the end of a line", windows.clone().into_bytes()),
        ("a byte order mark", ["\u{FEFF}", &windows].concat().into_bytes()),
        ("two bytes for each character", wide(&windows)),
        ("no line end at the end", text.trim_end().to_owned().into_bytes()),
        ("tabs", text.replace("  ", "\t").into_bytes()),
    ];
    for ((name, before), place) in cases.iter().flat_map(|case| [(case, CUSTOMER), (case, MODELS)]) {
        // Arrange
        let case = format!("{name}, {place}");
        let files = shell_with(before, &[]);

        // Act
        files.shell.run(EXCLUDE, &[("nodes", &files.key(place))]);
        let (while_out, excluded) = (bytes(&files, LIBRARY_FILE), last_result(&files));
        files.shell.run(INCLUDE, &[("nodes", &files.key(place))]);

        // Assert
        assert_eq!((excluded.as_str(), last_result(&files).as_str()), ("succeeded", "succeeded"), "case: {case}: {}", told(&files));
        assert!(is_insertion(before, &while_out), "case: {case}: {}", String::from_utf8_lossy(&while_out));
        if before.windows(2).any(|pair| pair == b"\r\n") {
            let is_whole = while_out.windows(2).all(|pair| pair[1] != b'\n' || pair[0] == b'\r');
            assert!(is_whole, "case: {case}: {}", String::from_utf8_lossy(&while_out));
        }
        assert!(bytes(&files, LIBRARY_FILE) == *before, "case: {case}: {}", String::from_utf8_lossy(&bytes(&files, LIBRARY_FILE)));
        assert!(files.path_exists(CUSTOMER), "case: {case}");
    }
}

/// Covers FILEOP-221: a project file without any group, whose only element ends where it begins, is as it was before, too.
#[test]
fn exclude_and_include_when_the_project_file_has_one_empty_element_should_give_it_back_byte_for_byte() {
    // Arrange
    let before = "<Project Sdk=\"Microsoft.NET.Sdk\" />\n";
    let files = shell_with(before.as_bytes(), &[]);

    // Act
    files.shell.run(EXCLUDE, &[("nodes", &files.key(CUSTOMER))]);
    let while_out = files.text(LIBRARY_FILE).unwrap_or_default();
    files.shell.run(INCLUDE, &[("nodes", &files.key(CUSTOMER))]);

    // Assert
    assert_eq!(while_out.matches("<Compile Remove=\"Models\\Customer.cs\" />").count(), 1, "{while_out}");
    assert_eq!(files.text(LIBRARY_FILE).as_deref(), Some(before));
}

/// Covers FILEOP-095 and FILEOP-096: a write-protected project file stays as it is, the operation fails, and the status bar says why.
#[test]
fn exclude_and_include_when_the_project_file_is_write_protected_should_fail_and_say_why() {
    for id in [EXCLUDE, INCLUDE] {
        // Arrange
        let files = shell_with(rich_text().as_bytes(), &[]);
        if id == INCLUDE {
            files.shell.run(EXCLUDE, &[("nodes", &files.key(CUSTOMER))]);
        }
        let (path, before) = (files.files.path(LIBRARY_FILE), bytes(&files, LIBRARY_FILE));
        set_write_protection(&path, true);

        // Act
        files.shell.run(id, &[("nodes", &files.key(CUSTOMER))]);
        set_write_protection(&path, false);

        // Assert
        assert!(bytes(&files, LIBRARY_FILE) == before, "command: {id}");
        assert_eq!(last_result(&files), "failed", "command: {id}");
        let status = files.shell.status();
        assert!(status.contains("Sample.Library.csproj") && status.contains("write-protected"), "command: {id}: {status}");
    }
}

/// Covers FILEOP-095 and FILEOP-096: with items of two projects, of which one cannot be written, that one stays as it is, the other one is written whole or not
/// at all, and the end does not look like a success.
#[test]
fn exclude_when_one_of_two_project_files_is_write_protected_should_write_no_half() {
    for protected in [LIBRARY_FILE, STANDARD_FILE] {
        // Arrange
        let files = shell_with(rich_text().as_bytes(), &[]);
        let before = [LIBRARY_FILE, STANDARD_FILE].map(|place| bytes(&files, place));
        set_write_protection(&files.files.path(protected), true);

        // Act
        files.shell.run(EXCLUDE, &[("nodes", &keys(&files, &[CUSTOMER, "Sample.Standard/Shelf.cs"]))]);
        set_write_protection(&files.files.path(protected), false);

        // Assert
        assert!(files.results().iter().any(|result| result == "failed"), "protected: {protected}: {}", told(&files));
        for ((place, entry), old) in [(LIBRARY_FILE, "Remove=\"Models\\Customer.cs\" />"), (STANDARD_FILE, "Remove=\"Shelf.cs\" />")].into_iter().zip(&before) {
            let new = bytes(&files, place);
            let text = String::from_utf8_lossy(&new);
            let is_whole = text.contains(entry) && text.contains("</Project>");
            assert!(new == *old || (place != protected && is_whole), "protected: {protected}: {place}: {text}");
        }
    }
}

/// Covers FILEOP-094 and FILEOP-096: with unsaved edits in the project file nothing is written while the question is open, and nothing after Cancel, whether an
/// item goes out or comes in.
#[test]
fn exclude_and_include_when_the_project_file_has_unsaved_edits_should_write_nothing_before_the_answer() {
    for id in [EXCLUDE, INCLUDE] {
        // Arrange
        let files = shell_with(rich_text().as_bytes(), &[]);
        if id == INCLUDE {
            files.shell.run(EXCLUDE, &[("nodes", &files.key(CUSTOMER))]);
        }
        let before = bytes(&files, LIBRARY_FILE);
        let path = files.files.path(LIBRARY_FILE).to_string_lossy().into_owned();
        files.shell.run("file.open-file", &[("path", &path)]);
        files.shell.edit(&path, "<Project Sdk=\"Microsoft.NET.Sdk\"><!-- edited --></Project>\n");

        // Act
        files.shell.run(id, &[("nodes", &files.key(CUSTOMER))]);
        let (asked, while_asking) = (question(&files).to_string(), bytes(&files, LIBRARY_FILE));
        answer(&files, "cancel");

        // Assert
        assert!(asked.contains("Sample.Library.csproj has unsaved edits"), "command: {id}: {asked}");
        assert!(while_asking == before && bytes(&files, LIBRARY_FILE) == before, "command: {id}");
        assert_eq!(last_result(&files), "stopped", "command: {id}");
    }
}

/// Covers FILEOP-095 and OUTSIDE-076: another program writes the project file after the command and before Rustide has finished, at whatever step. What it has
/// written stays, whole, with or without the entry, and the end is only a success with it when Rustide came later.
#[test]
fn exclude_when_another_program_writes_the_project_file_meanwhile_should_keep_what_it_wrote() {
    let written = rich_text().replace("<!-- the end -->", "<!-- written by another program -->");
    for steps in 0..12 {
        // Arrange
        let files = shell_with(rich_text().as_bytes(), &[]);

        // Act
        files.shell.start(EXCLUDE, &[("nodes", &files.key(CUSTOMER))]);
        for _ in 0..steps {
            files.shell.context.executor().tick();
        }
        fs::write(files.files.path(LIBRARY_FILE), &written).expect("the file can be written");
        files.shell.context.run_until_parked();

        // Assert
        let after = files.text(LIBRARY_FILE).unwrap_or_default();
        let has_entry = is_insertion(written.as_bytes(), after.as_bytes());
        assert!(after == written || has_entry, "steps: {steps}: {after}");
        assert!(steps > 0 || has_entry == (last_result(&files) == "succeeded"), "steps: {steps}: {}: {after}", told(&files));
    }
}

/// Covers FILEOP-092 and FILEOP-096: a file that is named in a file which the project imports is not excluded, neither file is written, also with another item
/// beside it, and a person is told which file it is.
#[test]
fn exclude_when_an_imported_file_names_the_item_should_be_refused_with_its_name() {
    let cases: [&[&str]; 2] = [&[CUSTOMER], &[CUSTOMER, "Sample.Library/Services/OrderService.cs"]];
    for places in cases {
        // Arrange
        let files = FileShell::loading(0).expect("the shell can be set up");
        let imported = "Directory.Build.props";
        let entry = "<Project>\n  <ItemGroup>\n    <Compile Include=\"Models\\Customer.cs\" />\n  </ItemGroup>\n</Project>\n";
        fs::write(files.files.path(imported), entry).expect("the file can be written");
        files.files.read_solution();
        let ProjectEvaluationOutcome::Evaluated { mut project } = files.files.evaluation(LIBRARY) else { panic!("the project can be evaluated") };
        project.input_files = Some([LIBRARY_FILE, imported].map(|place| files.files.path(place).to_string_lossy().into_owned()).to_vec());
        files.files.report(LIBRARY, ProjectEvaluationOutcome::Evaluated { project });
        files.files.finish();
        files.shell.context.run_until_parked();
        let before = [LIBRARY_FILE, imported].map(|place| bytes(&files, place));

        // Act
        files.shell.run(EXCLUDE, &[("nodes", &keys(&files, places))]);

        // Assert
        assert!([LIBRARY_FILE, imported].map(|place| bytes(&files, place)) == before, "items: {places:?}");
        let expected = "Customer.cs is named in Directory.Build.props. Change it there first.";
        assert!(files.shell.status().contains(expected), "items: {places:?}: {}", told(&files));
        assert!(!files.results().iter().any(|result| result == "succeeded"), "items: {places:?}");
    }
}

/// Covers FILEOP-096, FILEOP-213 and FILEOP-221: a thousand selected files are one operation, in which the project file changes once: at no step has it a part
/// of the entries. Including them all again is one more, and leaves it as it was.
#[test]
fn exclude_and_include_when_a_thousand_rows_are_selected_should_write_the_project_file_once() {
    // Arrange
    let names: Vec<String> = (0..MANY).map(|number| format!("Sample.Library/Many/Item{number:04}.cs")).collect();
    let before = rich_text();
    let files = shell_with(before.as_bytes(), &names);
    let all = keys(&files, &names);
    for place in [LIBRARY, "Sample.Library/Many"] {
        files.shell.run("solution-explorer.expand-node", &[("node", &files.key(place))]);
    }
    let mut states = Vec::new();

    // Act
    for id in [EXCLUDE, INCLUDE] {
        files.shell.start(id, &[("nodes", &all)]);
        files.shell.at_each_step(|_| {
            let text = files.text(LIBRARY_FILE);
            if states.last() != Some(&text) {
                states.push(text);
            }
        });
    }

    // Assert
    assert_eq!(files.results(), ["succeeded", "succeeded"], "{}", files.shell.status());
    assert_eq!(states.len(), 3, "as it was, without the files, and as it was again");
    let while_out = states.get(1).cloned().flatten().unwrap_or_default();
    assert_eq!(while_out.matches("Remove=\"Many\\Item").count(), MANY);
    assert_eq!([states.first(), states.last()].map(|state| state.cloned().flatten()), [Some(before.clone()), Some(before)]);
}
