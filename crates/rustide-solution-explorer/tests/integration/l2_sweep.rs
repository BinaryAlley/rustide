//! Integration tests for the Git links of the Solution Explorer, added in the sweep of stage L2 (specs/git/connections-to-other-features.md, GITLINK-001
//! and GITLINK-020 to GITLINK-025).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, AppContext as _, Entity};
use rustide_commands::{CommandId, CommandOutcome, MenuItem};
use rustide_platform::DISKS_USUALLY_IGNORE_CASE;
use rustide_user_interface::{SolutionExplorerProvider, TreeStatus, register_solution_explorer_provider};
use serde_json::{Value, json};

use crate::{
    search_shell::{SOLUTION_ROW, SearchShell},
    source_control_shell::{FakeSource, SourceControlShell, project_file, register_source, sample_path},
};

/// Returns a provider called `id` whose status for `CUSTOMERUPPER.txt` is `status` and whose Git menu holds the command `command`.
fn provider(id: &'static str, status: TreeStatus, command: &'static str, observed: &Entity<u8>) -> SolutionExplorerProvider {
    let observed = observed.clone();
    SolutionExplorerProvider {
        id,
        file_status: Rc::new(move |path: &Path, _: &App| (path.file_name().and_then(|name| name.to_str()) == Some("CUSTOMERUPPER.txt")).then_some(status)),
        changed_files: Rc::new(|_: &App| Some(Arc::from(Vec::<PathBuf>::new()))),
        context_menu_rows: Rc::new(move |_, _| vec![MenuItem::Command(CommandId::new(command))]),
        observe: Rc::new(move |app: &mut App, callback: Rc<dyn Fn(&mut App)>| app.observe(&observed, move |_, changed_app| callback(changed_app))),
    }
}

/// Returns the status that the state of `shell` gives the row whose text is `text`, or `null` when the row or its status is missing.
fn status_of(shell: &SearchShell, text: &str) -> Value {
    shell.row(text).and_then(|row| row.get("status").cloned()).unwrap_or(Value::Null)
}

/// Returns the toolbar button of `command` in `state`, or an empty value when there is none.
fn toolbar_button(state: &Value, command: &str) -> Value {
    state
        .get("toolbar")
        .and_then(Value::as_array)
        .and_then(|buttons| buttons.iter().find(|button| button.get("command") == Some(&json!(command))))
        .cloned()
        .unwrap_or(Value::Null)
}

/// Returns the status of the row whose text is `text` in `rows`, or `null` when it is not there.
fn status_in(rows: &[Value], text: &str) -> Value {
    rows.iter().find(|row| row.get("text") == Some(&json!(text))).and_then(|row| row.get("status").cloned()).unwrap_or(Value::Null)
}

/// Covers GITLINK-001 and GITLINK-002: a provider that registers after the Solution Explorer exists still gives statuses and changed files, which the
/// explorer follows.
#[test]
fn state_when_a_provider_registers_after_the_solution_explorer_should_show_its_statuses() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let changed = project_file("Sample.Library", "CUSTOMERUPPER.txt");
    let source = shell.context.update(|app| app.new(|_| FakeSource::with([(changed.clone(), TreeStatus::New)], vec![changed])));
    shell.context.update(|app| register_source(app, &source)).expect("the provider is new");
    shell.context.run_until_parked();
    shell.context.run_until_parked();
    drop(shell.run_on("solution-explorer.expand-node", "Sample.Library"));

    // Act
    let statuses = ["CUSTOMERUPPER.txt", "Sample.Library", SOLUTION_ROW].map(|text| status_of(&shell, text));
    let outcome = shell.run("solution-explorer.pending-changes-filter", &[]);
    let filtered = shell.rows();

    // Assert
    assert_eq!(statuses, [json!("new"), json!("unchanged"), json!("unchanged")], "the provider's statuses appear on the tree");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(filtered, [SOLUTION_ROW, "  Sample.Library", "    CUSTOMERUPPER.txt"], "the provider's changed files fill the filter");
}

/// Covers GITLINK-001: of two providers the first that answers a file's status is used, and the Git submenu keeps their rows in registration order.
#[test]
fn state_when_two_providers_register_should_use_the_first_status_and_keep_their_menu_order() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let observed = shell.context.update(|app| app.new(|_| 0_u8));
    shell
        .context
        .update(|app| register_solution_explorer_provider(app, provider("first", TreeStatus::New, "test.first", &observed)))
        .expect("the first id is new");
    shell
        .context
        .update(|app| register_solution_explorer_provider(app, provider("second", TreeStatus::InConflict, "test.second", &observed)))
        .expect("the second id is new");
    shell.context.run_until_parked();
    shell.context.run_until_parked();
    drop(shell.run_on("solution-explorer.expand-node", "Sample.Library"));

    // Act
    let status = status_of(&shell, "CUSTOMERUPPER.txt");
    let key = shell.key("CUSTOMERUPPER.txt");
    drop(shell.run("solution-explorer.select-node", &[("node", &key)]));
    let menu = shell.state().get("contextMenu").and_then(Value::as_array).cloned().unwrap_or_default();
    let git = menu.iter().find(|row| row.get("kind") == Some(&json!("submenu")) && row.get("label") == Some(&json!("Git"))).cloned().unwrap_or(Value::Null);
    let rows = git.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let order: Vec<Value> = rows
        .iter()
        .map(|row| match row.get("kind").and_then(Value::as_str) {
            Some("separator") => json!("separator"),
            _ => row.get("command").cloned().unwrap_or(Value::Null),
        })
        .collect();

    // Assert
    assert_eq!(status, json!("new"), "the first provider's status is used");
    assert_eq!(order, [json!("test.first"), json!("separator"), json!("test.second")], "the rows follow registration order");
}

/// Covers GITLINK-024, SETOOL-002 and SETOOL-011: without a solution the pending changes filter has no button and cannot run, and a solution opened afterwards
/// starts with the filter off.
#[test]
fn run_when_the_pending_changes_filter_is_used_without_a_solution_should_fail_and_change_nothing() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    let command = "solution-explorer.pending-changes-filter";
    let before = shell.state();

    // Act
    let outcome = shell.run(command, &[]);
    let after = shell.state();
    let rows = shell.rows();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "outcome: {outcome:?}");
    assert_eq!(after, before, "nothing changed");
    assert_eq!(rows, Vec::<String>::new(), "no rows appear without a solution");
    assert_eq!(toolbar_button(&after, command), Value::Null, "the button is not there while no solution is open");
    shell.open_solution();
    shell.load.finish_everything();
    shell.context.run_until_parked();
    let button = toolbar_button(&shell.state(), command);
    let said = ["isEnabled", "isChecked", "isImplemented"].map(|field| button.get(field).cloned());
    assert_eq!(said, [Some(json!(true)), Some(json!(false)), Some(json!(true))], "the filter works once a solution is open, and is off: {button}");
}

/// Covers GITLINK-020, GITLINK-021 and GITLINK-024: where disks ignore case, another spelling of a changed file's path names the same tree node, so the
/// pending changes filter shows it, while the folders and the solution above it keep their padlock.
#[test]
fn state_when_a_changed_path_differs_only_in_case_should_mark_its_nodes_and_show_it_in_the_filter() {
    // Arrange
    let changed = project_file("Sample.App", "MODELS/CUSTOMER.CS");
    let shell = SourceControlShell::with_source(FakeSource::with([], vec![changed])).expect("the shell can be set up");
    shell.expand("Sample.App");
    shell.expand("Models");

    // Act
    let statuses = ["Models", "Sample.App", SOLUTION_ROW].map(|text| status_of(&shell.shell, text));
    drop(shell.shell.run("solution-explorer.pending-changes-filter", &[]));
    shell.settle();
    let rows = shell.shell.rows();

    // Assert
    assert_eq!(statuses, [json!("unchanged"), json!("unchanged"), json!("unchanged")], "the folders and the solution show their padlock");
    if DISKS_USUALLY_IGNORE_CASE {
        assert_eq!(rows, [SOLUTION_ROW, "  Sample.App", "    Models", "      Customer.cs"], "the filter shows the file and its nodes");
    } else {
        assert_eq!(rows, Vec::<String>::new(), "the filter shows nothing");
    }
}

/// Covers GITLINK-024 and GITBASE-015: as the provider changes, the pending changes filter keeps the nodes that the user collapsed collapsed.
#[test]
fn change_when_the_provider_changes_should_keep_a_collapsed_node_of_the_pending_changes_filter_collapsed() {
    // Arrange
    let changed = project_file("Sample.Library", "Services/OrderService.cs");
    let shell =
        SourceControlShell::with_source(FakeSource::with([(changed.clone(), TreeStatus::Modified)], vec![changed.clone()])).expect("the shell can be set up");
    drop(shell.shell.run("solution-explorer.pending-changes-filter", &[]));
    shell.settle();
    drop(shell.shell.run_on("solution-explorer.collapse-node", "Services"));
    shell.settle();
    let before = (shell.shell.expansion("Services"), shell.shell.rows());

    // Act
    shell.change_source(|source| {
        source.statuses.insert(changed, TreeStatus::New);
    });
    let after = (shell.shell.expansion("Services"), shell.shell.rows());

    // Assert
    assert_eq!(before.0.as_deref(), Some("collapsed"), "the node starts collapsed");
    assert!(!before.1.iter().any(|line| line.contains("OrderService.cs")), "the child is hidden: {:?}", before.1);
    assert_eq!(after, before, "the node stays collapsed and its child hidden as the provider changes");
}

/// Covers GITLINK-023 and GITLINK-024: rows read in parts, and rows shown by the pending changes filter and by a search inside it, carry their status.
#[test]
fn state_when_rows_are_paged_or_shown_by_the_filter_or_a_search_should_carry_their_status() {
    // Arrange
    let order = project_file("Sample.Library", "Services/OrderService.cs");
    let program = project_file("Sample.App", "Program.cs");
    let customer = project_file("Sample.App", "Models/Customer.cs");
    let source = FakeSource::with(
        [(order.clone(), TreeStatus::Modified), (program.clone(), TreeStatus::New), (customer.clone(), TreeStatus::InConflict)],
        vec![order, program, customer],
    );
    let shell = SourceControlShell::with_source(source).expect("the shell can be set up");
    for node in ["Sample.App", "Models", "Sample.Library", "Services", "Sample.Library.Tests"] {
        shell.expand(node);
    }

    // Act
    let paged = shell.shell.rows_in_parts_of(3);
    drop(shell.shell.run("solution-explorer.pending-changes-filter", &[]));
    shell.settle();
    let filtered = shell.shell.rows_in_parts_of(3);
    let filtered_outline = shell.shell.rows();
    drop(shell.shell.search_for("Order"));
    let searched = shell.shell.rows_in_parts_of(3);
    let searched_outline = shell.shell.rows();

    // Assert
    assert_eq!(
        [status_in(&paged, "OrderService.cs"), status_in(&paged, "Program.cs"), status_in(&paged, "Customer.cs"), status_in(&paged, SOLUTION_ROW)],
        [json!("modified"), json!("new"), json!("conflict"), json!("unchanged")],
        "rows read in parts carry their status, files marked and the solution with its padlock"
    );
    assert_eq!(
        filtered_outline,
        [SOLUTION_ROW, "  Sample.App", "    Models", "      Customer.cs", "    Program.cs", "  Sample.Library", "    Services", "      OrderService.cs"],
        "the filtered tree"
    );
    assert_eq!(
        [status_in(&filtered, "Customer.cs"), status_in(&filtered, "Services"), status_in(&filtered, SOLUTION_ROW)],
        [json!("conflict"), json!("unchanged"), json!("unchanged")],
        "the filtered tree's rows carry their status"
    );
    assert_eq!(searched_outline, [SOLUTION_ROW, "  Sample.Library", "    Services", "      [Order]Service.cs"], "the search inside the filter");
    assert_eq!(
        [status_in(&searched, "OrderService.cs"), status_in(&searched, "Services"), status_in(&searched, SOLUTION_ROW)],
        [json!("modified"), json!("unchanged"), json!("unchanged")],
        "the searched tree's rows carry their status"
    );
}

/// Covers GITLINK-021 and the operator's comparison with Visual Studio (2026-12-21): a project shows the state of its own file, so a changed project
/// file marks the project, leaves the folders and the solution with their padlock, and is not a file node of the pending changes filter.
#[test]
fn state_when_only_the_project_file_changed_should_mark_only_the_project() {
    // Arrange
    let project = sample_path("Sample.App/Sample.App.csproj");
    let shell = SourceControlShell::with_source(FakeSource::with([(project.clone(), TreeStatus::Modified)], vec![project])).expect("the shell can be set up");
    shell.expand("Sample.App");

    // Act
    let statuses = ["Sample.App", "Models", SOLUTION_ROW].map(|text| status_of(&shell.shell, text));
    drop(shell.shell.run("solution-explorer.pending-changes-filter", &[]));
    shell.settle();
    let filtered = shell.shell.rows();

    // Assert
    assert_eq!(
        statuses,
        [json!("modified"), json!("unchanged"), json!("unchanged")],
        "the project is judged by its own file; the folder and the solution keep the padlock"
    );
    assert_eq!(filtered, Vec::<String>::new(), "no file node is changed");
}

/// Covers GITLINK-024: the pending changes filter follows the provider while a search is shown in it, and the search runs again on what the filter shows then.
#[test]
fn change_when_the_provider_changes_while_the_pending_changes_filter_shows_a_search_should_search_again() {
    // Arrange
    let order = project_file("Sample.Library", "Services/OrderService.cs");
    let program = project_file("Sample.App", "Program.cs");
    let source = FakeSource::with([(order.clone(), TreeStatus::Modified), (program.clone(), TreeStatus::New)], vec![order, program.clone()]);
    let shell = SourceControlShell::with_source(source).expect("the shell can be set up");
    drop(shell.shell.run("solution-explorer.pending-changes-filter", &[]));
    shell.settle();
    drop(shell.shell.search_for("Order"));
    let before = shell.shell.rows();

    // Act
    shell.change_source(|changed| {
        changed.changed = vec![program.clone()];
        changed.statuses.insert(program.clone(), TreeStatus::New);
    });
    let after = shell.shell.rows();
    let message = shell.shell.state().pointer("/search/message").cloned().unwrap_or(Value::Null);

    // Assert
    assert_eq!(before, [SOLUTION_ROW, "  Sample.Library", "    Services", "      [Order]Service.cs"], "the search starts with the match: {before:?}");
    assert_eq!(after, Vec::<String>::new(), "the search follows the new state");
    assert_eq!(message, json!("No matching items"), "the message says that nothing matches anymore");
}
