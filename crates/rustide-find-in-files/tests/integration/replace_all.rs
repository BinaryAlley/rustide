//! Integration tests for Replace All (FINDFILES-051, FINDFILES-052, FINDFILES-054, FINDFILES-055 and FINDFILES-057): which files change, how, and what the
//! results say.

use std::{collections::BTreeSet, fs};

use rustide_commands::CommandOutcome;
use rustide_text::TextEncoding;
use rustide_user_interface::{DETECT_UTF8, SettingsRegistry, SystemEncoding};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{FindShell, REFRESH, file_name, found_files, highlights, items, many_files, places, refusal, shop},
    replace_shell::{AFTER, BEFORE, REPLACE_ALL, ReadOnlyFile, UNDO_GLOBAL, UNDO_STEPS, has_run, make_old, names_in, on_disk, three_files, written_at},
};

/// The files of [`shop`] that the whole solution has.
const IN_SOLUTION: [&str; 6] =
    ["Outside/Shared.cs", "Shop/App/Cart.cs", "Shop/App/Models/Item.cs", "Shop/Library/Open.txt", "Shop/Library/Price.cs", "Shop/docs/readme.md"];

/// The files of [`shop`] that belong to no project.
const IN_NO_PROJECT: [&str; 2] = ["Outside/Loose.txt", "Shop/App/Unlisted.txt"];

/// What is expected of one listed line: its number, its column, its text and what is marked in it.
type ListedLine = (u64, u64, &'static str, &'static [&'static str]);

/// Covers FINDFILES-051, FINDFILES-054 and FINDFILES-062: every match in the searched files is replaced and listed, and nothing else is touched. No file is
/// opened for it, and nothing is left beside the files.
#[test]
fn replace_all_when_called_should_change_every_match_in_the_files_that_are_searched() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let names_before = names_in(&files.path("Shop/App"));

    // Act
    let results = shell.replace("Total", "Sum", &[]);

    // Assert
    for name in IN_SOLUTION {
        assert_eq!(on_disk(&files.path(name)), AFTER, "{name}");
    }
    for name in IN_NO_PROJECT {
        assert_eq!(on_disk(&files.path(name)), BEFORE, "{name}");
    }
    let expected = json!({ "matchingLines": 6, "matchingFiles": 6, "searchedFiles": 6, "unreadFiles": 0, "replacements": 6, "unwrittenFiles": 0 });
    assert_eq!((&results["counts"], &results["unwrittenFiles"]), (&expected, &json!([])));
    assert_eq!((&results["search"]["newText"], &results["search"]["preserveCase"]), (&json!("Sum"), &json!(false)));
    assert!(items(&results).iter().all(|item| item["text"] == "one Sum here" && highlights(item) == [Some("Sum")]), "{results}");
    assert!(shell.status().contains('6'), "the status bar does not say how many: {}", shell.status());
    assert_eq!(shell.active_document(), Value::Null, "a file was opened");
    assert_eq!(names_in(&files.path("Shop/App")), names_before);
}

/// Covers ENCODING-011 and ENCODING-020: closed files are searched and written in the encoding that the editor would find, and a file whose encoding lacks a
/// character of the new text is left as it is, with the reason.
#[test]
fn replace_all_when_files_are_in_the_code_page_should_find_and_write_them_in_it() {
    let cases: [(bool, &str, [&[u8]; 2], usize); 3] = [
        (true, "\u{fc}ber", [b"\xFCber \xE9\n", b"\xC3\xBCber \xC3\xA9\n"], 0),
        (false, "\u{fc}ber", [b"\xFCber \xE9\n", b"caf\xC3\xA9 \xC3\xA9\n"], 0),
        (true, "\u{4e2d}", [b"caf\xE9 \xE9\n", b"\xE4\xB8\xAD \xC3\xA9\n"], 1),
    ];
    for (detects_utf8, new_text, expected, unwritten) in cases {
        // Arrange
        let mut files = SolutionOnDisk::new();
        let names = ["Shop/App/Old.txt", "Shop/App/New.txt"];
        let paths = [files.write(names[0], b"caf\xE9 \xE9\n"), files.write(names[1], b"caf\xC3\xA9 \xC3\xA9\n")];
        files.add_project("App", &names);
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.context.update(|app| {
            SystemEncoding::set(app, TextEncoding::of_code_page(1252));
            SettingsRegistry::set(app, &DETECT_UTF8, detects_utf8);
        });

        // Act
        let results = shell.replace("caf\u{e9}", new_text, &[]);

        // Assert
        let written = paths.map(|path| fs::read(path).unwrap_or_default());
        assert_eq!(written, expected.map(<[u8]>::to_vec), "{new_text}, detection {detects_utf8}");
        assert_eq!(results["counts"]["unwrittenFiles"], unwritten, "{results}");
        let reason = results["unwrittenFiles"][0]["reason"].as_str().unwrap_or_default();
        assert_eq!(reason.contains("windows-1252 has no character \u{27}\u{4e2d}\u{27}"), unwritten == 1, "{results}");
    }
}

/// Covers FINDFILES-051: the place to look in holds for replacing too.
#[test]
fn replace_all_when_a_place_is_chosen_should_change_only_the_files_there() {
    let cases: [(&str, &[&str]); 4] = [
        ("current-project", &["Outside/Shared.cs", "Shop/App/Cart.cs", "Shop/App/Models/Item.cs"]),
        ("current-directory", &["Shop/App/Cart.cs", "Shop/App/Models/Item.cs", "Shop/App/Unlisted.txt"]),
        ("all-open-documents", &["Outside/Loose.txt", "Shop/App/Cart.cs"]),
        ("current-document", &["Shop/App/Cart.cs"]),
    ];
    for (look_in, expected) in cases {
        // Arrange
        let files = shop();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        for name in ["Outside/Loose.txt", "Shop/App/Cart.cs"] {
            shell.open(&files.path(name));
        }

        // Act
        shell.replace("Total", "Sum", &[("lookIn", look_in)]);

        // Assert
        let changed: BTreeSet<&str> = IN_SOLUTION.into_iter().chain(IN_NO_PROJECT).filter(|name| shell.text_of(&files.path(name)) != BEFORE).collect();
        assert_eq!(changed, expected.iter().copied().collect::<BTreeSet<_>>(), "{look_in}");
        assert!(changed.iter().all(|name| shell.text_of(&files.path(name)) == AFTER), "{look_in}");
    }
}

/// Covers FINDFILES-011 and FINDFILES-052: an open document is changed in the editor, with what was typed before, and stays unsaved. Its file is not written.
#[test]
fn replace_all_when_documents_are_open_should_change_them_in_the_editor_only() {
    // Arrange
    let (files, [edited, clean, closed]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&edited);
    shell.type_at_start(&edited, "fresh Total, ");
    shell.open(&clean);

    // Act
    let results = shell.replace("Total", "Sum", &[]);

    // Assert
    assert_eq!(shell.text_in_editor(&edited).as_deref(), Some("fresh Sum, one Sum here\n"));
    assert_eq!(shell.text_in_editor(&clean).as_deref(), Some(AFTER));
    assert_eq!((shell.is_unsaved(&edited), shell.is_unsaved(&clean)), (true, true));
    assert_eq!([&edited, &clean, &closed].map(|path| on_disk(path)), [BEFORE, BEFORE, AFTER]);
    assert_eq!(results["counts"]["replacements"], 4, "{}", results["counts"]);
}

/// Covers FINDFILES-054: the results are the lines as they are afterwards, at the places where they are then, with the new text marked.
#[test]
fn replace_all_when_it_has_ended_should_list_the_lines_as_they_are_now() {
    let cases: [(&str, (&str, &str), &[ListedLine]); 4] = [
        ("\tTotal Total\nPrice\nTotal\n", ("Total", "Sum"), &[(1, 2, "Sum Sum", &["Sum", "Sum"]), (3, 1, "Sum", &["Sum"])]),
        ("a Total b\n", ("Total", ""), &[(1, 3, "a  b", &[""])]),
        ("one\ntwo\nTotal\n", (r"one\ntwo|Total", "x"), &[(1, 1, "x", &["x"]), (2, 1, "x", &["x"])]),
        ("a Total\nTotal\n", ("Total", r"x\n"), &[(1, 3, "a x", &["x"]), (3, 1, "x", &["x"])]),
    ];
    for (contents, (text, new_text), expected) in cases {
        // Arrange
        let mut files = SolutionOnDisk::new();
        files.write("Shop/App/Cart.txt", contents);
        files.add_project("App", &["Shop/App/Cart.txt"]);
        let shell = FindShell::new(&files).expect("the shell can be set up");

        // Act
        let results = shell.replace(text, new_text, &[("useRegularExpressions", "true")]);

        // Assert
        let listed: Vec<Value> = items(&results).iter().map(|item| json!([item["line"], item["column"], item["text"], highlights(item)])).collect();
        let wanted: Vec<Value> = expected.iter().map(|(line, column, shown, marked)| json!([line, column, shown, marked])).collect();
        assert_eq!(listed, wanted, "{text:?} by {new_text:?} in {contents:?}");
    }
}

/// Covers FINDFILES-052 and UNDOREDO-051: every byte that does not belong to a match stays, with the encoding, the byte order mark and the line ends, also when
/// the replacement is taken back.
#[test]
fn replace_all_when_files_have_different_encodings_and_line_ends_should_keep_them() {
    let wide = |text: &str, to_bytes: fn(u16) -> [u8; 2]| -> Vec<u8> { format!("\u{feff}{text}").encode_utf16().flat_map(to_bytes).collect() };
    let text = |word: &str| format!("é {word} 😀\r\nlast {word}");
    let cases = [
        ("UTF-8", text("Total").into_bytes(), text("Süm").into_bytes()),
        ("UTF-8 with a byte order mark", format!("\u{feff}{}", text("Total")).into_bytes(), format!("\u{feff}{}", text("Süm")).into_bytes()),
        ("UTF-16, low byte first", wide(&text("Total"), u16::to_le_bytes), wide(&text("Süm"), u16::to_le_bytes)),
        ("UTF-16, high byte first", wide(&text("Total"), u16::to_be_bytes), wide(&text("Süm"), u16::to_be_bytes)),
        ("every line end at once", b"Total\r\nTotal\nTotal\rTotal\r\n\r\n".to_vec(), "Süm\r\nSüm\nSüm\rSüm\r\n\r\n".into()),
        ("nothing but the match", b"Total".to_vec(), "Süm".into()),
    ];
    for (case, before, after) in cases {
        // Arrange
        let mut files = SolutionOnDisk::new();
        let path = files.write("Shop/App/Cart.txt", &before);
        files.add_project("App", &["Shop/App/Cart.txt"]);
        let shell = FindShell::new(&files).expect("the shell can be set up");

        // Act
        shell.replace("Total", "Süm", &[]);

        // Assert
        assert_eq!(fs::read(&path).expect("the file is there"), after, "{case}");
        assert!(has_run(&shell.run(UNDO_GLOBAL, &[])), "{case}: it cannot be taken back");
        assert_eq!(fs::read(&path).expect("the file is there"), before, "{case}: after Undo");
    }
}

/// Covers FINDFILES-051: a file without a match is not written, so that other programs do not take it for changed.
#[test]
fn replace_all_when_a_file_has_no_match_should_not_write_it() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let [with, without] = [("Shop/App/With.txt", "Total\n"), ("Shop/App/Without.txt", "Price\n")].map(|(name, text)| files.write(name, text));
    files.add_project("App", &["Shop/App/With.txt", "Shop/App/Without.txt"]);
    let [with_time, without_time] = [&with, &without].map(|path| make_old(path).expect("the time can be set"));
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    shell.replace("Total", "Sum", &[]);

    // Assert
    assert_ne!(written_at(&with), Ok(with_time));
    assert_eq!(written_at(&without), Ok(without_time));
}

/// Covers FINDFILES-031 and UNDOREDO-054: where nothing matches, nothing changes, the numbers are zeros, and there is nothing to take back.
#[test]
fn replace_all_when_nothing_matches_should_change_nothing_and_leave_nothing_to_undo() {
    // Arrange
    let (files, paths) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&paths[0]);

    // Act
    let results = shell.replace("nowhere", "Sum", &[]);

    // Assert
    let expected = json!({ "matchingLines": 0, "matchingFiles": 0, "searchedFiles": 3, "unreadFiles": 0, "replacements": 0, "unwrittenFiles": 0 });
    assert_eq!(results["counts"], expected);
    assert_eq!(paths.each_ref().map(|path| on_disk(path)), [BEFORE; 3]);
    assert!(!shell.is_unsaved(&paths[0]));
    assert_eq!(shell.global_enabled(), (false, false));
    assert_eq!(shell.steps(UNDO_STEPS, &paths[0]), Vec::<String>::new());
}

/// Covers FINDFILES-055: a file in the middle that cannot be written stays as it is and is named with the reason, and its lines are not listed as replaced. The
/// others are replaced, and Undo takes them back.
#[test]
fn replace_all_when_a_file_cannot_be_written_should_name_it_and_change_the_others() {
    // Arrange
    let (files, [one, two, protected]) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let _read_only = ReadOnlyFile::new(&protected).expect("the file can be protected");

    // Act
    let results = shell.replace("Total", "Sum", &[]);

    // Assert
    let unwritten = results["unwrittenFiles"].as_array().cloned().unwrap_or_default();
    assert_eq!(unwritten.iter().map(file_name).collect::<Vec<_>>(), ["Three.txt"], "{results}");
    assert!(unwritten[0]["reason"].as_str().is_some_and(|reason| !reason.trim().is_empty()), "{results}");
    assert_eq!((&results["counts"]["replacements"], &results["counts"]["unwrittenFiles"]), (&json!(2), &json!(1)), "{}", results["counts"]);
    assert_eq!(found_files(&results), ["One.txt", "Two.txt"]);
    assert_eq!([&one, &two, &protected].map(|path| on_disk(path)), [AFTER, AFTER, BEFORE]);
    assert_eq!(names_in(&files.path("Shop/App")), ["App.csproj", "One.txt", "Three.txt", "Two.txt"]);
    assert!(has_run(&shell.run(UNDO_GLOBAL, &[])), "it cannot be taken back");
    assert_eq!([&one, &two, &protected].map(|path| on_disk(path)), [BEFORE; 3]);
}

/// Covers FINDFILES-018 and FINDFILES-055: what is no text, or does not fit its encoding, keeps every byte, and a file that is gone is not created.
#[test]
fn replace_all_when_a_file_is_no_text_should_keep_every_byte() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let contents: [(&str, &[u8]); 3] =
        [("Shop/App/binary.dat", b"Total\0\xff\x02Total"), ("Shop/App/broken.txt", b"Total \xff\xfe Total"), ("Shop/App/cut.txt", b"\xff\xfeT\0o\0t\0a\0l\0x")];
    let paths = contents.map(|(name, bytes)| files.write(name, bytes));
    files.write("Shop/App/good.txt", "Total\n");
    files.add_project("App", &["Shop/App/binary.dat", "Shop/App/broken.txt", "Shop/App/cut.txt", "Shop/App/gone.txt", "Shop/App/good.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.replace("Total", "Sum", &[]);

    // Assert
    for (path, (name, bytes)) in paths.iter().zip(contents) {
        assert_eq!(fs::read(path).expect("the file is there"), bytes, "{name}");
    }
    assert!(!files.path("Shop/App/gone.txt").exists());
    assert_eq!((found_files(&results), &results["counts"]["replacements"]), (vec!["good.txt".to_owned()], &json!(1)), "{results}");
}

/// Covers FINDFILES-057: a file that the solution reaches by several paths, listed by two projects or through a link to its folder, is changed once. Where it
/// is open, that happens in the editor and not on disk. The new text holds the old one, so a second time would show.
#[test]
fn replace_all_when_a_file_is_reached_by_several_paths_should_change_it_once() {
    for is_open in [false, true] {
        // Arrange
        let mut files = SolutionOnDisk::new();
        let shared = files.write("Outside/Shared.txt", "Total\n");
        let linked = files.write("Shop/App/Real/Cart.txt", "Total\n");
        files.link_folder("Shop/App/Again", "Shop/App/Real");
        files.add_project("App", &["Outside/Shared.txt", "Shop/App/Again/Cart.txt", "Shop/App/Real/Cart.txt"]);
        files.add_project("Library", &["Outside/Shared.txt"]);
        let shell = FindShell::new(&files).expect("the shell can be set up");
        if is_open {
            shell.open(&shared);
            shell.open(&linked);
        }

        // Act
        shell.replace("Total", "Total Total", &[]);

        // Assert
        for path in [&shared, &linked] {
            assert_eq!(shell.text_of(path), "Total Total\n", "{}, open: {is_open}", path.display());
            assert_eq!(on_disk(path), if is_open { "Total\n" } else { "Total Total\n" }, "{} on disk, open: {is_open}", path.display());
        }
    }
}

/// Covers FINDFILES-057: a file that would be larger than 64 MB afterwards is left and named, and the others are replaced.
#[test]
fn replace_all_when_a_file_would_become_too_large_should_leave_and_name_it() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let contents = "a".repeat(7_000);
    let large = files.write("Shop/App/Large.txt", &contents);
    let small = files.write("Shop/App/Small.txt", "a");
    files.add_project("App", &["Shop/App/Large.txt", "Shop/App/Small.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.replace("a", &"b".repeat(10_000), &[]);

    // Assert
    let size = on_disk(&large).len();
    assert!(on_disk(&large) == contents, "the file was changed, it has {size} bytes");
    assert_eq!(on_disk(&small).len(), 10_000);
    let unwritten = results["unwrittenFiles"].as_array().cloned().unwrap_or_default();
    assert_eq!(unwritten.iter().map(file_name).collect::<Vec<_>>(), ["Large.txt"]);
}

/// Covers FINDFILES-004, FINDFILES-017 and FINDFILES-057: what makes no sense is refused with a reason before anything is read. A forgotten new text is refused
/// too, because it would delete every match.
#[test]
fn replace_all_when_an_argument_makes_no_sense_should_refuse_and_change_nothing() {
    // Arrange
    let (files, paths) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let long = "x".repeat(10_001);
    let cases: [(&str, &[(&str, &str)]); 6] = [
        ("no new text", &[("text", "Total")]),
        ("a new text that is too long", &[("text", "Total"), ("newText", &long)]),
        ("an option that is neither on nor off", &[("text", "Total"), ("newText", "Sum"), ("preserveCase", "perhaps")]),
        ("no text", &[("text", ""), ("newText", "Sum")]),
        ("an expression that is not valid", &[("text", "(Total"), ("newText", "Sum"), ("useRegularExpressions", "true")]),
        ("a place that does not exist", &[("text", "Total"), ("newText", "Sum"), ("lookIn", "the-moon")]),
    ];

    for (case, arguments) in cases {
        // Act
        let outcome = shell.run(REPLACE_ALL, arguments);

        // Assert
        let message = refusal(&outcome).unwrap_or_default();
        assert!(!message.is_empty() && message.len() < 1_000, "{case}: {outcome:?}");
        assert_eq!(paths.each_ref().map(|path| on_disk(path)), [BEFORE; 3], "{case}");
        assert_eq!(shell.results()["search"], Value::Null, "{case}");
    }
}

/// Covers FINDFILES-057: Refresh searches for the old text again and replaces nothing, so what the new text has of the old one stays as it is.
#[test]
fn refresh_when_the_results_are_of_a_replacement_should_only_search() {
    // Arrange
    let (files, paths) = three_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&paths[0]);
    shell.replace("Total", "Total Total", &[]);

    // Act
    let outcome = shell.run(REFRESH, &[]);

    // Assert
    let results = shell.results();
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(paths.each_ref().map(|path| shell.text_of(path)), ["one Total Total here\n"; 3]);
    assert_eq!(results["counts"], json!({ "matchingLines": 3, "matchingFiles": 3, "searchedFiles": 3, "unreadFiles": 0 }));
    assert!(items(&results).iter().all(|item| highlights(item) == [Some("Total"), Some("Total")]), "{results}");
}

/// Covers FINDFILES-033 and FINDFILES-054: several matches in a line are one row, and every one of them is replaced and counted.
#[test]
fn replace_all_when_there_are_many_files_should_count_every_replacement() {
    // Arrange
    let files = many_files(150);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.replace("Total", "Sum", &[]);

    // Assert
    let counts = &results["counts"];
    assert_eq!((&counts["replacements"], &counts["matchingLines"], &counts["matchingFiles"]), (&json!(450), &json!(300), &json!(150)), "{counts}");
    assert_eq!(places(&results)[..2], [("File000.txt".to_owned(), 1, 1), ("File000.txt".to_owned(), 3, 1)]);
    let folder = files.path("Shop/App");
    let left: Vec<String> = names_in(&folder).into_iter().filter(|name| on_disk(&folder.join(name)).contains("Total")).collect();
    assert_eq!(left, Vec::<String>::new());
}
