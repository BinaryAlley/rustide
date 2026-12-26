//! Integration tests for Find All References and its window (specs/editor/find-all-references.md), with a language service that the test plays.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{App, Modifiers, MouseButton, VisualTestContext, point, px, size};
use rustide_commands::{CommandArguments, CommandAvailability, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{
    CompletionItemKind, DeclarationPlace, DescriptionPart, FoundReferences, LanguageServiceError, ReferenceDefinition, ReferenceKind, ReferencePlace,
    ReferenceSearchStep, SymbolLocation, SymbolRelation, fixtures::FakeLanguageService,
};
use rustide_text::ByteOffset;
use rustide_user_interface::{CommandDispatcher, MainWindow, SolutionService, StateRegistry, StatusMessage, ToolWindowId, install_key_bindings};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// The file that is open: the class, and a use of it.
const BASKET: &str = "class Basket { }\nclass Use { Basket first; }\nclass Rest { }\n";

/// A file that is not open, with a use of a constructor.
const SHELF: &str = "class Shelf { }\n    class More\n    {\n        Basket Make() => new Basket();\n    }\n";

/// The project of all places.
const PROJECT: &str = "Orchard.App";

/// A shell with an open file, and what a search of the class in it finds.
struct ReferencesShell {
    /// The shell.
    editor: EditorFixture,
    /// The language service.
    service: Arc<FakeLanguageService>,
    /// The file that is open.
    basket: PathBuf,
    /// The file that is not.
    shelf: PathBuf,
}

impl ReferencesShell {
    /// Creates the shell with the caret in front of the name of the class. A search waits for what the test tells.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or a file could not be written or opened.
    fn new() -> Result<Self, String> {
        let editor = EditorFixture::new()?;
        let service = Arc::new(FakeLanguageService::default());
        editor.classify_csharp_semantically_with(&service);
        service.find_references_in(Vec::new());
        let shelf = editor.file("Shelf.cs", SHELF)?;
        let basket = editor.open("Basket.cs", BASKET)?;
        editor.run("editor.set-selection", &[("anchor", "6"), ("head", "6")]);
        Ok(Self { editor, service, basket, shelf })
    }

    /// Creates the shell in which a search has found everything.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or the search did not start.
    fn with_results() -> Result<Self, String> {
        let shell = Self::new()?;
        shell.search(0)?;
        Ok(shell)
    }

    /// Runs the command, which begins the search with the number `call`, and tells it everything.
    ///
    /// # Errors
    ///
    /// Returns the outcome of a command that failed.
    fn search(&self, call: usize) -> Result<(), String> {
        let outcome = self.editor.run("edit.find-all-references", &[]);
        self.service.tell_references(call, Ok(self.found()));
        self.finish(call, "Basket");
        if outcome == CommandOutcome::Completed { Ok(()) } else { Err(format!("{outcome:?}")) }
    }

    /// Ends the search with the number `call`, which was for `symbol`.
    fn finish(&self, call: usize, symbol: &str) {
        self.service.tell_references(call, Ok(ReferenceSearchStep::Finished { symbol: symbol.to_owned(), has_more: false }));
        self.editor.settle();
    }

    /// Returns two uses of the class, one in each file, and one of a class of a library.
    fn found(&self) -> ReferenceSearchStep {
        let definition = |number: u32, code: &str, declaration: Option<DeclarationPlace>| ReferenceDefinition {
            number,
            code: vec![DescriptionPart { text: code.to_owned(), classification: None }],
            kind: CompletionItemKind::Class,
            declaration,
        };
        let declaration = DeclarationPlace { path: Arc::from(self.basket.as_path()), line: 1, column: 7 };
        let places = vec![
            place(&self.basket, (2, 13), "class Use { Basket first; }", (12, ReferenceKind::Other, 0)),
            place(&self.shelf, (4, 30), "Basket Make() => new Basket();", (21, ReferenceKind::Constructor, 0)),
            place(&self.shelf, (4, 9), "Basket Make() => new Basket();", (0, ReferenceKind::Other, 1)),
        ];
        let definitions = vec![definition(0, "class Basket", Some(declaration)), definition(1, "class Library", None)];
        ReferenceSearchStep::Found(FoundReferences { definitions, places })
    }

    /// Returns the state of the window that was used last.
    fn state(&self) -> Value {
        self.editor.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null)
    }

    /// Returns the field `name` of the state.
    fn field(&self, name: &str) -> Value {
        self.state().get(name).cloned().unwrap_or(Value::Null)
    }

    /// Returns the ids and the counts of the groups.
    fn groups(&self) -> Vec<(String, u64)> {
        let groups = self.field("groups").as_array().cloned().unwrap_or_default();
        let told = |group: &Value| Some((group.get("id")?.as_str()?.to_owned(), group.get("count")?.as_u64()?));
        groups.iter().filter_map(told).collect()
    }

    /// Returns of every place whether the list shows it.
    fn shown(&self) -> Vec<bool> {
        let locations = self.field("locations").as_array().cloned().unwrap_or_default();
        locations.iter().filter_map(|location| location.get("isShown")?.as_bool()).collect()
    }

    /// Returns the name of the active file and the caret in it.
    fn caret(&self) -> (Option<String>, u64) {
        let name = self.editor.active_path().and_then(|path| Some(Path::new(&path).file_name()?.to_str()?.to_owned()));
        (name, self.editor.selection().1)
    }

    /// Returns what the status bar says.
    fn status(&self) -> String {
        self.editor.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Closes the tool window `id`.
    fn close_window(&self, id: &'static str) {
        let closed = self.editor.context.update(|app| self.editor.docking.update(app, |docking, context| docking.close(ToolWindowId::new(id), context)));
        assert!(closed.is_ok(), "{id} is a tool window: {closed:?}");
        self.editor.settle();
    }

    /// Runs `id` with `arguments` for an agent.
    fn run_for_agent(&self, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), arguments, app);
        let outcome = self.editor.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), run));
        self.editor.settle();
        outcome
    }

    /// Returns the numbers of the windows with results, and which of them was used last.
    fn windows(&self) -> Vec<(u64, bool, bool)> {
        let state = self.editor.context.read(|app| StateRegistry::read(app, "symbol-results.windows")).unwrap_or(Value::Null);
        let windows = state.get("windows").and_then(Value::as_array).cloned().unwrap_or_default();
        let told = |window: &Value| Some((window.get("window")?.as_u64()?, window.get("isKept")?.as_bool()?, window.get("isUsedLast")?.as_bool()?));
        windows.iter().filter_map(told).collect()
    }
}

/// Returns a use of the name with six characters at `line` and `column` of `path`, whose line `code` has it at `start`.
fn place(path: &Path, (line, column): (u32, u32), code: &str, (start, kind, definition): (usize, ReferenceKind, u32)) -> ReferencePlace {
    ReferencePlace {
        definition,
        project: Arc::from(PROJECT),
        path: Arc::from(path),
        start_line: line,
        start_column: column,
        end_line: line,
        end_column: column + 6,
        kind,
        code: vec![DescriptionPart { text: code.to_owned(), classification: None }],
        name_in_code: ByteOffset::new(start)..ByteOffset::new(start + 6),
    }
}

/// Covers FINDREF-001: the command has both shortcuts, of which menus show the one with two parts, and the argument that Go To Definition has.
#[test]
fn command_when_find_all_references_is_looked_up_should_have_its_shortcuts_and_the_path() {
    // Arrange
    let shell = ReferencesShell::new().expect("the shell can be set up");

    // Act
    let command = shell.editor.command("edit.find-all-references").expect("the command is registered");

    // Assert
    assert_eq!((command.label, command.shortcut, command.more_shortcuts), ("Find All References", Some("Ctrl+K, R"), &["Shift+F12"][..]));
    assert_eq!(command.parameters.iter().map(|parameter| (parameter.name, parameter.is_required)).collect::<Vec<_>>(), [("path", false)]);
    assert!(shell.editor.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("edit.find-all-references"))));
}

/// Covers FINDREF-003, FINDREF-004 and FINDREF-007: the window opens before anything is found and selects nothing. It fills while the search goes on, in groups
/// that count up, and has the names of the symbol once that is known.
#[test]
fn find_all_references_when_places_come_should_show_them_while_the_search_goes_on() {
    // Arrange
    let shell = ReferencesShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.editor.run("edit.find-all-references", &[]);
    let at_once = shell.state();
    shell.service.tell_references(0, Ok(shell.found()));
    shell.editor.settle();
    let meanwhile = (shell.field("isSearching"), shell.field("tabTitle"), shell.groups());
    shell.finish(0, "Basket");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let expected = [("isShown", json!(true)), ("isSearching", json!(true)), ("tabTitle", json!("Find References")), ("locationCount", json!(0))];
    for (name, value) in expected {
        assert_eq!(at_once.get(name), Some(&value), "{name}");
    }
    let groups = vec![(PROJECT.to_owned(), 3), (format!("{PROJECT} > definition 0"), 2), (format!("{PROJECT} > definition 1"), 1)];
    assert_eq!(meanwhile, (json!(true), json!("Find References"), groups.clone()));
    assert_eq!((shell.field("isSearching"), shell.field("selectedRow"), shell.groups()), (json!(false), Value::Null, groups));
    assert_eq!((shell.field("tabTitle"), shell.field("title")), (json!("'Basket' references"), json!("'Basket' references - Entire solution")));
    let first = shell.field("locations").get(0).cloned().unwrap_or_default();
    let of_first = ["definition", "kind", "codeStart", "codeEnd", "isShown", "project"].map(|name| first.get(name).cloned().unwrap_or_default());
    assert_eq!(of_first, [json!(0), json!("other"), json!(12), json!(18), json!(true), json!(PROJECT)]);
}

/// Covers FINDREF-012 and FINDREF-004: without results a sentence says why, and a search that fails says so in the window and in the status bar.
#[test]
fn find_all_references_when_nothing_is_found_should_say_why() {
    let finished = |symbol: &str| Ok(ReferenceSearchStep::Finished { symbol: symbol.to_owned(), has_more: false });
    let failed = Err(LanguageServiceError::Failed { message: "no project".to_owned() });
    let cases = [
        ("a symbol without uses", finished("Run"), json!("No references to 'Run' were found."), Value::Null, "'Run' references"),
        ("no symbol", finished(""), json!("There is no symbol at the caret."), Value::Null, "Find References"),
        ("a failure", failed, Value::Null, json!("Finding references failed: no project"), "Find References"),
    ];

    for (case, step, message, problem, tab_title) in cases {
        // Arrange
        let shell = ReferencesShell::new().expect("the shell can be set up");
        shell.editor.run("edit.find-all-references", &[]);

        // Act
        shell.service.tell_references(0, step);
        shell.editor.settle();

        // Assert
        assert_eq!((shell.field("message"), shell.field("problem"), shell.field("isSearching")), (message, problem.clone(), json!(false)), "case: {case}");
        assert_eq!(shell.field("tabTitle"), json!(tab_title), "case: {case}");
        assert_eq!(json!(shell.status()) == problem, problem != Value::Null, "case: {case}: {}", shell.status());
    }
}

/// Covers FINDREF-005 and FINDREF-006: a new search, the command that stops it and closing the window cancel the search under way; an edit does not.
#[test]
fn find_all_references_when_something_ends_the_search_should_cancel_it() {
    let cases =
        [("an edit", "", false), ("a new search", "edit.find-all-references", true), ("Esc", "symbol-results.stop-search", true), ("closing", "close", true)];

    for (case, command, is_cancelled) in cases {
        // Arrange
        let shell = ReferencesShell::new().expect("the shell can be set up");
        shell.editor.run("edit.find-all-references", &[]);
        shell.service.tell_references(0, Ok(shell.found()));
        shell.editor.settle();

        // Act
        match command {
            "" => shell.editor.type_text("x"),
            "close" => {
                shell.close_window("find-symbol-results");
            }
            _ => {
                shell.editor.run(command, &[]);
            }
        }

        // Assert
        assert_eq!(shell.service.is_reference_search_cancelled(0), is_cancelled, "case: {case}");
        assert_eq!(shell.windows().len(), usize::from(command != "close"), "case: {case}: the search takes the same window");
    }
}

/// Covers FINDREF-013 and FINDREF-014: selecting a result shows its place only in a file that is open, and opening it also in one that is not. The heading of a
/// definition is opened at the declaration, and one of a library says that there is none.
#[test]
fn symbol_results_select_and_open_when_a_row_is_given_should_go_to_its_place() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");
    let definition = |number: u32| format!("{PROJECT} > definition {number}");

    // Act
    shell.editor.run("symbol-results.select", &[("row", "0")]);
    let of_open_file = shell.caret();
    shell.editor.run("symbol-results.select", &[("row", "1")]);
    let of_closed_file = shell.caret();
    shell.editor.run("symbol-results.open", &[]);
    let opened = shell.caret();
    shell.editor.run("symbol-results.select", &[("group", &definition(0))]);
    let of_heading = shell.caret();
    shell.editor.run("symbol-results.open", &[]);
    let declaration = shell.caret();
    shell.editor.run("symbol-results.select", &[("group", &definition(1))]);
    let of_library = shell.editor.run("symbol-results.open", &[]);

    // Assert
    let (in_basket, in_shelf) = (|offset| (Some("Basket.cs".to_owned()), offset), |offset| (Some("Shelf.cs".to_owned()), offset));
    assert_eq!((of_open_file, of_closed_file), (in_basket(29), in_basket(29)));
    let constructor = SHELF.rfind("Basket()").and_then(|offset| u64::try_from(offset).ok()).unwrap_or_default();
    assert_eq!((opened, of_heading, declaration), (in_shelf(constructor), in_shelf(constructor), in_basket(6)));
    assert!(matches!(of_library, CommandOutcome::Failed { .. }), "{of_library:?}");
    assert!(shell.status().contains("library"), "{}", shell.status());
}

/// Covers FINDREF-015: Next Location goes through the headings of definitions and the results and begins again at the top, and Previous Location goes back.
#[test]
fn next_location_when_it_is_run_again_and_again_should_go_through_all_results() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");
    let selected = || {
        let groups = shell.field("groups").as_array().cloned().unwrap_or_default();
        let group = groups.iter().find(|group| group.get("isSelected") == Some(&json!(true))).and_then(|group| group.get("id")).cloned();
        group.unwrap_or_else(|| shell.field("selectedRow"))
    };
    let run = |id: &'static str| {
        assert_eq!(shell.editor.run(id, &[]), CommandOutcome::Completed, "{id}");
        selected()
    };

    // Act
    let forward: Vec<Value> = (0..6).map(|_| run("symbol-results.next-location")).collect();
    let back: Vec<Value> = (0..2).map(|_| run("symbol-results.previous-location")).collect();

    // Assert
    let heading = |number: u32| json!(format!("{PROJECT} > definition {number}"));
    assert_eq!(forward, [heading(0), json!(0), json!(1), heading(1), json!(2), heading(0)]);
    assert_eq!(back, [json!(2), heading(1)]);
}

/// Covers FINDREF-017 and FINDREF-019: the scope and the search text hide places at once, the headings count what is left, the title says the scope, and Clear
/// All Filters shows everything again.
#[test]
fn scope_and_search_when_they_are_chosen_should_leave_the_places_that_fit() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");
    let is_clear_enabled = || shell.editor.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("symbol-results.clear-all-filters")));
    let enabled_at_first = is_clear_enabled();

    // Act
    shell.editor.run("symbol-results.scope", &[("scope", "current-document")]);
    let of_document = (shell.shown(), shell.groups(), shell.field("title"));
    shell.editor.run("symbol-results.search", &[("text", "MAKE")]);
    let of_both = shell.shown();
    shell.editor.run("symbol-results.scope", &[("scope", "entire-solution")]);
    let of_text = shell.shown();
    let enabled_with_text = is_clear_enabled();
    shell.editor.run("symbol-results.clear-all-filters", &[]);

    // Assert
    let title = json!("'Basket' references - Current Document (Basket.cs)");
    assert_eq!(of_document, (vec![true, false, false], vec![(PROJECT.to_owned(), 1), (format!("{PROJECT} > definition 0"), 1)], title));
    assert_eq!((of_both, of_text), (vec![false; 3], vec![false, true, true]));
    assert_eq!((shell.shown(), shell.field("searchText"), shell.field("scope")), (vec![true; 3], json!(""), json!("entire-solution")));
    assert_eq!((enabled_at_first, enabled_with_text, is_clear_enabled()), (false, true, false));
    for (id, name) in [("symbol-results.scope", "scope"), ("symbol-results.group-by", "grouping")] {
        assert!(matches!(shell.editor.run(id, &[(name, "nowhere")]), CommandOutcome::Failed { .. }), "{id}");
    }
}

/// Covers FINDREF-017: the scope of open documents follows them.
#[test]
fn scope_when_a_document_opens_should_show_its_places() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");
    shell.editor.run("symbol-results.scope", &[("scope", "open-documents")]);
    let before = shell.shown();

    // Act
    shell.editor.run("file.open-file", &[("path", &shell.shelf.to_string_lossy())]);

    // Assert
    assert_eq!((before, shell.shown()), (vec![true, false, false], vec![true; 3]));
}

/// Covers FINDREF-017: the scope of changed documents holds those with changes that are not saved, and follows them.
#[test]
fn scope_when_a_document_changes_should_show_the_places_of_changed_documents() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");
    shell.editor.run("symbol-results.scope", &[("scope", "changed-documents")]);
    let before = shell.shown();

    // Act
    shell.editor.run("editor.insert-text", &[("text", "x")]);
    shell.editor.settle();

    // Assert
    assert_eq!((before, shell.shown()), (vec![false; 3], vec![true, false, false]));
}

/// Covers FINDREF-017: the scope of the current project is that of the active document, and the title names it.
#[test]
fn scope_when_it_is_the_current_project_should_show_the_places_of_that_project() {
    for (project, expected) in [(PROJECT, vec![true; 3]), ("Another", vec![false; 3])] {
        // Arrange
        let shell = ReferencesShell::new().expect("the shell can be set up");
        let mut files = SolutionOnDisk::new();
        files.add_project(project, &[&shell.basket.to_string_lossy()]);
        let solution = shell.editor.context.read(SolutionService::main).expect("the shell has a solution");
        let load = files.load();
        shell.editor.context.update(|app| solution.update(app, |service, context| service.open_load(load, context)));
        shell.editor.settle();
        shell.editor.run("file.open-file", &[("path", &shell.basket.to_string_lossy())]);
        shell.search(0).expect("the search runs");

        // Act
        shell.editor.run("symbol-results.scope", &[("scope", "current-project")]);

        // Assert
        assert_eq!((shell.shown(), shell.field("title")), (expected, json!(format!("'Basket' references - Current Project ({project})"))), "{project}");
    }
}

/// Covers FINDREF-004 and AGENTS.md rule 24: many places are put in order in the background. What was there stays usable meanwhile, and what is selected stays
/// selected.
#[test]
fn references_found_when_there_are_many_should_be_arranged_in_the_background_and_keep_the_selection() {
    // Arrange
    let shell = ReferencesShell::new().expect("the shell can be set up");
    shell.editor.run("edit.find-all-references", &[]);
    shell.service.tell_references(0, Ok(shell.found()));
    shell.editor.settle();
    shell.editor.run("symbol-results.select", &[("row", "1")]);
    let many = || {
        let places = (1..=3_000).map(|line| place(&shell.shelf, (line, 1), "Basket more;", (0, ReferenceKind::Other, 0))).collect();
        ReferenceSearchStep::Found(FoundReferences { definitions: Vec::new(), places })
    };

    // Act
    shell.service.tell_references(0, Ok(many()));
    shell.service.tell_references(0, Ok(many()));
    shell.editor.settle();
    shell.finish(0, "Basket");

    // Assert
    assert_eq!((shell.field("locationCount"), shell.field("status")), (json!(6_003), json!("ready")));
    assert_eq!(shell.groups().first(), Some(&(PROJECT.to_owned(), 6_003)), "what came while the first were arranged is there too");
    assert_eq!(shell.field("selectedRow"), json!(1));
}

/// Covers FINDREF-020 and FINDREF-021: a column is hidden and shown again, the widths are locked, and the setting of the columns keeps both. The list view has
/// no columns to change.
#[test]
fn column_commands_when_run_should_change_the_columns_and_their_menu() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");
    let headings = || {
        let columns = shell.field("columns").as_array().cloned().unwrap_or_default();
        columns.iter().filter_map(|column| Some(column.get("heading")?.as_str()?.to_owned())).collect::<Vec<_>>()
    };
    let is_kind_checked = || shell.state().pointer("/contextMenu/0/rows/5/isChecked").cloned();
    let before = (headings().contains(&"Kind".to_owned()), is_kind_checked());

    // Act
    shell.editor.run("symbol-results.toggle-column", &[("column", "kind")]);
    let hidden = (headings().contains(&"Kind".to_owned()), is_kind_checked());
    shell.editor.run("symbol-results.toggle-column", &[("column", "kind")]);
    let locked = shell.editor.run("symbol-results.lock-column-widths", &[]);
    let is_locked = shell.state().pointer("/contextMenu/2/isChecked").cloned();
    let unknown = shell.editor.run("symbol-results.toggle-column", &[("column", "nowhere")]);
    shell.editor.run("symbol-results.list-view", &[]);
    let is_enabled_in_list_view = shell.editor.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("symbol-results.toggle-column")));

    // Assert
    assert_eq!((before, hidden), ((true, Some(json!(true))), (false, Some(json!(false)))));
    assert_eq!((locked, is_locked), (CommandOutcome::Completed, Some(json!(true))));
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
    assert!(!is_enabled_in_list_view);
}

/// Covers FINDREF-017: Copy writes the selected results as the list view does, without the headings, and is disabled while no result is selected. Group by and
/// the columns are disabled in the list view.
#[test]
fn copy_when_rows_are_selected_should_write_the_results_as_lines() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");
    let is_enabled = |id: &'static str| shell.editor.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)));
    shell.editor.run("symbol-results.select", &[("group", PROJECT)]);
    let with_heading = is_enabled("symbol-results.copy");

    // Act
    shell.editor.run("symbol-results.select", &[("row", "1"), ("selection", "range")]);
    let outcome = shell.editor.run("symbol-results.copy", &[]);
    let copied = shell.editor.context.read_from_clipboard().and_then(|item| item.text());
    shell.editor.run("symbol-results.list-view", &[]);

    // Assert
    let line = |path: &Path, line: u32, code: &str| format!("{}({line}):{code}", path.display());
    let expected = [line(&shell.basket, 2, "class Use { Basket first; }"), line(&shell.shelf, 4, "Basket Make() => new Basket();")].join("\n");
    assert_eq!((with_heading, outcome, copied), (false, CommandOutcome::Completed, Some(expected)));
    assert_eq!(shell.field("isListView"), json!(true));
    assert_eq!(["symbol-results.group-by", "symbol-results.toggle-column", "symbol-results.lock-column-widths"].map(is_enabled), [false; 3]);
}

/// Covers FINDREF-018: results that are kept stay, and the next search uses a window of its own. The commands act on the one that is shown by its number, five
/// windows can keep their results, and closing one gives it free.
#[test]
fn keep_results_when_it_is_pressed_should_leave_the_window_to_its_results() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");

    // Act
    for call in 1..=5 {
        assert_eq!(shell.editor.run("symbol-results.keep-results", &[]), CommandOutcome::Completed, "before search {call}");
        shell.search(call).expect("the search runs");
    }
    let sixth = shell.editor.run("symbol-results.keep-results", &[]);
    let all = shell.windows();
    shell.editor.run("symbol-results.show-window", &[("window", "2")]);
    let used_second = shell.windows();
    shell.close_window("find-symbol-results-2");
    shell.search(6).expect("the search runs");

    // Assert
    assert!(matches!(sixth, CommandOutcome::Failed { .. }), "one window is left for the next search: {sixth:?}");
    assert_eq!(all, (1..=6).map(|number| (number, number != 6, number == 6)).collect::<Vec<_>>());
    assert_eq!(used_second.iter().find(|(_, _, is_used_last)| *is_used_last).map(|(number, ..)| *number), Some(2));
    assert_eq!(shell.windows().iter().filter(|(_, is_kept, _)| *is_kept).count(), 4, "a window that is closed keeps nothing");
    assert!(matches!(shell.editor.run("symbol-results.show-window", &[("window", "9")]), CommandOutcome::Failed { .. }));
}

/// Covers FINDREF-006: results of Go To Implementation come into the same window, without what belongs to references, and references after them too.
#[test]
fn go_to_implementation_when_references_show_should_replace_them() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");
    let code = vec![DescriptionPart { text: "class One".to_owned(), classification: None }];
    let location = |line| SymbolLocation { path: shell.shelf.clone(), start_line: line, start_column: 7, end_line: line, end_column: 9, code: code.clone() };
    shell.service.set_symbol_name("Basket");
    shell.service.set_symbol_locations(SymbolRelation::Implementation, vec![location(1), location(2)]);
    let columns = || shell.field("columns").as_array().map_or(0, Vec::len);
    let with_kind = columns();

    // Act
    shell.editor.run("edit.go-to-implementation", &[]);
    shell.editor.settle();

    // Assert
    assert_eq!((shell.field("searched"), shell.field("locationCount"), shell.field("grouping")), (json!("implementations"), json!(2), json!("project-only")));
    assert_eq!((columns() + 1, shell.field("definitions"), shell.windows().len()), (with_kind, json!([]), 1));
    shell.search(1).expect("the search runs");
    assert_eq!((shell.field("searched"), shell.field("locationCount"), columns()), (json!("references"), json!(3), with_kind));
}

/// Covers FINDREF-016: the rows follow the edits of a document, also after it was saved.
#[test]
fn locations_when_the_document_is_edited_should_follow_the_edits() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");
    let columns = || shell.field("locations").as_array().map(|all| all.iter().filter_map(|place| place.get("column")?.as_u64()).collect::<Vec<_>>());

    // Act
    shell.editor.run("editor.set-selection", &[("anchor", "17"), ("head", "17")]);
    shell.editor.type_text("xy");
    let after_edit = columns();
    shell.editor.run("file.save", &[]);
    shell.editor.settle();
    let after_save = columns();
    shell.editor.type_text("z");

    // Assert
    assert_eq!((after_edit, after_save, columns()), (Some(vec![15, 30, 9]), Some(vec![15, 30, 9]), Some(vec![16, 30, 9])));
    shell.editor.run("symbol-results.open", &[("row", "0")]);
    assert_eq!(shell.caret(), (Some("Basket.cs".to_owned()), 32));
}

/// Covers FINDREF-021: Group by is remembered by a setting for references and one for implementations, and each value gives its groups. The choices that are
/// not implemented are marked so.
#[test]
fn group_by_when_a_grouping_is_chosen_should_group_the_results_by_it() {
    let (project, definition) = (|count| (PROJECT.to_owned(), count), |number: u32, count| (format!("definition {number}"), count));
    let cases = [
        ("definition-only", vec![definition(0, 2), definition(1, 1)]),
        (
            "definition-then-project",
            vec![definition(0, 2), (format!("definition 0 > {PROJECT}"), 2), definition(1, 1), (format!("definition 1 > {PROJECT}"), 1)],
        ),
        ("no-grouping", Vec::new()),
        ("project-only", vec![project(3)]),
    ];
    let shell = ReferencesShell::with_results().expect("the search ran");

    for (grouping, expected) in cases {
        // Act
        shell.editor.run("symbol-results.group-by", &[("grouping", grouping)]);
        let by_command = shell.groups();
        shell.editor.choose_setting("references.grouping", json!("project-then-definition"));
        let default_count = shell.groups().len();
        shell.editor.choose_setting("references.grouping", json!(grouping));

        // Assert
        assert_eq!((by_command, default_count, shell.groups()), (expected.clone(), 3, expected), "{grouping}");
    }
    let is_implemented = |id| shell.editor.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id)));
    assert_eq!((is_implemented("symbol-results.group-by"), is_implemented("symbol-results.group-by-other-parts")), (true, false));
    assert!(shell.editor.setting_names().contains(&"implementations.grouping"));
}

/// Covers FINDREF-022: an agent is told only of places in files that it may read, by its own numbers, and cannot reach the others through the commands.
#[test]
fn state_when_an_agent_reads_it_should_leave_out_files_that_it_may_not_read() {
    // Arrange
    let shell = ReferencesShell::with_results().expect("the search ran");
    let read = |app: &mut App| StateRegistry::read(app, "symbol-results.window");
    let told = shell.editor.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), read)).unwrap_or(Value::Null);

    // Act
    let selected = shell.run_for_agent("symbol-results.select", &CommandArguments::default().with("row", "0"));
    let toggled = shell.run_for_agent("symbol-results.toggle-group", &CommandArguments::default().with("project", PROJECT));

    // Assert
    let fields = ["locationCount", "locations", "groups", "definitions"].map(|name| told.get(name).cloned().unwrap_or_default());
    assert_eq!(fields, [json!(0), json!([]), json!([]), json!([])], "no solution is open, so no folder may be read");
    assert!(!told.to_string().contains("Shelf"), "{told}");
    assert!(matches!((&selected, &toggled), (CommandOutcome::Failed { .. }, CommandOutcome::Failed { .. })), "{selected:?} {toggled:?}");
    assert_eq!(shell.field("locationCount"), json!(3), "a person is told all");
}

/// Returns the drawn shell with the results.
///
/// # Errors
///
/// Returns why the shell could not be set up or the search did not start.
fn drawn_shell() -> Result<(ReferencesShell, VisualTestContext), String> {
    let mut shell = ReferencesShell::new()?;
    let window = shell.editor.open_dock_window();
    shell.search(0)?;
    window.run_until_parked();
    Ok((shell, window))
}

/// Covers FINDREF-011: resting on a result shows the lines around it, from the document or from the file. A heading shows none, and leaving the row hides them.
#[test]
fn code_box_when_the_pointer_rests_on_a_row_should_show_the_lines_around_the_result() {
    // Arrange
    let (shell, mut window) = drawn_shell().expect("the search runs");
    let mut rest_on = |row: &'static str| {
        let drawn = window.debug_bounds(row).expect("the row is drawn");
        window.simulate_mouse_move(drawn.origin + point(px(150.0), drawn.size.height / 2.0), None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        (shell.field("codeBox"), window.debug_bounds("symbol-results-code-box").is_some())
    };

    // Act
    let shown = ["symbol-results-row-2", "symbol-results-row-3", "symbol-results-row-1"].map(&mut rest_on);

    // Assert
    let of_document = json!(["class Basket { }", "class Use { Basket first; }", "class Rest { }", ""]);
    let of_file = json!(["class Shelf { }", "    class More", "    {", "        Basket Make() => new Basket();", "    }", ""]);
    assert_eq!(shown, [(of_document, true), (of_file, true), (Value::Null, false)]);
}

/// Covers FINDREF-017: the boxes for the scope and the grouping open their lists, and a choice there runs the command. Esc closes a list. The choices that do
/// nothing yet belong to a placeholder.
#[test]
fn toolbar_boxes_when_clicked_should_open_their_lists_and_run_what_is_chosen() {
    // Arrange
    let (shell, mut window) = drawn_shell().expect("the search runs");
    let mut click = |selector: &'static str| {
        let drawn = window.debug_bounds(selector).expect("the element is drawn");
        window.simulate_click(drawn.center(), Modifiers::none());
        window.run_until_parked();
        shell.field("openList")
    };

    // Act
    let opened_scope = click("symbol-results.scope-button");
    let after_scope = click("menu-choice-2");
    let scope = shell.field("scope");
    let opened_grouping = click("symbol-results-group-by");
    let after_grouping = click("menu-choice-1");
    let grouping = shell.field("grouping");
    let opened_again = click("symbol-results-group-by");
    window.simulate_keystrokes("escape");

    // Assert
    assert_eq!((opened_scope, after_scope, scope), (json!("scope"), Value::Null, json!("current-document")));
    assert_eq!((opened_grouping, after_grouping, grouping), (json!("grouping"), Value::Null, json!("definition-only")));
    assert_eq!((opened_again, shell.field("openList")), (json!("grouping"), Value::Null));
    let commands = shell.editor.context.read(CommandDispatcher::commands);
    let other = commands.iter().find(|command| command.id.as_str() == "symbol-results.group-by-other-parts").map(|command| command.availability);
    assert_eq!(other, Some(CommandAvailability::NotImplemented));
}

/// Covers FINDREF-020: a right click on a row selects it and opens the menu, which hides the box with the code. Esc closes the menu.
#[test]
fn context_menu_when_a_row_is_right_clicked_should_open_for_that_row() {
    // Arrange
    let (shell, mut window) = drawn_shell().expect("the search runs");
    let caret = shell.caret();
    let row = window.debug_bounds("symbol-results-row-3").expect("the row is drawn");
    let position = row.origin + point(px(150.0), row.size.height / 2.0);

    // Act
    window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
    window.simulate_mouse_up(position, MouseButton::Right, Modifiers::none());
    window.run_until_parked();
    let opened = (shell.field("isContextMenuOpen"), shell.field("selectedRow"), shell.field("codeBox"));
    let is_drawn = window.debug_bounds("menu-0").is_some();
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    assert_eq!((opened, is_drawn), ((json!(true), json!(1), Value::Null), true));
    assert_eq!((shell.field("isContextMenuOpen"), shell.caret()), (json!(false), caret), "the menu goes to no place");
}

/// Opens the main window of `shell`, which runs the commands of the shortcuts.
///
/// # Errors
///
/// Returns that the shell has no solution service.
fn open_main_window(shell: &mut ReferencesShell) -> Result<VisualTestContext, String> {
    let (docking, documents) = (shell.editor.docking.clone(), shell.editor.documents.clone());
    let solution = shell.editor.context.read(SolutionService::main).ok_or("the shell has no solution service")?;
    shell.editor.context.update(install_key_bindings);
    let (_, window) = shell.editor.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
    window.simulate_resize(size(px(1_600.0), px(1_000.0)));
    window.update(|activated, _| activated.activate_window());
    window.run_until_parked();
    Ok(window.clone())
}

/// Covers FINDREF-003, FINDREF-013 to FINDREF-015 and FINDREF-019 with the keyboard: the focus is in the list, the first Down selects the first heading, Enter
/// folds a project, F8 works from the document too, and Ctrl+C copies.
#[test]
fn keys_when_the_window_has_opened_should_work_in_the_list() {
    // Arrange
    let mut shell = ReferencesShell::new().expect("the shell can be set up");
    let mut window = open_main_window(&mut shell).expect("the main window opens");
    shell.search(0).expect("the search runs");
    window.run_until_parked();
    let is_collapsed = || shell.state().pointer("/groups/0/isCollapsed").cloned();

    // Act
    window.simulate_keystrokes("down");
    let first = shell.state().pointer("/groups/0/isSelected").cloned();
    window.simulate_keystrokes("enter");
    let folded = is_collapsed();
    window.simulate_keystrokes("enter down down");
    let caret = shell.caret();
    window.simulate_keystrokes("down enter");
    window.run_until_parked();
    let opened = shell.caret().0;
    window.simulate_keystrokes("shift-f8");
    let previous = (shell.field("selectedRow"), shell.caret());
    window.simulate_keystrokes("f8");
    let next = shell.field("selectedRow");
    shell.editor.run("symbol-results.show-window", &[("window", "1")]);
    window.run_until_parked();
    window.simulate_keystrokes("ctrl-c");
    let copied = shell.editor.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();

    // Assert
    assert_eq!((first, folded, is_collapsed()), (Some(json!(true)), Some(json!(true)), Some(json!(false))));
    assert_eq!((caret, opened.as_deref()), ((Some("Basket.cs".to_owned()), 29), Some("Shelf.cs")));
    assert_eq!((previous, next), ((json!(0), (Some("Basket.cs".to_owned()), 29)), json!(1)));
    assert!(copied.ends_with("(4):Basket Make() => new Basket();"), "{copied}");
}

/// Covers FINDREF-005 and FINDREF-019 with the keyboard: Esc in the list ends the search under way, and typing in the search box filters while the focus stays
/// in it.
#[test]
fn keys_when_a_search_runs_should_end_it_and_filter_the_results() {
    // Arrange
    let mut shell = ReferencesShell::new().expect("the shell can be set up");
    let mut window = open_main_window(&mut shell).expect("the main window opens");
    shell.editor.run("edit.find-all-references", &[]);
    shell.service.tell_references(0, Ok(shell.found()));
    window.run_until_parked();
    let has_progress = window.debug_bounds("symbol-results-progress").is_some();

    // Act
    window.simulate_keystrokes("escape");
    let stopped = (shell.service.is_reference_search_cancelled(0), shell.field("isSearching"), shell.field("problem") != Value::Null);
    let search_box = window.debug_bounds("symbol-results.search-button").expect("the search box is drawn");
    window.simulate_click(search_box.center(), Modifiers::none());
    window.simulate_input("make");
    let filtered = shell.shown();
    window.simulate_keystrokes("escape");

    // Assert
    assert_eq!((has_progress, stopped), (true, (true, json!(false), true)));
    assert_eq!((filtered, shell.shown()), (vec![false, true, true], vec![true; 3]));
    assert!(window.debug_bounds("symbol-results-note").is_some(), "the window says that the search did not finish");
}

/// Covers FINDREF-019: the cross stands in the search box only while there is a text. It empties the box, and the focus stays in it.
#[test]
fn search_box_when_its_cross_is_clicked_should_be_empty_and_keep_the_focus() {
    // Arrange
    let (shell, mut window) = drawn_shell().expect("the search runs");
    let has_cross_when_empty = window.debug_bounds("symbol-results.search-clear").is_some();
    let search_box = window.debug_bounds("symbol-results.search-button").expect("the search box is drawn");
    window.simulate_click(search_box.center(), Modifiers::none());
    window.simulate_input("make");
    let filtered = shell.shown();

    // Act
    let cross = window.debug_bounds("symbol-results.search-clear").expect("the cross is drawn while there is a text");
    window.simulate_click(cross.center(), Modifiers::none());
    let (emptied, text) = (shell.shown(), shell.field("searchText"));
    let has_cross_afterwards = window.debug_bounds("symbol-results.search-clear").is_some();
    window.simulate_input("make");

    // Assert
    assert_eq!((has_cross_when_empty, has_cross_afterwards), (false, false));
    assert_eq!((filtered.clone(), emptied, text), (vec![false, true, true], vec![true; 3], json!("")));
    assert_eq!(shell.shown(), filtered, "what is typed next goes into the box");
}

/// Covers FINDREF-020 and CTXMENU-010: Shift+F10 and the menu key open the menu for the selected row.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_be_for_the_selected_row() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let (shell, mut window) = drawn_shell().expect("the search runs");
        let row = window.debug_bounds("symbol-results-row-3").expect("the row is drawn");
        let position = row.origin + point(px(150.0), row.size.height / 2.0);
        window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
        window.simulate_mouse_up(position, MouseButton::Right, Modifiers::none());
        window.simulate_keystrokes("escape");
        window.run_until_parked();
        let before = shell.field("isContextMenuOpen");

        // Act
        window.simulate_keystrokes(key);
        window.run_until_parked();

        // Assert
        let after = (shell.field("isContextMenuOpen"), shell.field("selectedRow"), window.debug_bounds("menu-0").is_some());
        assert_eq!((before, after), (json!(false), (json!(true), json!(1), true)), "case: {key}");
    }
}
