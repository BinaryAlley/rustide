//! Integration tests for where Find in Files searches: the places of FINDFILES-010, the texts of FINDFILES-011 and what FINDFILES-012 leaves out.

use std::fs;

use rustide_platform::{
    SavesFolder,
    fixtures::{SaveStep, start_whole_file, start_whole_file_through},
};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::json;

use crate::find_shell::{FIND_ALL, FindShell, RESULTS, SEARCH, file_name, found_files, refusal, shop};

/// Covers FINDFILES-010. A file that two projects hold is searched once.
#[test]
fn find_all_when_a_place_is_chosen_should_search_the_files_of_that_place_and_no_others() {
    let cases = [
        ("entire-solution", &["Shop/Library/Open.txt", "Shop/App/Cart.cs"][..], &["Cart.cs", "Item.cs", "Open.txt", "Price.cs", "Shared.cs", "readme.md"][..]),
        ("current-project", &["Shop/Library/Open.txt", "Shop/App/Cart.cs"], &["Cart.cs", "Item.cs", "Shared.cs"]),
        ("current-project", &["Shop/App/Cart.cs", "Shop/Library/Open.txt"], &["Open.txt", "Price.cs", "Shared.cs"]),
        ("current-directory", &["Shop/Library/Open.txt", "Shop/App/Cart.cs"], &["Cart.cs", "Item.cs", "Unlisted.txt"]),
        ("current-directory", &["Shop/App/Cart.cs", "Outside/Loose.txt"], &["Loose.txt", "Shared.cs"]),
        ("all-open-documents", &["Outside/Loose.txt", "Shop/App/Unlisted.txt", "Shop/App/Cart.cs"], &["Cart.cs", "Loose.txt", "Unlisted.txt"]),
        ("current-document", &["Shop/App/Cart.cs", "Outside/Loose.txt"], &["Loose.txt"]),
    ];

    for (look_in, opened, expected) in cases {
        // Arrange
        let files = shop();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        for file in opened {
            shell.open(&files.path(file));
        }

        // Act
        let results = shell.find("Total", &[("lookIn", look_in)]);

        // Assert
        assert_eq!(found_files(&results), expected, "{look_in} with {opened:?}: {results}");
        assert_eq!(results["search"]["lookIn"], look_in, "{look_in}: {results}");
        assert_eq!(results["counts"]["matchingFiles"], expected.len(), "{look_in} with {opened:?}: {results}");
        assert_eq!(results["counts"]["unreadFiles"], 0, "{look_in} with {opened:?}: {results}");
    }
}

/// Covers FINDFILES-031: the files that were searched count, whether they match or not.
#[test]
fn find_all_when_some_files_do_not_match_should_count_all_that_were_searched() {
    // Arrange
    let files = shop();
    files.write("Shop/docs/empty.txt", "");
    files.write("Shop/docs/other.txt", "nothing to see\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/docs/readme.md"));

    // Act
    let results = shell.find("Total", &[("lookIn", "current-directory")]);

    // Assert
    assert_eq!(results["counts"], json!({ "matchingLines": 1, "matchingFiles": 1, "searchedFiles": 3, "unreadFiles": 0 }), "{results}");
}

/// Covers FINDFILES-010 and the edge case without a solution.
#[test]
fn find_all_when_the_place_is_not_there_should_refuse_and_search_nothing() {
    // Arrange
    let files = shop();
    let shell = FindShell::with_settings(None, 0).expect("the shell can be set up");
    let offered = shell.state(SEARCH)["lookInChoices"].clone();
    let cases = [
        ("no solution is open", "entire-solution", false),
        ("no solution is open", "current-project", false),
        ("no document is open", "current-project", true),
        ("no document is open", "current-document", true),
        ("there is no such place", "the-moon", true),
        ("there is no such place", "", true),
    ];

    for (case, look_in, has_solution) in cases {
        if has_solution {
            shell.open_solution(&files);
        }

        // Act
        let outcome = shell.run(FIND_ALL, &[("text", "Total"), ("lookIn", look_in)]);

        // Assert
        assert!(refusal(&outcome).is_some_and(|message| !message.trim().is_empty()), "{case}, {look_in}: {outcome:?}");
        assert_eq!(shell.results()["search"], json!(null), "{case}, {look_in}: {}", shell.state(RESULTS));
    }
    let places: Vec<(&str, bool)> = offered
        .as_array()
        .map_or_else(Vec::new, |all| all.iter().map(|place| (place["id"].as_str().unwrap_or_default(), place["isAvailable"] == true)).collect());
    let ids: Vec<&str> = places.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, ["entire-solution", "current-project", "current-directory", "all-open-documents", "current-document"], "{offered}");
    assert!(places.iter().take(2).all(|(_, is_available)| !is_available), "nothing is open: {offered}");
}

/// Covers FINDFILES-010: a document that belongs to no project has no current project.
#[test]
fn find_all_when_the_active_document_is_in_no_project_should_refuse_the_current_project() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Outside/Loose.txt"));

    // Act
    let outcome = shell.run(FIND_ALL, &[("text", "Total"), ("lookIn", "current-project")]);

    // Assert
    assert!(refusal(&outcome).is_some(), "{outcome:?}");
    assert_eq!(shell.results()["search"], json!(null));
}

/// Covers FINDFILES-010: the list of places names the current directory, and offers what is there.
#[test]
fn find_all_when_a_document_is_active_should_offer_every_place_with_the_path_of_its_folder() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    shell.open(&files.path("Shop/App/Cart.cs"));

    // Assert
    let choices = shell.state(SEARCH)["lookInChoices"].clone();
    let folder = files.path("Shop/App").display().to_string();
    let expected = ["Entire solution", "Current project", &format!("Current directory ({folder})"), "All open documents", "Current document"];
    for (position, label) in expected.into_iter().enumerate() {
        assert_eq!(choices[position]["label"], label, "{choices}");
        assert_eq!(choices[position]["isAvailable"], true, "{label}: {choices}");
    }
}

/// Covers the edge case without a solution: the current directory is the last folder used.
#[test]
fn find_all_when_no_document_is_open_any_more_should_search_the_last_directory_again() {
    // Arrange
    let files = shop();
    let shell = FindShell::with_settings(None, 0).expect("the shell can be set up");
    shell.open(&files.path("Shop/App/Cart.cs"));
    shell.find("Total", &[("lookIn", "current-directory")]);
    shell.run("window.close-document", &[]);

    // Act
    let results = shell.find("here", &[("lookIn", "current-directory")]);

    // Assert
    assert_eq!(found_files(&results), ["Cart.cs", "Item.cs", "Unlisted.txt"], "{results}");
}

/// Covers FINDFILES-011: whatever place is searched, an open document is searched with its unsaved changes, and its file is left alone.
#[test]
fn find_all_when_a_document_has_unsaved_changes_should_search_its_text_in_the_editor() {
    for look_in in ["entire-solution", "current-project", "current-directory", "all-open-documents", "current-document"] {
        // Arrange
        let files = shop();
        let path = files.path("Shop/App/Cart.cs");
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&path);
        shell.edit(&path, (0, "one Total".len()), "a\nfresh Sum");

        // Act
        let fresh = shell.find("fresh", &[("lookIn", look_in)]);
        let old = shell.find("Total", &[("lookIn", look_in)]);

        // Assert
        assert_eq!(found_files(&fresh), ["Cart.cs"], "{look_in}: {fresh}");
        assert_eq!((&fresh["results"][0]["line"], &fresh["results"][0]["column"]), (&json!(2), &json!(1)), "{look_in}: {fresh}");
        assert!(!found_files(&old).contains(&"Cart.cs".to_owned()), "{look_in}: {old}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("one Total here\n"), "{look_in}");
    }
}

/// Covers FINDFILES-012 and the default file types of FINDFILES-003: what is left out is not counted either.
#[test]
fn find_all_when_folders_are_hidden_or_hold_build_output_should_leave_their_files_out() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let hidden = files.add_hidden_folder("Shop/App");
    let left_out = ["Shop/App/bin/Debug/Copy.cs", "Shop/App/obj/Made.cs", "Shop/App/.cache/Old.cs", "Shop/App/Models/obj/Deep.cs"];
    for file in left_out.into_iter().chain(["Shop/App/Cart.cs", "Shop/App/Models/Item.cs", "Shop/App/cabin/object.cs"]) {
        files.write(file, "Total\n");
    }
    files.write(&format!("{hidden}/Secret.cs"), "Total\n");
    files.write(&format!("{hidden}/deeper/Secret.cs"), "Total\n");
    files
        .add_project("App", &["Shop/App/Cart.cs", "Shop/App/Models/Item.cs", "Shop/App/cabin/object.cs", "Shop/App/obj/Made.cs", "Shop/App/bin/Debug/Copy.cs"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/App/Cart.cs"));

    for (look_in, searched_count) in [("current-directory", 4), ("current-project", 3), ("entire-solution", 3)] {
        // Act
        let results = shell.find("Total", &[("lookIn", look_in)]);

        // Assert
        assert_eq!(found_files(&results), ["Cart.cs", "Item.cs", "object.cs"], "{look_in}: {results}");
        // The folder also holds the project file, which does not match.
        assert_eq!(results["counts"]["searchedFiles"], searched_count, "{look_in}: {results}");
        assert_eq!(results["counts"]["unreadFiles"], 0, "{look_in}: {results}");
    }
}

/// Covers FINDFILES-018: project and solution files are no files of the solution, but files of their folder like any other.
#[test]
fn find_all_when_project_and_solution_files_match_should_find_them_only_in_the_current_directory() {
    // Arrange
    let files = shop();
    files.write("Shop/notes.txt", "Total\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    for file in ["Shop/Shop.slnx", "Shop/App/App.csproj", "Shop/Library/Library.csproj"] {
        files.write(file, "<!-- Total -->\n");
    }
    let cases = [
        ("entire-solution", "Shop/App/Cart.cs", &["Cart.cs", "Item.cs", "Open.txt", "Price.cs", "Shared.cs", "readme.md"][..]),
        ("current-project", "Shop/App/Cart.cs", &["Cart.cs", "Item.cs", "Shared.cs"]),
        (
            "current-directory",
            "Shop/notes.txt",
            &["App.csproj", "Cart.cs", "Item.cs", "Library.csproj", "Open.txt", "Price.cs", "Shop.slnx", "Unlisted.txt", "notes.txt", "readme.md"],
        ),
    ];

    for (look_in, active, expected) in cases {
        shell.open(&files.path(active));

        // Act
        let results = shell.find("Total", &[("lookIn", look_in)]);

        // Assert
        assert_eq!(found_files(&results), expected, "{look_in}: {results}");
        assert_eq!(results["counts"]["searchedFiles"], expected.len(), "{look_in}: {results}");
    }
}

/// Covers FINDFILES-018: only the path below the searched folder decides what is left out, not where that folder lies.
#[test]
fn find_all_when_the_solution_lies_below_a_folder_with_such_a_name_should_search_it_all_the_same() {
    for parents in ["bin", "obj", ".work", ".work/bin/Debug"] {
        // Arrange
        let mut files = SolutionOnDisk::below(parents);
        let listed = ["Shop/App/Cart.cs", "Shop/App/Models/Item.cs", "Shop/App/bin/Copy.cs", "Shop/App/.cache/Old.cs"];
        for file in listed {
            files.write(file, "Total\n");
        }
        files.add_project("App", &listed);
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&files.path("Shop/App/Cart.cs"));

        for look_in in ["entire-solution", "current-project", "current-directory"] {
            // Act
            let results = shell.find("Total", &[("lookIn", look_in)]);

            // Assert
            assert_eq!(found_files(&results), ["Cart.cs", "Item.cs"], "{look_in} below {parents}: {results}");
        }
    }
}

/// Covers FINDFILES-018: a text that does not fit its encoding was not searched, wherever the fault is, and the user learns why.
#[test]
fn find_all_when_a_text_does_not_fit_its_encoding_should_count_it_as_unread_with_the_reason() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.txt", "Total\n");
    files.write("Shop/App/Late.txt", ["Total\n".repeat(50_000).as_bytes(), b"caf\xE9\n"].concat());
    files.write("Shop/App/Marked.txt", b"\xEF\xBB\xBFcaf\xE9 Total\n");
    files.write("Shop/App/Torn.txt", b"Total \xE2\x82");
    files.add_project("App", &["Shop/App/Cart.txt", "Shop/App/Late.txt", "Shop/App/Marked.txt", "Shop/App/Torn.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.find("Total", &[]);

    // Assert
    assert_eq!(found_files(&results), ["Cart.txt"], "{}", results["counts"]);
    assert_eq!(results["counts"], json!({ "matchingLines": 1, "matchingFiles": 1, "searchedFiles": 1, "unreadFiles": 3 }));
    let unread = results["unreadFiles"].as_array().cloned().unwrap_or_default();
    assert_eq!(unread.iter().map(file_name).collect::<Vec<_>>(), ["Late.txt", "Marked.txt", "Torn.txt"]);
    assert!(unread.iter().all(|file| file["reason"].as_str().is_some_and(|reason| !reason.trim().is_empty())), "{unread:?}");
}

/// Covers FINDFILES-018: a file on another computer counts as unread because it is there, not because opening it failed, which would mean that the search had
/// asked for it. The address is that of this computer, so that not even a search that does ask leaves it.
#[test]
fn find_all_when_a_project_names_a_file_on_another_computer_should_count_it_as_unread_and_not_touch_it() {
    if !cfg!(windows) {
        // Only Windows has paths that name a computer.
        return;
    }
    // Arrange
    let remote = r"\\127.0.0.1\no-such-share-of-rustide\Remote.cs";
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "Total\n");
    files.add_project("App", &["Shop/App/Cart.cs", remote]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/App/Cart.cs"));

    for look_in in ["entire-solution", "current-project"] {
        // Act
        let results = shell.find("Total", &[("lookIn", look_in)]);

        // Assert
        assert_eq!(found_files(&results), ["Cart.cs"], "{look_in}: {results}");
        assert_eq!(results["counts"]["unreadFiles"], 1, "{look_in}: {results}");
        assert_eq!(results["unreadFiles"][0]["path"], remote, "{look_in}: {results}");
        assert!(results["unreadFiles"][0]["reason"].as_str().is_some_and(|reason| reason.contains("another computer")), "{look_in}: {results}");
    }
}

/// Covers FINDFILES-012: a binary file is left out. A text the editor cannot read is not passed over in silence, since it was not searched (AGENTS.md rule 30).
#[test]
fn find_all_when_files_hold_no_text_should_leave_binary_files_out_and_name_those_it_cannot_read() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.txt", "Total\n");
    files.write("Shop/App/Picture.png", [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\xff\xfe"[..], b"Total", &[0; 64], &[0xC3, 0x28]].concat());
    files.write("Shop/App/Old.txt", b"caf\xE9 Total\n");
    files.add_project("App", &["Shop/App/Cart.txt", "Shop/App/Old.txt", "Shop/App/Picture.png"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.find("Total", &[]);

    // Assert
    assert_eq!(found_files(&results), ["Cart.txt"], "{results}");
    assert_eq!(results["counts"], json!({ "matchingLines": 1, "matchingFiles": 1, "searchedFiles": 1, "unreadFiles": 1 }), "{results}");
    let unread: Vec<String> = results["unreadFiles"].as_array().map_or_else(Vec::new, |all| all.iter().map(file_name).collect());
    assert_eq!(unread, ["Old.txt"], "{results}");
}

/// Covers FILECMD-042: the text of a save that was cut off, which waits for the user's decision, is no file of its own for a search.
#[test]
fn find_all_when_an_unfinished_save_stays_should_not_search_its_temporary_file() {
    // Arrange
    let files = shop();
    let path = files.path("Shop/App/Cart.cs");
    let temporaries: Vec<_> = [SaveStep::PartlyWritten, SaveStep::MarkedComplete]
        .into_iter()
        .map(|step| start_whole_file(&path, b"Total, and Total again\n", step).map(|held| held.temporary_path().to_path_buf()))
        .collect::<Result<_, _>>()
        .expect("the saves start");
    files.write("Shop/App/Cart.cs", "somebody else's Total\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&path);

    // Act
    let results = shell.find("Total", &[("lookIn", "current-directory")]);

    // Assert
    assert!(temporaries.iter().all(|temporary| temporary.exists()), "{temporaries:?}");
    assert_eq!(found_files(&results), ["Cart.cs", "Item.cs", "Unlisted.txt"], "{results}");
    assert_eq!(results["counts"]["unreadFiles"], 0, "{results}");
}

/// Covers FILECMD-044 and SOLSTATE-002: what lies in `.rt` is not searched, not even from the folder above it and with file types that leave nothing out.
#[test]
fn find_all_when_saves_are_in_the_folder_for_them_should_not_search_them() {
    // Arrange
    let files = shop();
    let path = files.path("Shop/App/Cart.cs");
    let root = files.solution_folder();
    let saves = SavesFolder::new(&root, &root.join(".rt").join("saves"));
    let held = start_whole_file_through(&saves, &path, b"Total, and Total again\n", SaveStep::MarkedComplete).expect("the save starts");
    files.write("Shop/App/.rt/saves/notes.txt", "Total\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&path);

    for look_in in ["current-directory", "entire-solution"] {
        // Act
        let results = shell.find("Total", &[("lookIn", look_in), ("fileTypes", "*.*")]);

        // Assert
        let found = found_files(&results);
        assert!(found.contains(&"Cart.cs".to_owned()), "{look_in}: {results}");
        assert!(!found.iter().any(|name| name == "notes.txt" || name.starts_with(".rustide-save")), "{look_in}: {results}");
    }
    assert!(held.temporary_path().starts_with(saves.path()), "{held:?}");
}
