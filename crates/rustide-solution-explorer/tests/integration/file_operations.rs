//! Integration tests for adding files and folders in the Solution Explorer by command, as automation does it (specs/solution-explorer/file-operations.md,
//! stage 1). The dialog's window is tested in `new_item_dialog`.

use std::fs;

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, DETECT_UTF8, GIT_FOLDER_REFUSAL, OPEN_SOLUTIONS, SettingsRegistry, SolutionState, fixtures::expect_other_threads,
};
use serde_json::{Value, json};

use crate::{
    file_shell::{ADD_NEW_FOLDER, ADD_NEW_ITEM, CONFIRM_NEW_ITEM, FileShell, SET_NEW_ITEM_NAME},
    showing_all_files::SHOW_ALL_FILES,
};

/// How many operations the state remembers (FILEOP-213).
const REMEMBERED_OPERATIONS: usize = 20;

/// Covers FILEOP-023, FILEOP-025, FILEOP-027, FILEOP-210 and FILEOP-213.
#[test]
fn add_new_item_when_given_a_name_should_make_select_and_open_the_file() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    let outcome = files.add("Sample.Library/Models", "Order.cs");

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    let text = files.text("Sample.Library/Models/Order.cs").map(|text| text.replace("\r\n", "\n"));
    assert_eq!(text.as_deref(), Some("Sample.Library\nModels\nOrder.cs\n14.0\n"), "the language was told where the file is");
    assert_eq!(files.shell.selected().as_deref(), Some("Order.cs"));
    assert_eq!(files.shell.expansion("Models").as_deref(), Some("expanded"));
    assert_eq!(files.shell.opened(), ["Order.cs"]);
    assert_eq!(files.results(), ["succeeded"]);
    assert_eq!(files.dialog(), Value::Null, "a command with a name opens no dialog");
}

/// Covers FILEOP-029: each project's own C# version reaches the language.
#[test]
fn add_new_item_when_the_project_is_for_net_standard_should_tell_the_language_its_version() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    files.add("Sample.Standard", "Order.cs");

    // Assert
    assert_eq!(files.text("Sample.Standard/Order.cs").map(|text| text.replace("\r\n", "\n")).as_deref(), Some("Sample.Standard\n\nOrder.cs\n7.3\n"));
}

/// Covers FILEOP-020 and FILEOP-023: folders in the name, several names, and only folders; all files open, the last one active and selected.
#[test]
fn add_new_item_when_several_are_named_should_make_them_all() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    files.add("Sample.Library", "Data/Old/Order.cs, README, Empty/");

    // Assert
    assert!(files.text("Sample.Library/Data/Old/Order.cs").is_some());
    assert_eq!(files.text("Sample.Library/README").as_deref(), Some(""));
    assert!(files.files.path("Sample.Library/Empty").is_dir());
    assert_eq!(files.shell.opened(), ["Order.cs", "README"]);
    assert_eq!(files.shell.expansion("Old").as_deref(), Some("expanded"));
    let rows = files.shell.rows();
    assert!(rows.iter().any(|row| row.trim() == "Empty"), "{rows:?}");
    assert_eq!(files.results(), ["succeeded"], "one command is one operation");
}

/// Covers FILEOP-006 and FILEOP-020: without a node the selected one counts, and for a file the folder it is in.
#[test]
fn add_new_item_when_no_node_is_given_should_add_to_the_folder_of_the_selected_one() {
    // Arrange
    let cases = [
        ("Sample.Library", "Sample.Library/Order.cs"),
        ("Sample.Library/Models", "Sample.Library/Models/Order.cs"),
        ("Sample.Library/Models/Customer.cs", "Sample.Library/Models/Order.cs"),
    ];

    for (selected, expected) in cases {
        let files = FileShell::new().expect("the shell can be set up");
        files.shell.run("solution-explorer.select-node", &[("node", &files.key(selected))]);

        // Act
        files.shell.run(ADD_NEW_ITEM, &[("name", "Order.cs")]);

        // Assert
        assert!(files.text(expected).is_some(), "case: {selected}: {:?}", files.everything_on_disk());
    }
}

/// Covers FILEOP-007, FILEOP-011 and the edge case "The project is still loading or failed to load".
#[test]
fn add_new_item_when_the_node_takes_no_files_should_fail_and_change_nothing() {
    // Arrange
    let files = FileShell::loading(1).expect("the shell can be set up");
    files.files.read_solution();
    files.files.evaluate_project("Sample.Library");
    files.files.fail_project("Sample.Standard");
    files.shell.context.run_until_parked();
    let before = files.everything_on_disk();
    let cases = [
        ("the solution", files.shell.key("Solution 'SampleSolution' (3 of 4 projects)")),
        ("a solution folder", files.shell.key("docs")),
        ("a solution item", files.shell.key("readme.md")),
        ("the dependencies", files.shell.key("Dependencies")),
        ("a project that is loading", files.key("Sample.Listing")),
        ("a project that failed to load", files.key("Sample.Standard")),
        ("no node at all", "project|nowhere".to_owned()),
    ];

    for (case, node) in cases {
        for command in [ADD_NEW_ITEM, ADD_NEW_FOLDER] {
            // Act
            let outcome = files.shell.run(command, &[("node", &node), ("name", "Order.cs")]);

            // Assert
            assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "case: {case}, {command}: {outcome:?}");
            assert_eq!(files.everything_on_disk(), before, "case: {case}, {command}");
        }
    }
    assert_eq!(files.results(), Vec::<String>::new(), "nothing was started");
}

/// Covers FILEOP-023, FILEOP-075 and FILEOP-210: a name given to the command is checked as if it had been typed.
#[test]
fn add_new_item_when_the_name_cannot_be_used_should_fail_with_the_reason_and_change_nothing() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let before = files.everything_on_disk();
    let cases = [
        ("", "Enter a name."),
        ("../Order.cs", "Only names and folders below this one are possible here."),
        ("Models/../../Order.cs", "Only names and folders below this one are possible here."),
        ("/Order.cs", "Only names and folders below this one are possible here."),
        ("a?.cs", "A name cannot contain ?."),
        ("C:/Order.cs", "Only names and folders below this one are possible here."),
        ("Order.cs:stream", "A name cannot contain :."),
        ("Order.", "A name cannot end with a dot."),
        ("com1.cs", "Windows reserves this name."),
        (&"a".repeat(256), "The name is too long."),
        ("Order.cs, a|b.cs", "A name cannot contain |."),
        ("Order.cs,,Line.cs", "A name is missing between two commas."),
        ("Order.cs, Line.cs, Order.cs", "Order.cs is in the list twice."),
    ];

    for (name, expected) in cases {
        // Act
        let outcome = files.add("Sample.Library", name);

        // Assert
        assert_eq!(outcome, CommandOutcome::Failed { message: expected.to_owned() }, "case: {name}");
        assert_eq!(files.shell.status(), expected, "case: {name}");
        assert_eq!(files.everything_on_disk(), before, "case: {name}");
    }
}

/// Covers FILEOP-003 and FILEOP-023: what exists is never replaced, and nothing of a list is made when one of its names is taken.
#[test]
fn add_new_item_when_the_name_exists_should_leave_what_is_there() {
    // Arrange
    let cases = ["Customer.cs", "Order.cs, Customer.cs", "Data/Order.cs, Empty/, Customer.cs"];

    for name in cases {
        let files = FileShell::new().expect("the shell can be set up");
        let text = files.text("Sample.Library/Models/Customer.cs");
        let before = files.everything_on_disk();

        // Act
        files.add("Sample.Library/Models", name);

        // Assert
        assert_eq!(files.text("Sample.Library/Models/Customer.cs"), text, "case: {name}");
        assert_eq!(files.everything_on_disk(), before, "case: {name}");
        assert_eq!(files.shell.status(), "Customer.cs already exists here.", "case: {name}");
        assert_eq!(files.shell.opened(), Vec::<String>::new(), "case: {name}");
        assert!(!files.results().contains(&"succeeded".to_owned()), "case: {name}");
    }
}

/// Covers FILEOP-023: names that differ only in their letter case are the same name where the disk makes no difference, and two names elsewhere.
#[test]
fn add_new_item_when_names_differ_only_in_letter_case_should_follow_the_disk() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let ignores_letter_case = files.files.path("SAMPLE.LIBRARY").exists();
    let before = files.everything_on_disk();

    // Act
    let outcome = files.add("Sample.Library", "Order.cs, order.cs");

    // Assert
    if ignores_letter_case {
        assert_eq!(outcome, CommandOutcome::Failed { message: "order.cs is in the list twice.".to_owned() });
        assert_eq!(files.everything_on_disk(), before);
    } else {
        assert_eq!(files.everything_on_disk().len(), before.len() + 2);
    }
}

/// Covers FILEOP-010, FILEOP-091 and the introduction of the stages: until stage 4 no project file is written.
#[test]
fn add_new_item_when_the_project_file_would_have_to_change_should_refuse_and_say_so() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let project_file = files.text("Sample.Listing/Sample.Listing.csproj");
    let before = files.everything_on_disk();

    // Act
    let outcomes = [
        files.add("Sample.Listing", "Order.cs"),
        files.add("Sample.Listing", "Data/"),
        files.shell.run(ADD_NEW_FOLDER, &[("node", &files.key("Sample.Listing"))]),
    ];

    // Assert
    let expected = "This would change Sample.Listing.csproj, which Rustide cannot do yet.";
    assert_eq!(outcomes, [(); 3].map(|()| CommandOutcome::Failed { message: expected.to_owned() }));
    assert_eq!(files.shell.status(), expected);
    assert_eq!(files.text("Sample.Listing/Sample.Listing.csproj"), project_file);
    assert_eq!(files.everything_on_disk(), before);
}

/// Covers the edge case "A new file would lie where the project leaves files out", among them Git's own data folder, which a project never holds.
#[test]
fn add_new_item_when_the_project_leaves_the_folder_out_should_refuse_and_say_so() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    fs::create_dir_all(files.files.path("Sample.Library/.git/hooks")).expect("the folder can be made");
    let before = files.everything_on_disk();

    for name in ["bin/Order.cs", "obj/Data/", ".git/", ".git/hooks/post-commit", ".GIT/hooks/post-commit", "Order.cs, bin/Line.cs"] {
        // Act
        let outcome = files.add("Sample.Library", name);

        // Assert
        assert_eq!(outcome, CommandOutcome::Failed { message: "Sample.Library leaves this folder out.".to_owned() }, "case: {name}");
        assert_eq!(files.everything_on_disk(), before, "case: {name}");
    }
}

/// Covers FILEOP-023 and FILEOP-212: Git's own data folder is closed to agents only. For a person `.git` is a name like any other without an extension, and is
/// taken where the folder exists. What agents get is tested where they are answered, in `rustide-cli`.
#[test]
fn add_new_item_when_a_person_types_names_of_git_should_treat_them_as_any_other() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    fs::create_dir_all(files.files.path("Sample.Standard/.git/hooks")).expect("the folder can be made");

    // Act
    for name in [".git", ".gitignore"] {
        files.add("Sample.Library", name);
    }
    files.add("Sample.Standard", ".git");

    // Assert
    assert_eq!([".git", ".gitignore"].map(|name| files.text(&format!("Sample.Library/{name}"))), [Some(String::new()), Some(String::new())]);
    assert_eq!(files.shell.status(), ".git already exists here.");
    assert!(files.files.path("Sample.Standard/.git/hooks").is_dir());
}

/// Covers FILEOP-180 and FILEOP-213: an operation that fails says so in the status bar and in the state, with the item and the reason in our own words.
#[test]
fn add_new_item_when_the_folder_has_gone_should_fail_with_the_reason() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    fs::remove_dir_all(files.files.path("Sample.Library/Models")).expect("the folder can be removed");

    // Act
    files.add("Sample.Library/Models", "Order.cs");

    // Assert
    assert_eq!(files.results(), ["failed"]);
    assert!(!files.files.path("Sample.Library/Models").exists(), "the folder is not made again");
    let operation = files.operations().pop().unwrap_or_default();
    let failure = operation.pointer("/failures/0").cloned().unwrap_or_default();
    let reason = failure.get("reason").and_then(Value::as_str).unwrap_or_default();
    assert_eq!(failure.get("item"), Some(&json!("Order.cs")));
    assert!(!reason.is_empty(), "{operation}");
    let status = files.shell.status();
    assert!(status.contains("Order.cs") && status.contains(reason), "{status}");
    assert_eq!(files.shell.opened(), Vec::<String>::new());
}

/// Covers FILEOP-216: what a list made before one of its items failed is in the tree, but is neither opened nor selected.
#[test]
fn add_new_item_when_a_later_item_fails_should_show_what_was_made_without_opening_or_selecting_it() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.shell.run("solution-explorer.select-node", &[("node", &files.key("Sample.Library/Models"))]);
    // Short enough for the rules, which count characters, and too long for every file system.
    let too_long = "🦀".repeat(255);

    // Act
    files.add("Sample.Library", &format!("Order.cs, {too_long}"));

    // Assert
    assert_eq!(files.results(), ["failed"]);
    assert!(files.text("Sample.Library/Order.cs").is_some(), "what was made stays");
    assert!(files.shell.row("Order.cs").is_some(), "{:?}", files.shell.rows());
    assert_eq!(files.shell.selected().as_deref(), Some("Models"));
    assert_eq!(files.shell.opened(), Vec::<String>::new());
}

/// Covers FILEOP-030 and FILEOP-031.
#[test]
fn add_new_folder_when_run_should_make_show_and_select_a_folder_with_the_lowest_free_number() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let node = files.key("Sample.Library/Models");

    // Act
    let mut selected = Vec::new();
    for _ in 0..2 {
        files.shell.run(ADD_NEW_FOLDER, &[("node", &node)]);
        selected.push(files.shell.selected());
    }
    files.shell.run(ADD_NEW_FOLDER, &[("node", &node), ("name", "Data")]);

    // Assert
    assert_eq!(selected, [Some("NewFolder1".to_owned()), Some("NewFolder2".to_owned())]);
    assert_eq!(files.shell.selected().as_deref(), Some("Data"));
    assert!(["NewFolder1", "NewFolder2", "Data"].iter().all(|name| files.files.path(&format!("Sample.Library/Models/{name}")).is_dir()));
    assert_eq!(files.results(), ["succeeded"; 3]);
}

/// Covers FILEOP-030 and FILEOP-075: the name of a folder is one name, not a list or a path, and follows the same rules.
#[test]
fn add_new_folder_when_the_name_cannot_be_used_should_fail_and_change_nothing() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let before = files.everything_on_disk();
    let cases = [
        ("..", "Enter a name."),
        ("a/b", "A name cannot contain /."),
        ("a\\b", "A name cannot contain \\."),
        ("nul", "Windows reserves this name."),
        ("Models", "Models already exists here."),
    ];

    for (name, expected) in cases {
        // Act
        files.shell.run(ADD_NEW_FOLDER, &[("node", &files.key("Sample.Library")), ("name", name)]);

        // Assert
        assert_eq!(files.shell.status(), expected, "case: {name}");
        assert_eq!(files.everything_on_disk(), before, "case: {name}");
    }
}

/// Covers FILEOP-031: an empty folder that was there before is shown, and one that the project leaves out is not.
#[test]
fn tree_when_the_project_has_empty_folders_should_show_those_it_does_not_leave_out() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    files.shell.run("solution-explorer.expand-node", &[("node", &files.key("Sample.Library"))]);

    // Assert
    let rows = files.shell.rows();
    assert!(rows.iter().any(|row| row.trim() == "Nothing"), "{rows:?}");
    assert!(!rows.iter().any(|row| row.trim() == "bin"), "{rows:?}");
}

/// Covers FILEOP-213: the result gives the number under which the state tells how the operation ended.
#[test]
fn adding_commands_when_they_start_an_operation_should_return_its_number() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let node = files.key("Sample.Library");

    // Act
    let by_name = files.shell.run(ADD_NEW_ITEM, &[("node", &node), ("name", "Order.cs")]);
    let folder = files.shell.run(ADD_NEW_FOLDER, &[("node", &node)]);
    let dialog = files.shell.run(ADD_NEW_ITEM, &[("node", &node)]);
    let from_the_dialog = files.shell.run(CONFIRM_NEW_ITEM, &[]);

    // Assert
    let numbers: Vec<u64> = files.operations().iter().filter_map(|operation| operation.get("number").and_then(Value::as_u64)).collect();
    let started: Vec<CommandOutcome> = numbers.iter().map(|&operation| CommandOutcome::Started { operation }).collect();
    assert_eq!(started, [by_name, folder, from_the_dialog]);
    assert_eq!(dialog, CommandOutcome::Completed, "opening the dialog is done at once and starts no operation");
}

/// Covers FILEOP-213: what fails after the command returned is told by the state, not by the command.
#[test]
fn add_new_item_when_the_work_fails_later_should_still_have_started() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    fs::remove_dir_all(files.files.path("Sample.Library/Models")).expect("the folder can be removed");

    // Act
    let outcome = files.add("Sample.Library/Models", "Order.cs");

    // Assert
    let operation = files.operations().pop().unwrap_or_default();
    let number = operation.get("number").and_then(Value::as_u64).unwrap_or_default();
    assert_eq!(outcome, CommandOutcome::Started { operation: number });
    assert_eq!(operation.get("result"), Some(&json!("failed")));
}

/// Covers FILEOP-001, FILEOP-004 and FILEOP-213: the command only starts the work, and a second one has to wait for its end.
#[test]
fn add_new_item_when_an_operation_runs_should_be_disabled() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let node = files.key("Sample.Library");

    // Act
    files.shell.start(ADD_NEW_ITEM, &[("node", &node), ("name", "First.cs")]);

    // Assert
    let while_running = files.results();
    let on_disk_at_once = files.text("Sample.Library/First.cs");
    let is_enabled = |id: &'static str| files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)));
    let enabled_while_running = [ADD_NEW_ITEM, ADD_NEW_FOLDER].map(is_enabled);
    let second = files.shell.start(ADD_NEW_ITEM, &[("node", &node), ("name", "Second.cs")]);
    files.shell.context.run_until_parked();
    assert_eq!(while_running, ["running"]);
    assert_eq!(on_disk_at_once, None, "AGENTS.md rule 24: the disk is not touched on the user interface thread");
    assert_eq!(enabled_while_running, [false; 2]);
    assert!(matches!(&second, CommandOutcome::Failed { message } if !message.is_empty()), "a run check keeps it from running, also with arguments: {second:?}");
    assert_eq!(files.results(), ["succeeded"]);
    assert_eq!(files.text("Sample.Library/Second.cs"), None);
    assert_eq!([ADD_NEW_ITEM, ADD_NEW_FOLDER].map(is_enabled), [true; 2]);
}

/// Covers the edge case "No solution open".
#[test]
fn add_new_item_when_no_solution_is_open_should_be_disabled() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    let outcome = files.shell.context.update(|app| {
        let close = CommandDispatcher::run(CommandId::new("file.close-solution"), &CommandArguments::default(), app);
        assert_eq!(close, CommandOutcome::Completed);
        CommandDispatcher::run(CommandId::new(ADD_NEW_ITEM), &CommandArguments::default(), app)
    });

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    let ids = [ADD_NEW_ITEM, ADD_NEW_FOLDER, CONFIRM_NEW_ITEM];
    assert_eq!(ids.map(|id| files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))), [false; 3]);
}

/// Covers FILEOP-213: the state keeps what an agent needs of the last 20 operations, oldest first.
#[test]
fn file_operations_when_more_than_twenty_ran_should_keep_the_last_twenty() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    for index in 0..=REMEMBERED_OPERATIONS {
        files.add("Sample.Library", &format!("Order{index}.txt"));
    }

    // Assert
    let operations = files.operations();
    let numbers: Vec<u64> = operations.iter().filter_map(|operation| operation.get("number").and_then(Value::as_u64)).collect();
    assert_eq!(operations.len(), REMEMBERED_OPERATIONS);
    assert_eq!(numbers.len(), REMEMBERED_OPERATIONS);
    assert!(numbers.is_sorted_by(|before, after| before < after), "{numbers:?}");
    let last = operations.last().cloned().unwrap_or_default();
    assert_eq!(last.get("kind"), Some(&json!("add-new-item")));
    assert_eq!(last.get("target"), Some(&json!("Sample.Library/")));
    assert_eq!((last.get("done"), last.get("total")), (Some(&json!(1)), Some(&json!(1))));
    assert_eq!(last.get("failures"), Some(&json!([])));
}

/// Covers FILEOP-190: the tree keeps its expanded nodes.
#[test]
fn add_new_item_when_nodes_are_expanded_should_keep_them() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    for node in ["Sample.Standard", "Sample.Library", "Sample.Library/Services"] {
        files.shell.run("solution-explorer.expand-node", &[("node", &files.key(node))]);
    }

    // Act
    files.add("Sample.Library/Models", "Order.cs");

    // Assert
    assert_eq!(
        ["Sample.Standard", "Sample.Library", "Services", "Models"].map(|text| files.shell.expansion(text)),
        [(); 4].map(|()| Some("expanded".to_owned()))
    );
}

/// Covers FILEOP-190: a search that would hide the new item is cleared, any other stays.
#[test]
fn add_new_item_when_a_search_is_shown_should_clear_it_only_if_it_hides_the_item() {
    // Arrange
    let cases = [("OrderLine.cs", "Order"), ("Customer2.cs", "")];

    for (name, expected_search) in cases {
        let files = FileShell::new().expect("the shell can be set up");
        files.shell.search_for("Order");

        // Act
        files.add("Sample.Library", name);

        // Assert
        let search = files.shell.search();
        assert_eq!(search.get("text").and_then(Value::as_str).unwrap_or_default(), expected_search, "case: {name}");
        assert_eq!(files.shell.selected().as_deref(), Some(name), "case: {name}");
    }
}

/// What the status bar said about an earlier command is over once something was added.
#[test]
fn add_new_item_when_it_worked_should_take_back_what_the_status_bar_said_before() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.add("Sample.Library/Models", "..");
    let before = files.shell.status();

    // Act
    files.add("Sample.Library/Models", "Order.cs");

    // Assert
    assert_ne!(before, "Ready");
    assert_eq!(files.shell.status(), "Ready");
}

/// Covers FILEOP-032 and FILEOP-216: while the dialog is open, nothing else is added, also not by name, and the dialog stays as it is.
#[test]
fn add_new_item_when_the_dialog_is_open_should_say_so_and_change_nothing() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.open_dialog("Sample.Library/Models");
    files.type_name("Order.cs");
    let (dialog, on_disk) = (files.dialog(), files.everything_on_disk());

    // Act
    let outcomes = [files.open_dialog("Sample.Library"), files.add("Sample.Library", "Other.cs")];

    // Assert
    for outcome in outcomes {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message == "The dialog for a new item is open already."), "{outcome:?}");
    }
    assert_eq!(files.dialog(), dialog);
    assert_eq!(files.everything_on_disk(), on_disk);
}

/// Runs the command `id` with `arguments` as an agent without a connection, which may use the solution's folder only, and lets what it started finish.
fn run_as_an_agent(files: &FileShell, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), arguments, app);
    let outcome = files.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), run));
    files.shell.context.run_until_parked();
    outcome
}

/// Covers FILEOP-212: what an agent types in the dialog is looked for on the disk, so it has to lie where the agent may look. A person types what they like.
#[test]
fn set_new_item_name_when_an_agent_names_a_closed_folder_should_refuse_and_say_nothing_of_what_is_there() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let hooks = files.files.path("Sample.Library/.git/hooks");
    fs::create_dir_all(&hooks).expect("the folder can be made");
    fs::write(hooks.join("post-commit"), "").expect("the file can be written");
    files.open_dialog("Sample.Library");
    let before = files.dialog();

    // Act
    let refused = run_as_an_agent(&files, SET_NEW_ITEM_NAME, &CommandArguments::default().with("name", ".git/hooks/post-commit"));
    let after_the_agent = files.dialog();
    let allowed = run_as_an_agent(&files, SET_NEW_ITEM_NAME, &CommandArguments::default().with("name", "Models/Customer.cs"));
    let of_the_agent = files.dialog_message();
    let by_a_person = files.type_name(".git/hooks/post-commit");

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message == GIT_FOLDER_REFUSAL), "{refused:?}");
    assert_eq!(after_the_agent, before);
    assert_eq!(allowed, CommandOutcome::Completed);
    assert_eq!(of_the_agent.0.as_deref(), Some("Customer.cs already exists here."));
    assert_eq!(by_a_person, CommandOutcome::Completed);
    assert_eq!(files.dialog().get("name"), Some(&json!(".git/hooks/post-commit")));
}

/// Covers ENCODING-023: while UTF-8 is not detected, a new file with a character outside of ASCII says with a signature that it is UTF-8.
#[test]
fn add_new_item_when_utf8_is_not_detected_should_sign_a_file_with_other_characters() {
    for (detects_utf8, name, is_signed) in [(false, "Gr\u{f6}\u{df}e.cs", true), (false, "Order.cs", false), (true, "Gr\u{f6}\u{df}e.cs", false)] {
        // Arrange
        let files = FileShell::new().expect("the shell can be set up");
        files.shell.context.update(|app| SettingsRegistry::set(app, &DETECT_UTF8, detects_utf8));

        // Act
        files.add("Sample.Library", name);

        // Assert
        let text = files.text(&format!("Sample.Library/{name}")).unwrap_or_default();
        assert!(text.contains(name), "{name}: {text:?}");
        assert_eq!(text.starts_with('\u{feff}'), is_signed, "{name}, detects UTF-8: {detects_utf8}");
    }
}

/// Covers MCPOPTIONS-061 and FILEOP-211: an agent adds a file that the build reads with Open Solutions only, and any other file without it.
#[test]
fn add_new_item_when_an_agent_adds_a_file_the_build_reads_should_make_it_with_open_solutions_only() {
    for (name, is_open_solutions_on, is_made) in [("Extra.props", false, false), ("Extra.props", true, true), ("Order.cs", false, true)] {
        // Arrange
        let files = FileShell::new().expect("the shell can be set up");
        let arguments = CommandArguments::default().with("node", files.key("Sample.Library")).with("name", name);
        let names_on = is_open_solutions_on.then_some(OPEN_SOLUTIONS.name).into_iter().collect();
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(ADD_NEW_ITEM), &arguments, app);

        // Act
        let outcome = files.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, run));
        files.shell.context.run_until_parked();

        // Assert
        let case = format!("case: {name}, Open Solutions: {is_open_solutions_on}");
        assert_eq!(matches!(outcome, CommandOutcome::Started { .. }), is_made, "{case}: {outcome:?}");
        assert_eq!(files.files.path("Sample.Library").join(name).is_file(), is_made, "{case}");
    }
}

/// Covers MCPOPTIONS-067, "Notes that cannot be written": an agent's new file that the build reads is not made and the reason is said. Any other is made.
#[test]
fn add_new_item_when_it_cannot_be_noted_should_make_no_file_of_the_build_for_an_agent() {
    for (name, is_made) in [("Extra.props", false), ("Order.cs", true)] {
        // Arrange
        let files = FileShell::new().expect("the shell can be set up");
        let blocked = files.files.path("Computer");
        fs::write(&blocked, "a file where the folder should be").expect("the file can be written");
        files.shell.context.update(|app| SolutionState::start(app, Some(blocked.join("Rustide"))));
        let arguments = CommandArguments::default().with("node", files.key("Sample.Library")).with("name", name);
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(ADD_NEW_ITEM), &arguments, app);

        // Act
        let names_on = [OPEN_SOLUTIONS.name].into_iter().collect();
        let outcome = files.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, run));
        files.shell.context.run_until_parked();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "case: {name}: {outcome:?}");
        assert_eq!(files.files.path("Sample.Library").join(name).is_file(), is_made, "case: {name}");
        assert_eq!(files.shell.status().contains("could not note"), !is_made, "case: {name}: {}", files.shell.status());
    }
}

/// Covers FILEOP-224: in a folder that is not in the project a file is made, opened and selected, also when the folder is still closed, and the project file
/// stays as it is, whether the project takes its files by patterns or lists them.
#[test]
fn add_new_item_when_the_folder_is_not_in_the_project_should_make_the_file_outside() {
    for (project, place, name, made) in [
        ("Sample.Library", "Sample.Library/bin", "Order.cs", "Sample.Library/bin/Order.cs"),
        ("Sample.Library", "Sample.Library", "bin/Data/Order.cs", "Sample.Library/bin/Data/Order.cs"),
        ("Sample.Listing", "Sample.Listing/Old", "Order.cs", "Sample.Listing/Old/Order.cs"),
    ] {
        // Arrange
        let files = shell_with_all_files_of(project);
        let project_file = format!("{project}/{project}.csproj");
        let before = files.text(&project_file);

        // Act
        let outcome = files.add(place, name);

        // Assert
        assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "case: {made}: {outcome:?}");
        assert_eq!((files.results(), files.text(&project_file)), (vec!["succeeded".to_owned()], before), "case: {made}");
        assert!(files.path_exists(made), "case: {made}");
        assert_eq!((files.shell.opened(), files.shell.selected().as_deref()), (vec!["Order.cs".to_owned()], Some("Order.cs")), "case: {made}");
        let is_excluded = files.shell.row("Order.cs").and_then(|row| row.get("isExcluded").cloned());
        assert_eq!(is_excluded, Some(json!(true)), "case: {made}");
    }
}

/// Covers FILEOP-224: a new folder in a folder that is not in the project is there too, and the commands can run on such a folder.
#[test]
fn add_new_folder_when_the_folder_is_not_in_the_project_should_make_it_outside() {
    for (project, place) in [("Sample.Library", "Sample.Library/bin"), ("Sample.Listing", "Sample.Listing/Old")] {
        // Arrange
        let files = shell_with_all_files_of(project);
        let project_file = format!("{project}/{project}.csproj");
        let before = files.text(&project_file);
        files.shell.run("solution-explorer.select-node", &[("node", &files.key(place))]);
        let can_run = [ADD_NEW_ITEM, ADD_NEW_FOLDER].map(|id| files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id))));

        // Act
        files.shell.run(ADD_NEW_FOLDER, &[("name", "Data")]);

        // Assert
        assert_eq!(can_run, [true, true], "case: {place}");
        assert!(files.files.path(&format!("{place}/Data")).is_dir(), "case: {place}");
        assert_eq!((files.text(&project_file), files.shell.selected().as_deref()), (before, Some("Data")), "case: {place}");
    }
}

/// Returns the shell with `project` expanded and showing all files, among them a folder `Old` that a project that lists its files does not have.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test")]
fn shell_with_all_files_of(project: &str) -> FileShell {
    let files = FileShell::new().expect("the shell can be set up");
    fs::create_dir_all(files.files.path("Sample.Listing/Old")).expect("the folder can be made");
    // The folder of the project is followed, which has a thread of the system.
    expect_other_threads(&files.shell.context);
    files.shell.run_on("solution-explorer.expand-node", project);
    files.shell.run_on("solution-explorer.select-node", project);
    files.shell.run(SHOW_ALL_FILES, &[]);
    files
}
