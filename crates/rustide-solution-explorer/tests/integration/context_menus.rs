//! Integration tests for the context menus of [`rustide_solution_explorer::SolutionExplorer`]: the rows of the menu of each kind of node, and which node they
//! act on (specs/solution-explorer/context-menus.md).

use std::{path::PathBuf, rc::Rc};

use gpui::{ClipboardEntry, ClipboardItem, ExternalPaths, Modifiers, MouseButton};
use rustide_commands::{Command, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StatePart};
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::{Value, json};

use crate::search_shell::{SearchShell, bounds_of, click, row_selector};

/// The menu of the solution while there are tests and every project is loaded (SECTX-010), as [`lines_of`] writes it.
const SOLUTION: &str = "\
Build Solution (F6)
Rebuild Solution [works] [dimmed]
Clean Solution [works] [dimmed]
Analyze and Code Cleanup >
Batch Build...
build.configuration-manager
Manage NuGet Packages for Solution... [works] [dimmed]
Restore NuGet Packages
---
Run Tests [works] [dimmed]
Debug Tests
---
Collapse All Descendants (Ctrl+Left Arrow) [works]
New Solution Explorer View
File Nesting >
  Add Solution Settings
---
Project Dependencies...
Project Build Order...
---
Add >
  New Project... [works] [dimmed]
  Existing Project... [works] [dimmed]
  Existing Web Site...
  ---
  New Item... (Ctrl+Shift+A) [works] [dimmed]
  Existing Item... (Shift+Alt+A) [works] [dimmed]
  New Solution Folder
  ---
  New EditorConfig
Sync Namespaces
---
Configure Startup Projects...
---
Git >
---
Paste (Ctrl+V) [works] [dimmed]
Rename (F2)
---
Copy Full Path [works]
Open Folder in File Explorer [works]
Open in Terminal [works]
Save As Solution Filter
Hide Unloaded Projects
---
Properties (Alt+Enter)";

/// The menu of an expanded solution folder without a project in it (SECTX-011).
const SOLUTION_FOLDER: &str = "\
Build [works] [dimmed]
Rebuild [works] [dimmed]
---
Add >
  New Project... [works] [dimmed]
  Existing Project... [works] [dimmed]
  Existing Web Site...
  ---
  New Item... (Ctrl+Shift+A) [works] [dimmed]
  Existing Item... (Shift+Alt+A) [works] [dimmed]
  New Solution Folder
  ---
  New EditorConfig
---
Collapse All Descendants (Ctrl+Left Arrow) [works]
Scope to This
New Solution Explorer View
---
Cut (Ctrl+X) [works] [dimmed]
Paste (Ctrl+V) [works] [dimmed]
Remove (Del) [works] [dimmed]
Rename (F2)
---
Reload Project [works] [dimmed]
Unload Project [works] [dimmed]
Hide Folder
Unhide Folders [dimmed]
---
Properties (Alt+Enter)";

/// The menu of an expanded class library of the .NET SDK style in a solution with tests (SECTX-012). No feature here keeps a startup project.
const LIBRARY: &str = "\
Build [works] [dimmed]
Rebuild [works] [dimmed]
Clean [works] [dimmed]
Analyze and Code Cleanup >
Pack [works] [dimmed]
Publish...
---
Run Tests [works] [dimmed]
Debug Tests
Show in Test Explorer [works] [dimmed]
---
Collapse All Descendants (Ctrl+Left Arrow) [works]
Scope to This
New Solution Explorer View
File Nesting >
  Add Project Settings
---
Edit Project File [works]
---
Build Dependencies >
  Project Dependencies...
  Project Build Order...
---
Add >
  New Item... (Ctrl+Shift+A) [works]
  Existing Item... (Shift+Alt+A) [works]
  Existing Item as Link... [works]
  New Folder [works]
  ---
  Project Reference... [works]
  Shared Project Reference...
  COM Reference...
  ---
  Service Reference...
  ---
  Class... (Shift+Alt+C)
  ---
  New EditorConfig
Manage NuGet Packages... [works] [dimmed]
Manage User Secrets
Remove Unused References...
Sync Namespaces
---
Configure Startup Projects...
Set as Startup Project [works] [dimmed]
Debug >
  Start New Instance [works] [dimmed]
  Start Without Debugging [works] [dimmed]
  Step Into New Instance [works] [dimmed]
---
Git >
---
Cut (Ctrl+X) [works] [dimmed]
Remove (Del) [works] [dimmed]
Rename (F2)
---
Unload Project [works]
Load Direct Dependencies [works]
Load Entire Dependency Tree
---
Copy Full Path [works]
Open Folder in File Explorer [works]
Open in Terminal [works]
---
Properties (Alt+Enter)";

/// The menu of an expanded project that failed to load (SECTX-031).
const FAILED_PROJECT: &str = "\
Reload Project [works]
Reload Project with Dependencies [works]
---
Collapse All Descendants (Ctrl+Left Arrow) [works]
Scope to This
New Solution Explorer View
---
Edit Project File [works]
---
Cut (Ctrl+X) [works] [dimmed]
Paste (Ctrl+V) [works] [dimmed]
Remove (Del) [works] [dimmed]";

/// The rows for the tests of a project, with the separator after them (SECTX-026).
const PROJECT_TESTS: &str = "Run Tests [works] [dimmed]\nDebug Tests\nShow in Test Explorer [works] [dimmed]\n---\n";

/// The rows for the tests of the solution or of a C# file, with the separator after them (SECTX-026).
const TESTS: &str = "Run Tests [works] [dimmed]\nDebug Tests\n---\n";

/// The rows of every node that can have children, here an expanded one (SECTX-003, SECTX-005).
const TREE_ROWS: &str = "Collapse All Descendants (Ctrl+Left Arrow) [works]\nScope to This\nNew Solution Explorer View";

/// The menu of the Dependencies node (SECTX-015).
const DEPENDENCIES: &str = "\
Add Project Reference... [works]
Add Shared Project Reference...
Add COM Reference...
---
Manage NuGet Packages... [works] [dimmed]
Remove Unused References...
---
Collapse All Descendants (Ctrl+Left Arrow) [works]
Scope to This
New Solution Explorer View
---
Paste (Ctrl+V) [works] [dimmed]";

/// The menu of the Packages group (SECTX-016).
const PACKAGES: &str = "\
Update... [works] [dimmed]
Manage NuGet Packages... [works] [dimmed]
---
Collapse All Descendants (Ctrl+Left Arrow) [works]
Scope to This
New Solution Explorer View";

/// The menu of a package (SECTX-034).
const PACKAGE: &str = "\
Update... [works] [dimmed]
---
Remove (Del) [works] [dimmed]
---
Collapse All Descendants (Ctrl+Left Arrow) [works] [dimmed]
Scope to This
New Solution Explorer View
---
Properties (Alt+Enter)";

/// The menu of the Projects group (SECTX-017).
const PROJECTS: &str = "\
Add Project Reference... [works]
Add Shared Project Reference...
---
Collapse All Descendants (Ctrl+Left Arrow) [works]
Scope to This
New Solution Explorer View
---
Paste (Ctrl+V) [works] [dimmed]";

/// The menu of a project reference (SECTX-033).
const PROJECT_REFERENCE: &str = "\
Navigate to Project (F12) [works]
---
Remove (Del) [works]
---
View in Object Browser
---
Scope to This
New Solution Explorer View
---
Copy Full Path [works]
Open Containing Folder
---
Properties (Alt+Enter)";

/// The menu of an expanded folder of a project of the .NET SDK style (SECTX-037).
const FOLDER: &str = "\
Add >
  New Item... (Ctrl+Shift+A) [works]
  Existing Item... (Shift+Alt+A) [works]
  Existing Item as Link... [works]
  New Folder [works]
  ---
  Class... (Shift+Alt+C)
  ---
  New EditorConfig
---
Collapse All Descendants (Ctrl+Left Arrow) [works]
Scope to This
New Solution Explorer View
---
Git >
---
Exclude From Project [works]
---
Cut (Ctrl+X) [works]
Copy (Ctrl+C) [works]
Delete (Del) [works]
Rename (F2) [works]
---
Copy Full Path [works]
Open Folder in File Explorer [works]
Open in Terminal [works]
---
Properties (Alt+Enter)";

/// The menu of a C# file of a test project (SECTX-020).
const CSHARP_FILE: &str = "\
Open [works]
Open With...
---
Code Cleanup >
---
Run Tests [works] [dimmed]
Debug Tests
---
Collapse All Descendants (Ctrl+Left Arrow) [works] [dimmed]
Scope to This
New Solution Explorer View
---
Compare With... [works] [dimmed]
---
Git >
---
Exclude From Project [works]
---
Cut (Ctrl+X) [works]
Copy (Ctrl+C) [works]
Delete (Del) [works]
Rename (F2) [works]
---
Copy Full Path [works]
Open Containing Folder
---
Properties (Alt+Enter)";

/// Returns `rows` of a menu's state, one line each: the label, the shortcut in brackets, `[works]` when the command is implemented and `[dimmed]` when it is
/// disabled. A separator is `---`; a submenu ends in ` >`, and its rows follow, indented.
pub(crate) fn lines_of(rows: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    for row in rows.as_array().into_iter().flatten() {
        let text = |field: &str| row.get(field).and_then(Value::as_str).unwrap_or_default();
        match text("kind") {
            "separator" => lines.push("---".to_owned()),
            "submenu" => {
                lines.push(format!("{} >", text("label")));
                lines.extend(lines_of(&row["rows"]).iter().map(|line| format!("  {line}")));
            }
            _ => {
                let shortcut = if text("shortcut").is_empty() { String::new() } else { format!(" ({})", text("shortcut")) };
                let works = if row["isImplemented"] == json!(true) { " [works]" } else { "" };
                let dimmed = if row["isEnabled"] == json!(false) { " [dimmed]" } else { "" };
                // The file manager is called otherwise on other systems than Windows (SECTX-047).
                let label = text("label").replace("File Manager", "File Explorer");
                lines.push(format!("{label}{shortcut}{works}{dimmed}"));
            }
        }
    }
    lines
}

/// Returns `menu` with each of `changes` made: the first text, which has to be there exactly once, replaced by the second.
fn changed(menu: &str, changes: &[(&str, &str)]) -> String {
    changes.iter().fold(menu.to_owned(), |text, (old, new)| {
        assert_eq!(text.matches(old).count(), 1, "the expected menu has this once: {old}");
        text.replacen(old, new, 1)
    })
}

/// Returns the key of the first row whose text is `text` and whose kind begins with `kind`, or an empty text when there is none.
fn key_of(shell: &SearchShell, kind: &str, text: &str) -> String {
    let field = |row: &Value, name: &str| row.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let rows = shell.rows_in_parts_of(StatePart::MAXIMUM_COUNT);
    rows.iter().find(|row| field(row, "text") == text && field(row, "kind").starts_with(kind)).map_or_default(|row| field(row, "key"))
}

/// Selects the row whose text is `text` and whose kind begins with `kind`, and returns its context menu as [`lines_of`] writes it, one text.
fn menu_of(shell: &SearchShell, kind: &str, text: &str) -> String {
    let outcome = shell.run("solution-explorer.select-node", &[("node", &key_of(shell, kind, text))]);
    assert_eq!(outcome, CommandOutcome::Completed, "{kind} {text} has a row");
    shell.state().get("contextMenu").map_or_default(lines_of).join("\n")
}

/// Returns the shell with `load` loaded, all but what `change` reports afterwards, and every node expanded.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn expanded_shell(load: SampleSolutionLoad, change: impl FnOnce(&SampleSolutionLoad)) -> Result<SearchShell, String> {
    let mut shell = SearchShell::new()?;
    shell.load = load;
    shell.open_solution();
    shell.load.finish_everything();
    change(&shell.load);
    shell.context.run_until_parked();
    let solution = shell.rows().first().cloned().unwrap_or_default();
    shell.run_on("solution-explorer.expand-all-descendants", &solution);
    Ok(shell)
}

/// A row and its menu: the start of the row's kind, its text, and the menu it should have, as [`lines_of`] writes it.
type MenuCase<'name> = (&'name str, &'name str, String);

/// Checks the menus of the cases of each shell, and reports all that differ at once.
fn assert_menus(shells: &[(&SearchShell, &[MenuCase<'_>])]) {
    let mut differences = Vec::new();
    for (shell, cases) in shells {
        for (kind, text, expected) in *cases {
            let menu = menu_of(shell, kind, text);
            if menu != *expected {
                differences.push(format!("==== {kind} {text} has:\n{menu}\n==== instead of:\n{expected}"));
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}

/// Covers SECTX-010, SECTX-025 to SECTX-027: the rows for tests are there only with a test project, and Load All Projects and Resolve Errors only with a
/// project that failed to load.
#[test]
fn state_when_the_solution_is_selected_should_have_the_rows_of_its_menu() {
    // Arrange
    let with_tests = expanded_shell(SampleSolutionLoad::new(), |_| {}).expect("the shell can be set up");
    let without_tests = expanded_shell(SampleSolutionLoad::new(), |load| load.fail_project("Sample.Library.Tests")).expect("the shell can be set up");
    let resolving = ("Add Solution Settings\n---\n", "Add Solution Settings\n---\nResolve Errors [works]\n---\n");
    let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, ("Save As Solution Filter\n", "Save As Solution Filter\nLoad All Projects [works]\n")]);

    // Act and Assert
    assert_menus(&[
        (&with_tests, &[("Solution", "Solution 'SampleSolution' (3 of 3 projects)", SOLUTION.to_owned())]),
        (&without_tests, &[("Solution", "Solution 'SampleSolution' (2 of 3 projects)", with_load_all)]),
    ]);
}

/// Covers SECTX-011, SECTX-029 and SECTX-045: a project counts in the folder that holds it and in the ones above that. There is a feature that builds here,
/// without which the rows are dimmed everywhere.
#[test]
fn state_when_a_solution_folder_is_selected_should_offer_to_build_and_unload_only_with_a_project_in_it() {
    // Arrange
    let shell = expanded_shell(SampleSolutionLoad::with_project_in_folders(), |_| {}).expect("the shell can be set up");
    let build = Command::new(CommandId::new("build.build-solution"), "Stand-in");
    let registered = shell.context.update(|app| CommandDispatcher::register(app, build, Some(Rc::new(|_, _| Ok(())))));
    assert_eq!(registered.map_err(|error| error.to_string()), Ok(()));
    let with_project = changed(
        SOLUTION_FOLDER,
        &[
            ("Build [works] [dimmed]\nRebuild [works] [dimmed]\n", "Build [works]\nRebuild [works]\n"),
            ("Unload Project [works] [dimmed]\n", "Unload Projects in Solution Folder [works]\n"),
        ],
    );
    let cases =
        [("SolutionFolder", "docs", SOLUTION_FOLDER.to_owned()), ("SolutionFolder", "inner", with_project.clone()), ("SolutionFolder", "outer", with_project)];

    // Act and Assert
    assert_menus(&[(&shell, &cases)]);
}

/// Covers SECTX-012 to SECTX-014, SECTX-026, SECTX-027, SECTX-030 and SECTX-031: the menu goes by the kind of the project, its format and whether it is loaded.
#[test]
fn state_when_a_project_is_selected_should_have_the_rows_of_its_kind() {
    // Arrange
    let shell = expanded_shell(SampleSolutionLoad::new(), |_| {}).expect("the shell can be set up");
    let changed_shell = expanded_shell(SampleSolutionLoad::new(), |load| {
        load.evaluate_changed_project("Sample.Library", &["Lamp.cs"], |project| project.is_sdk_style = false);
        load.fail_project("Sample.Library.Tests");
    })
    .expect("the shell can be set up");
    let web_project = changed(LIBRARY, &[("\nClean [works] [dimmed]\n", "\nClean [works] [dimmed]\nView >\n  View in Browser\n")]);
    let older_format = changed(
        LIBRARY,
        &[
            ("Pack [works] [dimmed]\nPublish...\n", ""),
            (PROJECT_TESTS, ""),
            ("File Nesting >\n  Add Project Settings\n", ""),
            ("Edit Project File [works]\n---\n", ""),
            ("Manage User Secrets\nRemove Unused References...\nSync Namespaces\n", ""),
            ("Cut (Ctrl+X) [works] [dimmed]\n", "Cut (Ctrl+X) [works] [dimmed]\nPaste (Ctrl+V) [works] [dimmed]\n"),
        ],
    );

    let loaded = [
        ("Project(", "Sample.Library", LIBRARY.to_owned()),
        ("Project(", "Sample.Library.Tests", LIBRARY.to_owned()),
        ("Project(", "Sample.App", web_project.clone()),
    ];
    let without_tests = [
        ("Project(", "Sample.App", changed(&web_project, &[(PROJECT_TESTS, "")])),
        ("Project(", "Sample.Library", older_format),
        ("FailedProject", "Sample.Library.Tests (unloaded)", FAILED_PROJECT.to_owned()),
    ];

    // Act and Assert
    assert_menus(&[(&shell, &loaded), (&changed_shell, &without_tests)]);
}

/// Covers SECTX-012 and SECTX-003: while a project is loading nothing says that it has tests, and it has no children to collapse.
#[test]
fn state_when_a_project_is_still_loading_should_have_the_menu_of_a_class_library_without_tests() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    shell.open_solution();
    shell.load.read_solution();
    shell.context.run_until_parked();
    // What can be added while a project loads belongs to FILEOP-020.
    let dimmed = [
        "Left Arrow) [works]",
        "New Item... (Ctrl+Shift+A) [works]",
        "  Existing Item... (Shift+Alt+A) [works]",
        "Existing Item as Link... [works]",
        "New Folder [works]",
        "  Project Reference... [works]",
    ]
    .map(|row| (row, format!("{row} [dimmed]")));
    let mut changes = vec![(PROJECT_TESTS, "")];
    changes.extend(dimmed.iter().map(|(row, dimmed_row)| (*row, dimmed_row.as_str())));

    // Act and Assert
    assert_menus(&[(&shell, &[("Project(", "Sample.App", changed(LIBRARY, &changes))])]);
}

/// Covers SECTX-015 to SECTX-017, SECTX-033, SECTX-034 and SECTX-036.
#[test]
fn state_when_a_node_of_the_dependencies_is_selected_should_have_the_rows_of_its_kind() {
    // Arrange
    let shell = expanded_shell(SampleSolutionLoad::new(), |_| {}).expect("the shell can be set up");
    let cases = [
        ("Dependencies", "Dependencies", DEPENDENCIES.to_owned()),
        ("DependencyGroup", "Analyzers", TREE_ROWS.to_owned()),
        ("Dependency(", "Sample.Analyzer", String::new()),
        ("DependencyGroup", "Frameworks", TREE_ROWS.to_owned()),
        ("Dependency(", "Microsoft.NETCore.App", String::new()),
        ("DependencyGroup", "Packages", PACKAGES.to_owned()),
        ("Dependency(", "Sample.Package (1.2.0)", PACKAGE.to_owned()),
        ("DependencyGroup", "Projects", PROJECTS.to_owned()),
        ("Dependency(", "Sample.Library", PROJECT_REFERENCE.to_owned()),
    ];

    // Act and Assert
    assert_menus(&[(&shell, &cases)]);
}

/// Covers SECTX-018, SECTX-019, SECTX-037 and SECTX-004: a folder of a project of the older format keeps Paste, dimmed.
#[test]
fn state_when_a_folder_of_a_project_is_selected_should_have_the_rows_of_its_kind() {
    // Arrange
    let shell = expanded_shell(SampleSolutionLoad::new(), |load| {
        load.evaluate_changed_project("Sample.Library", &["Services/OrderService.cs"], |project| project.is_sdk_style = false);
    })
    .expect("the shell can be set up");
    let cases = [
        ("Folder", "Models", FOLDER.to_owned()),
        ("PropertiesFolder", "Properties", format!("Open [works]\n---\n{FOLDER}")),
        ("WebRootFolder", "wwwroot", format!("View in Browser\nBrowse With...\n---\n{FOLDER}")),
        ("Folder", "Services", changed(FOLDER, &[("Copy (Ctrl+C) [works]\n", "Copy (Ctrl+C) [works]\nPaste (Ctrl+V) [works] [dimmed]\n")])),
    ];

    // Act and Assert
    assert_menus(&[(&shell, &cases)]);
}

/// Covers SECTX-003, SECTX-020 to SECTX-022, SECTX-026 and SECTX-038 to SECTX-040: the menu goes by the kind of the file, by whether files are nested under it
/// and by where it belongs.
#[test]
fn state_when_a_file_is_selected_should_have_the_rows_of_its_kind() {
    // Arrange
    let shell = expanded_shell(SampleSolutionLoad::new(), |load| {
        load.evaluate_project_with("Sample.Library", &["settings.yaml", "Dockerfile", "../shared/Linked.cs"]);
    })
    .expect("the shell can be set up");
    let without_tests = changed(CSHARP_FILE, &[(TESTS, "")]);
    let nesting = changed(&without_tests, &[("Left Arrow) [works] [dimmed]", "Left Arrow) [works]")]);
    let other = changed(&without_tests, &[("Collapse All Descendants (Ctrl+Left Arrow) [works] [dimmed]\n", "")]);
    let of_the_structure: [(&str, &str); 3] =
        [("Exclude From Project [works]\n---\n", ""), ("Delete (Del) [works]", "Remove (Del) [works] [dimmed]"), ("Rename (F2) [works]", "Rename (F2)")];
    let cases = [
        ("File(", "OrderServiceTests.cs", CSHARP_FILE.to_owned()),
        ("File(", "Customer.cs", without_tests.clone()),
        ("File(", "appsettings.json", nesting),
        ("File(", "appsettings.Development.json", other.clone()),
        ("File(", "settings.yaml", other.clone()),
        ("File(", "Dockerfile", other.clone()),
        ("File(", "readme.md", changed(&other, &of_the_structure)),
        (
            "File(",
            "Linked.cs",
            changed(&changed(&without_tests, &of_the_structure), &[("Rename (F2)\n", ""), ("Remove (Del) [works] [dimmed]", "Remove (Del) [works]")]),
        ),
    ];

    // Act and Assert
    assert_menus(&[(&shell, &cases)]);
}

/// Covers SECTX-004: Paste before a file was copied, while the clipboard holds a file of a project, as Copy puts it there (FILEOP-120), and once it holds only
/// text again.
#[test]
fn state_when_files_are_put_on_the_clipboard_should_enable_paste_where_they_can_go() {
    // Arrange
    let shell = expanded_shell(SampleSolutionLoad::new(), |load| {
        load.evaluate_changed_project("Sample.Library", &["Services/OrderService.cs"], |project| project.is_sdk_style = false);
        load.fail_project("Sample.Library.Tests");
    })
    .expect("the shell can be set up");
    let (dimmed, enabled) = (Some("Paste (Ctrl+V) [works] [dimmed]"), Some("Paste (Ctrl+V) [works]"));
    let cases = [
        ("Solution", "Solution 'SampleSolution' (2 of 3 projects)", dimmed, dimmed),
        ("SolutionFolder", "docs", dimmed, dimmed),
        ("Project(", "Sample.App", None, enabled),
        ("Folder", "Models", None, enabled),
        ("Project(", "Sample.Library", dimmed, enabled),
        ("Folder", "Services", dimmed, enabled),
        ("FailedProject", "Sample.Library.Tests (unloaded)", dimmed, dimmed),
        ("Dependencies", "Dependencies", dimmed, dimmed),
        ("File(", "Customer.cs", None, None),
    ];
    let paste_rows = || {
        cases.map(|(kind, text, ..)| {
            let rows: Vec<String> = menu_of(&shell, kind, text).lines().filter(|line| line.starts_with("Paste")).map(str::to_owned).collect();
            (text, rows.join(", "))
        })
    };
    let copied = ExternalPaths([shell.load.project_file("Sample.App", "Models/Customer.cs")].into_iter().collect());

    // Act
    let before = paste_rows();
    shell.context.write_to_clipboard(ClipboardItem { entries: vec![ClipboardEntry::ExternalPaths(copied)] });
    let with_a_file = paste_rows();
    shell.context.write_to_clipboard(ClipboardItem::new_string("Customer.cs".to_owned()));
    let with_text = paste_rows();

    // Assert
    let expected_before = cases.map(|(_, text, row, _)| (text, row.unwrap_or_default().to_owned()));
    let expected_with_a_file = cases.map(|(_, text, _, row)| (text, row.unwrap_or_default().to_owned()));
    let differences: Vec<_> = [("nothing", before, &expected_before), ("a file", with_a_file, &expected_with_a_file), ("text", with_text, &expected_before)]
        .into_iter()
        .filter(|(_, rows, expected)| rows != *expected)
        .collect();
    assert!(differences.is_empty(), "what the clipboard holds, the rows and the expected ones: {differences:#?}");
}

/// Covers SECTX-001, SECTX-028 and SECTX-033: a right click selects the row under the pointer alone, and a row of the menu acts on that node.
#[test]
fn copy_full_path_when_chosen_from_the_menu_of_another_node_should_act_on_that_node() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    for text in ["Sample.App", "Dependencies", "Projects"] {
        shell.run_on("solution-explorer.expand-node", text);
    }
    let mut window = shell.open_window();
    let project_file = shell.load.project_path("Sample.Library");
    let cases = [("SolutionFolder", "docs", None), ("Project(", "Sample.Library", Some(&project_file)), ("Dependency(", "Sample.Library", Some(&project_file))];

    for (kind, text, expected) in cases {
        shell.context.write_to_clipboard(ClipboardItem::new_string("nothing yet".to_owned()));
        shell.run_on("solution-explorer.select-node", "Sample.App");
        let key = key_of(&shell, kind, text);
        let index = shell.rows_in_parts_of(StatePart::MAXIMUM_COUNT).iter().position(|row| row["key"] == json!(key)).expect("the node has a row");
        let position = bounds_of(&mut window, row_selector(index)).center();

        // Act
        window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
        window.run_until_parked();
        let state = shell.state();
        let rows = state["contextMenu"].as_array().cloned().unwrap_or_default();
        let row = rows.iter().position(|row| row["command"] == json!("solution-explorer.copy-full-path"));
        match row {
            Some(row) => click(&mut window, Box::leak(format!("menu-0-row-{row}").into_boxed_str())),
            None => window.simulate_keystrokes("escape"),
        }
        window.run_until_parked();

        // Assert
        assert_eq!((&state["selectedNode"], &state["isContextMenuOpen"]), (&json!(key), &json!(true)), "{kind} {text}");
        assert_eq!(row.is_some(), expected.is_some(), "{kind} {text}: only a node with a path has the row");
        let copied = shell.context.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.map(PathBuf::from), Some(expected.cloned().unwrap_or_else(|| PathBuf::from("nothing yet"))), "{kind} {text}");
        assert_eq!(shell.state()["isContextMenuOpen"], json!(false), "{kind} {text}: the menu is closed");
    }
}

/// Covers SECTX-028: whatever is selected while the menu is open, such as by an agent, a row of it acts on the node that it was opened on.
#[test]
fn copy_full_path_when_another_node_is_selected_while_the_menu_is_open_should_act_on_the_node_of_the_menu() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    let project_file = shell.load.project_path("Sample.Library");
    let index = shell.rows().iter().position(|row| row.trim() == "Sample.Library").expect("the project has a row");
    let position = bounds_of(&mut window, row_selector(index)).center();
    window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
    window.run_until_parked();
    let rows = shell.state()["contextMenu"].as_array().cloned().unwrap_or_default();
    let row = rows.iter().position(|row| row["command"] == json!("solution-explorer.copy-full-path")).expect("the menu has the row");
    shell.run_on("solution-explorer.select-node", "Sample.App");
    window.run_until_parked();

    // Act
    click(&mut window, Box::leak(format!("menu-0-row-{row}").into_boxed_str()));
    window.run_until_parked();

    // Assert
    let copied = shell.context.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.map(PathBuf::from), Some(project_file));
}

/// Covers SECTX-025 and SECTX-003: the command of a row that a menu leaves out fails with the reason where it cannot do anything.
#[test]
fn collapse_all_descendants_when_the_node_can_have_no_children_should_fail_and_say_so() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "docs");
    shell.run_on("solution-explorer.select-node", "readme.md");
    let before = shell.rows();

    // Act
    let outcome = shell.run("solution-explorer.collapse-all-descendants", &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("readme.md")), "{outcome:?}");
    assert_eq!(shell.rows(), before);
}

/// Covers SECTX-003: in the results of a search every node is expanded, but one without anything below it has nothing to collapse.
#[test]
fn state_when_a_file_is_selected_in_the_results_of_a_search_should_have_nothing_to_collapse() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");

    // Act
    let menus = [("Project(", "Sample.App"), ("File(", "Customer.cs")].map(|(kind, text)| menu_of(&shell, kind, text));

    // Assert
    let can_collapse = menus.each_ref().map(|menu| menu.lines().any(|line| line == "Collapse All Descendants (Ctrl+Left Arrow) [works]"));
    assert_eq!(can_collapse, [true, false], "{menus:#?}");
}

/// Covers SECTX-004 and FILEOP-129: a file of a solution folder cannot go to a project, also not to one of its folders.
#[test]
fn state_when_a_file_of_a_solution_folder_is_on_the_clipboard_should_not_offer_to_paste_it_into_a_project() {
    // Arrange
    let shell = expanded_shell(SampleSolutionLoad::new(), |load| {
        load.evaluate_changed_project("Sample.Library", &["Services/OrderService.cs"], |project| project.is_sdk_style = false);
    })
    .expect("the shell can be set up");
    let solution_folder = shell.load.project_path("Sample.App").ancestors().nth(2).map_or_default(PathBuf::from);
    let copied = ExternalPaths([solution_folder.join("readme.md")].into_iter().collect());

    // Act
    shell.context.write_to_clipboard(ClipboardItem { entries: vec![ClipboardEntry::ExternalPaths(copied)] });

    // Assert
    let cases = [("Project(", "Sample.App", false), ("Folder", "Models", false), ("Project(", "Sample.Library", true), ("Folder", "Services", true)];
    for (kind, text, has_dimmed_row) in cases {
        let menu = menu_of(&shell, kind, text);
        let paste: Vec<&str> = menu.lines().filter(|line| line.starts_with("Paste")).collect();
        assert_eq!(paste, if has_dimmed_row { vec!["Paste (Ctrl+V) [works] [dimmed]"] } else { Vec::new() }, "{kind} {text}");
    }
}
