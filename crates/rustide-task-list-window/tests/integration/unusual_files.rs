//! Hostile-input tests for files of an unusual size, encoding or path: one that is too large to be read, one in UTF-16, and one that is named through links
//! that lead in a circle (TASKLIST-014, TASKLIST-064, TASKLIST-067).

use std::fs::OpenOptions;

use rustide_text::TextEncoding;
use rustide_user_interface::{DETECT_UTF8, SystemEncoding};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::json;

use crate::{
    harbor::{drawn_rows, is_open_to_agents},
    task_list_shell::{SHOW, TaskListShell, text_in},
};

/// One byte more than the largest file that is read, which has 64 MiB (TASKLIST-014).
const TOO_LARGE: u64 = 64 * 1024 * 1024 + 1;

/// Covers TASKLIST-014 and TASKLIST-067: a file of more than 64 MiB is not read, so it has no tasks, and the state counts it.
#[test]
fn show_when_a_file_is_larger_than_the_largest_that_is_read_should_list_no_task_of_it_and_count_it() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Depot/Small.cs", "// TODO: sweep the depot\n");
    let large = files.write("Shop/Depot/Large.cs", "// TODO: never read\n");
    let grown = OpenOptions::new().write(true).open(&large).and_then(|file| file.set_len(TOO_LARGE));
    files.add_project("Depot", &["Shop/Depot/Small.cs", "Shop/Depot/Large.cs"]);

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    assert!(grown.is_ok(), "the file cannot be made large: {grown:?}");
    assert_eq!(shell.descriptions(), ["TODO: sweep the depot"]);
    assert_eq!((shell.entries_field("unreadFiles"), shell.entries_field("isLooking")), (json!(1), json!(false)));
}

/// Covers TASKLIST-010 and TASKLIST-014: a file in UTF-16 with a byte order mark can be read as text, so its tasks are listed, in the same line and column
/// as those of a file with the same text in UTF-8.
#[test]
fn show_when_a_file_is_in_utf16_with_a_byte_order_mark_should_list_its_tasks_as_those_of_the_same_text_in_utf8() {
    // Arrange
    let text = "class Quay { }\n    // TODO: moor the boat\n";
    let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Depot/Plain.cs", text);
    files.write("Shop/Depot/Wide.cs", wide);
    files.add_project("Depot", &["Shop/Depot/Plain.cs", "Shop/Depot/Wide.cs"]);

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    let places: Vec<[String; 3]> = shell.tasks().iter().map(|task| ["description", "line", "column"].map(|field| text_in(task, field))).collect();
    let of_the_plain_file = places.first().cloned().unwrap_or_default();
    assert_eq!(of_the_plain_file.first().map(String::as_str), Some("TODO: moor the boat"));
    assert_eq!(places, [of_the_plain_file.clone(), of_the_plain_file], "one task of each file, at the same place");
    assert_eq!(shell.entries_field("unreadFiles"), json!(0));
}

/// Covers ENCODING-020: a file in the code page of the system is read in it, and one whose encoding is found in another way after the user turned the
/// detection off or on is read again, though nothing changed on the disk.
#[test]
fn show_when_files_are_in_the_code_page_should_read_them_as_the_editor_does() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Depot/A.cs", b"// TODO: caf\xE9\n");
    files.write("Shop/Depot/B.cs", b"// TODO: th\xC3\xA9\n");
    files.add_project("Depot", &["Shop/Depot/A.cs", "Shop/Depot/B.cs"]);
    let shell = TaskListShell::new(&files).expect("the shell can be set up");
    shell.context.update(|app| SystemEncoding::set(app, TextEncoding::of_code_page(1252)));

    // Act
    shell.run(SHOW, &[]);
    let detected = shell.descriptions();
    shell.choose_setting(DETECT_UTF8.name, json!(false));
    let of_the_system = shell.descriptions();
    shell.choose_setting(DETECT_UTF8.name, json!(true));

    // Assert
    assert_eq!(detected, ["TODO: caf\u{e9}", "TODO: th\u{e9}"]);
    assert_eq!(of_the_system, ["TODO: caf\u{e9}", "TODO: th\u{c3}\u{a9}"]);
    assert_eq!((shell.descriptions(), shell.entries_field("unreadFiles")), (detected, json!(0)));
}

/// Covers TASKLIST-064 and TASKLIST-067: a file that is named through two links that lead to each other cannot be read, and where its path leads cannot be
/// found out. So it has no tasks, for a person and for automation, it is not open to agents, it is counted once, and the look comes to its end.
#[test]
fn show_when_a_file_is_named_through_links_that_lead_in_a_circle_should_list_no_task_of_it_and_come_to_an_end() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Ring/Buoy.cs", "// TODO: paint the buoy\n");
    files.link_folder("Shop/Ring/There", "Shop/Ring/Back");
    files.link_folder("Shop/Ring/Back", "Shop/Ring/There");
    files.add_project("Ring", &["Shop/Ring/Buoy.cs", "Shop/Ring/There/Lost.cs"]);
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    assert_eq!(shell.descriptions(), ["TODO: paint the buoy"]);
    assert_eq!(drawn_rows(&mut window), 1, "a person's window shows no task of the file either");
    assert_eq!(shell.entries_field("isLooking"), json!(false));
    let counted = (shell.entries_field("unreadFiles"), shell.entries_field("filesLeftOut"));
    assert!([(json!(1), json!(0)), (json!(0), json!(1))].contains(&counted), "the file is counted once, as unread or as left out: {counted:?}");
    assert!(!is_open_to_agents(&shell, &files.path("Shop/Ring/There/Lost.cs")), "a path that leads nowhere is not open to agents");
}
