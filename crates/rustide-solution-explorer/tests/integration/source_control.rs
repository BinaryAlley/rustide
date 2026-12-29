//! Integration tests for the Git links of the Solution Explorer (specs/git/connections-to-other-features.md, GITLINK-001 to GITLINK-025): status glyphs, the
//! pending changes filter and the Git submenu of the context menus, through the provider extension point.

use std::{path::PathBuf, rc::Rc};

use gpui::AppContext as _;
use rustide_commands::{Command, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, TreeStatus};
use serde_json::{Value, json};

use crate::{
    search_shell::{CLEAR_SEARCH, SOLUTION_ROW, SearchShell, outline, rows_of, selected_text},
    source_control_shell::{FakeSource, STAGE, SourceControlShell, UNDO, project_file, register_source, sample_path, solution_file},
};

/// Returns the sample solution's children expanded so that the files named are visible.
fn expand_all(shell: &SourceControlShell) {
    for node in ["docs", "Sample.App", "Models", "Sample.Library", "Services", "Sample.Library.Tests"] {
        shell.expand(node);
    }
}

/// Returns the status of the row whose text is `text`, or `None` when the row is not there.
fn status_of(shell: &SourceControlShell, text: &str) -> Option<Value> {
    shell.shell.row(text).and_then(|row| row.get("status").cloned())
}

/// Returns a provider source with a changed file of each kind in the sample solution.
fn sample_source() -> FakeSource {
    let statuses = [
        (project_file("Sample.Library", "Services/OrderService.cs"), TreeStatus::Modified),
        (project_file("Sample.App", "Program.cs"), TreeStatus::New),
        (project_file("Sample.App", "Models/Customer.cs"), TreeStatus::InConflict),
        (project_file("Sample.Library", "customer.json"), TreeStatus::Ignored),
        (project_file("Sample.Library", "CUSTOMERUPPER.txt"), TreeStatus::Unchanged),
        (project_file("Sample.Library.Tests", "OrderServiceTests.cs"), TreeStatus::Unchanged),
        (sample_path("readme.md"), TreeStatus::Unchanged),
    ];
    let changed = vec![
        project_file("Sample.Library", "Services/OrderService.cs"),
        project_file("Sample.App", "Program.cs"),
        project_file("Sample.App", "Models/Customer.cs"),
    ];
    FakeSource::with(statuses, changed)
}

/// Covers GITLINK-020, GITLINK-021 and GITLINK-023: status glyphs on files, the padlock on folders and on projects and the solution judged by their own
/// file (operator's comparison with Visual Studio, 2026-12-21), no glyph on other kinds of node, and the state carried in `status`.
#[test]
fn state_when_a_provider_gives_statuses_should_show_them_on_files_and_on_the_nodes_above_them() {
    // Arrange
    let shell = SourceControlShell::with_source(sample_source()).expect("the shell can be set up");
    expand_all(&shell);

    // Act
    let cases = [
        ("OrderService.cs", Some(json!("modified"))),
        ("Program.cs", Some(json!("new"))),
        ("Customer.cs", Some(json!("conflict"))),
        ("customer.json", Some(json!("ignored"))),
        ("CUSTOMERUPPER.txt", Some(json!("unchanged"))),
        ("OrderServiceTests.cs", Some(json!("unchanged"))),
        ("readme.md", Some(json!("unchanged"))),
        ("Services", Some(json!("unchanged"))),
        ("Models", Some(json!("unchanged"))),
        ("Sample.App", Some(json!("unchanged"))),
        ("Sample.Library", Some(json!("unchanged"))),
        ("Sample.Library.Tests", Some(json!("unchanged"))),
        ("docs", Some(Value::Null)),
        (SOLUTION_ROW, Some(json!("unchanged"))),
    ];

    // Assert
    for (text, expected) in cases {
        assert_eq!(status_of(&shell, text), expected, "{text}");
    }
    let dependencies = shell.shell.row("Dependencies").unwrap_or_default();
    assert_eq!(dependencies.get("status"), Some(&Value::Null), "a node that is no file or folder has no glyph: {dependencies}");
}

/// Covers SETREE-042 and GITLINK-021: a project that failed to load and the row below it have no status glyph.
#[test]
fn state_when_a_project_failed_to_load_should_show_no_status_on_it() {
    // Arrange
    let shell = SourceControlShell::with_source(sample_source()).expect("the shell can be set up");

    // Act
    shell.shell.load.fail_project("Sample.Library");
    shell.settle();
    shell.expand("Sample.Library (unloaded)");

    // Assert
    let state = shell.shell.state();
    let rows = state.get("rows").and_then(Value::as_array).expect("the tree has rows");
    let statuses: Vec<_> = rows.iter().filter(|row| row.get("text") == Some(&json!("Sample.Library (unloaded)"))).map(|row| row.get("status")).collect();
    assert_eq!(statuses, [Some(&Value::Null), Some(&Value::Null)]);
    assert_eq!(status_of(&shell, "Sample.App"), Some(json!("unchanged")), "other projects keep theirs");
}

/// Covers GITLINK-021: a project and the solution are judged by what is under them in the tree, so a changed file on disk that is not in the tree leaves them
/// with the padlock.
#[test]
fn state_when_a_changed_file_is_not_in_the_tree_should_keep_the_padlock() {
    // Arrange
    let source = FakeSource::with([], vec![sample_path("outside.txt")]);
    let shell = SourceControlShell::with_source(source).expect("the shell can be set up");
    expand_all(&shell);

    // Act
    let statuses: Vec<Value> = [SOLUTION_ROW, "docs", "Sample.App", "Sample.Library", "Sample.Library.Tests", "CUSTOMERUPPER.txt"]
        .into_iter()
        .map(|text| status_of(&shell, text).unwrap_or(Value::Null))
        .collect();

    // Assert
    assert_eq!(statuses, [json!("unchanged"), Value::Null, json!("unchanged"), json!("unchanged"), json!("unchanged"), json!("unchanged")]);
}

/// Covers GITLINK-022: while the first state is being read, every status slot stays empty.
#[test]
fn state_when_the_provider_has_not_read_should_have_no_statuses() {
    // Arrange
    let source = FakeSource { is_ready: false, ..FakeSource::default() };
    let shell = SourceControlShell::with_source(source).expect("the shell can be set up");
    expand_all(&shell);

    // Act
    let statuses: Vec<Value> = [SOLUTION_ROW, "docs", "Sample.App", "Sample.Library", "CUSTOMERUPPER.txt"]
        .into_iter()
        .map(|text| status_of(&shell, text).unwrap_or(Value::Null))
        .collect();

    // Assert
    assert_eq!(statuses, vec![Value::Null; 5]);
}

/// Covers GITLINK-023: a staged file looks like any other changed file of its kind, and its row carries that state.
#[test]
fn state_when_a_file_is_staged_should_show_the_same_status_as_an_unstaged_one() {
    // Arrange
    let staged = project_file("Sample.Library", "Services/OrderService.cs");
    let unstaged = project_file("Sample.Library", "CUSTOMERUPPER.txt");
    let source = FakeSource::with([(staged.clone(), TreeStatus::Modified), (unstaged.clone(), TreeStatus::Modified)], vec![staged, unstaged]);
    let shell = SourceControlShell::with_source(source).expect("the shell can be set up");
    expand_all(&shell);

    // Act
    let statuses: Vec<Value> = ["OrderService.cs", "CUSTOMERUPPER.txt"].into_iter().map(|text| status_of(&shell, text).unwrap_or(Value::Null)).collect();

    // Assert
    assert_eq!(statuses[0], statuses[1], "both are modified");
    assert_eq!(statuses, vec![json!("modified"); 2]);
}

/// Covers GITLINK-022: only the visible rows ask for their glyph, and a state read asks only for the rows of its part.
#[test]
fn state_when_a_project_holds_many_files_should_ask_the_provider_only_for_visible_rows() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    let source = shell.context.update(|app| app.new(|_| FakeSource::default()));
    shell.context.update(|app| register_source(app, &source)).expect("the provider is new");
    shell.open_solution();
    let names: Vec<String> = (0..400).map(|index| format!("Invoice{index:03}.cs")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    shell.load.read_solution();
    shell.load.evaluate_project_with("Sample.Library", &names);
    shell.load.evaluate_project("Sample.App");
    shell.load.evaluate_project("Sample.Library.Tests");
    shell.load.finish();
    shell.context.run_until_parked();
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    shell.context.run_until_parked();
    let row_count = shell.state().get("rowCount").and_then(Value::as_u64).unwrap_or_default();
    source.update(&mut shell.context, |source, _| source.reset_queries());

    // Act
    let window = shell.open_window();
    window.run_until_parked();
    let on_screen = shell.context.read(|app| source.read(app).query_count());
    let asked: Vec<PathBuf> = shell.context.read(|app| source.read(app).queried.borrow().iter().cloned().collect());
    source.update(&mut shell.context, |source, _| source.reset_queries());
    let part = shell.part(Some(4), Some(20));
    let in_part = shell.context.read(|app| source.read(app).query_count());

    // Assert
    assert!(row_count > 400, "the tree holds the project's files: {row_count}");
    assert!(on_screen > 0, "the rows on screen ask for their glyphs");
    let row_count = usize::try_from(row_count).unwrap_or_default();
    assert!(asked.len() < row_count / 4, "only the rows on screen asked: {} distinct of {row_count}", asked.len());
    assert!(
        !asked.iter().any(|path| path.file_name().is_some_and(|name| name == "Invoice399.cs")),
        "a row far below the screen did not ask: {} asked",
        asked.len()
    );
    assert!(in_part > 0 && in_part <= 20, "the part of twenty rows asked only for its own rows: {in_part}");
    assert_eq!(rows_of(&part).len(), 20);
}

/// Covers GITLINK-024: the glyphs follow the provider as the files change, and a project and the solution show the state of their own file only.
#[test]
fn state_when_the_provider_changes_should_update_the_glyphs_and_the_nodes_above_them() {
    // Arrange
    let shell = SourceControlShell::with_source(FakeSource::default()).expect("the shell can be set up");
    expand_all(&shell);
    let before = [status_of(&shell, "OrderService.cs"), status_of(&shell, "Sample.Library"), status_of(&shell, SOLUTION_ROW)];

    // Act
    shell.change_source(|state| {
        state.statuses.insert(project_file("Sample.Library", "Services/OrderService.cs"), TreeStatus::Modified);
        state.statuses.insert(sample_path("Sample.Library/Sample.Library.csproj"), TreeStatus::Modified);
        state.statuses.insert(solution_file(), TreeStatus::Modified);
        state.changed.push(project_file("Sample.Library", "Services/OrderService.cs"));
    });
    let after = [status_of(&shell, "OrderService.cs"), status_of(&shell, "Sample.Library"), status_of(&shell, SOLUTION_ROW)];

    // Assert
    assert_eq!(before, [Some(json!("unchanged")), Some(json!("unchanged")), Some(json!("unchanged"))]);
    assert_eq!(after, [Some(json!("modified")), Some(json!("modified")), Some(json!("modified"))]);
}

/// Covers GITLINK-020 and GITLINK-021 and the operator's comparison with Visual Studio (2026-12-21): a folder keeps the padlock when a file in it
/// changes, and only a project or the solution whose own file changed shows the red check mark.
#[test]
fn state_when_only_a_file_inside_a_folder_changes_should_keep_the_folders_and_solution_unchanged() {
    // Arrange
    let changed = project_file("Sample.Library", "Services/OrderService.cs");
    let shell = SourceControlShell::with_source(FakeSource::with([(changed.clone(), TreeStatus::Modified)], vec![changed])).expect("the shell can be set up");
    expand_all(&shell);

    // Act
    let statuses = ["OrderService.cs", "Services", "Sample.Library", SOLUTION_ROW].map(|text| status_of(&shell, text));

    // Assert
    assert_eq!(
        statuses,
        [Some(json!("modified")), Some(json!("unchanged")), Some(json!("unchanged")), Some(json!("unchanged"))],
        "the modified file has the red check mark, the folders and solution its padlock"
    );
}

/// Covers GITLINK-024 and SETOOL-011: the pending changes filter shows only the files with changes and the nodes above them, follows the state, and the
/// toolbar button says whether it is on.
#[test]
fn run_when_the_pending_changes_filter_is_toggled_should_show_only_changed_files_and_the_nodes_above_them() {
    // Arrange
    let source = sample_source();
    let shell = SourceControlShell::with_source(source).expect("the shell can be set up");
    let full_rows = shell.shell.rows();
    let off_button = shell.toolbar_button("solution-explorer.pending-changes-filter");

    // Act
    let turned_on = shell.shell.run("solution-explorer.pending-changes-filter", &[]);
    let filtered = shell.shell.rows();
    let on_button = shell.toolbar_button("solution-explorer.pending-changes-filter");
    shell.change_source(|state| {
        state.changed = vec![project_file("Sample.App", "Program.cs")];
        state.statuses.insert(project_file("Sample.Library", "Services/OrderService.cs"), TreeStatus::Unchanged);
        state.statuses.insert(project_file("Sample.App", "Program.cs"), TreeStatus::New);
    });
    let followed = shell.shell.rows();
    let turned_off = shell.shell.run("solution-explorer.pending-changes-filter", &[]);
    let restored = shell.shell.rows();
    let off_again = shell.toolbar_button("solution-explorer.pending-changes-filter");

    // Assert
    assert_eq!(turned_on, CommandOutcome::Completed);
    assert_eq!(
        filtered,
        [SOLUTION_ROW, "  Sample.App", "    Models", "      Customer.cs", "    Program.cs", "  Sample.Library", "    Services", "      OrderService.cs",],
        "the changed files with the nodes above them"
    );
    assert_eq!(off_button.get("isChecked"), Some(&json!(false)), "the button says whether it is on: {off_button}");
    assert_eq!(on_button.get("isChecked"), Some(&json!(true)), "{on_button}");
    assert_eq!(on_button.get("isImplemented"), Some(&json!(true)), "the filter works: {on_button}");
    assert_eq!(followed, [SOLUTION_ROW, "  Sample.App", "    Program.cs"], "the filter follows the state");
    assert_eq!(turned_off, CommandOutcome::Completed);
    assert_eq!(restored, full_rows, "turning the filter off shows the full tree again");
    assert_eq!(off_again.get("isChecked"), Some(&json!(false)), "{off_again}");
    shell.expand("Sample.Library");
    shell.expand("Services");
    assert_eq!(status_of(&shell, "OrderService.cs"), Some(json!("unchanged")), "glyphs follow the state while the filter is off too");
    assert_eq!(status_of(&shell, "Sample.App"), Some(json!("unchanged")), "a project shows only the state of its own file");
}

/// Covers GITLINK-024: with the pending changes filter on, a search looks only among the files that have changes and the nodes above them.
#[test]
fn file_nesting_when_the_pending_changes_filter_is_on_should_keep_the_selected_file_and_what_is_collapsed() {
    // Arrange
    let shell = SourceControlShell::with_source(sample_source()).expect("the shell can be set up");
    shell.shell.run("solution-explorer.pending-changes-filter", &[]);
    shell.shell.run_on("solution-explorer.select-node", "Program.cs");
    shell.shell.run_on("solution-explorer.collapse-node", "Sample.Library");
    let before = (shell.shell.selected(), shell.shell.rows());

    // Act
    let outcome = shell.shell.run("solution-explorer.file-nesting", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(before.0.as_deref(), Some("Program.cs"));
    assert_eq!((shell.shell.selected(), shell.shell.rows()), before);
}

#[test]
fn search_for_when_the_pending_changes_filter_is_on_should_find_only_changed_files() {
    // Arrange
    let source = FakeSource::with(
        [(project_file("Sample.Library", "Services/OrderService.cs"), TreeStatus::Modified)],
        vec![project_file("Sample.Library", "Services/OrderService.cs")],
    );
    let shell = SourceControlShell::with_source(source).expect("the shell can be set up");
    let unfiltered = shell.shell.rows();
    shell.shell.run("solution-explorer.pending-changes-filter", &[]);
    let filtered = shell.shell.rows();

    // Act
    let found = shell.shell.search_for("Order");
    let matching = shell.shell.rows();
    let missing = shell.shell.search_for("Customer");
    let none = shell.shell.rows();
    let message = shell.shell.state().pointer("/search/message").cloned().unwrap_or(Value::Null);
    shell.shell.run(CLEAR_SEARCH, &[]);
    let cleared = shell.shell.rows();
    shell.shell.run("solution-explorer.pending-changes-filter", &[]);
    let full = shell.shell.rows();

    // Assert
    assert_eq!(found, CommandOutcome::Completed);
    assert_eq!(matching, [SOLUTION_ROW, "  Sample.Library", "    Services", "      [Order]Service.cs"], "the changed file that matches");
    assert_eq!(missing, CommandOutcome::Completed);
    assert_eq!(none, Vec::<String>::new(), "no unchanged file is found inside the filter");
    assert_eq!(message, json!("No matching items"));
    assert_eq!(cleared, filtered, "clearing the search shows the filtered tree again");
    assert_eq!(full, unfiltered, "and turning the filter off shows the whole solution");
    assert!(full.iter().any(|row| row.contains("Sample.Library")), "rows: {full:?}");
}

/// Covers GITLINK-025 and GITLINK-001: the rows a provider gives fill the "Git" submenu of the node's context menu, in the state and with each command's
/// implementation; without a provider the submenu stays empty.
#[test]
fn state_when_a_provider_gives_menu_rows_should_fill_the_git_submenu_of_the_nodes_menu() {
    // Arrange
    let shell = SourceControlShell::with_source(FakeSource::default()).expect("the shell can be set up");
    shell
        .shell
        .context
        .update(|app| {
            CommandDispatcher::register(app, Command::new(STAGE, "Stage"), Some(Rc::new(|_, _| Ok(()))))?;
            CommandDispatcher::register_placeholder(app, Command::new(UNDO, "Undo Changes"))
        })
        .expect("the test commands are new");
    for node in ["Sample.App", "Models"] {
        shell.expand(node);
    }
    shell.select("Customer.cs");
    drop(shell.shell.context.read(|app| shell.source.read(app).take_menu_queries()));

    // Act
    let file_menu = shell.git_submenu();
    let file_queries = shell.shell.context.read(|app| shell.source.read(app).take_menu_queries());
    shell.select("Models");
    drop(shell.shell.context.read(|app| shell.source.read(app).take_menu_queries()));
    let folder_menu = shell.git_submenu();
    let folder_queries = shell.shell.context.read(|app| shell.source.read(app).take_menu_queries());
    shell.select("Sample.App");
    drop(shell.shell.context.read(|app| shell.source.read(app).take_menu_queries()));
    let project_menu = shell.git_submenu();
    let project_queries = shell.shell.context.read(|app| shell.source.read(app).take_menu_queries());
    shell.select(SOLUTION_ROW);
    drop(shell.shell.context.read(|app| shell.source.read(app).take_menu_queries()));
    let solution_menu = shell.git_submenu();
    let solution_queries = shell.shell.context.read(|app| shell.source.read(app).take_menu_queries());
    let whole = shell.shell.state();

    // Assert
    let commands = |rows: &[Value]| -> Vec<Option<String>> { rows.iter().map(|row| row.get("command").and_then(Value::as_str).map(str::to_owned)).collect() };
    assert_eq!(commands(&file_menu), [Some(STAGE.as_str().to_owned()), None, Some(UNDO.as_str().to_owned())], "file rows: {file_menu:?}");
    assert_eq!(file_menu[0].get("isImplemented"), Some(&json!(true)), "an implemented command: {file_menu:?}");
    assert_eq!(file_menu[1].get("kind"), Some(&json!("separator")));
    assert_eq!(file_menu[2].get("isImplemented"), Some(&json!(false)), "a command that does nothing yet: {file_menu:?}");
    assert_eq!(file_menu[2].get("label"), Some(&json!("Undo Changes")));
    assert_eq!(
        file_queries,
        [(rustide_workspace::NodeKind::File(rustide_workspace::FileKind::CSharp), Some(project_file("Sample.App", "Models/Customer.cs")))]
    );
    assert_eq!(commands(&folder_menu), [Some(STAGE.as_str().to_owned())], "folder rows: {folder_menu:?}");
    assert_eq!(folder_queries.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(), [rustide_workspace::NodeKind::Folder]);
    assert_eq!(folder_queries.first().and_then(|(_, path)| path.clone()), Some(sample_path("Sample.App/Models")));
    assert_eq!(commands(&project_menu), [Some(STAGE.as_str().to_owned())], "project rows: {project_menu:?}");
    assert_eq!(project_queries.iter().map(|(kind, _)| format!("{kind:?}")).collect::<Vec<_>>(), ["Project(Web)"]);
    assert_eq!(project_queries.first().and_then(|(_, path)| path.clone()), Some(sample_path("Sample.App/Sample.App.csproj")));
    assert_eq!(commands(&solution_menu), [Some(STAGE.as_str().to_owned())], "solution rows: {solution_menu:?}");
    assert_eq!(solution_queries.iter().map(|(kind, _)| format!("{kind:?}")).collect::<Vec<_>>(), ["Solution"]);
    assert_eq!(solution_queries.first().and_then(|(_, path)| path.clone()), Some(solution_file()));
    let git_row = whole
        .get("contextMenu")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|entry| entry.get("label") == Some(&json!("Git"))))
        .cloned()
        .unwrap_or_default();
    assert_eq!(git_row.get("isImplemented"), Some(&json!(true)), "the submenu holds a command that works: {git_row}");
}

/// Covers GITLINK-001: without a provider, Solution Explorer shows no statuses and its "Git" submenu has no rows and is drawn as not implemented.
#[test]
fn state_when_no_provider_is_registered_should_show_no_status_and_an_empty_git_submenu() {
    // Arrange
    let shell = SourceControlShell::without_provider().expect("the shell can be set up");
    for node in ["Sample.App", "Models"] {
        shell.expand(node);
    }
    shell.select("Customer.cs");

    // Act
    let menu = shell.git_submenu();
    let row = shell.shell.row("Customer.cs").unwrap_or_default();
    let git_row = shell
        .shell
        .state()
        .get("contextMenu")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|entry| entry.get("label") == Some(&json!("Git"))))
        .cloned()
        .unwrap_or_default();

    // Assert
    assert_eq!(row.get("status"), Some(&Value::Null), "no glyphs without a provider: {row}");
    assert_eq!(menu, Vec::<Value>::new());
    assert_eq!(git_row.get("isImplemented"), Some(&json!(false)), "an empty Git submenu offers nothing that works: {git_row}");
}

/// Returns the shell with four changed files in the sample solution and the pending changes filter on.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
fn shell_with_filter() -> SourceControlShell {
    let files = [("Sample.App", "Models/Customer.cs"), ("Sample.Library", "Services/OrderService.cs")];
    let further = [("Sample.Library", "customer.json"), ("Sample.Library", "CUSTOMERUPPER.txt")];
    let changed: Vec<PathBuf> = files.into_iter().chain(further).map(|(project, file)| project_file(project, file)).collect();
    let statuses: Vec<_> = changed.iter().map(|path| (path.clone(), TreeStatus::Modified)).collect();
    let shell = SourceControlShell::with_source(FakeSource::with(statuses, changed)).expect("the shell can be set up");
    shell.shell.run("solution-explorer.pending-changes-filter", &[]);
    shell.settle();
    shell
}

/// Covers OUTSIDE-062, OUTSIDE-064 and SESEARCH-056: in the pending changes filter, and in a search inside it, a new tree keeps the selected item and the
/// collapsed nodes, and the rows are never gone in between.
#[test]
fn evaluated_project_when_the_pending_changes_filter_is_on_should_keep_what_is_selected_and_collapsed() {
    for searched in ["", "customer"] {
        // Arrange
        let shell = shell_with_filter();
        if !searched.is_empty() {
            shell.shell.search_for(searched);
        }
        shell.shell.run_on("solution-explorer.collapse-node", "Models");
        shell.shell.run_on("solution-explorer.select-node", "customer.json");
        let before = shell.shell.rows();

        // Act
        shell.shell.load.evaluate_project_with("Sample.Library", &["Services/OrderService.cs", "customer.json", "CUSTOMERUPPER.txt", "New.cs"]);
        let mut steps = Vec::new();
        shell.shell.at_each_step(|state| steps.push((outline(state), selected_text(state))));

        // Assert
        assert_eq!(shell.shell.expansion("Models").as_deref(), Some("collapsed"), "searched: {searched}");
        assert!(before.iter().any(|row| row.contains("Models")), "searched: {searched}: {before:?}");
        for (rows, selected) in steps {
            assert_eq!(rows, before, "searched: {searched}");
            assert_eq!(selected.as_deref(), Some("customer.json"), "searched: {searched}");
        }
    }
}

/// Covers OUTSIDE-062 and OUTSIDE-064: when the selected item is no longer among the rows of the pending changes filter, or of a search inside it, the next
/// item is selected, whether the solution has lost it or it has no changes anymore.
#[test]
fn evaluated_project_when_the_selected_item_leaves_the_pending_changes_filter_should_select_the_next_one() {
    for (searched, is_deleted) in [("", true), ("", false), ("customer", true), ("customer", false)] {
        // Arrange
        let shell = shell_with_filter();
        if !searched.is_empty() {
            shell.shell.search_for(searched);
        }
        shell.shell.run_on("solution-explorer.select-node", "customer.json");
        let selected_before = shell.shell.selected();

        // Act
        if is_deleted {
            shell.shell.load.evaluate_project_with("Sample.Library", &["Services/OrderService.cs", "CUSTOMERUPPER.txt"]);
            shell.settle();
        } else {
            shell.change_source(|source| source.changed.retain(|path| !path.ends_with("customer.json")));
        }

        // Assert
        assert_eq!(selected_before.as_deref(), Some("customer.json"), "searched: {searched}, deleted: {is_deleted}");
        assert_eq!(shell.shell.selected().as_deref(), Some("CUSTOMERUPPER.txt"), "searched: {searched}, deleted: {is_deleted}");
    }
}

/// Covers OUTSIDE-062: nobody knows what is in a project that cannot be read, or what has changed while no provider says so, so the selected item of the
/// pending changes filter is remembered for that time.
#[test]
fn state_when_nothing_is_known_of_the_selected_item_for_a_while_should_select_it_again_in_the_pending_changes_filter() {
    for is_provider_silent in [false, true] {
        // Arrange
        let shell = shell_with_filter();
        shell.shell.run_on("solution-explorer.collapse-node", "Models");
        shell.shell.run_on("solution-explorer.select-node", "customer.json");
        if is_provider_silent {
            shell.change_source(|source| source.is_ready = false);
        } else {
            shell.shell.load.fail_project("Sample.Library");
            shell.settle();
        }
        let selected_meanwhile = shell.shell.selected();

        // Act
        if is_provider_silent {
            shell.change_source(|source| source.is_ready = true);
        } else {
            shell.shell.load.evaluate_project("Sample.Library");
            shell.settle();
        }

        // Assert
        assert_eq!(selected_meanwhile, None, "silent provider: {is_provider_silent}");
        assert_eq!(shell.shell.selected().as_deref(), Some("customer.json"), "silent provider: {is_provider_silent}");
        assert_eq!(shell.shell.expansion("Models").as_deref(), Some("collapsed"), "silent provider: {is_provider_silent}");
    }
}

/// Covers GITLINK-024: a pending changes filter with no provider shows no files.
#[test]
fn run_when_the_pending_changes_filter_is_on_without_a_provider_should_show_no_rows() {
    // Arrange
    let shell = SourceControlShell::without_provider().expect("the shell can be set up");

    // Act
    shell.shell.run("solution-explorer.pending-changes-filter", &[]);
    let rows = shell.shell.rows();

    // Assert
    assert_eq!(rows, Vec::<String>::new(), "no provider gives no changed files");
}
