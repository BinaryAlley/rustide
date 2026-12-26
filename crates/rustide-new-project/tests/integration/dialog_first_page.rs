//! Integration tests for the first page of the dialog for new projects, by command and without a window (specs/shell/new-project.md, NEWPROJ-001 to NEWPROJ-019
//! and NEWPROJ-046).

use rustide_commands::CommandOutcome;
use rustide_host_protocol::{ListProjectKindsOutcome, ListProjectKindsResponse, MessageFromHost};
use serde_json::{Value, json};

use crate::{
    creation_shell::{ADD_NEW, CREATIONS, KINDS, LIST_KINDS, NEW, listed},
    dialog_shell::{CLEAR_FILTERS, CLOSE, DIALOG, DialogShell, NEXT, SEARCH, SELECT_KIND, SELECT_USED_KIND, SET_FILTER, offered},
    new_project_shell::failure,
};

/// Covers NEWPROJ-001 and NEWPROJ-002: each command opens the dialog with its heading, also while a solution is open, and creates nothing.
#[test]
fn new_project_when_a_person_gives_nothing_should_open_the_dialog() {
    for (id, heading, purpose) in [(NEW, "Create a new project", "new"), (ADD_NEW, "Add a new project", "add")] {
        // Arrange
        let dialog = DialogShell::new().expect("the shell can be set up");
        let before = dialog.state();

        // Act
        dialog.open(id).expect("the dialog opens");

        // Assert
        assert_eq!(before, Value::Null, "case: {id}");
        assert_eq!((dialog.field("/heading"), dialog.field("/purpose"), dialog.field("/page")), (json!(heading), json!(purpose), json!("kind")), "case: {id}");
        assert_eq!(dialog.creation.last_creation(), Value::Null, "case: {id}");
        assert!(dialog.creation.is_untouched(), "case: {id}");
    }
}

/// Covers NEWPROJ-001 and NEWPROJ-002: without a solution only the dialog for a new one opens.
#[test]
fn new_project_when_no_solution_is_open_should_open_the_dialog_only_for_a_new_one() {
    // Arrange
    let dialog = DialogShell::with_nothing_open().expect("the shell can be set up");

    // Act
    let adding = dialog.run(ADD_NEW, &[]);
    let after_adding = dialog.state();
    dialog.open(NEW).expect("the dialog opens");

    // Assert
    assert_ne!(adding, CommandOutcome::Completed);
    assert_eq!(after_adding, Value::Null);
    assert_eq!(dialog.field("/purpose"), json!("new"));
}

/// Covers NEWPROJ-002: from a solution folder the dialog opens for that folder.
#[test]
fn add_new_project_when_only_a_folder_is_given_should_open_the_dialog_for_it() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");

    // Act
    dialog.open_with(ADD_NEW, &[("folder", "Tools")]).expect("the dialog opens");

    // Assert
    assert_eq!(dialog.field("/solutionFolder"), json!("Tools"));
}

/// Covers NEWPROJ-089 and NEWPROJ-102: an agent gets no dialog but an error that names what is missing, and none of the dialog's commands runs for it.
#[test]
fn new_project_when_an_agent_gives_nothing_should_name_the_kind_and_open_nothing() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");

    // Act
    let outcomes = [NEW, ADD_NEW].map(|id| dialog.creation.shell.run_as_an_agent(id, &[]));
    let closed = dialog.state();
    dialog.open(NEW).expect("a person opens it");
    let before = dialog.state();
    let refused =
        [(SEARCH, vec![("text", "river")]), (CLEAR_FILTERS, vec![]), (CLOSE, vec![])].map(|(id, pairs)| dialog.creation.shell.run_as_an_agent(id, &pairs));

    // Assert
    assert!(outcomes.iter().all(|outcome| failure(outcome).contains("kind")), "{outcomes:?}");
    assert_eq!(closed, Value::Null);
    assert!(refused.iter().all(|outcome| failure(outcome).contains("belongs to the person")), "{refused:?}");
    assert_eq!(dialog.state(), before);
}

/// Covers NEWPROJ-057: the kinds are those of the SDK that the folder of the open solution chooses, or for a new one the place for new solutions.
#[test]
fn new_project_when_it_opens_the_dialog_should_ask_for_the_kinds_of_the_right_folder() {
    for (id, folder) in [(NEW, "Projects"), (ADD_NEW, "Shop")] {
        // Arrange
        let dialog = DialogShell::new().expect("the shell can be set up");

        // Act
        dialog.run(id, &[]);
        let is_listing = dialog.field("/isListing");
        let (_host, request) = dialog.creation.listing_host().expect("the kinds are asked for");

        // Assert
        assert_eq!(request.folder, dialog.creation.path(folder), "case: {id}");
        assert_eq!((is_listing, dialog.shown()), (json!(true), Vec::new()), "case: {id}: one sees that it takes a while");
        assert_ne!(dialog.field("/listMessage"), Value::Null, "case: {id}");
    }
}

/// Covers NEWPROJ-011, NEWPROJ-012, NEWPROJ-058 and NEWPROJ-070: a row for each kind and language, with a sentence of ours for the usual ones and that of the
/// author for others, and the labels in their order. The first row is selected.
#[test]
fn dialog_when_the_kinds_are_known_should_have_a_row_for_each() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");

    // Act
    dialog.open(NEW).expect("the dialog opens");

    // Assert
    assert_eq!(dialog.shown(), ["console C#", "console F#", "classlib C#", "winforms C#", "river"]);
    assert_eq!((dialog.selected().as_str(), dialog.field("/listMessage")), ("console C#", Value::Null));
    let first = json!({
        "kind": "console", "language": "C#", "name": "Console App", "description": "A program that runs in a terminal and talks to its user in text.",
        "labels": ["C#", "Linux", "macOS", "Windows", "Common", "Console"],
    });
    assert_eq!(dialog.field("/kinds/0"), first);
    assert_eq!(dialog.field("/kinds/3/labels"), json!(["C#", "Windows", "Common", "WinForms"]));
    let last = json!({ "kind": "river", "language": null, "name": "River Bed", "description": "What its author says.", "labels": ["Water"] });
    assert_eq!(dialog.field("/kinds/4"), last);
    assert_eq!((dialog.field("/kindCount"), dialog.field("/canGoOn")), (json!(5), json!(true)));
}

/// Covers NEWPROJ-014 and NEWPROJ-016: a search finds the rows that have all its words, selects the first one, and says when there is none.
#[test]
fn search_when_a_text_is_typed_should_leave_the_rows_with_all_words() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    let cases: [(&str, &[&str]); 6] = [
        ("class lib", &["classlib C#"]),
        ("LIBRARY", &["classlib C#"]),
        ("console f#", &["console F#"]),
        ("author", &["river"]),
        ("nothing-has-this", &[]),
        ("  ", &["console C#", "console F#", "classlib C#", "winforms C#", "river"]),
    ];

    for (text, expected) in cases {
        // Act
        dialog.act(SEARCH, &[("text", text)]).expect("the search runs");

        // Assert
        assert_eq!(dialog.shown(), expected, "case: {text}");
        assert_eq!(dialog.selected(), expected.first().copied().unwrap_or_default(), "case: {text}");
        assert_eq!(dialog.field("/canGoOn"), json!(!expected.is_empty()), "case: {text}");
        assert_eq!(dialog.field("/listMessage").is_null(), !expected.is_empty(), "case: {text}");
        assert_eq!(dialog.field("/search"), json!(text), "case: {text}");
    }
}

/// Covers NEWPROJ-015: each filter has the values that occur, by name, filters and search apply together, and "Clear all" sets everything back.
#[test]
fn set_filter_when_a_value_is_chosen_should_leave_what_has_it() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    let values = dialog.field("/filterValues");

    // Act
    dialog.act(SET_FILTER, &[("filter", "language"), ("value", "C#")]).expect("the filter is there");
    let of_language = dialog.shown();
    dialog.act(SET_FILTER, &[("filter", "platform"), ("value", "Linux")]).expect("the filter is there");
    let of_both = dialog.shown();
    dialog.act(SET_FILTER, &[("filter", "projectType"), ("value", "Library")]).expect("the filter is there");
    let of_all = dialog.shown();
    dialog.act(SEARCH, &[("text", "terminal")]).expect("the search runs");
    let with_search = (dialog.shown(), dialog.field("/filters"));
    dialog.act(CLEAR_FILTERS, &[]).expect("everything can be cleared");

    // Assert
    let expected = json!({
        "language": ["C#", "F#"], "platform": ["Linux", "macOS", "Windows"], "projectType": ["Common", "Console", "Library", "Water", "WinForms"],
    });
    assert_eq!(values, expected);
    assert_eq!(of_language, ["console C#", "classlib C#", "winforms C#"]);
    assert_eq!(of_both, ["console C#", "classlib C#"]);
    assert_eq!(of_all, ["classlib C#"]);
    assert_eq!(with_search, (Vec::new(), json!({ "language": "C#", "platform": "Linux", "projectType": "Library" })));
    assert_eq!((dialog.field("/search"), dialog.field("/filters/language"), dialog.shown().len()), (json!(""), Value::Null, 5));
    assert_eq!(dialog.selected(), "console C#");
}

/// Covers NEWPROJ-015: a filter that is not there, and a value that no kind has, are refused and change nothing.
#[test]
fn set_filter_when_the_filter_or_the_value_is_unknown_should_fail() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    let before = dialog.state();

    for pairs in [[("filter", "color"), ("value", "C#")], [("filter", "language"), ("value", "Latin")]] {
        // Act
        let outcome = dialog.run(SET_FILTER, &pairs);

        // Assert
        assert!(!failure(&outcome).is_empty(), "case: {pairs:?}");
        assert_eq!(dialog.state(), before, "case: {pairs:?}");
    }
}

/// Covers NEWPROJ-017: a kind that the list shows can be selected, and no other one.
#[test]
fn select_kind_when_the_kind_is_shown_should_select_it() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");

    // Act
    dialog.act(SELECT_KIND, &[("kind", "console"), ("language", "F#")]).expect("the kind is shown");
    let of_a_language = dialog.selected();
    dialog.act(SELECT_KIND, &[("kind", "river")]).expect("the kind is shown");
    let of_none = dialog.selected();
    let unknown = dialog.run(SELECT_KIND, &[("kind", "brook")]);
    dialog.act(SEARCH, &[("text", "console")]).expect("the search runs");
    let hidden = dialog.run(SELECT_KIND, &[("kind", "river")]);

    // Assert
    assert_eq!([of_a_language.as_str(), of_none.as_str()], ["console F#", "river"]);
    assert!(!failure(&unknown).is_empty() && !failure(&hidden).is_empty(), "{unknown:?} {hidden:?}");
    assert_eq!(dialog.selected(), "console C#");
}

/// Covers NEWPROJ-018 and NEWPROJ-112: the kinds that a person has created projects of are listed, the last one first and each once, whatever the letter case
/// that they were named in. What an agent has created does not count, and neither does what the .NET SDK does not offer now.
#[test]
fn dialog_when_projects_were_created_should_list_their_kinds_the_last_one_first() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    for (is_an_agents, kind, name) in
        [(false, ("classlib", "C#"), "One"), (false, ("console", "F#"), "Two"), (true, ("winforms", "C#"), "Three"), (false, ("CLASSLIB", "c#"), "Four")]
    {
        dialog.use_kind(is_an_agents, kind, name).expect("the project is created");
    }

    // Act
    dialog.open(NEW).expect("the dialog opens");
    let used = dialog.used();
    dialog.act(CLOSE, &[]).expect("the dialog closes");
    dialog.run(NEW, &[]);
    dialog.tell(offered().into_iter().filter(|kind| kind.name != "Class Library").collect()).expect("the kinds are taken");

    // Assert
    assert_eq!(used, ["classlib C#", "console F#"]);
    assert_eq!(dialog.used(), ["console F#"]);
}

/// Covers NEWPROJ-018 and NEWPROJ-112: one of the kinds used last is selected in the main list, for which a search or a filter that hides it is set back, and
/// one that does not hide it stays. No other kind can be chosen this way.
#[test]
fn select_used_kind_when_the_list_hides_the_kind_should_set_the_search_and_the_filters_back() {
    for (search, filter, is_hidden) in [("console", "F#", true), ("library", "C#", false)] {
        // Arrange
        let dialog = DialogShell::new().expect("the shell can be set up");
        dialog.use_kind(false, ("classlib", "C#"), "One").expect("the project is created");
        dialog.open(NEW).expect("the dialog opens");
        dialog.act(SET_FILTER, &[("filter", "language"), ("value", filter)]).expect("the filter is there");
        dialog.act(SEARCH, &[("text", search)]).expect("the search runs");

        // Act
        let unused = dialog.run(SELECT_USED_KIND, &[("kind", "console"), ("language", "F#")]);
        let used = dialog.run(SELECT_USED_KIND, &[("kind", "classlib"), ("language", "C#")]);

        // Assert
        assert!(!failure(&unused).is_empty(), "case: {search}: {unused:?}");
        assert_eq!((used, dialog.selected().as_str()), (CommandOutcome::Completed, "classlib C#"), "case: {search}");
        let expected = if is_hidden { (json!(""), Value::Null) } else { (json!(search), json!(filter)) };
        assert_eq!((dialog.field("/search"), dialog.field("/filters/language")), expected, "case: {search}");
        assert!(dialog.shown().contains(&"classlib C#".to_owned()), "case: {search}");
        dialog.act(NEXT, &[]).expect("the second page opens");
        assert!(!failure(&dialog.run(SELECT_USED_KIND, &[("kind", "classlib"), ("language", "C#")])).is_empty(), "another page is shown");
    }
}

/// Covers NEWPROJ-102 and NEWPROJ-112: an agent does not read which kinds were used, and cannot choose among them.
#[test]
fn select_used_kind_when_an_agent_runs_it_should_fail_and_tell_nothing() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.use_kind(false, ("classlib", "C#"), "One").expect("the project is created");
    dialog.open(NEW).expect("the dialog opens");

    // Act
    let outcome = dialog.creation.shell.run_as_an_agent(SELECT_USED_KIND, &[("kind", "classlib"), ("language", "C#")]);

    // Assert
    let told = dialog.creation.shell.state_for_an_agent(DIALOG);
    assert!(!failure(&outcome).contains("classlib"), "{outcome:?}");
    assert_eq!((told.get("usedKinds"), dialog.selected().as_str()), (Some(&Value::Null), "console C#"));
}

/// Covers NEWPROJ-019: the filters are there again when the dialog opens the next time, also after it was only closed, and the search is not.
#[test]
fn dialog_when_it_opens_again_should_remember_the_filters_and_not_the_search() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    dialog.act(SET_FILTER, &[("filter", "language"), ("value", "F#")]).expect("the filter is there");
    dialog.act(SEARCH, &[("text", "console")]).expect("the search runs");

    // Act
    dialog.act(CLOSE, &[]).expect("the dialog closes");
    let closed = dialog.state();
    dialog.open(ADD_NEW).expect("the dialog opens again");

    // Assert
    assert_eq!(closed, Value::Null);
    assert_eq!((dialog.field("/filters/language"), dialog.field("/search")), (json!("F#"), json!("")));
    assert_eq!(dialog.shown(), ["console F#"]);
}

/// Covers NEWPROJ-103: the kinds of the last time are there at once while the SDK is asked again, and the selection stays when the new ones arrive.
#[test]
fn dialog_when_it_opens_again_should_show_the_last_kinds_at_once() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    dialog.act(CLOSE, &[]).expect("the dialog closes");

    // Act
    dialog.run(NEW, &[]);
    let at_once = (dialog.shown().len(), dialog.field("/isListing"));
    dialog.act(SELECT_KIND, &[("kind", "river")]).expect("the kind is shown");
    let fewer = offered().into_iter().skip(2).collect();
    dialog.tell(fewer).expect("the kinds are asked for again");

    // Assert
    assert_eq!(at_once, (5, json!(true)));
    assert_eq!((dialog.shown().len(), dialog.selected().as_str()), (3, "river"));
}

/// Covers NEWPROJ-103: a listing that somebody starts by command takes nothing away from the dialog.
#[test]
fn dialog_when_somebody_lists_kinds_meanwhile_should_still_get_its_own() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.run(NEW, &[]);
    let (mut host, request) = dialog.creation.listing_host().expect("the kinds are asked for");

    // Act
    dialog.creation.begin(false, LIST_KINDS, &[("kind", "console")]).expect("the listing starts");
    drop(host.send(&listed(request.request_id, offered())));
    dialog.creation.tell_kinds().expect("the kinds are asked for by command");
    let has_ended = dialog.creation.wait_until(|| dialog.field("/isListing") == false && dialog.creation.shell.state(KINDS)["result"] == "succeeded");

    // Assert
    assert!(has_ended, "{}", dialog.state());
    assert_eq!(dialog.shown().len(), 5, "{}", dialog.state());
    assert_eq!(dialog.creation.shell.state(KINDS)["kindCount"], json!(2));
}

/// Covers NEWPROJ-046: without an SDK the first page says so in the place of the list, and nothing can be chosen.
#[test]
fn dialog_when_there_is_no_sdk_should_say_so_in_place_of_the_list() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.run(NEW, &[]);
    let (mut host, request) = dialog.creation.listing_host().expect("the kinds are asked for");

    // Act
    let outcome = ListProjectKindsOutcome::NoSdk { requested_version: None, global_json_path: None };
    drop(host.send(&MessageFromHost::ListProjectKindsResponse(ListProjectKindsResponse { request_id: request.request_id, outcome })));
    dialog.creation.wait_until(|| dialog.field("/isListing") == false);

    // Assert
    let message = dialog.field("/listMessage");
    assert!(message.as_str().is_some_and(|text| text.contains(".NET SDK")), "{message}");
    assert_eq!((dialog.shown().len(), dialog.field("/canGoOn"), dialog.selected().as_str()), (0, json!(false), ""));
}

/// Covers NEWPROJ-002: a dialog that adds to the open solution closes with it, and one for a new solution stays.
#[test]
fn dialog_when_the_solution_closes_should_close_if_it_adds_to_it() {
    for (id, stays) in [(NEW, true), (ADD_NEW, false)] {
        // Arrange
        let dialog = DialogShell::new().expect("the shell can be set up");
        dialog.open(id).expect("the dialog opens");

        // Act
        dialog.run("file.close-solution", &[]);

        // Assert
        assert_eq!(!dialog.state().is_null(), stays, "case: {id}");
    }
}

/// Covers NEWPROJ-099 and NEWPROJ-102: an agent reads that the dialog is open and nothing of the kinds, which can be the user's own, and nothing of what was
/// looked for.
#[test]
fn dialog_when_an_agent_reads_it_should_tell_only_that_it_is_open() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    dialog.act(SEARCH, &[("text", "river")]).expect("the search runs");

    // Act
    let told = dialog.creation.shell.state_for_an_agent(DIALOG);

    // Assert
    assert_eq!((&told["page"], &told["heading"]), (&json!("kind"), &json!("Create a new project")));
    assert_eq!((&told["search"], &told["selectedKind"], &told["kindCount"], &told["kinds"]), (&Value::Null, &Value::Null, &json!(0), &json!([])));
    assert!(!told.to_string().to_lowercase().contains("river"), "{told}");
}

/// Covers NEWPROJ-001: while a project is being created no second one can be begun, so there is no dialog either.
#[test]
fn new_project_when_a_creation_goes_on_should_open_no_dialog() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.creation.begin_gate(false, true).expect("the creation starts");

    // Act
    let outcome = dialog.run(NEW, &[]);

    // Assert
    assert_ne!(outcome, CommandOutcome::Completed);
    assert_eq!(dialog.state(), Value::Null, "{}", dialog.creation.shell.state(CREATIONS));
}
