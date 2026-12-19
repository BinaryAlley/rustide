//! Hostile-input tests for [`rustide_find_in_files::FindInFiles`]: texts, expressions, files and folders that no well-behaved caller produces.

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_shell::{FIND_ALL, FindShell, GO_TO_RESULT, found_files, highlights, ids, items, places, refusal, shop};

/// Searches with a regular expression.
const EXPRESSION: (&str, &str) = ("useRegularExpressions", "true");

/// Covers FINDFILES-015: expressions that an engine which tries every way to match would run for longer than anybody lives.
#[test]
fn find_all_when_an_expression_can_match_in_endless_ways_should_come_to_an_end() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.txt", format!("{}!\nTotal", "a".repeat(20_000)));
    files.add_project("App", &["Shop/App/Cart.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    for text in ["^(a+)+$", "^(a|a)*$", "^(a|aa)+$", "^(.*a){12}$", "^(([a-z])+.)+[A-Z]([a-z])+$", "^(a?){40}(a){40}$"] {
        // Act
        let results = shell.find(&format!("{text}|^Total$"), &[EXPRESSION]);

        // Assert
        assert_eq!(places(&results), [("Cart.txt".to_owned(), 2, 1)], "{text}");
    }
}

/// Covers FINDFILES-017: an expression that would take all memory is refused, and one that is nested too deeply does not end the program.
#[test]
fn find_all_when_an_expression_is_too_large_should_refuse_it_and_search_nothing() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let nested = format!("{}a{}", "(".repeat(100_000), ")".repeat(100_000));
    let cases = [("repeated repetitions", r"((((\w{100}){100}){100}){100})"), ("a large count", "a{4294967295}"), ("deep nesting", nested.as_str())];

    for (case, text) in cases {
        // Act
        let outcome = shell.run(FIND_ALL, &[("text", text), EXPRESSION]);

        // Assert
        let message = refusal(&outcome).unwrap_or_default();
        assert!(!message.is_empty(), "{case} was not refused");
        assert!(message.len() < 1_000, "{case}: the message has {} bytes", message.len());
        assert_eq!(shell.results()["search"], Value::Null, "{case}");
    }
}

/// A file that is one line of 100 MB: the place is right, and what is shown of the line is small.
#[test]
fn find_all_when_a_file_is_one_line_of_a_hundred_megabytes_should_find_the_text_and_show_a_small_part() {
    // Arrange
    let length = 100_000_000;
    let mut contents = vec![b'x'; length];
    contents.extend_from_slice(b"Total");
    contents.extend_from_slice(&vec![b'y'; 1_000]);
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Wide.txt", &contents);
    drop(contents);
    files.add_project("App", &["Shop/App/Wide.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.find("Total", &[]);

    // Assert
    assert_eq!(items(&results).len(), 1);
    let item = &items(&results)[0];
    assert_eq!((&item["line"], &item["column"], &item["isCut"]), (&json!(1), &json!(length + 1), &json!(true)));
    assert_eq!(highlights(item), [Some("Total")]);
    assert!(item["text"].as_str().is_some_and(|text| text.len() <= 10_000));
}

/// Covers FINDFILES-018: a folder that links to a folder around it is not followed, so the search ends and finds each file once.
#[test]
fn find_all_when_links_form_a_circle_should_find_each_file_once() {
    // Arrange
    let files = shop();
    files.write("Shop/App/Models/Deep/Last.cs", "Total\n");
    files.link_folder("Shop/App/Models/Deep/Around", "Shop/App");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/App/Cart.cs"));

    // Act
    let results = shell.find("Total", &[("lookIn", "current-directory")]);

    // Assert
    assert_eq!(found_files(&results), ["Cart.cs", "Item.cs", "Last.cs", "Unlisted.txt"], "{results}");
    assert_eq!(results["counts"]["matchingFiles"], 4, "{results}");
}

/// A file whose name is not valid text, which some other program made: it is found, and going to the result opens that very file.
#[test]
fn find_all_when_a_file_name_is_not_valid_text_should_find_the_file_and_open_it() {
    // Arrange
    let files = shop();
    let Some(odd) = files.write_with_invalid_name("Shop/App", "odd Total") else { return };
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/App/Cart.cs"));
    let results = shell.find("odd Total", &[("lookIn", "current-directory")]);

    // Act
    let outcome = shell.run(GO_TO_RESULT, &[("result", &ids(&results).concat())]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed, "{results}");
    assert_eq!(items(&results)[0]["path"], json!(odd.display().to_string()));
    assert_eq!(shell.active_document()["text"], "odd Total");
}

/// Texts that no keyboard types: each ends in a result or a refusal, and the next search works.
#[test]
fn find_all_when_the_text_is_odd_should_find_it_or_refuse_it() {
    // Arrange
    let long = "long Total ".repeat(100_000);
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.txt", format!("a\0b e\u{301} \u{feff}x \u{1f980}\n{long}\nTotal\n"));
    files.add_project("App", &["Shop/App/Cart.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let cases = [("a NUL character", "a\0b"), ("a combining character", "\u{301}"), ("a byte order mark", "\u{feff}x"), ("a megabyte of text", long.as_str())];

    for (case, text) in cases {
        // Act
        let outcome = shell.run(FIND_ALL, &[("text", text)]);

        // Assert
        match &outcome {
            CommandOutcome::Started { .. } => assert_eq!(shell.results()["counts"]["matchingLines"], 1, "{case}"),
            CommandOutcome::Failed { message } => assert!(!message.is_empty() && message.len() < 1_000, "{case}: the message has {} bytes", message.len()),
            CommandOutcome::Completed | CommandOutcome::Asked { .. } | CommandOutcome::NotImplemented { .. } | CommandOutcome::Unknown => {
                panic!("{case}: unexpected outcome")
            }
        }
        assert_eq!(shell.find("^Total$", &[EXPRESSION])["counts"]["matchingLines"], 1, "{case}");
    }
}

/// Paths in a project file that point anywhere: none ends the search, and none is searched twice.
#[test]
fn find_all_when_a_project_lists_strange_paths_should_search_each_file_once() {
    // Arrange
    let mut files = shop();
    let long = format!("Shop/App/{}.cs", "long".repeat(2_000));
    files.add_project("Odd", &["Shop/Odd/../App/Cart.cs", "Shop/Odd/./../Odd/./Own.cs", "Shop/Odd/nul\0inside.cs", "Shop/docs", long.as_str()]);
    files.write("Shop/Odd/Own.cs", "Total\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.find("Total", &[]);

    // Assert
    assert_eq!(found_files(&results), ["Cart.cs", "Item.cs", "Open.txt", "Own.cs", "Price.cs", "Shared.cs", "readme.md"], "{results}");
    assert_eq!(results["counts"]["unreadFiles"], 3, "{results}");
}
