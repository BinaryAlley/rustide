//! Integration tests for the context menus of [`rustide_solution_explorer::SolutionExplorer`]: the rows of the menu of each kind of node, and which node
//! they/// is not loaded.//! act on (specs/solution-explorer/context-menus.md)./// is not loaded./// is not loaded.use std::path::PathBuf;/// is not loaded.///
//! is not loaded.use gpui::{ClipboardEntry, ClipboardItem, ExternalPaths, Modifiers, MouseButton};/// is not loaded.use rustide_commands::CommandOutcome;/// is
//! not loaded.use rustide_user_interface::StatePart;/// is not loaded.use rustide_workspace::fixtures::SampleSolutionLoad;/// is not loaded.use
//! serde_json::{Value, json};/// is not loaded./// is not loaded.use crate::search_shell::{SearchShell, bounds_of, click, row_selector};/// is not loaded.///
//! is not loaded./// The menu of the solution while there are tests and every project is loaded (SECTX-010), as [`lines_of`] writes it./// is not loaded.const
//! SOLUTION: &str = "\/// is not loaded.Build Solution (F6)/// is not loaded.Rebuild Solution/// is not loaded.Clean Solution/// is not loaded.Analyze and Code
//! Cleanup >/// is not loaded.Batch Build.../// is not loaded.build.configuration-manager/// is not loaded.Manage NuGet Packages for Solution.../// is not
//! loaded.Restore NuGet Packages/// is not loaded.---/// is not loaded.Run Tests [works] [dimmed]/// is not loaded.Debug Tests/// is not loaded.---/// is not
//! loaded.Collapse All Descendants (Ctrl+Left Arrow) [works]/// is not loaded.New Solution Explorer View/// is not loaded.File Nesting >/// is not loaded.  Add
//! Solution Settings/// is not loaded.---/// is not loaded.Project Dependencies.../// is not loaded.Project Build Order.../// is not loaded.---/// is not
//! loaded.Add >/// is not loaded.  New Project... [works] [dimmed]/// is not loaded.  Existing Project... [works] [dimmed]/// is not loaded.  Existing Web
//! Site.../// is not loaded.  ---/// is not loaded.  New Item... (Ctrl+Shift+A) [works] [dimmed]/// is not loaded.  Existing Item... (Shift+Alt+A)/// is not
//! loaded.  New Solution Folder/// is not loaded.  ---/// is not loaded.  New EditorConfig/// is not loaded.Sync Namespaces/// is not loaded.---/// is not
//! loaded.Configure Startup Projects.../// is not loaded.---/// is not loaded.Git >/// is not loaded.---/// is not loaded.Paste (Ctrl+V) [dimmed]/// is not
//! loaded.Rename (F2)/// is not loaded.---/// is not loaded.Copy Full Path [works]/// is not loaded.Open Folder in File Explorer/// is not loaded.Open in
//! Terminal/// is not loaded.Save As Solution Filter/// is not loaded.Hide Unloaded Projects/// is not loaded.---/// is not loaded.Properties (Alt+Enter)";///
//! is not loaded./// is not loaded./// The menu of an expanded solution folder without a project in it (SECTX-011)./// is not loaded.const SOLUTION_FOLDER:
//! &str = "\/// is not loaded.Build [dimmed]/// is not loaded.Rebuild [dimmed]/// is not loaded.---/// is not loaded.Add >/// is not loaded.  New Project...
//! [works] [dimmed]/// is not loaded.  Existing Project... [works] [dimmed]/// is not loaded.  Existing Web Site.../// is not loaded.  ---/// is not loaded.
//! New Item... (Ctrl+Shift+A) [works] [dimmed]/// is not loaded.  Existing Item... (Shift+Alt+A)/// is not loaded.  New Solution Folder/// is not loaded.
//! ---/// is not loaded.  New EditorConfig/// is not loaded.---/// is not loaded.Collapse All Descendants (Ctrl+Left Arrow) [works]/// is not loaded.Scope to
//! This/// is not loaded.New Solution Explorer View/// is not loaded.---/// is not loaded.Cut (Ctrl+X)/// is not loaded.Paste (Ctrl+V) [dimmed]/// is not
//! loaded.Remove (Del) [works] [dimmed]/// is not loaded.Rename (F2)/// is not loaded.---/// is not loaded.Reload Project [dimmed]/// is not loaded.Unload
//! Project [dimmed]/// is not loaded.Hide Folder/// is not loaded.Unhide Folders [dimmed]/// is not loaded.---/// is not loaded.Properties (Alt+Enter)";/// is
//! not loaded./// is not loaded./// The menu of an expanded class library of the .NET SDK style in a solution with tests (SECTX-012). No feature here keeps a
//! startup project./// is not loaded.const LIBRARY: &str = "\/// is not loaded.Build/// is not loaded.Rebuild/// is not loaded.Clean/// is not loaded.Analyze
//! and Code Cleanup >/// is not loaded.Pack/// is not loaded.Publish.../// is not loaded.---/// is not loaded.Run Tests [works] [dimmed]/// is not loaded.Debug
//! Tests/// is not loaded.Show in Test Explorer [works] [dimmed]/// is not loaded.---/// is not loaded.Collapse All Descendants (Ctrl+Left Arrow) [works]/// is
//! not loaded.Scope to This/// is not loaded.New Solution Explorer View/// is not loaded.File Nesting >/// is not loaded.  Add Project Settings/// is not
//! loaded.---/// is not loaded.Edit Project File [works]/// is not loaded.---/// is not loaded.Build Dependencies >/// is not loaded.  Project
//! Dependencies.../// is not loaded.  Project Build Order.../// is not loaded.---/// is not loaded.Add >/// is not loaded.  New Item... (Ctrl+Shift+A)
//! [works]/// is not loaded.  Existing Item... (Shift+Alt+A)/// is not loaded.  Existing Item as Link.../// is not loaded.  New Folder [works]/// is not
//! loaded.  ---/// is not loaded.  Project Reference... [works]/// is not loaded.  Shared Project Reference.../// is not loaded.  COM Reference.../// is not
//! loaded.  ---/// is not loaded.  Service Reference.../// is not loaded.  ---/// is not loaded.  Class... (Shift+Alt+C)/// is not loaded.  ---/// is not
//! loaded.  New EditorConfig/// is not loaded.Manage NuGet Packages... [works] [dimmed]/// is not loaded.Manage User Secrets/// is not loaded.Remove Unused
//! References.../// is not loaded.Sync Namespaces/// is not loaded.---/// is not loaded.Configure Startup Projects.../// is not loaded.Set as Startup Project
//! [works] [dimmed]/// is not loaded.Debug >/// is not loaded.  Start New Instance [works] [dimmed]/// is not loaded.  Start Without Debugging [works]
//! [dimmed]/// is not loaded.  Step Into New Instance [works] [dimmed]/// is not loaded.---/// is not loaded.Git >/// is not loaded.---/// is not loaded.Cut
//! (Ctrl+X)/// is not loaded.Remove (Del) [works] [dimmed]/// is not loaded.Rename (F2)/// is not loaded.---/// is not loaded.Unload Project/// is not
//! loaded.Load Direct Dependencies/// is not loaded.Load Entire Dependency Tree/// is not loaded.---/// is not loaded.Copy Full Path [works]/// is not
//! loaded.Open Folder in File Explorer/// is not loaded.Open in Terminal/// is not loaded.---/// is not loaded.Properties (Alt+Enter)";/// is not loaded./// is
//! not loaded./// The menu of an expanded project that failed to load (SECTX-031)./// is not loaded.const FAILED_PROJECT: &str = "\/// is not loaded.Reload
//! Project/// is not loaded.Reload Project with Dependencies/// is not loaded.---/// is not loaded.Collapse All Descendants (Ctrl+Left Arrow) [works]/// is not
//! loaded.Scope to This/// is not loaded.New Solution Explorer View/// is not loaded.---/// is not loaded.Edit Project File [works]/// is not loaded.---/// is
//! not loaded.Cut (Ctrl+X)/// is not loaded.Paste (Ctrl+V) [dimmed]/// is not loaded.Remove (Del) [works] [dimmed]";/// is not loaded./// is not loaded./// The
//! rows for the tests of a project, with the separator after them (SECTX-026)./// is not loaded.const PROJECT_TESTS: &str = "Run Tests [works] [dimmed]\nDebug
//! Tests\nShow in Test Explorer [works] [dimmed]\n---\n";/// is not loaded./// is not loaded./// The rows for the tests of the solution or of a C# file, with
//! the separator after them (SECTX-026)./// is not loaded.const TESTS: &str = "Run Tests [works] [dimmed]\nDebug Tests\n---\n";/// is not loaded./// is not
//! loaded./// The rows of every node that can have children, here an expanded one (SECTX-003, SECTX-005)./// is not loaded.const TREE_ROWS: &str = "Collapse
//! All Descendants (Ctrl+Left Arrow) [works]\nScope to This\nNew Solution Explorer View";/// is not loaded./// is not loaded./// The menu of the Dependencies
//! node (SECTX-015)./// is not loaded.const DEPENDENCIES: &str = "\/// is not loaded.Add Project Reference... [works]/// is not loaded.Add Shared Project
//! Reference.../// is not loaded.Add COM Reference.../// is not loaded.---/// is not loaded.Manage NuGet Packages... [works] [dimmed]/// is not loaded.Remove
//! Unused References.../// is not loaded.---/// is not loaded.Collapse All Descendants (Ctrl+Left Arrow) [works]/// is not loaded.Scope to This/// is not
//! loaded.New Solution Explorer View/// is not loaded.---/// is not loaded.Paste (Ctrl+V) [dimmed]";/// is not loaded./// is not loaded./// The menu of the
//! Packages group (SECTX-016)./// is not loaded.const PACKAGES: &str = "\/// is not loaded.Update... [works] [dimmed]/// is not loaded.Manage NuGet Packages...
//! [works] [dimmed]/// is not loaded.---/// is not loaded.Collapse All Descendants (Ctrl+Left Arrow) [works]/// is not loaded.Scope to This/// is not
//! loaded.New Solution Explorer View";/// is not loaded./// is not loaded./// The menu of a package (SECTX-034)./// is not loaded.const PACKAGE: &str = "\///
//! is not loaded.Update... [works] [dimmed]/// is not loaded.---/// is not loaded.Remove (Del) [works] [dimmed]/// is not loaded.---/// is not loaded.Collapse
//! All Descendants (Ctrl+Left Arrow) [works] [dimmed]/// is not loaded.Scope to This/// is not loaded.New Solution Explorer View/// is not loaded.---/// is not
//! loaded.Properties (Alt+Enter)";/// is not loaded./// is not loaded./// The menu of the Projects group (SECTX-017)./// is not loaded.const PROJECTS: &str =
//! "\/// is not loaded.Add Project Reference... [works]/// is not loaded.Add Shared Project Reference.../// is not loaded.---/// is not loaded.Collapse All
//! Descendants (Ctrl+Left Arrow) [works]/// is not loaded.Scope to This/// is not loaded.New Solution Explorer View/// is not loaded.---/// is not loaded.Paste
//! (Ctrl+V) [dimmed]";/// is not loaded./// is not loaded./// The menu of a project reference (SECTX-033)./// is not loaded.const PROJECT_REFERENCE: &str =
//! "\/// is not loaded.Navigate to Project (F12) [works]/// is not loaded.---/// is not loaded.Remove (Del) [works]/// is not loaded.---/// is not loaded.View
//! in Object Browser/// is not loaded.---/// is not loaded.Scope to This/// is not loaded.New Solution Explorer View/// is not loaded.---/// is not loaded.Copy
//! Full Path [works]/// is not loaded.Open Containing Folder/// is not loaded.---/// is not loaded.Properties (Alt+Enter)";/// is not loaded./// is not
//! loaded./// The menu of an expanded folder of a project of the .NET SDK style (SECTX-037)./// is not loaded.const FOLDER: &str = "\/// is not loaded.Add >///
//! is not loaded.  New Item... (Ctrl+Shift+A) [works]/// is not loaded.  Existing Item... (Shift+Alt+A)/// is not loaded.  Existing Item as Link.../// is not
//! loaded.  New Folder [works]/// is not loaded.  ---/// is not loaded.  Class... (Shift+Alt+C)/// is not loaded.  ---/// is not loaded.  New EditorConfig///
//! is not loaded.---/// is not loaded.Collapse All Descendants (Ctrl+Left Arrow) [works]/// is not loaded.Scope to This/// is not loaded.New Solution Explorer
//! View/// is not loaded.---/// is not loaded.Git >/// is not loaded.---/// is not loaded.Exclude From Project/// is not loaded.---/// is not loaded.Cut
//! (Ctrl+X)/// is not loaded.Copy (Ctrl+C)/// is not loaded.Delete (Del)/// is not loaded.Rename (F2)/// is not loaded.---/// is not loaded.Copy Full Path
//! [works]/// is not loaded.Open Folder in File Explorer/// is not loaded.Open in Terminal/// is not loaded.---/// is not loaded.Properties (Alt+Enter)";/// is
//! not loaded./// is not loaded./// The menu of a C# file of a test project (SECTX-020)./// is not loaded.const CSHARP_FILE: &str = "\/// is not loaded.Open
//! [works]/// is not loaded.Open With.../// is not loaded.---/// is not loaded.Code Cleanup >/// is not loaded.---/// is not loaded.Run Tests [works]
//! [dimmed]/// is not loaded.Debug Tests/// is not loaded.---/// is not loaded.Collapse All Descendants (Ctrl+Left Arrow) [works] [dimmed]/// is not
//! loaded.Scope to This/// is not loaded.New Solution Explorer View/// is not loaded.---/// is not loaded.Compare With... [works] [dimmed]/// is not
//! loaded.---/// is not loaded.Git >/// is not loaded.---/// is not loaded.Exclude From Project/// is not loaded.---/// is not loaded.Cut (Ctrl+X)/// is not
//! loaded.Copy (Ctrl+C)/// is not loaded.Delete (Del)/// is not loaded.Rename (F2)/// is not loaded.---/// is not loaded.Copy Full Path [works]/// is not
//! loaded.Open Containing Folder/// is not loaded.---/// is not loaded.Properties (Alt+Enter)";/// is not loaded./// is not loaded./// Returns `rows` of a
//! menu's state, one line each: the label, the shortcut in brackets, `[works]` when the command is implemented and `[dimmed]` when it is/// is not loaded.///
//! disabled. A separator is `---`; a submenu ends in ` >`, and its rows follow, indented./// is not loaded.fn lines_of(rows: &Value) -> Vec<String> {let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let mut lines = Vec::new();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, for
//! row in rows.as_array().into_iter().flatten() {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     let text = |field: &str|
//! row.get(field).and_then(Value::as_str).unwrap_or_default();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     match text("kind") {let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         "separator" => lines.push("---".to_owned()),let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving,         "submenu" => {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,             lines.push(format!("{} >",
//! text("label")));let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,             lines.extend(lines_of(&row["rows"]).iter().map(|line| format!("
//! {line}")));let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         }let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! _ => {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,             let shortcut = if text("shortcut").is_empty() { String::new() } else {
//! format!(" ({})", text("shortcut")) };let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,             let works = if row["isImplemented"] ==
//! json!(true) { " [works]" } else { "" };let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,             let dimmed = if row["isEnabled"] ==
//! json!(false) { " [dimmed]" } else { "" };let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! lines.push(format!("{}{shortcut}{works}{dimmed}", text("label")));let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         }let with_load_all
//! = changed(SOLUTION, &[(TESTS, ""), resolving,     }let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, }let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, lines/// is not loaded.}/// is not loaded./// is not loaded./// Returns `menu` with each of `changes` made: the first text, which
//! has to be there exactly once, replaced by the second./// is not loaded.fn changed(menu: &str, changes: &[(&str, &str)]) -> String {let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, changes.iter().fold(menu.to_owned(), |text, (old, new)| {let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving,     assert_eq!(text.matches(old).count(), 1, "the expected menu has this once: {old}");let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving,     text.replacen(old, new, 1)let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, })/// is not loaded.}/// is not loaded./// is not
//! loaded./// Returns the key of the first row whose text is `text` and whose kind begins with `kind`, or an empty text when there is none./// is not loaded.fn
//! key_of(shell: &SearchShell, kind: &str, text: &str) -> String {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let field = |row: &Value,
//! name: &str| row.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let rows =
//! shell.rows_in_parts_of(StatePart::MAXIMUM_COUNT);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, rows.iter().find(|row| field(row, "text")
//! == text && field(row, "kind").starts_with(kind)).map_or_default(|row| field(row, "key"))/// is not loaded.}/// is not loaded./// is not loaded./// Selects
//! the row whose text is `text` and whose kind begins with `kind`, and returns its context menu as [`lines_of`] writes it, one text./// is not loaded.fn
//! menu_of(shell: &SearchShell, kind: &str, text: &str) -> String {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let outcome =
//! shell.run("solution-explorer.select-node", &[("node", &key_of(shell, kind, text))]);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! assert_eq!(outcome, CommandOutcome::Completed, "{kind} {text} has a row");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! shell.state().get("contextMenu").map_or_default(lines_of).join("\n")/// is not loaded.}/// is not loaded./// is not loaded./// Returns the shell with `load`
//! loaded, all but what `change` reports afterwards, and every node expanded./// is not loaded.////// is not loaded./// # Errors/// is not loaded.////// is not
//! loaded./// Returns why the shell could not be set up./// is not loaded.fn expanded_shell(load: SampleSolutionLoad, change: impl FnOnce(&SampleSolutionLoad))
//! -> Result<SearchShell, String> {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let mut shell = SearchShell::new()?;let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, shell.load = load;let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, shell.open_solution();let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, shell.load.finish_everything();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! change(&shell.load);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, shell.context.run_until_parked();let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, let solution = shell.rows().first().cloned().unwrap_or_default();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! shell.run_on("solution-explorer.expand-all-descendants", &solution);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, Ok(shell)/// is not
//! loaded.}/// is not loaded./// is not loaded./// A row and its menu: the start of the row's kind, its text, and the menu it should have, as [`lines_of`]
//! writes it./// is not loaded.type MenuCase<'name> = (&'name str, &'name str, String);/// is not loaded./// is not loaded./// Checks the menus of the cases of
//! each shell, and reports all that differ at once./// is not loaded.fn assert_menus(shells: &[(&SearchShell, &[MenuCase<'_>])]) {let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, let mut differences = Vec::new();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, for (shell,
//! cases) in shells {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     for (kind, text, expected) in *cases {let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,         let menu = menu_of(shell, kind, text);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! if menu != *expected {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,             differences.push(format!("==== {kind} {text}
//! has:\n{menu}\n==== instead of:\n{expected}"));let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         }let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving,     }let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, }let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, assert!(differences.is_empty(), "{}", differences.join("\n\n"));/// is not loaded.}/// is not loaded./// is not loaded./// Covers SECTX-010,
//! SECTX-025 to SECTX-027: the rows for tests are there only with a test project, and Load All Projects and Resolve Errors only with one that/// is not
//! loaded.#[test]/// is not loaded.fn state_when_the_solution_is_selected_should_have_the_rows_of_its_menu() {let with_load_all = changed(SOLUTION, &[(TESTS,
//! ""), resolving, // Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let with_tests = expanded_shell(SampleSolutionLoad::new(), |_|
//! {}).expect("the shell can be set up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let without_tests =
//! expanded_shell(SampleSolutionLoad::new(), |load| load.fail_project("Sample.Library.Tests")).expect("the shell can be set up");let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, let resolving = ("Add Solution Settings\n---\n", "Add Solution Settings\n---\nResolve Errors\n---\n");("Save As
//! Solution Filter\n", "Save As Solution Filter\nLoad All Projects\n")]);/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, //
//! Act and Assertlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, assert_menus(&[let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! (&with_tests, &[("Solution", "Solution 'SampleSolution' (3 of 3 projects)", SOLUTION.to_owned())]),let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving,     (&without_tests, &[("Solution", "Solution 'SampleSolution' (2 of 3 projects)", with_load_all)]),let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, ]);/// is not loaded.}/// is not loaded./// is not loaded./// Covers SECTX-011 and SECTX-029: a project counts in the folder that
//! holds it and in the ones above that./// is not loaded.#[test]/// is not loaded.fn
//! state_when_a_solution_folder_is_selected_should_offer_to_build_and_unload_only_with_a_project_in_it() {let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, // Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let shell =
//! expanded_shell(SampleSolutionLoad::with_project_in_folders(), |_| {}).expect("the shell can be set up");let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, let with_project = changed(let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     SOLUTION_FOLDER,let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     &[("Build [dimmed]\nRebuild [dimmed]\n", "Build\nRebuild\n"), ("Unload Project [dimmed]\n", "Unload Projects
//! in Solution Folder\n")],let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, );let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! let cases =let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     [("SolutionFolder", "docs", SOLUTION_FOLDER.to_owned()), ("SolutionFolder",
//! "inner", with_project.clone()), ("SolutionFolder", "outer", with_project)];/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! // Act and Assertlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, assert_menus(&[(&shell, &cases)]);/// is not loaded.}/// is not loaded.///
//! is not loaded./// Covers SECTX-012 to SECTX-014, SECTX-026, SECTX-027, SECTX-030 and SECTX-031: the menu goes by the kind of the project, its format and
//! whether it is loaded./// is not loaded.#[test]/// is not loaded.fn state_when_a_project_is_selected_should_have_the_rows_of_its_kind() {let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, // Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let shell =
//! expanded_shell(SampleSolutionLoad::new(), |_| {}).expect("the shell can be set up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let
//! changed_shell = expanded_shell(SampleSolutionLoad::new(), |load| {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! load.evaluate_changed_project("Sample.Library", &["Lamp.cs"], |project| project.is_sdk_style = false);let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving,     load.fail_project("Sample.Library.Tests");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, })let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, .expect("the shell can be set up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let
//! test_project = changed(LIBRARY, &[("\nClean\n", "\nClean\nView >\n")]);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let web_project =
//! changed(LIBRARY, &[("\nClean\n", "\nClean\nView >\n  View in Browser\n")]);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let older_format
//! = changed(let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     LIBRARY,let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! &[let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         ("Pack\nPublish...\n", ""),let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving,         (PROJECT_TESTS, ""),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         ("File Nesting >\n  Add Project Settings\n",
//! ""),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         ("Edit Project File [works]\n---\n", ""),let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving,         ("Manage User Secrets\nRemove Unused References...\nSync Namespaces\n", ""),let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving,         ("Cut (Ctrl+X)\n", "Cut (Ctrl+X)\nPaste (Ctrl+V) [dimmed]\n"),let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving,     ],let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, );/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, let loaded = [let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("Project(", "Sample.Library", LIBRARY.to_owned()),let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("Project(", "Sample.Library.Tests", test_project),let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving,     ("Project(", "Sample.App", web_project.clone()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, ];let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let without_tests = [let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! ("Project(", "Sample.App", changed(&web_project, &[(PROJECT_TESTS, "")])),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("Project(",
//! "Sample.Library", older_format),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("FailedProject", "Sample.Library.Tests (unloaded)",
//! FAILED_PROJECT.to_owned()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, ];/// is not loaded.let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, // Act and Assertlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, assert_menus(&[(&shell, &loaded),
//! (&changed_shell, &without_tests)]);/// is not loaded.}/// is not loaded./// is not loaded./// Covers SECTX-012 and SECTX-003: while a project is loading
//! nothing says that it has tests, and it has no children to collapse./// is not loaded.#[test]/// is not loaded.fn
//! state_when_a_project_is_still_loading_should_have_the_menu_of_a_class_library_without_tests() {let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, // Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let mut shell = SearchShell::new().expect("the shell can be set
//! up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, shell.open_solution();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! shell.load.read_solution();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, shell.context.run_until_parked();let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, // What can be added while a project loads belongs to FILEOP-020.let with_load_all = changed(SOLUTION, &[(TESTS,
//! ""), resolving, let dimmed = ["Left Arrow) [works]", "New Item... (Ctrl+Shift+A) [works]", "New Folder [works]", "  Project Reference... [works]"].map(|row|
//! (row, format!("{row} [dimmed]")));let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let mut changes = vec![(PROJECT_TESTS, "")];let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, changes.extend(dimmed.iter().map(|(row, dimmed_row)| (*row, dimmed_row.as_str())));/// is not
//! loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Act and Assertlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! assert_menus(&[(&shell, &[("Project(", "Sample.App", changed(LIBRARY, &changes))])]);/// is not loaded.}/// is not loaded./// is not loaded./// Covers
//! SECTX-015 to SECTX-017, SECTX-033, SECTX-034 and SECTX-036./// is not loaded.#[test]/// is not loaded.fn
//! state_when_a_node_of_the_dependencies_is_selected_should_have_the_rows_of_its_kind() {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, //
//! Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let shell = expanded_shell(SampleSolutionLoad::new(), |_| {}).expect("the shell can
//! be set up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let cases = [let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! ("Dependencies", "Dependencies", DEPENDENCIES.to_owned()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("DependencyGroup",
//! "Analyzers", TREE_ROWS.to_owned()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("Dependency(", "Sample.Analyzer", String::new()),let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("DependencyGroup", "Frameworks", TREE_ROWS.to_owned()),let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     ("Dependency(", "Microsoft.NETCore.App", String::new()),let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving,     ("DependencyGroup", "Packages", PACKAGES.to_owned()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("Dependency(",
//! "Sample.Package (1.2.0)", PACKAGE.to_owned()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("DependencyGroup", "Projects",
//! PROJECTS.to_owned()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("Dependency(", "Sample.Library", PROJECT_REFERENCE.to_owned()),let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, ];/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Act and
//! Assertlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, assert_menus(&[(&shell, &cases)]);/// is not loaded.}/// is not loaded./// is not
//! loaded./// Covers SECTX-018, SECTX-019, SECTX-037 and SECTX-004: a folder of a project of the older format keeps Paste, dimmed./// is not loaded.#[test]///
//! is not loaded.fn state_when_a_folder_of_a_project_is_selected_should_have_the_rows_of_its_kind() {let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, // Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let shell = expanded_shell(SampleSolutionLoad::new(), |load| {let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     load.evaluate_changed_project("Sample.Library", &["Services/OrderService.cs"], |project|
//! project.is_sdk_style = false);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, })let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, .expect("the shell can be set up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let cases = [let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     ("Folder", "Models", FOLDER.to_owned()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! ("PropertiesFolder", "Properties", format!("Open [works]\n---\n{FOLDER}")),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! ("WebRootFolder", "wwwroot", format!("View in Browser\nBrowse With...\n---\n{FOLDER}")),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! ("Folder", "Services", changed(FOLDER, &[("Copy (Ctrl+C)\n", "Copy (Ctrl+C)\nPaste (Ctrl+V) [dimmed]\n")])),let with_load_all = changed(SOLUTION, &[(TESTS,
//! ""), resolving, ];/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Act and Assertlet with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, assert_menus(&[(&shell, &cases)]);/// is not loaded.}/// is not loaded./// is not loaded./// Covers SECTX-003, SECTX-020 to
//! SECTX-022, SECTX-026 and SECTX-038 to SECTX-040: the menu goes by the kind of the file, by whether files are nested under it/// is not loaded./// and by
//! where it belongs./// is not loaded.#[test]/// is not loaded.fn state_when_a_file_is_selected_should_have_the_rows_of_its_kind() {let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, // Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let shell =
//! expanded_shell(SampleSolutionLoad::new(), |load| {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! load.evaluate_project_with("Sample.Library", &["settings.yaml", "Dockerfile", "../shared/Linked.cs"]);let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, })let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, .expect("the shell can be set up");let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, let without_tests = changed(CSHARP_FILE, &[(TESTS, "")]);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let
//! nesting = changed(&without_tests, &[("Left Arrow) [works] [dimmed]", "Left Arrow) [works]")]);let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, let other = changed(&without_tests, &[("Collapse All Descendants (Ctrl+Left Arrow) [works] [dimmed]\n", "")]);let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, let of_the_structure: [(&str, &str); 2] = [("Exclude From Project\n---\n", ""), ("Delete (Del)", "Remove (Del)
//! [works] [dimmed]")];let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let cases = [let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving,     ("File(", "OrderServiceTests.cs", CSHARP_FILE.to_owned()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("File(",
//! "Customer.cs", without_tests.clone()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("File(", "appsettings.json", nesting),let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("File(", "appsettings.Development.json", other.clone()),let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     ("File(", "settings.yaml", other.clone()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! ("File(", "Dockerfile", other.clone()),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("File(", "readme.md", changed(&other,
//! &of_the_structure)),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("File(", "Linked.cs", changed(&changed(&without_tests,
//! &of_the_structure), &[("Rename (F2)\n", "")])),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, ];/// is not loaded.let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, // Act and Assertlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, assert_menus(&[(&shell,
//! &cases)]);/// is not loaded.}/// is not loaded./// is not loaded./// Covers SECTX-004: Paste before a file was copied, while the clipboard holds a file of a
//! project, as Copy puts it there (FILEOP-120), and once it holds only/// is not loaded./// text again./// is not loaded.#[test]/// is not loaded.fn
//! state_when_files_are_put_on_the_clipboard_should_enable_paste_where_they_can_go() {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, //
//! Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let shell = expanded_shell(SampleSolutionLoad::new(), |load| {let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     load.evaluate_changed_project("Sample.Library", &["Services/OrderService.cs"], |project|
//! project.is_sdk_style = false);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     load.fail_project("Sample.Library.Tests");let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, })let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, .expect("the shell can be set
//! up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let (dimmed, enabled) = (Some("Paste (Ctrl+V) [dimmed]"), Some("Paste (Ctrl+V)"));let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let cases = [let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("Solution",
//! "Solution 'SampleSolution' (2 of 3 projects)", dimmed, dimmed),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("SolutionFolder",
//! "docs", dimmed, dimmed),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("Project(", "Sample.App", None, enabled),let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     ("Folder", "Models", None, enabled),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! ("Project(", "Sample.Library", dimmed, enabled),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("Folder", "Services", dimmed,
//! enabled),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("FailedProject", "Sample.Library.Tests (unloaded)", dimmed, dimmed),let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     ("Dependencies", "Dependencies", dimmed, dimmed),let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving,     ("File(", "Customer.cs", None, None),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, ];let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, let paste_rows = || {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     cases.map(|(kind, text,
//! ..)| {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         let rows: Vec<String> = menu_of(&shell, kind, text).lines().filter(|line|
//! line.starts_with("Paste")).map(str::to_owned).collect();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         (text, rows.join(", "))let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     })let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, };let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, let copied = ExternalPaths([shell.load.project_file("Sample.App",
//! "Models/Customer.cs")].into_iter().collect());/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Actlet with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, let before = paste_rows();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! shell.context.write_to_clipboard(ClipboardItem { entries: vec![ClipboardEntry::ExternalPaths(copied)] });let with_load_all = changed(SOLUTION, &[(TESTS,
//! ""), resolving, let with_a_file = paste_rows();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! shell.context.write_to_clipboard(ClipboardItem::new_string("Customer.cs".to_owned()));let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let
//! with_text = paste_rows();/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Assertlet with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, let expected_before = cases.map(|(_, text, row, _)| (text, row.unwrap_or_default().to_owned()));let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, let expected_with_a_file = cases.map(|(_, text, _, row)| (text, row.unwrap_or_default().to_owned()));let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let differences: Vec<_> = [("nothing", before, &expected_before), ("a file", with_a_file,
//! &expected_with_a_file), ("text", with_text, &expected_before)]let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     .into_iter()let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     .filter(|(_, rows, expected)| rows != *expected)let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving,     .collect();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, assert!(differences.is_empty(), "what the clipboard
//! holds, the rows and the expected ones: {differences:#?}");/// is not loaded.}/// is not loaded./// is not loaded./// Covers SECTX-001, SECTX-028 and
//! SECTX-033: a right click selects the row under the pointer alone, and a row of the menu acts on that node./// is not loaded.#[test]/// is not loaded.fn
//! copy_full_path_when_chosen_from_the_menu_of_another_node_should_act_on_that_node() {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, //
//! Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let mut shell = SearchShell::with_solution().expect("the shell can be set up");let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, for text in ["Sample.App", "Dependencies", "Projects"] {let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving,     shell.run_on("solution-explorer.expand-node", text);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, }let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let mut window = shell.open_window();let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, let project_file = shell.load.project_path("Sample.Library");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let cases =
//! [("SolutionFolder", "docs", None), ("Project(", "Sample.Library", Some(&project_file)), ("Dependency(", "Sample.Library", Some(&project_file))];/// is not
//! loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, for (kind, text, expected) in cases {let with_load_all = changed(SOLUTION, &[(TESTS,
//! ""), resolving,     shell.context.write_to_clipboard(ClipboardItem::new_string("nothing yet".to_owned()));let with_load_all = changed(SOLUTION, &[(TESTS,
//! ""), resolving,     shell.run_on("solution-explorer.select-node", "Sample.App");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     let key
//! = key_of(&shell, kind, text);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     let index =
//! shell.rows_in_parts_of(StatePart::MAXIMUM_COUNT).iter().position(|row| row["key"] == json!(key)).expect("the node has a row");let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     let position = bounds_of(&mut window, row_selector(index)).center();/// is not loaded.let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     // Actlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! window.run_until_parked();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     let state = shell.state();let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     let rows = state["contextMenu"].as_array().cloned().unwrap_or_default();let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     let row = rows.iter().position(|row| row["command"] == json!("solution-explorer.copy-full-path"));let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     match row {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         Some(row)
//! => click(&mut window, Box::leak(format!("menu-0-row-{row}").into_boxed_str())),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,         None
//! => window.simulate_keystrokes("escape"),let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     }let with_load_all = changed(SOLUTION, &[(TESTS,
//! ""), resolving,     window.run_until_parked();/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     // Assertlet
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     assert_eq!((&state["selectedNode"], &state["isContextMenuOpen"]), (&json!(key),
//! &json!(true)), "{kind} {text}");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     assert_eq!(row.is_some(), expected.is_some(), "{kind}
//! {text}: only a node with a path has the row");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     let copied =
//! shell.context.read_from_clipboard().and_then(|item| item.text());let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! assert_eq!(copied.map(PathBuf::from), Some(expected.cloned().unwrap_or_else(|| PathBuf::from("nothing yet"))), "{kind} {text}");let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving,     assert_eq!(shell.state()["isContextMenuOpen"], json!(false), "{kind} {text}: the menu is closed");let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, }/// is not loaded.}/// is not loaded./// is not loaded./// Covers SECTX-028: whatever is
//! selected while the menu is open, such as by an agent, a row of it acts on the node that it was opened on./// is not loaded.#[test]/// is not loaded.fn
//! copy_full_path_when_another_node_is_selected_while_the_menu_is_open_should_act_on_the_node_of_the_menu() {let with_load_all = changed(SOLUTION, &[(TESTS,
//! ""), resolving, // Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let mut shell = SearchShell::with_solution().expect("the shell can
//! be set up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let mut window = shell.open_window();let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, let project_file = shell.load.project_path("Sample.Library");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let
//! index = shell.rows().iter().position(|row| row.trim() == "Sample.Library").expect("the project has a row");let with_load_all = changed(SOLUTION, &[(TESTS,
//! ""), resolving, let position = bounds_of(&mut window, row_selector(index)).center();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! window.run_until_parked();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let rows =
//! shell.state()["contextMenu"].as_array().cloned().unwrap_or_default();let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let row =
//! rows.iter().position(|row| row["command"] == json!("solution-explorer.copy-full-path")).expect("the menu has the row");let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, shell.run_on("solution-explorer.select-node", "Sample.App");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! window.run_until_parked();/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Actlet with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, click(&mut window, Box::leak(format!("menu-0-row-{row}").into_boxed_str()));let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, window.run_until_parked();/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Assertlet with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, let copied = shell.context.read_from_clipboard().and_then(|item| item.text());let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, assert_eq!(copied.map(PathBuf::from), Some(project_file));/// is not loaded.}/// is not loaded./// is not
//! loaded./// Covers SECTX-025 and SECTX-003: the command of a row that a menu leaves out fails with the reason where it cannot do anything./// is not
//! loaded.#[test]/// is not loaded.fn collapse_all_descendants_when_the_node_can_have_no_children_should_fail_and_say_so() {let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, // Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let shell =
//! SearchShell::with_solution().expect("the shell can be set up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! shell.run_on("solution-explorer.expand-node", "docs");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! shell.run_on("solution-explorer.select-node", "readme.md");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let before = shell.rows();/// is
//! not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Actlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let outcome
//! = shell.run("solution-explorer.collapse-all-descendants", &[]);/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, //
//! Assertlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, assert!(matches!(&outcome, CommandOutcome::Failed { message } if
//! message.contains("readme.md")), "{outcome:?}");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, assert_eq!(shell.rows(), before);/// is not
//! loaded.}/// is not loaded./// is not loaded./// Covers SECTX-003: in the results of a search every node is expanded, but one without anything below it has
//! nothing to collapse./// is not loaded.#[test]/// is not loaded.fn state_when_a_file_is_selected_in_the_results_of_a_search_should_have_nothing_to_collapse()
//! {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let shell =
//! SearchShell::with_solution().expect("the shell can be set up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,
//! shell.search_for("customer");/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Actlet with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, let menus = [("Project(", "Sample.App"), ("File(", "Customer.cs")].map(|(kind, text)| menu_of(&shell, kind, text));/// is not
//! loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Assertlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let
//! can_collapse = menus.each_ref().map(|menu| menu.lines().any(|line| line == "Collapse All Descendants (Ctrl+Left Arrow) [works]"));let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, assert_eq!(can_collapse, [true, false], "{menus:#?}");/// is not loaded.}/// is not loaded./// is not loaded.///
//! Covers SECTX-004 and FILEOP-129: a file of a solution folder cannot go to a project, also not to one of its folders./// is not loaded.#[test]/// is not
//! loaded.fn state_when_a_file_of_a_solution_folder_is_on_the_clipboard_should_not_offer_to_paste_it_into_a_project() {let with_load_all = changed(SOLUTION,
//! &[(TESTS, ""), resolving, // Arrangelet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let shell = expanded_shell(SampleSolutionLoad::new(),
//! |load| {let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     load.evaluate_changed_project("Sample.Library", &["Services/OrderService.cs"],
//! |project| project.is_sdk_style = false);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, })let with_load_all = changed(SOLUTION, &[(TESTS,
//! ""), resolving, .expect("the shell can be set up");let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let solution_folder =
//! shell.load.project_path("Sample.App").ancestors().nth(2).map_or_default(PathBuf::from);let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, let
//! copied = ExternalPaths([solution_folder.join("readme.md")].into_iter().collect());/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving, // Actlet with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, shell.context.write_to_clipboard(ClipboardItem { entries:
//! vec![ClipboardEntry::ExternalPaths(copied)] });/// is not loaded.let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, // Assertlet with_load_all
//! = changed(SOLUTION, &[(TESTS, ""), resolving, let cases = [("Project(", "Sample.App", false), ("Folder", "Models", false), ("Project(", "Sample.Library",
//! true), ("Folder", "Services", true)];let with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving, for (kind, text, has_dimmed_row) in cases {let
//! with_load_all = changed(SOLUTION, &[(TESTS, ""), resolving,     let menu = menu_of(&shell, kind, text);let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving,     let paste: Vec<&str> = menu.lines().filter(|line| line.starts_with("Paste")).collect();let with_load_all = changed(SOLUTION, &[(TESTS, ""),
//! resolving,     assert_eq!(paste, if has_dimmed_row { vec!["Paste (Ctrl+V) [dimmed]"] } else { Vec::new() }, "{kind} {text}");let with_load_all =
//! changed(SOLUTION, &[(TESTS, ""), resolving, }/// is not loaded.}/// is not loaded.
