//! Integration tests for File types: which files a search leaves out, and which texts are kept (FINDFILES-013, FINDFILES-019, FINDFILES-070).

use std::fs;

use rustide_user_interface::SettingsRegistry;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_shell::{FIND_ALL, FIND_NEXT, FindShell, SEARCH, file_name, found_files, refusal, shop};

/// What File types holds before the user chose anything, and the first of the rows that its list always has (FINDFILES-019).
pub(crate) const DEFAULT_FILE_TYPES: &str = r"!*\bin\*;!*\obj\*;!*\.*\*";

/// The row for C# and web projects.
pub(crate) const WEB_FILE_TYPES: &str =
    concat!("*.cs;*.vb;*.resx;*.xsd;*.wsdl;*.htm;*.html;*.aspx;*.ascx;*.asmx;*.svc;*.asax;*.config;*.asp;*.asa;*.cshtml;", "*.vbhtml;*.razor;*.css;*.xml");

/// The row for C++.
pub(crate) const CPP_FILE_TYPES: &str = "*.ixx;*.cppm;*.c;*.cpp;*.cxx;*.cc;*.tli;*.tlh;*.h;*.hh;*.hpp;*.hxx;*.hh;*.inl;*.ipp;*.rc;*.resx;*.idl;*.asm;*.inc";

/// The settings in which the choices are kept.
const SETTINGS: [&str; 3] = ["find-in-files.file-types", "find-in-files.earlier-file-types", "find-in-files.include-miscellaneous-files"];

/// The files of the solution of [`typed_files`], by their names in the order of the alphabet.
const ALL_FILES: [&str; 7] = ["Cart.cs", "Copy.cs", "Item.Designer.cs", "Item.cs", "Made.cs", "Page.cshtml", "notes.TXT"];

/// Returns a solution whose project holds files of several kinds, all with the word `Total`, some of them in folders that the default leaves out.
fn typed_files() -> SolutionOnDisk {
    solution_of(&[
        "Shop/App/Cart.cs",
        "Shop/App/Models/Item.cs",
        "Shop/App/Models/Item.Designer.cs",
        "Shop/App/Page.cshtml",
        "Shop/App/notes.TXT",
        "Shop/App/bin/Copy.cs",
        "Shop/App/obj/Debug/Made.cs",
    ])
}

/// Returns a solution with one project of `names`, each a file with the word `Total`.
fn solution_of(names: &[&str]) -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    for name in names {
        files.write(name, "Total\n");
    }
    files.add_project("App", names);
    files
}

/// Covers FINDFILES-013 and FINDFILES-070: what is found, and the number of searched files, which is the same.
#[test]
fn find_all_when_file_types_are_given_should_search_only_the_files_that_fit() {
    let source = ["Cart.cs", "Copy.cs", "Item.Designer.cs", "Item.cs", "Made.cs"];
    let cases: [(&str, &[&str]); 18] = [
        (DEFAULT_FILE_TYPES, &["Cart.cs", "Item.Designer.cs", "Item.cs", "Page.cshtml", "notes.TXT"]),
        ("", &ALL_FILES),
        (" ; ;", &ALL_FILES),
        ("*", &ALL_FILES),
        ("*.cs", &source),
        ("*.CS", &source),
        ("*.txt", &["notes.TXT"]),
        (" *.txt ;; *.cshtml ;", &["Page.cshtml", "notes.TXT"]),
        (r"*.cs;!*\bin\*;!*\obj\*;!*\.*\*", &["Cart.cs", "Item.Designer.cs", "Item.cs"]),
        (r"!*\bin\*;*.cs;!*\.*\*;!*\obj\*", &["Cart.cs", "Item.Designer.cs", "Item.cs"]),
        ("!*.cs", &["Page.cshtml", "notes.TXT"]),
        ("*.cs;!*.designer.cs;!made.cs", &["Cart.cs", "Copy.cs", "Item.cs"]),
        ("cart.cs", &["Cart.cs"]),
        ("?art.cs;?.TXT", &["Cart.cs"]),
        (r"*\models\*", &["Item.Designer.cs", "Item.cs"]),
        ("*/Models/Item.cs", &["Item.cs"]),
        (r"\App\*.cshtml", &["Page.cshtml"]),
        ("*.none", &[]),
    ];
    // Arrange
    let files = typed_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");

    for (file_types, expected) in cases {
        // Act
        let results = shell.find("Total", &[("fileTypes", file_types)]);

        // Assert
        assert_eq!(found_files(&results), expected, "{file_types}");
        assert_eq!((&results["counts"]["searchedFiles"], &results["counts"]["unreadFiles"]), (&json!(expected.len()), &json!(0)), "{file_types}");
        assert_eq!(results["search"]["fileTypes"], file_types);
    }
}

/// Covers FINDFILES-070: the signs of a regular expression stand for themselves in a pattern.
#[test]
fn find_all_when_a_file_name_has_odd_signs_should_take_the_pattern_as_it_is_written() {
    // Arrange
    let names = ["Cart(1).cs", "CartX.cs", "[ab].cs", "a.cs", "a+b.cs", "aab.cs", "a$.cs", "x^{2}.cs", "\u{e4}pfel.cs"];
    let files = solution_of(&names.map(|name| format!("Shop/App/{name}")).each_ref().map(String::as_str));
    let shell = FindShell::new(&files).expect("the shell can be set up");

    for name in names {
        // Act
        let results = shell.find("Total", &[("fileTypes", name)]);

        // Assert
        assert_eq!(found_files(&results), [name]);
    }
}

/// Covers FINDFILES-018 and FINDFILES-070: of a file that a project names outside the searched folder only the name is compared.
#[test]
fn find_all_when_a_file_lies_outside_the_folder_should_compare_only_its_name() {
    // Arrange
    let files = solution_of(&["Shop/App/Cart.cs", "Outside/bin/Shared.cs"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    for (file_types, expected) in [(DEFAULT_FILE_TYPES, &["Cart.cs", "Shared.cs"][..]), ("shared.*", &["Shared.cs"]), (r"*\outside\*", &[]), ("!*.cs", &[])] {
        // Act
        let results = shell.find("Total", &[("fileTypes", file_types)]);

        // Assert
        assert_eq!(found_files(&results), expected, "{file_types}");
    }
}

/// Covers FINDFILES-070: a pattern that begins with a drive is compared with the whole path, so a path copied from elsewhere works.
#[cfg(windows)]
#[test]
fn find_all_when_a_pattern_begins_with_a_drive_should_compare_the_whole_path() {
    // Arrange
    let files = typed_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let folder = files.path("Shop/App").to_string_lossy().into_owned();
    let cases = [
        (format!(r"{folder}\Models\*"), &["Item.Designer.cs", "Item.cs"][..]),
        (format!(r"{folder}\*\Item.cs").to_uppercase(), &["Item.cs"]),
        (format!(r"*.cshtml;*.txt;!{folder}\notes.*"), &["Page.cshtml"]),
        (r"Q:\Models\*".to_owned(), &[]),
    ];

    for (file_types, expected) in cases {
        // Act
        let results = shell.find("Total", &[("fileTypes", &file_types)]);

        // Assert
        assert_eq!(found_files(&results), expected, "{file_types}");
    }
}

/// Covers FINDFILES-070: Current document is searched whatever its type, and the other places follow the patterns, each from its own folder on.
#[test]
fn find_all_when_another_place_is_searched_should_follow_the_types_except_in_the_current_document() {
    // Arrange
    let files = typed_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    for name in ["notes.TXT", "bin/Copy.cs", "Cart.cs"] {
        shell.open(&files.path(&format!("Shop/App/{name}")));
    }
    let cases: [(&str, &str, &[&str]); 7] = [
        ("current-document", "*.txt", &["Cart.cs"]),
        ("current-document", "!*", &["Cart.cs"]),
        ("all-open-documents", "*.txt", &["notes.TXT"]),
        ("current-project", "*.cshtml;*.txt", &["Page.cshtml", "notes.TXT"]),
        ("current-directory", "*.cshtml;*.txt", &["Page.cshtml", "notes.TXT"]),
        ("current-directory", r"*.cs;!*\bin\*", &["Cart.cs", "Item.Designer.cs", "Item.cs", "Made.cs"]),
        ("current-directory", r"\Models\*", &["Item.Designer.cs", "Item.cs"]),
    ];

    for (look_in, file_types, expected) in cases {
        // Act
        let results = shell.find("Total", &[("lookIn", look_in), ("fileTypes", file_types)]);

        // Assert
        assert_eq!(found_files(&results), expected, "{look_in}, {file_types}");
    }
}

/// Covers FINDFILES-012 and FINDFILES-070: an empty box finds what the default leaves out, but still nothing in hidden folders.
#[test]
fn find_all_when_the_box_is_empty_should_still_leave_hidden_folders_out() {
    // Arrange
    let files = typed_files();
    let hidden = files.add_hidden_folder("Shop/App");
    files.write(&format!("{hidden}/Secret.cs"), "Total\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/App/Cart.cs"));

    // Act
    let results = shell.find("Total", &[("lookIn", "current-directory"), ("fileTypes", "")]);

    // Assert
    let names = found_files(&results);
    assert!(names.contains(&"Copy.cs".to_owned()) && names.contains(&"Made.cs".to_owned()), "{names:?}");
    assert!(!names.contains(&"Secret.cs".to_owned()), "{names:?}");
}

/// Covers FINDFILES-023 and FINDFILES-070: Find Next goes only through files of these types, and its choice is kept as that of Find All is.
#[test]
fn find_next_when_file_types_are_given_should_skip_the_other_files() {
    // Arrange
    let files = typed_files();
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let visited = [0, 1, 2].map(|_| {
        shell.run(FIND_NEXT, &[("text", "Total"), ("lookIn", "entire-solution"), ("fileTypes", "*.cshtml;*.txt")]);
        file_name(&shell.active_document())
    });

    // Assert
    assert_eq!(visited[0], visited[2], "{visited:?}");
    assert!(visited.contains(&"notes.TXT".to_owned()) && visited.contains(&"Page.cshtml".to_owned()), "{visited:?}");
    assert_eq!(shell.state(SEARCH)["fileTypes"], "*.cshtml;*.txt");
}

/// Covers FINDFILES-019 and FINDFILES-070: the texts that were searched with, the latest first, then always the three rows, and none of them twice.
#[test]
fn find_all_when_types_were_typed_should_list_them_before_the_three_rows() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let listed = || {
        let choices = shell.state(SEARCH)["fileTypeChoices"].clone();
        let rows = choices.as_array().cloned().unwrap_or_default();
        rows.into_iter().map(|row| (row["text"].as_str().unwrap_or_default().to_owned(), row["isChosen"] == true)).collect::<Vec<_>>()
    };
    let row = |text: &str, is_chosen: bool| (text.to_owned(), is_chosen);
    let at_first = listed();

    // Act
    for file_types in ["*.cs", "*.md", WEB_FILE_TYPES, "*.cs", ""] {
        shell.find("Total", &[("fileTypes", file_types)]);
    }
    let after_an_empty_one = listed();
    shell.find("Total", &[("fileTypes", "*.md")]);

    // Assert
    let rows = |chosen: Option<&str>, typed: &[&str]| {
        typed.iter().chain(&[DEFAULT_FILE_TYPES, WEB_FILE_TYPES, CPP_FILE_TYPES]).map(|text| row(text, chosen == Some(*text))).collect::<Vec<_>>()
    };
    assert_eq!(at_first, rows(Some(DEFAULT_FILE_TYPES), &[]));
    assert_eq!(after_an_empty_one, rows(None, &["*.cs", "*.md"]));
    assert_eq!(listed(), rows(Some("*.md"), &["*.md", "*.cs"]));
}

/// Covers FINDFILES-070: the last 20 texts are kept, each once.
#[test]
fn find_all_when_many_types_were_typed_should_keep_the_last_twenty() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    for index in 0..25 {
        shell.find("Total", &[("fileTypes", &format!("*.{index}"))]);
    }

    // Assert
    let expected: Vec<String> = (5..25).rev().map(|index| format!("*.{index}")).collect();
    assert_eq!(shell.state(SEARCH)["earlierFileTypes"], json!(expected));
    assert_eq!(shell.state(SEARCH)["fileTypeChoices"].as_array().map(Vec::len), Some(23));
}

/// Covers FINDFILES-007 and FINDFILES-078: the choices are kept in settings of their own, which the next Rustide starts with.
#[test]
fn find_all_when_rustide_is_started_again_should_have_the_same_file_types() {
    // Arrange
    let files = shop();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let shell = FindShell::with_settings(Some(folder.path()), 0).expect("the shell can be set up");
    shell.open_solution(&files);
    let choices = |of: &FindShell| ["fileTypes", "earlierFileTypes", "includeMiscellaneousFiles"].map(|name| of.state(SEARCH)[name].clone());
    let at_first = choices(&shell);
    shell.find("Total", &[("fileTypes", "*.cs"), ("includeMiscellaneousFiles", "false")]);
    drop(shell);

    // Act
    let restarted = FindShell::with_settings(Some(folder.path()), 1).expect("the shell can be set up");

    // Assert
    assert_eq!(at_first, [json!(DEFAULT_FILE_TYPES), json!([]), json!(true)]);
    assert_eq!(choices(&restarted), [json!("*.cs"), json!(["*.cs"]), json!(false)]);
    restarted.open_solution(&files);
    assert_eq!(found_files(&restarted.find("Total", &[])), ["Cart.cs", "Item.cs", "Price.cs", "Shared.cs"]);
    let registered = restarted.context.read(SettingsRegistry::settings);
    for name in SETTINGS {
        assert!(registered.iter().any(|(known, description)| *known == name && !description.trim().is_empty()), "{name}");
    }
}

/// Covers ADR 0004: a settings file that somebody edited does not bring nonsense into the search.
#[test]
fn find_all_when_the_kept_file_types_make_no_sense_should_use_the_default() {
    // Arrange
    let files = shop();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let nonsense = json!({ SETTINGS[0]: 3, SETTINGS[1]: ["", "*.a", "*.a", "*.b"], SETTINGS[2]: "perhaps" });
    fs::write(folder.path().join("settings.json"), nonsense.to_string()).expect("the file can be written");

    // Act
    let shell = FindShell::with_settings(Some(folder.path()), 0).expect("the shell can be set up");

    // Assert
    let state = shell.state(SEARCH);
    assert_eq!([&state["fileTypes"], &state["includeMiscellaneousFiles"]], [&json!(DEFAULT_FILE_TYPES), &json!(true)], "{state}");
    assert_eq!(state["earlierFileTypes"], json!(["*.a", "*.b"]));
    shell.open_solution(&files);
    assert_eq!(shell.find("Total", &[])["resultCount"], 6);
}

/// Covers FINDFILES-070 and AGENTS.md rule 46: patterns that could match in endless ways come to an end, and a text that is too long is refused.
#[test]
fn find_all_when_the_file_types_are_hostile_should_end_or_refuse() {
    // Arrange
    let long_name = format!("Shop/App/{}.cs", "a".repeat(120));
    let files = solution_of(&[&long_name]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let (endless, many) = (format!("{}b", "*a".repeat(100)), "*a*a*a*b;".repeat(1_000));

    // Act
    let counts = [&endless, &many].map(|file_types| shell.find("Total", &[("fileTypes", file_types)])["resultCount"].clone());
    let refused = shell.run(FIND_ALL, &[("text", "Total"), ("fileTypes", &"*".repeat(10_001))]);

    // Assert
    assert_eq!(counts, [json!(0), json!(0)]);
    assert!(refusal(&refused).is_some_and(|reason| !reason.is_empty()), "{refused:?}");
    assert_ne!(shell.state(SEARCH)["fileTypes"], Value::from("*".repeat(10_001)));
}
