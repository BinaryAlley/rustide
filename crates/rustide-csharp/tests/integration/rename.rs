//! Behavior tests for renaming a symbol with the real language host (specs/editor/rename.md): from the caret to the changed files, and back with undo. Run
//! `dotnet build host` first.

use std::fs;

use gpui::{AppContext as _, VisualTestContext, px, size};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, DockingService, MainWindow, StateRegistry, StatusMessage, install_key_bindings};
use serde_json::{Value, json};

use crate::colors_after_loading::{CSharpShell, real_host, restore};

/// The project of the class. The .NET SDK adds no using directives of its own to it.
const SHOP: &str = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>"#;

/// The project that uses the class of the other one.
const TILL: &str = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup><ItemGroup><ProjectReference Include="../Shop/Shop.csproj" /></ItemGroup></Project>"#;

/// The file of the class, with the line ends of Windows.
const BASKET: &str = "namespace Shop;\r\n\r\npublic class Basket\r\n{\r\n    public Basket Copy() => new Basket();\r\n}\r\n";

/// The file that uses the class in the other project.
const COUNTER: &str = "namespace Till;\n\npublic class Counter\n{\n    // A Basket of today.\n    private readonly Shop.Basket first = new Shop.Basket();\n}\n";

/// Returns the application with the sample solution open and loaded by the real host.
///
/// # Errors
///
/// Returns why it could not be set up.
fn sample_shell() -> Result<CSharpShell, String> {
    let host = real_host()?;
    let language_host = host.clone();
    let files = [
        ("Shop.slnx", r#"<Solution><Project Path="Shop/Shop.csproj" /><Project Path="Till/Till.csproj" /></Solution>"#),
        ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
        ("Shop/Shop.csproj", SHOP),
        ("Shop/Basket.cs", BASKET),
        ("Till/Till.csproj", TILL),
        ("Till/Counter.cs", COUNTER),
    ];
    let shell = CSharpShell::new(move || language_host.spawn(), host, &files)?;
    restore(&shell)?;
    if shell.open_solution() { Ok(shell) } else { Err("the solution did not open".to_owned()) }
}

/// Runs the command `id` with `arguments` in `shell`, as a person does.
fn run_with(shell: &CSharpShell, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
    let outcome = shell.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
    shell.context.run_until_parked();
    outcome
}

/// Returns the paths of the open documents.
fn open_paths(shell: &CSharpShell) -> Vec<Value> {
    let state = shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
    state.get("documents").and_then(Value::as_array).into_iter().flatten().filter_map(|document| document.get("path").cloned()).collect()
}

/// Renames what is at the first `place` of the active document to `new_name` with the further `arguments`, and waits for its end: the changed text or
/// something else in the status bar than before.
fn rename(shell: &CSharpShell, place: &str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let text = shell.active_state("text").as_str().unwrap_or_default().to_owned();
    let caret = text.find(place).map_or(0, |start| start + place.len()).to_string();
    run_with(shell, "editor.set-selection", &[("anchor", &caret), ("head", &caret)]);
    let status = shell.context.read(StatusMessage::text);
    let outcome = run_with(shell, "edit.rename", arguments);
    shell.wait_until(|waiting| waiting.active_state("text").as_str() != Some(text.as_str()) || waiting.context.read(StatusMessage::text) != status);
    outcome
}

/// Opens the main window of `shell`, with the shortcuts and the keyboard.
fn open_window(shell: &mut CSharpShell) -> VisualTestContext {
    let (solution, documents) = (shell.solution.clone(), shell.documents.clone());
    let docking = shell.context.update(|app| {
        install_key_bindings(app);
        app.new(|_| DockingService::new(0.25))
    });
    let (_, opened) = shell.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
    opened.simulate_resize(size(px(1_600.0), px(1_000.0)));
    let mut window = opened.clone();
    window.update(|activated, _| activated.activate_window());
    window
}

/// Covers RENAME-001, RENAME-004, RENAME-006, RENAME-019 and RENAME-022 with the real host: F2, the new name and Enter rename in both projects, and one Undo
/// takes that back.
#[test]
fn rename_in_the_box_with_the_real_host_should_change_both_projects_and_be_undone_at_once() {
    // Arrange
    let mut shell = sample_shell().expect("the sample opens");
    let mut window = open_window(&mut shell);
    shell.open_file("Till/Counter.cs");
    assert!(shell.wait_until(|waiting| waiting.has_classification(6, "type.class")), "{}", shell.active_state("text"));
    let basket = || fs::read_to_string(shell.path_of("Shop/Basket.cs")).unwrap_or_default();
    let caret = COUNTER.find("Shop.Basket").map_or(0, |start| start + "Shop.Ba".len()).to_string();
    run_with(&shell, "editor.set-selection", &[("anchor", &caret), ("head", &caret)]);
    let rename_state = |waiting: &CSharpShell| waiting.context.read(|app| StateRegistry::read(app, "editor.rename")).unwrap_or_default();

    // Act
    window.simulate_keystrokes("f2");
    let is_found = shell.wait_until(|waiting| rename_state(waiting).get("isSearching") == Some(&json!(false)));
    let state = rename_state(&shell);
    window.simulate_input("Hamper");
    window.simulate_keystrokes("enter");
    let is_renamed = shell.wait_until(|waiting| waiting.active_state("text") != json!(COUNTER) && basket() != BASKET);
    let renamed = (shell.active_state("text"), basket());
    window.simulate_keystrokes("ctrl-z");
    let is_back = shell.wait_until(|waiting| waiting.active_state("text") == json!(COUNTER) && basket() == BASKET);

    // Assert
    assert!(is_found, "{state} {}", shell.context.read(StatusMessage::text));
    assert_eq!([state.get("oldName"), state.get("referenceCount"), state.get("fileCount")], [Some(&json!("Basket")), Some(&json!(5)), Some(&json!(2))]);
    assert!(is_renamed, "{}", shell.context.read(StatusMessage::text));
    let expected = COUNTER.replace("Shop.Basket", "Shop.Hamper");
    assert_eq!(renamed, (json!(expected), BASKET.replace("Basket", "Hamper")));
    assert!(is_back, "{} {:?}", shell.active_state("text"), basket());
}

/// Covers RENAME-013, RENAME-019, RENAME-022 and RENAME-023 with the real host: a class that two projects use is renamed in the open file, which stays
/// unsaved, and in the closed one, which is written with its line ends. One Undo takes both back.
#[test]
fn rename_with_the_real_host_should_change_both_projects_and_undo_should_take_it_back() {
    // Arrange
    let shell = sample_shell().expect("the sample opens");
    shell.open_file("Till/Counter.cs");
    // The class of the other project has its color once the solution has been loaded.
    assert!(shell.wait_until(|waiting| waiting.has_classification(6, "type.class")), "{}", shell.active_state("text"));
    let basket = || fs::read_to_string(shell.path_of("Shop/Basket.cs")).unwrap_or_default();

    // Act
    let refused = rename(&shell, "Shop.Basket", &[("newName", "1a")]);
    // Only the language knows that this sign cannot be in a name.
    let invalid = rename(&shell, "Shop.Basket", &[("newName", "Basket€")]);
    let told_invalid = (invalid, shell.context.read(StatusMessage::text), shell.active_state("text"), basket());
    let outcome = rename(&shell, "Shop.Basket", &[("newName", "Hamper"), ("includeComments", "true")]);

    // Assert
    assert_eq!(refused, CommandOutcome::Failed { message: "The new name is not a valid name.".to_owned() });
    assert_eq!(told_invalid, (CommandOutcome::Completed, "The new name is not a valid name.".into(), json!(COUNTER), BASKET.to_owned()));
    assert_eq!(outcome, CommandOutcome::Completed);
    let expected = COUNTER.replace("Basket", "Hamper");
    assert_eq!(shell.active_state("text"), json!(expected), "{}", shell.context.read(StatusMessage::text));
    assert_eq!(basket(), BASKET.replace("Basket", "Hamper"));
    assert_eq!(open_paths(&shell), [json!(shell.path_of("Till/Counter.cs").to_string_lossy())], "no file is opened");
    assert_eq!(fs::read_to_string(shell.path_of("Till/Counter.cs")).ok().as_deref(), Some(COUNTER), "the open file stays unsaved");
    run_with(&shell, "edit.undo", &[]);
    let is_back = |waiting: &CSharpShell| waiting.active_state("text") == json!(COUNTER) && basket() == BASKET;
    assert!(shell.wait_until(is_back), "{} {:?}", shell.active_state("text"), basket());
}
