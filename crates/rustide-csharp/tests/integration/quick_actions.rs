//! Behavior tests for quick actions with the real language host (specs/editor/quick-actions.md): from the caret to the changed text, and back with undo. Run
//! `dotnet build host` first.

use std::fs;

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::colors_after_loading::{CSharpShell, real_host, restore};

/// The project of the sample. The .NET SDK adds no using directives of its own to it.
const PROJECT: &str = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>"#;

/// A file with a missing using directive.
const MISSING_USING: &str = "namespace Shop;\n\npublic class Names\n{\n    public StringBuilder All = new();\n}\n";

/// A file with a using directive that is not needed.
const UNNEEDED_USING: &str = "using System.Text;\n\nnamespace Shop;\n\npublic class Plain\n{\n}\n";

/// A file with an interface that is not implemented.
const MISSING_MEMBER: &str = "using System;\n\nnamespace Shop;\n\npublic class Till : IDisposable\n{\n}\n";

/// A file without any mark, which a refactoring can change.
const NOTHING_WRONG: &str = "namespace Shop;\n\npublic class Sign\n{\n    public int Of(int value)\n    {\n        if (value > 0)\n        {\n            return 1;\n        }\n        return 2;\n    }\n}\n";

/// A file that calls a method which the class in [`BASKET`] does not have.
const MISSING_METHOD: &str =
    "namespace Shop;\n\npublic class Counter\n{\n    public void Clear(Basket basket, int limit)\n    {\n        basket.Empty(limit);\n    }\n}\n";

/// The file of the class that gets the method.
const BASKET: &str = "namespace Shop;\n\npublic class Basket\n{\n}\n";

/// Returns the application with the sample solution open and loaded by the real host.
///
/// # Errors
///
/// Returns why it could not be set up.
fn sample_shell() -> Result<CSharpShell, String> {
    let host = real_host()?;
    let language_host = host.clone();
    let files = [
        ("Shop.slnx", r#"<Solution><Project Path="Shop/Shop.csproj" /></Solution>"#),
        ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
        ("Shop/Shop.csproj", PROJECT),
        ("Shop/Names.cs", MISSING_USING),
        ("Shop/Plain.cs", UNNEEDED_USING),
        ("Shop/Till.cs", MISSING_MEMBER),
        ("Shop/Sign.cs", NOTHING_WRONG),
        ("Shop/Counter.cs", MISSING_METHOD),
        ("Shop/Basket.cs", BASKET),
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

/// Returns the text of the active document.
fn active_text(shell: &CSharpShell) -> String {
    shell.active_state("text").as_str().unwrap_or_default().to_owned()
}

/// Returns the text of the open document called `name` and whether it has unsaved changes, or `None` when it is not open.
fn open_document(shell: &CSharpShell, name: &str) -> Option<(String, bool)> {
    let state = shell.context.read(|app| StateRegistry::read(app, "shell.documents"))?;
    let path = shell.path_of(name).to_string_lossy().into_owned();
    let document = state.get("documents")?.as_array()?.iter().find(|document| document.get("path") == Some(&json!(path)))?;
    Some((document.pointer("/state/text")?.as_str()?.to_owned(), document.get("isDirty")?.as_bool()?))
}

/// Opens the file `name`, puts the caret into `place` of its `text`, and applies the action called `title` once it is offered there.
///
/// # Errors
///
/// Returns what was offered instead, or why the command failed.
fn apply(shell: &CSharpShell, name: &str, (text, place): (&str, &str), title: &str) -> Result<(), String> {
    shell.open_file(name);
    if !shell.wait_until(|waiting| active_text(waiting) == text) {
        return Err(format!("{name} did not open"));
    }
    let caret = text.find(place).map_or(0, |start| start + 1).to_string();
    run_with(shell, "editor.set-selection", &[("anchor", &caret), ("head", &caret)]);
    let offered = |waiting: &CSharpShell| {
        let state = waiting.active_state("quickActions");
        let action = state.get("actions")?.as_array()?.iter().find(|action| action.get("title") == Some(&json!(title)))?.get("action")?.to_string();
        Some((state.get("list")?.as_str()?.to_owned(), action))
    };
    shell.wait_until(|waiting| offered(waiting).is_some());
    let (list, action) = offered(shell).ok_or_else(|| shell.active_state("quickActions").to_string())?;
    let outcome = run_with(shell, "edit.apply-quick-action", &[("list", &list), ("action", &action)]);
    if outcome == CommandOutcome::Completed { Ok(()) } else { Err(format!("{outcome:?}")) }
}

/// Covers QUICKACT-012, QUICKACT-014 and QUICKACT-016 with the real host: each action changes the open file as described and leaves the caret in its line, and
/// one undo takes it back.
#[test]
fn apply_quick_action_with_the_real_host_should_change_the_file_and_undo_should_take_it_back() {
    let cases = [
        ("Shop/Names.cs", MISSING_USING, "StringBuilder", "using System.Text;", "using System.Text;\n\nnamespace Shop;\n", ""),
        ("Shop/Plain.cs", UNNEEDED_USING, "using", "Remove unnecessary usings", "namespace Shop;\n", "using"),
        (
            "Shop/Till.cs",
            MISSING_MEMBER,
            "IDisposable",
            "Implement interface",
            "    public void Dispose()\n    {\n        throw new NotImplementedException();\n    }\n",
            "",
        ),
        ("Shop/Sign.cs", NOTHING_WRONG, "if (", "Invert if", "if (value <= 0)", "value > 0"),
    ];
    // Arrange
    let shell = sample_shell().expect("the sample opens");
    for (name, text, place, title, expected, missing) in cases {
        // Act
        let applied = apply(&shell, name, (text, place), title);

        // Assert
        assert_eq!(applied, Ok(()), "{name}");
        let has_changed = shell.wait_until(|waiting| active_text(waiting) != text);
        let changed = active_text(&shell);
        assert!(has_changed, "{name}: {}", shell.context.read(StatusMessage::text));
        assert!(changed.contains(expected) && (missing.is_empty() || !changed.contains(missing)) && !changed.contains('\r'), "{name}: {changed:?}");
        assert_eq!(open_document(&shell, name), Some((changed, true)), "{name}");
        assert_eq!(fs::read_to_string(shell.path_of(name)).ok().as_deref(), Some(text), "{name}");
        run_with(&shell, "edit.undo", &[]);
        assert_eq!(open_document(&shell, name), Some((text.to_owned(), false)), "{name}");
    }
}

/// Covers QUICKACT-012, QUICKACT-014 and QUICKACT-028 with the real host: a missing method is made in the file of its class, which was not open. That file
/// opens behind the active one, unsaved, and one undo in it takes the method back.
#[test]
fn apply_quick_action_when_the_method_belongs_in_a_closed_file_should_open_it_unsaved() {
    // Arrange
    let shell = sample_shell().expect("the sample opens");

    // Act
    let applied = apply(&shell, "Shop/Counter.cs", (MISSING_METHOD, "Empty"), "Generate method 'Empty'");

    // Assert
    assert_eq!(applied, Ok(()));
    let is_made = |waiting: &CSharpShell| open_document(waiting, "Shop/Basket.cs").is_some_and(|(text, is_dirty)| is_dirty && text != BASKET);
    assert!(shell.wait_until(is_made), "{}", shell.context.read(StatusMessage::text));
    let (basket, _) = open_document(&shell, "Shop/Basket.cs").unwrap_or_default();
    assert!(basket.contains("void Empty(int limit)") && basket.contains("NotImplementedException") && !basket.contains('\r'), "{basket:?}");
    assert_eq!((active_text(&shell).as_str(), shell.active_state("caret").get("line").and_then(Value::as_u64)), (MISSING_METHOD, Some(7)));
    let is_error_gone = |waiting: &CSharpShell| !waiting.active_state("diagnostics").to_string().contains("CS1061");
    assert!(shell.wait_until(is_error_gone), "{}", shell.active_state("diagnostics"));
    assert_eq!(fs::read_to_string(shell.path_of("Shop/Basket.cs")).ok().as_deref(), Some(BASKET));
    shell.open_file("Shop/Basket.cs");
    run_with(&shell, "edit.undo", &[]);
    assert_eq!(open_document(&shell, "Shop/Basket.cs"), Some((BASKET.to_owned(), false)));
}
