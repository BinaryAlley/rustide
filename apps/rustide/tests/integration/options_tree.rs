//! Tests for what the workbench shows in the options window (specs/options/options-window.md) and in the menu that opens it: the whole tree, red where nothing
//! works yet, and the settings that do.

use std::collections::BTreeSet;

use rustide_commands::CommandOutcome;
use rustide_user_interface::{CommandDispatcher, KEEP_UNSAVED_WORK, SettingsRegistry};
use serde_json::{Value, json};

use crate::edit_shell::EditShell;

/// The setting that is in the window already (OPTIONS-078).
const EXTERNAL_ITEMS: &str = "solution-explorer.search-within-external-items";

/// The setting that switches off the question before an undo over several files (UNDOREDO-050).
const ASK_BEFORE_GLOBAL_UNDO: &str = "edit.ask-before-global-undo-in-edited-files";

/// The settings of the editor that have a page, in the order of their names.
const EDITOR_SETTINGS: [&str; 49] = [
    "editor.adaptive-formatting",
    "editor.auto-detect-utf8-encoding",
    "editor.automatic-delimiter-highlighting",
    "editor.box-selection",
    "editor.brace-pair-colorization",
    "editor.change-tracking-mode",
    "editor.collapse-regions-on-file-open",
    "editor.combine-inheritance-margin-with-indicator-margin",
    "editor.copy-rich-text",
    "editor.cut-or-copy-line-without-selection",
    "editor.drag-and-drop-text-editing",
    "editor.enable-go-to-definition-on-click",
    "editor.follow-project-coding-conventions",
    "editor.go-to-definition-click-modifier",
    "editor.highlight-current-line",
    "editor.highlight-symbol-references",
    "editor.horizontal-scroll-bar-location",
    "editor.horizontal-scrolling-sensitivity",
    "editor.include-global-imports-in-inheritance-margin",
    "editor.indicator-margin",
    "editor.line-spacing",
    "editor.maximum-sticky-lines",
    "editor.navigation-bar",
    "editor.open-definition-in-peek-view",
    "editor.rich-text-maximum-length",
    "editor.select-subword-on-double-click",
    "editor.selection-margin",
    "editor.show-caret-position",
    "editor.show-editing-context",
    "editor.show-error-squiggles",
    "editor.show-file-health-indicator",
    "editor.show-indentation",
    "editor.show-inheritance-margin",
    "editor.show-line-endings",
    "editor.show-reference-hints",
    "editor.show-remarks-in-symbol-information",
    "editor.show-selection-count",
    "editor.show-selection-matches",
    "editor.show-structure-guide-lines",
    "editor.show-symbol-information-on-hover",
    "editor.show-typing-mode",
    "editor.sticky-lines-to-prefer",
    "editor.sticky-scroll",
    "editor.surround-selections",
    "editor.track-changes",
    "editor.vertical-scrolling-sensitivity",
    "editor.view-bidirectional-control-characters",
    "editor.view-white-space",
    "editor.view-zero-width-characters",
];

/// The setting that closes the console window of a debugged program, which there is on Windows alone (OPTDEBUG-033).
const CLOSE_CONSOLE: &str = "debug.close-console-when-stopped";

/// The settings of the debugger that work, in the order of their names (OPTDEBUG-001).
const DEBUGGER_SETTINGS: [&str; 16] = [
    "debug.break-all-programs",
    "debug.bring-to-front-on-pause",
    CLOSE_CONSOLE,
    "debug.confirm-delete-all-breakpoints",
    "debug.diagnostic-tools",
    "debug.highlight-statements",
    "debug.keep-expanded-values-open",
    "debug.my-code-only",
    "debug.prevent-precompiled-code",
    "debug.require-matching-source",
    "debug.show-elapsed-time",
    "debug.show-exception-window",
    "debug.show-run-to-click",
    "debug.step-over-properties",
    "debug.suppress-optimization",
    "debug.warn-without-my-code",
];

/// The settings of Quick Find that work, in the order of their names (QUICKFIND-042).
const QUICK_FIND_SETTINGS: [&str; 4] = ["find.fill-from-editor", "find.limit-to-selection", "find.show-informational-messages", "find.show-warning-messages"];

/// The setting of Find in Files that keeps the results of every search, which the page of Quick Find shows (QUICKFIND-040).
const KEEP_RESULTS: &str = "find-in-files.keep-results-by-default";

/// The entries of the tree in their order, one on each line and two spaces further in for each level (OPTIONS-030 and OPTIONS-034).
const TREE: &str = "\
MCP
  General
  Dangerous Actions
Environment
  General
  AutoRecover
  Documents
  Extensions
  Find and Replace
  Fonts and Colors
  Import and Export Settings
  International Settings
  Keyboard
  Preview Features
  Product Updates
  Security
  Tabs and Windows
  Task List
  Terminal
Projects and Solutions
  General
  ASP.NET Core
  Cloud Functions
  Build And Run
  Locations
  SDK-Style Projects
  Service Dependencies
    General
  VB Defaults
  Web Package Management
    External Web Tools
    Package Restore
  Web Projects
Source Control
  Git Global Settings
  Git Repository Settings
    General
    Remotes
Text Editor
  General
  Advanced
  Code Cleanup
  File Extension
  Inlay Hints
  Reference Hints
  All Languages
    General
    Scroll Bars
    Tabs
  C#
    General
    Scroll Bars
    Tabs
    Advanced
    Code Style
      General
      Formatting
        General
        Indentation
        New Lines
        Spacing
        Wrapping
      Naming
    Completion List
  CSS
    General
    Scroll Bars
    Tabs
    Advanced
  Dockerfile
    General
    Scroll Bars
    Tabs
  F#
    General
    Scroll Bars
    Tabs
    Advanced
    Code Fixes
    Formatting
    Completion List
    Performance
    Quick Info
  HTML
    General
    Scroll Bars
    Tabs
    Advanced
  JavaScript/TypeScript
    General
    Scroll Bars
    Tabs
    Advanced
      General
    Code Validation
      JavaScript Errors
    Formatting
      General
      New Lines
      Spacing
    Completion List
      General
    Language Service
      General
    Linting
      General
    Project
      General
  JSON
    General
    Scroll Bars
    Tabs
    Advanced
    Schema
  LESS
    General
    Scroll Bars
    Tabs
    Advanced
  Plain Text
    General
    Scroll Bars
    Tabs
  Razor (ASP.NET Core)
    General
    Scroll Bars
    Tabs
    Advanced
  Rest
    General
    Scroll Bars
    Tabs
    Advanced
  SCSS
    General
    Scroll Bars
    Tabs
    Advanced
  SQL
    General
    Scroll Bars
    Tabs
    Completion List
  Visual Basic
    General
    Scroll Bars
    Tabs
    Advanced
    Code Style
      General
      Naming
    Completion List
  XAML
    General
    Scroll Bars
    Tabs
    Formatting
      General
      Spacing
    Miscellaneous
  XML
    General
    Scroll Bars
    Tabs
    Formatting
    Miscellaneous
  YAML
    General
Debugging
  General
  .NET Hot Reload
  Value Views
  Crashed Programs
  Output Window
  Symbols
  XAML Hot Reload
Linux Debugging
  General
Cloud
  Accounts
Code Coverage
  General
  Editor Marks
  Included Code
  Report
Container Tools
  General
  Single Project
  Containers Window
  Compose
Cross Platform
  Connection Manager
  Logging and Diagnostics
Database Tools
  General
  Data Connections
  Query and View Designers
  Table and Database Designers
    Table and Diagram Options
    Column Options
  SQL Editor
    General
    Query Execution
      General
      Advanced
    Query Results
      General
      Results To Grid
      Results To Text
    Editor Tab and Status Bar
  Data Compare
F# Tools
  F# Interactive
NuGet Package Manager
  General
  Configuration Files
  Package Sources
  Package Source Mapping
Output Coloring
  General
Test
  General
Text Templating
  General
Web Live Preview
  General
Windows Forms Designer
  General
  Data UI Customization
XAML Designer
  General";

/// The rows of the Tools menu: the kind, the label and the shortcut of each (MENUBAR-033).
const TOOLS_ROWS: [(&str, &str, Option<&str>); 23] = [
    ("command", "Get Tools and Features...", None),
    ("command", "Manage Preview Features", None),
    ("separator", "", None),
    ("command", "Connect to Database...", None),
    ("command", "Connect to Server...", None),
    ("separator", "", None),
    ("submenu", "Database Server", None),
    ("separator", "", None),
    ("command", "Code Snippets Manager...", Some("Ctrl+K, Ctrl+B")),
    ("separator", "", None),
    ("command", "Choose Toolbox Items...", None),
    ("separator", "", None),
    ("submenu", "NuGet Package Manager", None),
    ("separator", "", None),
    ("command", "Create GUID", None),
    ("command", "Error Lookup", None),
    ("command", "External Tools...", None),
    ("separator", "", None),
    ("submenu", "Theme", None),
    ("submenu", "Command Line", None),
    ("command", "Import and Export Settings...", None),
    ("command", "Customize...", None),
    ("command", "Options...", None),
];

/// Returns the text in the field `name` of `entry`, or an empty one when it has none.
fn text<'entry>(entry: &'entry Value, name: &str) -> &'entry str {
    entry.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Returns the entries of the tree of the options window, which is open.
fn tree(shell: &EditShell) -> Vec<Value> {
    shell.state("options.window").get("tree").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the names on the way to each entry of `entries`, joined by ` > `.
fn name_paths(entries: &[Value]) -> Vec<String> {
    let mut names: Vec<&str> = Vec::new();
    entries
        .iter()
        .map(|entry| {
            names.truncate(entry.get("depth").and_then(Value::as_u64).and_then(|depth| usize::try_from(depth).ok()).unwrap_or_default());
            names.push(text(entry, "name"));
            names.join(" > ")
        })
        .collect()
}

/// Returns every item of `items`, going into groups, so that settings inside a group are found too.
fn items_in(items: &[Value]) -> Vec<&Value> {
    items
        .iter()
        .flat_map(|item| match item.get("items").and_then(Value::as_array) {
            Some(children) => items_in(children),
            None => vec![item],
        })
        .collect()
}

/// Opens the options window of `shell` and goes to the page whose names are `name_path`. Returns what that ended with.
fn open_page(shell: &EditShell, name_path: &str) -> CommandOutcome {
    shell.run("tools.options", &[]);
    let entries = tree(shell);
    let index = name_paths(&entries).iter().position(|path| path == name_path);
    let id = index.and_then(|index| entries.get(index)).map_or_else(String::new, |entry| text(entry, "id").to_owned());
    shell.run("options.select-page", &[("page", &id)])
}

/// Returns whether "Search within external items" is on in the list of the Solution Explorer's search box.
fn is_on_in_the_search_box(shell: &EditShell) -> Option<bool> {
    let options = shell.state("solution-explorer.tree").pointer("/search/options").and_then(Value::as_array).cloned().unwrap_or_default();
    options.iter().find(|option| text(option, "label").to_lowercase().contains("external items")).and_then(|option| option.get("isOn")).and_then(Value::as_bool)
}

/// Covers OPTIONS-019, OPTIONS-020, OPTIONS-021, OPTIONS-030, OPTIONS-034, OPTIONS-036 and OPTIONS-037: every entry with its name, its place and its level, and
/// none of those that are left out.
#[test]
fn options_window_when_opened_for_the_first_time_should_have_the_whole_tree() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    let outcome = shell.run("tools.options", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let entries = tree(&shell);
    let indent = |entry: &Value| entry.get("depth").and_then(Value::as_u64).and_then(|depth| usize::try_from(depth).ok()).unwrap_or(40);
    let lines: Vec<String> = entries.iter().map(|entry| format!("{}{}", "  ".repeat(indent(entry)), text(entry, "name"))).collect();
    let expected: Vec<&str> = TREE.lines().collect();
    let first_difference = expected.iter().zip(&lines).position(|(wanted, line)| wanted != line);
    assert_eq!(first_difference.map(|index| (expected.get(index), lines.get(index))), None, "the first line that differs");
    assert_eq!(lines.len(), expected.len());
    let expanded: Vec<&str> = entries.iter().filter(|entry| entry.get("isExpanded") == Some(&json!(true))).map(|entry| text(entry, "name")).collect();
    assert_eq!(expanded, ["MCP"]);
    let state = shell.state("options.window");
    let selected = entries.iter().position(|entry| entry.get("id") == state.get("selected"));
    assert_eq!(selected, Some(1), "MCP > General: {:?}", state.get("selected"));
}

/// Covers OPTIONS-019, OPTIONS-031, OPTIONS-033, NOTDONE-001 and NOTDONE-006: red is everything but what holds a setting that works. The section MCP has
/// tests of its own.
#[test]
fn options_window_when_opened_should_show_everything_in_red_that_does_not_work() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    shell.run("tools.options", &[]);

    // Assert
    let entries = tree(&shell);
    let is_working = |entry: &&(String, Value)| entry.1.get("isImplemented") != Some(&json!(false));
    let named: Vec<(String, Value)> = name_paths(&entries).into_iter().zip(entries).filter(|(path, _)| path != "MCP" && !path.starts_with("MCP > ")).collect();
    let working: Vec<&str> = named.iter().filter(is_working).map(|(path, _)| path.as_str()).collect();
    let expected = [
        "Environment",
        "Environment > General",
        "Environment > AutoRecover",
        "Environment > Documents",
        "Environment > Find and Replace",
        "Projects and Solutions",
        "Projects and Solutions > General",
        "Text Editor",
        "Text Editor > General",
        "Text Editor > Advanced",
        "Text Editor > Reference Hints",
        "Text Editor > All Languages",
        "Text Editor > All Languages > General",
        "Text Editor > C#",
        "Text Editor > C# > General",
        "Text Editor > C# > Advanced",
        "Text Editor > C# > Code Style",
        "Text Editor > C# > Code Style > Formatting",
        "Text Editor > C# > Code Style > Formatting > General",
        "Text Editor > C# > Completion List",
        "Debugging",
        "Debugging > General",
        "Code Coverage",
        "Code Coverage > General",
        "Code Coverage > Editor Marks",
        "Code Coverage > Report",
        "Container Tools",
        "Container Tools > Containers Window",
        "NuGet Package Manager",
        "NuGet Package Manager > General",
        "NuGet Package Manager > Configuration Files",
        "NuGet Package Manager > Package Sources",
        "NuGet Package Manager > Package Source Mapping",
    ];
    assert_eq!(working, expected);
}

/// Covers OPTIONS-030 and OPTIONS-072: each entry can be named, so no id is taken twice.
#[test]
fn options_window_when_opened_should_give_every_entry_an_id_of_its_own() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    shell.run("tools.options", &[]);
    let entries = tree(&shell);

    for entry in &entries {
        // Act
        let outcome = shell.run("options.select-page", &[("page", text(entry, "id"))]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{entry}");
        assert_eq!(shell.state("options.window").get("selected"), entry.get("id"), "{entry}");
    }
    let ids: BTreeSet<&str> = entries.iter().map(|entry| text(entry, "id")).collect();
    assert_eq!((ids.len(), ids.contains("")), (TREE.lines().count(), false));
}

/// Returns the part of an id that stands for `name` (OPTIONS-076).
fn part_of_id(name: &str) -> String {
    let spelled = name.to_lowercase().replace('#', "-sharp ").replace('+', "-plus ");
    spelled.split(|character: char| !character.is_alphanumeric()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join("-")
}

/// Covers OPTIONS-076: the id of every entry is made of the names on the way to it, also with characters that cannot stand in an id.
#[test]
fn options_window_when_opened_should_make_the_ids_of_the_names_on_the_way_to_the_entry() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    shell.run("tools.options", &[]);

    // Assert
    let entries = tree(&shell);
    assert_eq!(["F#", "C/C++", ".NET"].map(part_of_id), ["f-sharp", "c-c-plus-plus", "net"], "the examples of the specification");
    for (path, entry) in name_paths(&entries).iter().zip(&entries) {
        assert_eq!(text(entry, "id"), path.split(" > ").map(part_of_id).collect::<Vec<_>>().join("."), "{path}");
    }
    let special = [
        "mcp.dangerous-actions",
        "text-editor.c-sharp.tabs",
        "text-editor.razor-asp-net-core",
        "text-editor.javascript-typescript",
        "debugging.net-hot-reload",
    ];
    for id in special {
        assert!(entries.iter().any(|entry| text(entry, "id") == id), "{id}");
    }
}

/// Covers OPTIONS-078 and SESEARCH-017: the page has the check box, outside any group, and both places show the same setting.
#[test]
fn options_window_when_the_external_items_are_switched_on_should_do_the_same_as_the_search_box() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let opened = open_page(&shell, "Projects and Solutions > General");
    let contents = shell.state("options.window").get("contents").cloned().unwrap_or_default();
    let shown = || {
        let items = shell.state("options.window").get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
        items.iter().find(|item| text(item, "setting") == EXTERNAL_ITEMS).and_then(|item| item.get("value")).and_then(Value::as_bool)
    };
    let at_first = (shown(), is_on_in_the_search_box(&shell));

    // Act
    shell.run("options.set-value", &[("setting", EXTERNAL_ITEMS), ("value", "true")]);
    let before_accepting = is_on_in_the_search_box(&shell);
    shell.run("options.accept", &[]);
    let after_accepting = is_on_in_the_search_box(&shell);
    shell.run("tools.options", &[]);
    let when_opened_again = shown();
    shell.run(EXTERNAL_ITEMS, &[]);
    let after_the_search_box = (shown(), is_on_in_the_search_box(&shell));

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    let labels: Vec<&str> = contents.as_array().into_iter().flatten().map(|item| text(item, "label")).collect();
    assert_eq!(
        labels,
        ["Reopen documents on solution load", "Restore Solution Explorer project hierarchy state on solution load", "Search within external items"],
        "{contents}"
    );
    assert_eq!(at_first, (Some(false), Some(false)));
    assert_eq!((before_accepting, after_accepting, when_opened_again), (Some(false), Some(true), Some(true)));
    assert_eq!(after_the_search_box, (Some(false), Some(false)));
}

/// Covers DOCWELL-047 and OPTEDITOR-007: the Navigation bar check box is on the All Languages General page, and shows its setting.
#[test]
fn options_window_when_all_languages_general_is_selected_should_show_the_navigation_bar_check_box() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    let opened = open_page(&shell, "Text Editor > All Languages > General");

    // Assert
    let contents = shell.state("options.window").get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
    let navigation_bar = items_in(&contents).into_iter().find(|item| text(item, "setting") == "editor.navigation-bar").cloned().unwrap_or_default();
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(text(&navigation_bar, "label"), "Navigation bar");
    assert_eq!(navigation_bar.get("value"), Some(&json!(true)), "the bar is on at first");
    assert_eq!((navigation_bar.get("isImplemented"), navigation_bar.get("isEnabled")), (Some(&json!(true)), Some(&json!(true))));
}

/// Covers QUICKFIND-040, OPTENV-006 and OPTIONS-033: the page has its settings in the order of the specification. Five work, and the other one is there in red
/// and cannot be changed. Keeping the results of searches belongs to Find in Files, and is off at first.
#[test]
fn options_window_when_find_and_replace_is_selected_should_show_what_works_and_what_does_not_yet() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    let opened = open_page(&shell, "Environment > Find and Replace");

    // Assert
    let contents = shell.state("options.window").get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
    let is_on = |item: &Value, field: &str| item.get(field).and_then(Value::as_bool);
    let shown: Vec<(&str, Option<bool>, Option<bool>)> =
        contents.iter().map(|item| (text(item, "label"), is_on(item, "isImplemented"), is_on(item, "isEnabled"))).collect();
    let (works, is_planned) = ((Some(true), Some(true)), (Some(false), Some(false)));
    let expected = [
        ("Display informational messages", works),
        ("Display warning messages", works),
        ("Automatically populate Find What with text from the editor", works),
        ("Automatically limit search to selection", works),
        ("Use editor background in the Find All References tool window", is_planned),
        ("Keep search results by default", works),
    ];
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(shown, expected.map(|(label, (is_implemented, is_enabled))| (label, is_implemented, is_enabled)));
    for name in QUICK_FIND_SETTINGS {
        let setting = contents.iter().find(|item| text(item, "setting") == name);
        assert_eq!(setting.and_then(|item| is_on(item, "value")), Some(true), "{name} is on at first");
    }
    let kept = contents.iter().find(|item| text(item, "label") == "Keep search results by default").cloned().unwrap_or_default();
    assert_eq!((text(&kept, "setting"), is_on(&kept, "value")), (KEEP_RESULTS, Some(false)), "{kept}");
}

/// Covers OPTENV-017, OPTENV-019 and OPTENV-020 to OPTENV-023: the page Environment > General is the first of its section and has its rows in the order
/// of the specification. Four of them work and show what is in force at first; the others are there in red, without a value.
#[test]
fn options_window_when_environment_general_is_selected_should_show_what_works_and_what_does_not_yet() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    let opened = open_page(&shell, "Environment > General");

    // Assert
    let window = shell.state("options.window");
    let contents = window.get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
    let rows = items_in(&contents);
    let working: Vec<(&str, &str, &str, Option<&Value>)> = rows
        .iter()
        .filter(|row| row.get("isImplemented") == Some(&json!(true)))
        .map(|row| (text(row, "label"), text(row, "kind"), text(row, "setting"), row.get("value")))
        .collect();
    let expected = [
        ("Tooltip colors:", "choice", "environment.tooltip-colors", Some(json!("light"))),
        ("Apply title case styling to menu bar", "check-box", "environment.title-case-menu-bar", Some(json!(true))),
        ("Items to show in Window menu:", "number", "environment.window-menu-item-count", Some(json!(10))),
        ("Items to show in recently used files list:", "number", "environment.recent-item-count", Some(json!(10))),
        ("Close button affects active tool window only", "check-box", "docking.close-button-affects-active-tool-window-only", Some(json!(true))),
    ];
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(text(&window, "selected"), "environment.general", "{window}");
    assert_eq!(working, expected.iter().map(|(label, kind, setting, value)| (*label, *kind, *setting, value.as_ref())).collect::<Vec<_>>());
    let red: Vec<&&Value> = rows.iter().filter(|row| row.get("isImplemented") == Some(&json!(false))).collect();
    assert_eq!(red.len(), 11, "{red:?}");
    assert!(red.iter().all(|row| row.get("value") == Some(&Value::Null) && row.get("isEnabled") == Some(&json!(false))), "{red:?}");
    let first_of_environment = name_paths(&tree(&shell)).into_iter().find(|path| path.starts_with("Environment > "));
    assert_eq!(first_of_environment.as_deref(), Some("Environment > General"));
}

/// Covers OPTENV-021 and OPTIONS-052 in the whole of Rustide: the menu strip writes its titles as named until OK, and in capitals from then on.
#[test]
fn options_window_when_environment_general_is_accepted_should_change_the_menu_strip_at_once() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let titles = || -> Vec<String> { shell.state("shell.menus").as_array().into_iter().flatten().map(|menu| text(menu, "title").to_owned()).collect() };
    let labels: Vec<String> = shell.state("shell.menus").as_array().into_iter().flatten().map(|menu| text(menu, "label").to_owned()).collect();
    let at_first = titles();
    open_page(&shell, "Environment > General");

    // Act
    let chosen = shell.run("options.set-value", &[("setting", "environment.title-case-menu-bar"), ("value", "false")]);
    let before_ok = titles();
    let accepted = shell.run("options.accept", &[]);

    // Assert
    assert_eq!((chosen, accepted), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(labels.contains(&"File".to_owned()) && at_first == labels && before_ok == labels, "nothing changes before OK: {before_ok:?}");
    assert_eq!(titles(), labels.iter().map(|label| label.to_uppercase()).collect::<Vec<_>>());
}

/// Covers QUICKFIND-040 and FINDFILES-037: with the check box ticked and OK, the searches from then on keep their results; with Cancel nothing changes.
#[test]
fn options_window_when_keeping_results_is_switched_on_should_keep_those_of_the_next_searches() {
    for (close, is_kept) in [("options.cancel", false), ("options.accept", true)] {
        // Arrange
        let shell = EditShell::new().expect("the workbench opens");
        shell.open("Shop.txt", "one two\n").expect("the file opens");
        let find = |word: &str| {
            let outcome = shell.run("find-in-files.find-all", &[("text", word), ("lookIn", "current-document")]);
            shell.settle();
            assert!(matches!(outcome, CommandOutcome::Started { .. }), "{word}: {outcome:?}");
        };
        let windows = || {
            let listed = shell.state("find-in-files.results-windows").get("windows").and_then(Value::as_array).cloned().unwrap_or_default();
            listed.iter().map(|window| (text(window, "title").to_owned(), window.get("isKept").and_then(Value::as_bool))).collect::<Vec<_>>()
        };
        find("one");
        let before = windows();
        open_page(&shell, "Environment > Find and Replace");

        // Act
        let chosen = shell.run("options.set-value", &[("setting", KEEP_RESULTS), ("value", "true")]);
        shell.run(close, &[]);
        find("two");

        // Assert
        assert_eq!((chosen, before), (CommandOutcome::Completed, vec![("Find \"one\"".to_owned(), Some(false))]), "{close}");
        assert_eq!(windows(), [("Find \"two\"".to_owned(), Some(is_kept))], "{close}");
    }
}

/// Covers QUICKFIND-040 and OPTIONS-081: agents may change whether results are kept, as they may keep them themselves.
#[test]
fn options_settings_when_read_should_say_that_agents_may_keep_results_by_default() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    let listed = shell.state("options.settings").as_array().cloned().unwrap_or_default();

    // Assert
    let setting = listed.iter().find(|setting| text(setting, "name") == KEEP_RESULTS).cloned().unwrap_or_default();
    assert_eq!((text(&setting, "page"), setting.get("isForUserOnly")), ("environment.find-and-replace", Some(&json!(false))), "{setting}");
}

/// Covers OPTIONS-079 and QUICKFIND-040: what Rustide remembers without a page is in no page of the window, but can be read.
#[test]
#[expect(clippy::too_many_lines, reason = "the names of all settings with a page stand here in their order")]
fn options_settings_when_read_should_name_the_page_only_of_the_settings_that_are_in_the_window() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    let listed = shell.state("options.settings").as_array().cloned().unwrap_or_default();

    // Assert
    let registered = shell.context.read(SettingsRegistry::settings);
    assert_eq!(listed.len(), registered.len());
    let on_a_page = listed.iter().filter(|setting| !text(setting, "name").starts_with("mcp.") && setting.get("page") != Some(&Value::Null));
    let expected: Vec<&str> = [
        "code-coverage.crap-score-limit",
        "code-coverage.cyclomatic-complexity-limit",
        "code-coverage.enabled",
        "code-coverage.hide-fully-covered",
        "code-coverage.hide-not-coverable",
        "code-coverage.hide-uncovered",
        "code-coverage.margin-covered",
        "code-coverage.margin-partially-covered",
        "code-coverage.margin-uncovered",
        "code-coverage.namespace-display",
        "code-coverage.npath-complexity-limit",
        "code-coverage.scroll-bar-covered",
        "code-coverage.scroll-bar-partially-covered",
        "code-coverage.scroll-bar-uncovered",
        "code-coverage.show-in-editor",
        "code-coverage.show-in-margin",
        "code-coverage.show-in-scroll-bar",
        "code-coverage.show-toolbar",
        "code-coverage.types-with-namespace",
        "comparison.display-mode",
        "comparison.open-from-margin",
        "comparison.show-overview-margin",
        "completion-list.default-mode",
        "completion-list.show-after-deleting",
        "completion-list.show-item-filters",
        "completion-list.show-unimported-items",
        "containers.confirm-before-pruning-containers",
        "containers.confirm-before-pruning-images",
        "containers.confirm-before-removing-a-container",
        "containers.confirm-before-removing-an-image",
        "containers.group-by-compose-project",
        "csharp.colorize-json-strings",
        "csharp.colorize-regular-expressions",
        "csharp.fade-out-unreachable-code",
        "csharp.fade-out-unused-usings",
        "csharp.format-block-on-closing-brace",
        "csharp.format-on-paste",
        "csharp.format-on-return",
        "csharp.format-statement-on-semicolon",
        "csharp.format-when-typing",
        "csharp.separate-using-groups",
        "csharp.sort-system-usings-first",
    ]
    .into_iter()
    .chain(DEBUGGER_SETTINGS.into_iter().filter(|name| cfg!(windows) || *name != CLOSE_CONSOLE))
    .chain(["docking.close-button-affects-active-tool-window-only", "documents.reopen-with-solution", ASK_BEFORE_GLOBAL_UNDO])
    .chain(EDITOR_SETTINGS.into_iter().filter(|name| cfg!(windows) || !name.contains("rich-text")))
    .chain([
        "environment.recent-item-count",
        "environment.title-case-menu-bar",
        "environment.tooltip-colors",
        "environment.window-menu-item-count",
        KEEP_RESULTS,
    ])
    .chain(QUICK_FIND_SETTINGS)
    .chain(["packages.download-missing", "packages.restore-before-build", "parameter-info.show-while-typing"])
    .chain(["recovery.days-kept", "recovery.interval-minutes", KEEP_UNSAVED_WORK.name, "solution-explorer.restore-expanded-nodes", EXTERNAL_ITEMS])
    .collect();
    assert_eq!(on_a_page.map(|setting| text(setting, "name")).collect::<Vec<_>>(), expected);
}

/// Covers OPTIONS-083: what is allowed, for each kind of setting that there is.
#[test]
fn options_settings_when_read_should_say_what_each_setting_allows() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let cases = [
        (EXTERNAL_ITEMS, json!({ "kind": "boolean" })),
        ("build.maximum-parallel-projects", json!({ "kind": "number", "minimum": 1, "maximum": 32 })),
        ("completion-list.default-mode", json!({ "kind": "choice", "values": ["automatic", "tab-only", "last-used"] })),
    ];

    // Act
    let listed = shell.state("options.settings").as_array().cloned().unwrap_or_default();

    // Assert
    for (name, allowed) in cases {
        let setting = listed.iter().find(|setting| text(setting, "name") == name);
        assert_eq!(setting.and_then(|setting| setting.get("allowed")), Some(&allowed), "{name}");
    }
    let kinds = ["boolean", "number", "choice", "text"];
    for setting in &listed {
        let kind = setting.pointer("/allowed/kind").and_then(Value::as_str).unwrap_or_default();
        assert!(kinds.contains(&kind), "{setting}");
    }
}

/// Covers MENUBAR-033, MENUBAR-034, OPTIONS-001, NOTDONE-001 and NOTDONE-002: besides Options only the menu of the NuGet packages has a row that works.
#[test]
fn menus_state_when_read_should_list_every_row_of_the_tools_menu_in_order() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    let menus = shell.state("shell.menus").as_array().cloned().unwrap_or_default();

    // Assert
    let tools = menus.iter().find(|menu| text(menu, "label") == "Tools").cloned().unwrap_or_default();
    let rows = tools.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let shown: Vec<(&str, &str, Option<&str>)> =
        rows.iter().map(|row| (text(row, "kind"), text(row, "label"), row.get("shortcut").and_then(Value::as_str))).collect();
    assert_eq!(shown, TOOLS_ROWS);
    let working: Vec<(&str, &str, Option<&Value>)> = rows
        .iter()
        .filter(|row| row.get("isImplemented") == Some(&json!(true)))
        .map(|row| (text(row, "label"), text(row, "command"), row.get("isEnabled")))
        .collect();
    assert_eq!(working, [("NuGet Package Manager", "", None), ("Options...", "tools.options", Some(&json!(true)))]);
    assert_eq!(tools.get("isImplemented"), Some(&json!(true)), "the menu's title is not red any more");
    let options = shell.context.read(|app| {
        let commands = CommandDispatcher::commands(app);
        commands.into_iter().find(|command| command.id.as_str() == "tools.options").map(|command| (command.icon, command.shortcut))
    });
    assert_eq!(options, Some((Some("gear"), None)));
}

/// Covers OPTIONS-001 with the mouse, and OPTIONS-065: the menu opens the window, and the keys go to its tree.
#[test]
fn simulate_click_when_the_row_of_the_tools_menu_is_clicked_should_open_the_window() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    let windows = shell.context.windows().len();

    // Act
    let was_clicked = shell.click("menu-strip-Tools") && shell.click("menu-0-row-22");

    // Assert
    assert!(was_clicked, "the row is drawn");
    assert_eq!(shell.context.windows().len(), windows + 1);
    assert_ne!(shell.state("options.window"), Value::Null);
}
