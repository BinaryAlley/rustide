//! Integration tests for [`FindInFiles`]: what it registers, and how its parts work at the same time.

use gpui::AppContext as _;
use rustide_commands::{CommandArguments, CommandError, CommandId, CommandOrigin, CommandOutcome};
use rustide_find_in_files::FindInFiles;
use rustide_platform::is_same_path;
use rustide_user_interface::{CommandDispatcher, DocumentWell, SolutionService};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::Value;

use crate::find_shell::{FIND_ALL, FIND_NEXT, FindShell, GO_TO_RESULT, SEARCH, ids, needle_in_the_last_file, places, shop, value_at};

/// A feature that is created twice would have two lists of results under one name.
#[test]
fn create_when_it_was_created_already_should_refuse() {
    // Arrange
    let shell = FindShell::with_settings(None, 0).expect("the shell can be set up");

    // Act
    let outcome = shell.context.update(|app| {
        let solution = app.new(|_| SolutionService::new(HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into())));
        let documents = app.new(|_| DocumentWell::new());
        FindInFiles::create(&solution, &documents, app).map(drop)
    });

    // Assert
    assert!(matches!(outcome, Err(CommandError::DuplicateId { .. })), "{outcome:?}");
}

/// Covers FINDFILES-023 and FINDFILES-039: results that are about to follow an edit still do when a find step comes between, and the step finds the text where
/// it is now.
#[test]
fn find_next_when_the_results_have_not_followed_an_edit_yet_should_not_keep_them_from_it() {
    // Arrange
    let files = shop();
    let path = files.path("Shop/App/Cart.cs");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&path);
    let before = shell.find("Total", &[("lookIn", "current-document")]);
    shell.edit(&path, (0, 0), "new\n");
    shell.context.run_until_parked();

    // Act
    shell.start(FIND_NEXT, &[]);
    let edited_meanwhile = shell.waits_for_a_time();
    shell.settle();

    // Assert
    assert!(edited_meanwhile, "the results wait before they follow");
    assert_eq!(places(&before), [("Cart.cs".to_owned(), 1, 5)]);
    assert_eq!(places(&shell.results()), [("Cart.cs".to_owned(), 2, 5)]);
    let step = shell.state(SEARCH);
    assert_eq!((value_at(&step, "/step/status"), value_at(&step, "/step/line")), (&"found".into(), &2.into()));
}

/// Closes the active document, whose changes are thrown away, without letting anything else go on.
fn throw_changes_away(shell: &FindShell) {
    shell.start("window.close-document", &[]);
    let question = value_at(&shell.state("shell.question"), "/id").to_string();
    shell.start("window.answer-question", &[("question", &question), ("answer", "dont-save")]);
}

/// Covers FINDFILES-039: changes that were there before the search began, and that it found text behind, are gone as well when they are thrown away.
#[test]
fn find_all_when_changes_from_before_the_search_are_thrown_away_should_lead_to_the_text_in_the_file() {
    for is_found_before in [true, false] {
        // Arrange
        let files = shop();
        let path = files.path("Shop/App/Cart.cs");
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&path);
        shell.edit(&path, (0, 0), "new\n");
        shell.settle();
        shell.edit(&path, (0, 0), "new\n");
        shell.start_finding("Total", &[("lookIn", "current-document")]);
        if is_found_before {
            shell.settle();
            assert_eq!(places(&shell.results()), [("Cart.cs".to_owned(), 3, 5)]);
        }

        // Act
        throw_changes_away(&shell);
        shell.settle();

        // Assert
        assert_eq!(places(&shell.results()), [("Cart.cs".to_owned(), 1, 5)], "found before: {is_found_before}");
    }
}

/// Covers FINDFILES-039: whenever a search comes to a file that is edited, saved, edited again and closed without saving meanwhile, the result is where the
/// text is in the file. An edit can come after the file was searched and before its results are in the list.
#[test]
fn find_all_when_changes_are_thrown_away_during_the_search_should_lead_to_the_text_in_the_file() {
    for step_count in [0, 50, 100, 150, 200, 220, 240, 260, 300, 400] {
        // Arrange
        let (files, path) = needle_in_the_last_file();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&path);
        shell.start_finding("Needle", &[]);

        // Act
        shell.edit(&path, (0, 0), "new\nnew\n");
        shell.save_meanwhile(&path);
        for _ in 0..step_count {
            shell.step();
        }
        shell.edit(&path, (0, 0), "new\nnew\n");
        for _ in 0..step_count.min(5) {
            shell.step();
        }
        throw_changes_away(&shell);
        shell.settle();

        // Assert
        let results = shell.results();
        assert_eq!(places(&results), [("Last.txt".to_owned(), 3, 1)], "after {step_count} steps: {results}");
    }
}

/// Covers FINDFILES-011, FINDFILES-034 and FINDFILES-039: a file that is open under another spelling of its path is that document, with its unsaved text and
/// its edits. Where the disk tells capitals apart, the other spelling is another file, which the solution does not have.
#[test]
fn go_to_result_when_the_file_is_open_under_another_spelling_should_use_that_document() {
    // Arrange
    let files = shop();
    let path = files.path("Shop/App/Cart.cs");
    let other_spelling = path.with_file_name("CART.cs");
    if !is_same_path(&path, &other_spelling) {
        return;
    }
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&other_spelling);
    shell.edit(&other_spelling, (0, 0), "new\n");
    let found = shell.find("Total", &[]);
    let index = places(&found).iter().position(|(name, ..)| name == "CART.cs").expect("the text of the document is searched");
    shell.edit(&other_spelling, (0, 0), "new\n");
    shell.settle();

    // Act
    let outcome = shell.run(GO_TO_RESULT, &[("result", &ids(&found)[index])]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(places(&found)[index], ("CART.cs".to_owned(), 2, 5), "{found}");
    assert_eq!(places(&shell.results())[index], ("CART.cs".to_owned(), 3, 5));
    let documents = shell.state("shell.documents");
    assert_eq!(value_at(&documents, "/documents").as_array().map(Vec::len), Some(1), "{documents}");
}

/// Covers FINDFILES-064: when no open document tells that the folder to look in leads outside, the search finds out before it lists a file. It ends without the
/// names or the number of the files there, and so does a find step. A person's search is not limited.
#[test]
fn find_all_when_only_the_disk_tells_that_the_folder_leads_outside_should_list_nothing_for_an_agent() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "Total\n");
    files.write("Elsewhere/Linked.cs", "Total\n");
    files.link_folder("Shop/App/Link", "Elsewhere");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/App/Link/Linked.cs"));
    let for_a_person = shell.find("Total", &[("lookIn", "current-directory")]);
    shell.run("window.close-document", &[]);
    let arguments = CommandArguments::default().with("text", "Total").with("lookIn", "current-directory");

    for command in [FIND_NEXT, FIND_ALL] {
        // Act
        let outcome = shell.context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(command), &arguments, agent_app))
        });
        shell.settle();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{command}: {outcome:?}");
        assert_eq!(shell.active_document(), Value::Null, "{command}");
    }
    let results = shell.results();
    assert_eq!(places(&for_a_person), [("Linked.cs".to_owned(), 1, 1)]);
    assert_eq!(value_at(&shell.state(SEARCH), "/step/status"), "stopped");
    assert_eq!(value_at(&results, "/search/status"), "stopped", "{results}");
    for number in ["/resultCount", "/counts/searchedFiles", "/counts/unreadFiles"] {
        assert_eq!(value_at(&results, number), 0, "{number}: {results}");
    }
    assert!(!results.to_string().contains("Linked.cs"), "{results}");
}
