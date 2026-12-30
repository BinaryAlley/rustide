//! Integration tests for the window "Code Coverage": its table, its views, its commands, its files and what an agent gets of them.

use std::{fs, path::Path};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{ClosedFolder, ClosedFolders, CommandDispatcher, Setting, SettingsRegistry, StateRegistry, TestRunEnding, open_document};
use serde_json::{Value, json};

use crate::coverage_shell::CoverageShell;

/// The state of the window.
const WINDOW: &str = "code-coverage.window";

/// The state of the results.
const RESULTS: &str = "code-coverage.results";

/// The state of the hotspots.
const HOTSPOTS: &str = "code-coverage.risk-hotspots";

/// The method with 2⁸ ways through it, as the results name it.
const BRANCHING: &str = "System.Void Shop.Core.Prices.Rules::Apply()";

/// Returns the shell after a run with two assemblies: `Shop.Tests` with the class of the usual source file, and `Shop.Core` with two classes in a folder of
/// their own, one with a method of many branches and one of which nothing ran.
#[expect(clippy::expect_used, reason = "a run without the collector must fail the test that needs its results")]
fn shell_with_two_assemblies() -> CoverageShell {
    let shell = CoverageShell::new();
    let rules = shell.files.write("Shop/Prices/Rules.cs", "namespace Shop.Core.Prices;\nclass Rules\n{\n    void Apply() => work();\n}\n");
    let price = shell.files.write("Shop/Prices/Price.cs", "class Price\n{\n    int half => 1;\n}\n");
    let branches: Vec<Value> =
        (0..16).map(|number| json!({ "Line": 4, "Offset": number / 2, "Path": number % 2, "Ordinal": number, "Hits": number % 2 })).collect();
    let [source, rules, price] = [&shell.source(), &rules, &price].map(|path| path.to_string_lossy().into_owned());
    let results = json!({
        "Shop.Tests.dll": { source: { "Shop.Tests.Cart": { "System.Void Shop.Tests.Cart::Add()": { "Lines": { "5": 2, "6": 0 }, "Branches": [] } } } },
        "Shop.Core.dll": {
            rules: { "Shop.Core.Prices.Rules": { BRANCHING: { "Lines": { "4": 1 }, "Branches": branches } } },
            price: { "Shop.Core.Price": { "System.Int32 Shop.Core.Price::get_half()": { "Lines": { "3": 0 }, "Branches": [] } } },
        },
    });
    let collectors = shell.begin_run(1);
    let collector = collectors.first().expect("the collector takes part");
    shell.end_run(1, TestRunEnding::Completed, Some((collector, &results.to_string())));
    shell
}

/// Returns the texts of the rows of the table, each behind as many dots as it stands far in.
fn rows(shell: &CoverageShell) -> Vec<String> {
    let state = shell.state(WINDOW);
    let text = |row: &Value| Some(format!("{}{}", ".".repeat(usize::try_from(row["level"].as_u64()?).ok()?), row["text"].as_str()?));
    state.pointer("/content/rows").and_then(Value::as_array).into_iter().flatten().filter_map(text).collect()
}

/// Reads the state `id` as an agent does, which prepares it first.
fn state_for_agent(shell: &CoverageShell, id: &str) -> Value {
    let as_agent = |app: &mut gpui::App| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| StateRegistry::prepare(agent_app, id));
    let preparing = shell.context.update(as_agent);
    shell.context.run_until_parked();
    shell.context.foreground_executor().block_test(preparing);
    let read = |app: &mut gpui::App| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| StateRegistry::read(agent_app, id));
    shell.context.update(read).unwrap_or_default()
}

/// Runs the command `id` with `pairs` for an agent without permissions.
fn run_for_agent(shell: &CoverageShell, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let run = |app: &mut gpui::App| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |run_app| CommandDispatcher::run(CommandId::new(id), &arguments, run_app))
    };
    let outcome = shell.context.update(run);
    shell.context.run_until_parked();
    outcome
}

/// Returns the text of the document that is open for `path`, or `None` when there is none.
fn open_text(shell: &CoverageShell, path: &Path) -> Option<String> {
    shell.context.read(|app| Some(open_document(app, path)?.text_snapshot(app)?.to_text()))
}

/// Covers COVERAGE-050, COVERAGE-051: without results the window says how to get some and has no table, and its command shows it.
#[test]
fn show_when_there_are_no_results_should_say_how_to_begin() {
    // Arrange
    let shell = CoverageShell::new();
    let at_first = shell.state(WINDOW)["isShown"].clone();

    // Act
    let outcome = shell.run("view.code-coverage", &[]);

    // Assert
    let state = shell.state(WINDOW);
    assert_eq!((outcome, &at_first, &state["isShown"]), (CommandOutcome::Completed, &json!(false), &json!(true)));
    assert_eq!((&state["content"], &state["controls"]), (&Value::Null, &Value::Null));
    assert!(state["beginning"]["text"].is_string(), "{state}");
}

/// Covers COVERAGE-053, COVERAGE-054: several assemblies are folded at first, and the commands fold and unfold one or all.
#[test]
fn fold_when_the_commands_run_should_show_and_hide_the_classes() {
    // Arrange
    let shell = shell_with_two_assemblies();
    let at_first = rows(&shell);

    // Act
    shell.run("code-coverage.toggle-group", &[("assembly", "Shop.Core")]);
    let one_unfolded = rows(&shell);
    shell.run("code-coverage.expand-all", &[]);
    let all_unfolded = rows(&shell).len();
    shell.run("code-coverage.collapse-all", &[]);

    // Assert
    assert_eq!(at_first, ["Shop.Core", "Shop.Tests"]);
    assert_eq!(one_unfolded, ["Shop.Core", ".Shop.Core.Price", ".Shop.Core.Prices.Rules", "Shop.Tests"]);
    assert_eq!((all_unfolded, rows(&shell)), (5, at_first));
}

/// Covers COVERAGE-054, COVERAGE-122: the grouping by namespaces has its levels, and one that does not exist is refused.
#[test]
fn group_by_when_grouped_by_namespace_should_have_a_group_for_each() {
    // Arrange
    let shell = shell_with_two_assemblies();
    shell.run("code-coverage.expand-all", &[]);

    // Act
    let refused = shell.run("code-coverage.group-by", &[("grouping", "colors")]);
    shell.run("code-coverage.group-by", &[("grouping", "namespace-3")]);

    // Assert
    let expected =
        ["Shop.Core", ".Shop.Core", "..Shop.Core.Price", ".Shop.Core.Prices", "..Shop.Core.Prices.Rules", "Shop.Tests", ".Shop.Tests", "..Shop.Tests.Cart"];
    assert_eq!(rows(&shell), expected);
    assert_ne!(refused, CommandOutcome::Completed);
    assert_eq!(shell.state(RESULTS)["grouping"], json!("namespace-3"));
}

/// Covers COVERAGE-054: under a filter the numbers of a group are those of what is left, and those of the summary stay.
#[test]
fn filter_when_a_text_is_given_should_narrow_the_rows_and_their_numbers() {
    // Arrange
    let shell = shell_with_two_assemblies();
    let coverable = |state: &Value| state.pointer("/content/rows/0/numbers/coverableLines").cloned();
    let before = (coverable(&shell.state(WINDOW)), shell.state(RESULTS)["summary"].clone());

    // Act
    shell.run("code-coverage.filter", &[("text", "PRICES")]);
    let filtered = (rows(&shell), coverable(&shell.state(WINDOW)), shell.state(RESULTS)["summary"].clone());
    shell.run("code-coverage.filter", &[("text", "")]);

    // Assert
    assert_eq!((filtered.0, filtered.1), (vec!["Shop.Core".to_owned()], Some(json!(1))));
    assert_eq!((before.0, filtered.2), (Some(json!(2)), before.1));
    assert_eq!(rows(&shell), ["Shop.Core", "Shop.Tests"]);
}

/// Covers COVERAGE-053, COVERAGE-122: a column sorts the groups, and an unknown one is refused.
#[test]
fn sort_when_sorted_by_a_share_should_order_the_groups() {
    // Arrange
    let shell = shell_with_two_assemblies();

    // Act
    shell.run("code-coverage.sort", &[("column", "total-branches"), ("direction", "up")]);
    let up = rows(&shell);
    shell.run("code-coverage.sort", &[("column", "total-branches"), ("direction", "down")]);
    let down = rows(&shell);
    let refused = shell.run("code-coverage.sort", &[("column", "color")]);

    // Assert
    assert_eq!((up, down), (vec!["Shop.Tests".to_owned(), "Shop.Core".to_owned()], vec!["Shop.Core".to_owned(), "Shop.Tests".to_owned()]));
    assert_ne!(refused, CommandOutcome::Completed);
}

/// Covers COVERAGE-058, COVERAGE-059: the settings of the page Report are followed at once, and what they hide is counted.
#[test]
fn settings_when_changed_should_change_the_table() {
    // Arrange
    let shell = shell_with_two_assemblies();
    shell.run("code-coverage.expand-all", &[]);
    let hide = Setting { name: "code-coverage.hide-uncovered", default: false, description: "" };
    let with_namespace = Setting { name: "code-coverage.types-with-namespace", default: true, description: "" };

    // Act
    shell.context.update(|app| {
        SettingsRegistry::set(app, &hide, true);
        SettingsRegistry::set(app, &with_namespace, false);
    });
    shell.context.run_until_parked();

    // Assert
    let state = shell.state(WINDOW);
    assert_eq!(rows(&shell), ["Shop.Core", ".Rules", "Shop.Tests", ".Cart"]);
    assert_eq!(state["content"]["hiddenClassCount"], json!(1));
    assert!(state["notice"].is_string(), "{state}");
}

/// Covers COVERAGE-052: the setting hides the toolbar.
#[test]
fn show_toolbar_when_off_should_leave_the_toolbar_out() {
    // Arrange
    let shell = shell_with_two_assemblies();
    let at_first = shell.state(WINDOW)["toolbar"].is_null();

    // Act
    let show = Setting { name: "code-coverage.show-toolbar", default: true, description: "" };
    shell.context.update(|app| SettingsRegistry::set(app, &show, false));

    // Assert
    assert_eq!((at_first, shell.state(WINDOW)["toolbar"].is_null()), (false, true));
}

/// Covers COVERAGE-056: a class opens at its name where it is declared, so what is typed then stands before it.
#[test]
fn open_class_when_the_class_is_declared_should_put_the_caret_at_its_name() {
    // Arrange
    let shell = shell_with_two_assemblies();
    let path = shell.files.path("Shop/Prices/Rules.cs");

    // Act
    let unknown = shell.run("code-coverage.open-class", &[("assembly", "Shop.Core"), ("class", "Shop.Core.Basket")]);
    let opened = shell.run("code-coverage.open-class", &[("assembly", "Shop.Core"), ("class", "Shop.Core.Prices.Rules")]);
    shell.run("editor.insert-text", &[("text", "New")]);

    // Assert
    assert_eq!((unknown == CommandOutcome::Completed, opened), (false, CommandOutcome::Completed));
    assert!(open_text(&shell, &path).is_some_and(|text| text.contains("class NewRules")));
}

/// Covers COVERAGE-057: the summary counts everything and says how many tests ran.
#[test]
fn set_view_when_the_summary_is_chosen_should_have_its_rows() {
    // Arrange
    let shell = shell_with_two_assemblies();

    // Act
    shell.run("code-coverage.set-view", &[("view", "summary")]);

    // Assert
    let state = shell.state(WINDOW);
    let value = |name: &str| {
        let rows = state.pointer("/content/rows").and_then(Value::as_array).into_iter().flatten();
        rows.filter(|row| row["name"] == name).find_map(|row| row["value"].as_str()).map(str::to_owned)
    };
    let values = ["Tests", "Classes", "Line coverage"].map(value);
    assert_eq!(values.each_ref().map(Option::as_deref), [Some("1"), Some("3"), Some("50% (2 of 4)")]);
}

/// Covers COVERAGE-050, COVERAGE-092: the log has the lines of the output.
#[test]
fn set_view_when_the_log_is_chosen_should_have_the_lines_of_the_output() {
    // Arrange
    let shell = shell_with_two_assemblies();

    // Act
    shell.run("code-coverage.set-view", &[("view", "log")]);

    // Assert
    let content = shell.state(WINDOW)["content"].clone();
    assert_eq!(content["output"], json!("Code Coverage"));
    assert!(content["lineCount"].as_u64().is_some_and(|count| count > 0), "{content}");
}

/// Covers COVERAGE-070, COVERAGE-071, COVERAGE-121: the method over a limit is listed, opens at its first line, and is gone with a higher limit.
#[test]
fn hotspots_when_a_method_is_over_a_limit_should_list_and_open_it() {
    // Arrange
    let shell = shell_with_two_assemblies();
    let path = shell.files.path("Shop/Prices/Rules.cs");
    let limit = Setting { name: "code-coverage.npath-complexity-limit", default: 200_u32, description: "" };

    // Act
    let listed = shell.state(HOTSPOTS);
    let opened = shell.run("code-coverage.open-method", &[("assembly", "Shop.Core"), ("class", "Shop.Core.Prices.Rules"), ("method", BRANCHING)]);
    shell.context.update(|app| SettingsRegistry::set(app, &limit, 256));
    shell.context.run_until_parked();

    // Assert
    let method = &listed["methods"][0];
    assert_eq!((&listed["methodCount"], &method["method"], &method["npathComplexity"]), (&json!(1), &json!(BRANCHING), &json!(256)));
    assert_eq!((&method["isOverNpathComplexity"], &method["isOverCyclomaticComplexity"]), (&json!(true), &json!(false)));
    assert_eq!((opened, open_text(&shell, &path).is_some()), (CommandOutcome::Completed, true));
    assert_eq!(shell.state(HOTSPOTS)["methodCount"], json!(0));
}

/// Covers COVERAGE-080, COVERAGE-082: the files are written when they are asked for, and go with the results.
#[test]
fn open_results_file_when_there_are_results_should_write_and_later_delete_it() {
    // Arrange
    let without = CoverageShell::new().run("code-coverage.open-results-file", &[]);
    let shell = shell_with_two_assemblies();
    let folders = || fs::read_dir(shell.files.path("runs")).map(Iterator::count).ok();
    let before = folders();

    // Act
    let outcomes = ["code-coverage.open-results-file", "code-coverage.open-risk-hotspots-file"].map(|id| shell.run(id, &[]));
    let written = folders();
    shell.run("code-coverage.clear", &[]);

    // Assert
    assert_ne!(without, CommandOutcome::Completed);
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!((before, written, folders()), (Some(0), Some(1), Some(0)));
}

/// Covers COVERAGE-120, COVERAGE-121: an agent gets neither the names nor the numbers of classes in a closed folder, in no state, while a person gets them.
#[test]
fn states_when_a_folder_is_closed_should_tell_an_agent_nothing_of_its_classes() {
    // Arrange
    let shell = shell_with_two_assemblies();
    shell.run("code-coverage.expand-all", &[]);
    let open = state_for_agent(&shell, RESULTS);
    let closed = ClosedFolder::new(shell.files.path("Shop/Prices"), "This folder is closed.");
    shell.context.update(|app| ClosedFolders::close(app, closed));

    // Act
    let told = [RESULTS, WINDOW, HOTSPOTS].map(|id| state_for_agent(&shell, id));

    // Assert
    assert_eq!((&open["classCount"], &open["summary"]["assemblies"]), (&json!(3), &json!(2)));
    let [results, _, hotspots] = &told;
    assert_eq!((&results["classCount"], &results["summary"]["assemblies"]), (&json!(1), &json!(1)));
    assert_eq!((&results["summary"]["numbers"]["coverableLines"], &hotspots["foundCount"]), (&json!(2), &json!(0)));
    assert!(told.iter().all(|state| !state.to_string().contains("Shop.Core")), "{told:?}");
    assert_eq!(shell.state(RESULTS)["classCount"], json!(3));
}

/// Covers COVERAGE-122, COVERAGE-123: the commands answer an agent about a class in a closed folder as about one that does not exist, and give it no file with
/// the results.
#[test]
fn commands_when_a_folder_is_closed_should_refuse_an_agent_as_for_an_unknown_class() {
    // Arrange
    let shell = shell_with_two_assemblies();
    shell.run("code-coverage.expand-all", &[]);
    let closed = ClosedFolder::new(shell.files.path("Shop/Prices"), "This folder is closed.");
    shell.context.update(|app| ClosedFolders::close(app, closed));

    // Act
    let answers =
        |id: &'static str| ["Shop.Core.Price", "Shop.Core.Basket"].map(|class| run_for_agent(&shell, id, &[("assembly", "Shop.Core"), ("class", class)]));
    let (opened, selected) = (answers("code-coverage.open-class"), answers("code-coverage.select-row"));
    let file = run_for_agent(&shell, "code-coverage.open-results-file", &[]);

    // Assert
    for [of_closed, of_unknown] in [opened, selected] {
        assert_ne!(of_closed, CommandOutcome::Completed);
        assert_eq!(of_closed, of_unknown);
    }
    assert_ne!(file, CommandOutcome::Completed);
    assert_eq!(open_text(&shell, &shell.files.path("Shop/Prices/Price.cs")), None);
}

/// Covers COVERAGE-054, COVERAGE-120, COVERAGE-121: what is folded and the levels to group by are worked out for an agent from the classes that it may see, and
/// a group that it folds is folded for it.
#[test]
fn toggle_group_when_an_agent_sees_one_assembly_should_go_by_what_it_sees() {
    // Arrange
    let shell = shell_with_two_assemblies();
    let closed = ClosedFolder::new(shell.files.path("Shop/Prices"), "This folder is closed.");
    shell.context.update(|app| ClosedFolders::close(app, closed));
    let count = |state: &Value, place: &str| state.pointer(place).and_then(Value::as_array).map(Vec::len);
    let (told, of_person) = (state_for_agent(&shell, WINDOW), shell.state(WINDOW));

    // Act
    let outcome = run_for_agent(&shell, "code-coverage.toggle-group", &[("assembly", "Shop.Tests")]);
    let after = state_for_agent(&shell, WINDOW);
    let refused = ["Shop.Core", "Shop.Absent"].map(|assembly| run_for_agent(&shell, "code-coverage.toggle-group", &[("assembly", assembly)]));

    // Assert
    assert_eq!((count(&told, "/content/rows"), count(&of_person, "/content/rows")), (Some(2), Some(2)), "{told}");
    assert_eq!((&told["content"]["rows"][0]["isExpanded"], &of_person["content"]["rows"][0]["isExpanded"]), (&json!(true), &json!(false)));
    assert!(count(&told, "/content/groupings") < count(&of_person, "/content/groupings"), "{told}");
    assert_eq!((outcome, &after["content"]["rows"][0]["isExpanded"]), (CommandOutcome::Completed, &json!(false)), "{after}");
    assert_ne!(refused[0], CommandOutcome::Completed);
    assert_eq!(refused[0], refused[1]);
}

/// Covers COVERAGE-070, COVERAGE-120, COVERAGE-121: an agent is not told that a person lists the hotspots of an assembly of which it may not know, and cannot
/// choose it.
#[test]
fn choose_assembly_when_an_agent_may_not_know_of_it_should_be_as_if_there_were_none() {
    // Arrange
    let shell = shell_with_two_assemblies();
    shell.run("code-coverage.set-view", &[("view", "risk-hotspots")]);
    let closed = ClosedFolder::new(shell.files.path("Shop/Prices"), "This folder is closed.");
    shell.context.update(|app| ClosedFolders::close(app, closed));
    let before = state_for_agent(&shell, WINDOW);

    // Act
    let by_a_person = shell.run("code-coverage.choose-hotspots-assembly", &[("assembly", "Shop.Core")]);
    let told = [WINDOW, HOTSPOTS].map(|id| state_for_agent(&shell, id));
    let refused = ["Shop.Core", "Shop.Absent"].map(|name| run_for_agent(&shell, "code-coverage.choose-hotspots-assembly", &[("assembly", name)]));

    // Assert
    assert_eq!(by_a_person, CommandOutcome::Completed);
    assert_eq!(shell.state(WINDOW)["content"]["assembly"], json!("Shop.Core"));
    assert_eq!(told[0], before);
    assert!(told.iter().all(|state| !state.to_string().contains("Shop.Core")), "{told:?}");
    assert_ne!(refused[0], CommandOutcome::Completed);
    assert_eq!(refused[0], refused[1]);
}

/// Covers COVERAGE-121: an agent gets the path of the chosen file only when that is open to it, measured or not. A closed one is like one without results.
#[test]
fn file_state_when_the_chosen_file_is_closed_should_not_tell_an_agent_which_one_it_is() {
    // Arrange
    let shell = shell_with_two_assemblies();
    let [closed, open] = [shell.files.path("Shop/Prices/Price.cs"), shell.files.write("Shop/Shop.Tests/Unmeasured.cs", "class Unmeasured;\n")];
    let folder = ClosedFolder::new(shell.files.path("Shop/Prices"), "This folder is closed.");
    shell.context.update(|app| ClosedFolders::close(app, folder));

    // Act
    let [of_closed, of_open] = [&closed, &open].map(|path| {
        shell.run("code-coverage.choose-file", &[("path", &path.to_string_lossy())]);
        state_for_agent(&shell, "code-coverage.file")
    });

    // Assert
    assert_eq!((&of_closed["path"], &of_open["path"]), (&Value::Null, &json!(open.to_string_lossy())));
    let without_path = |mut state: Value| {
        state.as_object_mut().and_then(|fields| fields.remove("path"));
        state
    };
    assert_eq!(without_path(of_closed), without_path(of_open));
}

/// Covers COVERAGE-015, COVERAGE-120: a source file behind a link that leads out of the solution counts for a person. For an agent the place decides to which
/// the link leads.
#[test]
fn states_when_a_link_leads_out_of_the_solution_should_count_the_file_for_a_person_only() {
    // Arrange
    let shell = CoverageShell::new();
    shell.files.write("Outside/Ledger.cs", "class Ledger\n{\n}\n");
    shell.files.link_folder("Shop/Linked", "Outside");
    let linked = shell.files.path("Shop/Linked/Ledger.cs");
    let mut results: Value = serde_json::from_str(&shell.results()).expect("the usual results are whole");
    results["Shop.Tests.dll"][linked.to_string_lossy().as_ref()]["Shop.Tests.Ledger"]["Add()"] = json!({ "Lines": { "1": 1 }, "Branches": [] });
    let collectors = shell.begin_run(1);
    let collector = collectors.first().expect("the collector takes part");

    // Act
    shell.end_run(1, TestRunEnding::Completed, Some((collector, &results.to_string())));

    // Assert
    let told = state_for_agent(&shell, RESULTS);
    assert_eq!((&shell.state(RESULTS)["classCount"], &told["classCount"]), (&json!(2), &json!(1)), "{told}");
    assert!(!told.to_string().contains("Ledger"), "{told}");
}
