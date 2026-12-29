//! Integration tests for [`register_error_list_window`]: the tool window and its place, the columns, the rows and the empty texts (ERRORLIST-001, ERRORLIST-003
//! to ERRORLIST-005, BUILDBASE-001 to BUILDBASE-003).

use gpui::{VisualTestContext, px, size};
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_error_list_window::{ERROR_LIST_WINDOW, register_error_list_window};
use rustide_user_interface::{CommandDispatcher, SolutionService, StateRegistry};
use rustide_workspace::{EarlierEntries, ErrorListEntry, Severity};
use serde_json::{Value, json};

use crate::error_list_shell::{
    COLUMNS, ENTRIES_STATE, EXPLORER, ErrorListShell, MESSAGE, ORDERS, ROWS, RegisteredFirst, WINDOW_STATE, bounds_of, cell_selector, control_selector,
    heading_selector, homeless, located, press, project_file, row_selector, text_in,
};

/// Returns the innermost split of `node` that the document well is a child of, and the position of the well in it.
fn split_of_documents(node: &Value) -> Option<(&Value, usize)> {
    let children = node.get("children")?.as_array()?;
    let position = children.iter().position(|child| child.pointer("/node/kind") == Some(&json!("documentWell")));
    position.map(|found| (node, found)).or_else(|| children.iter().find_map(|child| split_of_documents(child.get("node")?)))
}

/// Returns where the Error List is in the docked layout of `shell`: `None` unless it is the next pane below the document well, in a column that the tool window
/// on the right is beside; otherwise the part of the column's height that its pane takes, and the window that the pane shows.
fn place_below_documents(shell: &ErrorListShell) -> Option<(f64, String)> {
    let docking = shell.state("shell.docking");
    let (split, position) = split_of_documents(docking.pointer("/layout/docked")?)?;
    let children = split.get("children")?.as_array()?;
    let pane = children.get(position + 1)?;
    let holds = |node: &Value, window: &str| node.to_string().contains(&format!("\"{window}\""));
    if split.get("axis") != Some(&json!("column")) || !holds(pane, ERROR_LIST_WINDOW.as_str()) || holds(split, EXPLORER.as_str()) {
        return None;
    }
    let weights: f64 = children.iter().filter_map(|child| child.get("weight")?.as_f64()).sum();
    Some((pane.get("weight")?.as_f64()? / weights, text_in(pane.get("node")?, "shownWindow")))
}

/// Returns the widths of the headings that `window` draws, from left to right.
fn heading_widths(window: &mut VisualTestContext) -> [f32; 6] {
    COLUMNS.map(|column| f32::from(bounds_of(window, heading_selector(column)).size.width))
}

/// Covers ERRORLIST-001: the window, its state and its title are there without a window on the screen.
#[test]
fn register_error_list_window_when_called_should_add_the_tool_window_and_its_state() {
    // Arrange, Act
    let shell = ErrorListShell::new().expect("the shell can be set up");

    // Assert
    let title = shell.context.read(|app| shell.docking.read(app).tool_window(ERROR_LIST_WINDOW).map(|window| window.entry.title().to_string()));
    assert_eq!(title.as_deref(), Some("Error List"));
    assert!(shell.state(WINDOW_STATE).is_object(), "the window has no state");
}

/// Covers MCPOPTIONS-054: an agent sees an entry about a file in a closed folder with its place, but not the description, which can hold words of the file,
/// in the list and in the window. Every other entry it reads whole, and a person reads all.
#[test]
fn states_when_an_entry_is_about_a_closed_file_should_keep_the_description_from_an_agent() {
    // Arrange
    let closed = if cfg!(windows) { "C:/shop/.git/Hooks.cs" } else { "/shop/.git/Hooks.cs" };
    let entries = [located(Severity::Error, "Shop", closed, 1, "secret-8812"), located(Severity::Error, "Shop", ORDERS, 2, "open-3301")];
    let mut shell = ErrorListShell::with_entries(entries).expect("the shell can be set up");
    let _window = shell.open_window();
    let read = |origin: CommandOrigin, state: &str| {
        shell.context.update(|app| CommandDispatcher::run_for(app, origin, |reader_app| StateRegistry::read(reader_app, state))).unwrap_or_default()
    };

    for (state, rows) in [(ENTRIES_STATE, "entries"), (WINDOW_STATE, "rows")] {
        // Act
        let [for_an_agent, for_a_person] = [CommandOrigin::Agent(None), CommandOrigin::User].map(|origin| read(origin, state));

        // Assert
        let told: Vec<(String, bool)> =
            for_an_agent[rows].as_array().into_iter().flatten().map(|row| (text_in(row, "description"), row.get("withheld").is_some())).collect();
        assert!(told.contains(&(String::new(), true)) && told.contains(&("open-3301".to_owned(), false)) && told.len() == 2, "{state}: {for_an_agent}");
        assert!(!for_an_agent.to_string().contains("secret-8812"), "{state}: {for_an_agent}");
        assert!(for_a_person.to_string().contains("secret-8812") && !for_a_person.to_string().contains("withheld"), "{state}: {for_a_person}");
    }
}

/// Covers the contract of [`rustide_user_interface::RegistrationError`]: a feature registers once.
#[test]
fn register_error_list_window_when_called_twice_should_fail() {
    // Arrange
    let shell = ErrorListShell::new().expect("the shell can be set up");

    // Act
    let again = shell.context.update(|app| register_error_list_window(app, &shell.solution, &shell.docking));

    // Assert
    assert!(again.is_err(), "the window was registered twice");
}

/// Covers BUILDBASE-002: below the documents and left of the pane on the right, whichever window registers first.
#[test]
fn register_error_list_window_when_the_layout_is_the_default_should_dock_it_below_the_documents() {
    for first in [RegisteredFirst::Explorer, RegisteredFirst::ErrorList] {
        // Arrange, Act
        let shell = ErrorListShell::with_order(first).expect("the shell can be set up");

        // Assert
        let (share, shown) = place_below_documents(&shell).unwrap_or_default();
        assert_eq!(shown, "error-list", "first: {first:?}, docking: {}", shell.state("shell.docking"));
        assert!((share - 0.3).abs() < 0.01, "first: {first:?}, the pane takes {share} of the height");
    }
}

/// Covers BUILDBASE-002 and DOCK-036: Reset Window Layout brings the window back to its first place.
#[test]
fn reset_window_layout_when_the_error_list_was_moved_should_dock_it_below_the_documents_again() {
    // Arrange
    let shell = ErrorListShell::new().expect("the shell can be set up");
    let first = place_below_documents(&shell);
    shell.run("window.float", &[("toolWindow", "error-list")]);
    let moved = place_below_documents(&shell);

    // Act
    let outcome = shell.run("window.reset-window-layout", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(first.is_some(), "docking: {}", shell.state("shell.docking"));
    assert_eq!(moved, None);
    assert_eq!(place_below_documents(&shell), first);
}

/// Covers BUILDBASE-002: the pane is drawn below the documents, and does not reach under the pane on the right.
#[test]
fn window_when_drawn_should_end_where_the_pane_on_the_right_begins() {
    // Arrange
    let mut shell = ErrorListShell::new().expect("the shell can be set up");
    shell.open_document(ORDERS);

    // Act
    let mut window = shell.open_window();

    // Assert
    let [rows, documents, explorer] = [ROWS, "sample-document", EXPLORER.as_str()].map(|selector| bounds_of(&mut window, selector));
    assert!(rows.top() > documents.bottom(), "rows: {rows:?}, documents: {documents:?}");
    assert!(rows.right() <= explorer.left(), "rows: {rows:?}, explorer: {explorer:?}");
    assert!(explorer.bottom() >= rows.bottom(), "rows: {rows:?}, explorer: {explorer:?}");
}

/// Covers BUILDBASE-003 and BUILDBASE-001: the row of the View menu works, and brings the closed window back.
#[test]
fn view_error_list_when_the_window_is_closed_should_show_and_activate_it() {
    // Arrange
    let shell = ErrorListShell::new().expect("the shell can be set up");
    shell.run("window.close-tool-window", &[("toolWindow", "error-list")]);
    let closed = shell.state("shell.docking");

    // Act
    let outcome = shell.run("view.error-list", &[]);

    // Assert
    let docking = shell.state("shell.docking");
    assert_eq!(closed["layout"]["closed"], json!(["error-list"]));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((&docking["layout"]["closed"], &docking["active"]), (&json!([]), &json!("error-list")));
}

/// Covers BUILDBASE-003: both shortcuts give the list the focus, so that the keys work in it.
#[test]
fn view_error_list_when_its_shortcuts_are_pressed_should_activate_the_window() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([homeless(Severity::Error, "first"), homeless(Severity::Warning, "last")]).expect("the shell can be set up");
    let mut window = shell.open_window();

    for keys in ["ctrl-w e", "ctrl-\\ e"] {
        shell.select("first", "only");
        shell.open_document(ORDERS);
        window.run_until_parked();
        let was_in_document = shell.is_document_focused(&mut window);

        // Act
        press(&mut window, keys);
        press(&mut window, "end");

        // Assert
        assert!(was_in_document, "keys: {keys}");
        assert_eq!(shell.state("shell.docking")["active"], json!("error-list"), "keys: {keys}");
        assert_eq!(shell.selected(), ["last"], "keys: {keys}");
    }
}

/// Covers ERRORLIST-003: the headings, in their order, the first without a text.
#[test]
fn columns_when_read_should_be_those_of_the_spec() {
    // Arrange
    let shell = ErrorListShell::new().expect("the shell can be set up");

    // Act
    let columns = shell.window_state("columns").as_array().cloned().unwrap_or_default();

    // Assert
    let names: Vec<String> = columns.iter().map(|column| text_in(column, "column")).collect();
    let headings: Vec<String> = columns.iter().map(|column| text_in(column, "heading")).collect();
    assert_eq!(names, COLUMNS);
    assert_eq!(headings, ["", "Code", "Description", "Project", "File", "Line"]);
}

/// Covers ERRORLIST-001 and ERRORLIST-003: the headings are side by side between the toolbar and the rows, and only the description grows with the window.
#[test]
fn columns_when_the_window_gets_wider_should_widen_the_description_only() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([homeless(Severity::Error, "error")]).expect("the shell can be set up");
    let mut window = shell.open_window();
    let headings = COLUMNS.map(|column| bounds_of(&mut window, heading_selector(column)));
    let [toolbar, row] = [control_selector("error-list.toggle-errors"), row_selector(0)].map(|selector| bounds_of(&mut window, selector));
    let narrow = heading_widths(&mut window);

    // Act
    window.simulate_resize(size(px(2_000.0), px(1_000.0)));
    window.run_until_parked();

    // Assert
    let wide = heading_widths(&mut window);
    for ((column, before), after) in COLUMNS.iter().zip(narrow).zip(wide) {
        assert_eq!(after > before + 1.0, *column == "description", "column: {column}, before: {before}, after: {after}");
    }
    for pair in headings.windows(2) {
        let gap = f32::from(pair[1].left() - pair[0].right());
        assert!(gap.abs() <= 1.0, "the headings have a gap or overlap: {headings:?}");
    }
    assert!(headings[0].top() >= toolbar.bottom() && headings[0].bottom() <= row.top(), "toolbar: {toolbar:?}, headings: {headings:?}, row: {row:?}");
    let [severity, code, description, project, file, line] = narrow;
    assert!(severity < line && line < code && code < project, "severity: {severity}, line: {line}, code: {code}, project: {project}");
    assert!((project - file).abs() <= 1.0 && file < description, "project: {project}, file: {file}, description: {description}");
}

/// Covers ERRORLIST-003 and ERRORLIST-004: what each column shows, with the file's name alone and each line of a message below the one before, and nothing
/// where nothing is known. That `\r\n` is one line break is how such files are read everywhere else.
#[test]
fn rows_when_drawn_should_show_what_is_known_of_each_entry() {
    // Arrange
    let path = "/shop/Data/Orders.cs";
    let added = [
        located(Severity::Error, "Shop", path, 12, "first line\nsecond line"),
        located(Severity::Warning, "Shop", path, 7, "windows\r\nline break"),
        ErrorListEntry { code: Some("MSB4011".to_owned()), ..homeless(Severity::Message, "a hint") },
    ];
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let expected = [
        ("severity", ["error", "", "warning", "", "message"]),
        ("code", ["CS0103", "", "CS0103", "", "MSB4011"]),
        ("description", ["first line", "second line", "windows", "line break", "a hint"]),
        ("project", ["Shop", "", "Shop", "", ""]),
        ("file", ["Orders.cs", "", "Orders.cs", "", ""]),
        ("line", ["12", "", "7", "", ""]),
    ];
    for (column, texts) in expected {
        assert_eq!(shell.cells(column), texts, "column: {column}");
        let cell = bounds_of(&mut window, cell_selector(0, column));
        let heading = bounds_of(&mut window, heading_selector(column));
        assert!(cell.left() >= heading.left() && cell.right() <= heading.right() + px(1.0), "column: {column}, cell: {cell:?}, heading: {heading:?}");
    }
    assert_eq!(shell.descriptions(), ["first line\nsecond line", "windows\r\nline break", "a hint"], "agents get the text unchanged");
}

/// Covers ERRORLIST-004: rows are all of one height, whatever is in them, and follow each other without a gap.
#[test]
fn rows_when_a_description_is_long_should_stay_as_tall_as_the_others() {
    // Arrange
    let added =
        [homeless(Severity::Error, "short"), homeless(Severity::Warning, &"a long text ".repeat(200)), homeless(Severity::Message, "one\ntwo\nthree\nfour")];
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let [short, long, broken] = [0, 1, 2].map(|index| bounds_of(&mut window, row_selector(index)));
    assert_eq!((long.size.height, broken.size.height), (short.size.height, short.size.height));
    assert_eq!((long.top(), broken.top()), (short.bottom(), long.bottom()));
    let description = bounds_of(&mut window, cell_selector(1, "description"));
    let project = bounds_of(&mut window, heading_selector("project"));
    assert!(description.right() <= project.left() + px(1.0), "the description runs into the next column: {description:?}, {project:?}");
}

/// Covers ERRORLIST-005: the text for each reason why the list has no rows, and none while it has some or no solution is open.
#[test]
fn message_when_there_are_no_rows_should_say_why() {
    // Arrange
    let mut shell = ErrorListShell::new().expect("the shell can be set up");
    let mut messages = vec![("no solution", shell.window_state("message"))];

    // Act
    shell.open_solution();
    messages.push(("no build yet", shell.window_state("message")));
    shell.source.begin_run(1);
    shell.source.finish_project(&project_file("Shop"), EarlierEntries::Remove);
    shell.publish([]);
    messages.push(("a build without entries", shell.window_state("message")));
    shell.publish([homeless(Severity::Warning, "warning")]);
    messages.push(("an entry", shell.window_state("message")));
    shell.run("error-list.toggle-warnings", &[]);
    messages.push(("a hidden entry", shell.window_state("message")));
    shell.run("error-list.toggle-warnings", &[]);
    shell.context.update(|app| shell.solution.update(app, SolutionService::close));
    shell.settle();
    messages.push(("a closed solution", shell.window_state("message")));

    // Assert
    let expected = [
        ("no solution", Value::Null),
        ("no build yet", json!("Build the solution to see its errors and warnings here.")),
        ("a build without entries", json!("No errors, warnings or messages.")),
        ("an entry", Value::Null),
        ("a hidden entry", json!("No entry matches the filters.")),
        ("a closed solution", Value::Null),
    ];
    assert_eq!(messages, expected);
}

/// Covers ERRORLIST-005: a build that runs and has reported nothing yet leaves the text as it was, before the first build and after one without any entries.
#[test]
fn message_when_a_build_has_reported_nothing_yet_should_keep_the_text_it_had() {
    // Arrange
    let mut shell = ErrorListShell::new().expect("the shell can be set up");
    shell.open_solution();
    let mut messages = Vec::new();

    // Act
    for number in 1..=2 {
        shell.source.begin_run(number);
        shell.publish([]);
        messages.push(shell.window_state("message"));
        shell.source.finish_project(&project_file("Shop"), EarlierEntries::Remove);
        shell.publish([]);
        messages.push(shell.window_state("message"));
    }

    // Assert
    let [not_built, without_entries] = ["Build the solution to see its errors and warnings here.", "No errors, warnings or messages."];
    assert_eq!(messages, [not_built, without_entries, without_entries, without_entries]);
}

/// Covers ERRORLIST-005: the text is centered at the top of the list, and goes away with the first entry.
#[test]
fn message_when_drawn_should_be_centered_at_the_top_of_the_list() {
    // Arrange
    let mut shell = ErrorListShell::new().expect("the shell can be set up");
    shell.open_solution();

    // Act
    let mut window = shell.open_window();
    let [rows, message] = [ROWS, MESSAGE].map(|selector| bounds_of(&mut window, selector));
    shell.publish([homeless(Severity::Error, "error")]);

    // Assert
    let distance = f32::from(message.center().x - rows.center().x);
    assert!(distance.abs() <= 2.0, "rows: {rows:?}, message: {message:?}");
    assert!(message.top() >= rows.top() && message.bottom() < rows.center().y, "rows: {rows:?}, message: {message:?}");
    assert_eq!(window.debug_bounds(MESSAGE), None, "the text is still there");
}

/// Covers ERRORLIST-060 and AGENTS.md rule 61: the list and the window can be read with no window on the screen, which then shows no rows.
#[test]
fn state_when_there_is_no_window_should_still_hold_the_entries() {
    // Arrange, Act
    let shell = ErrorListShell::with_entries([homeless(Severity::Error, "error")]).expect("the shell can be set up");

    // Assert
    assert_eq!(shell.state(ENTRIES_STATE)["entryCount"], json!(1));
    assert_eq!(shell.window_state("rows"), json!([]));
    assert_eq!(text_in(&shell.control("error-list.toggle-errors"), "text"), "1 Error");
}

/// Covers the edge case "The list is closed during a build": entries are collected all the same.
#[test]
fn window_when_closed_while_entries_arrive_should_show_them_once_it_is_back() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([homeless(Severity::Error, "before")]).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run("window.close-tool-window", &[("toolWindow", "error-list")]);
    let is_drawn_while_closed = window.debug_bounds(ROWS).is_some();

    // Act
    shell.publish([homeless(Severity::Warning, "meanwhile")]);
    shell.run("view.error-list", &[]);
    window.run_until_parked();

    // Assert
    assert!(!is_drawn_while_closed);
    assert_eq!(shell.cells("description"), ["before", "meanwhile"]);
}
