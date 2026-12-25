//! Behavior tests for what the language host hears of C# files that the editor saves (DIAG-016 in specs/editor/diagnostics.md): it has the text of an open
//! document already, so nothing is told of its file, and a file that Save As replaces is opened with its new text instead.

use std::{fs, path::Path};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, LanguageHost, fixtures::expect_other_threads};
use rustide_workspace::{
    HostLaunchOptions, LanguageHostClient,
    fixtures::{FakeHostProcess, FakeLanguageHost},
};

use crate::colors_after_loading::CSharpShell;

/// The text of the document that is saved.
const ORDER: &str = "class Order;\n";

/// What is typed at its beginning.
const TYPED: &str = "// new\n";

/// Sets the application up with `Order.cs` open and changed, and `Other.cs` closed, and returns it with the client of the language host and the host itself,
/// which runs.
#[expect(clippy::expect_used, reason = "the application and the stand-in for the host must start, or the test that asks for them fails")]
fn shell_with_changed_document() -> (CSharpShell, LanguageHostClient, FakeHostProcess) {
    let fake_host = FakeLanguageHost::default();
    let project_options = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
    let shell =
        CSharpShell::new(fake_host.connector(), project_options, &[("Order.cs", ORDER), ("Other.cs", "class Other;\n")]).expect("the shell can be set up");
    expect_other_threads(&shell.context);
    let client = shell.context.read(LanguageHost::client).expect("the application has a language host");
    let host = fake_host.start_with_workspace(&client).expect("the host starts");
    assert_eq!(shell.open_file("Order.cs"), CommandOutcome::Completed);
    let arguments = CommandArguments::default().with("text", TYPED);
    let typed = shell.context.update(|app| CommandDispatcher::run(CommandId::new("editor.insert-text"), &arguments, app));
    assert_eq!(typed, CommandOutcome::Completed);
    (shell, client, host)
}

/// Returns whether the file at `path` gets the changed text of the document.
fn is_written(shell: &CSharpShell, path: &Path) -> bool {
    shell.wait_until(|_| fs::read_to_string(path).is_ok_and(|text| text == format!("{TYPED}{ORDER}")))
}

/// Covers DIAG-016: saving writes what the host has from the editor already.
#[test]
fn save_when_the_document_is_open_for_the_language_host_should_tell_nothing() {
    // Arrange
    let (shell, client, mut host) = shell_with_changed_document();

    // Act
    shell.run("file.save");
    let is_saved = is_written(&shell, &shell.path_of("Order.cs"));
    shell.settle();

    // Assert
    assert!(is_saved, "the document was not saved");
    assert_eq!(host.told_changes(&client), Some(Vec::new()));
}

/// Covers DIAG-016: after Save As over a closed file the document is open under that path, with its text, so the file need not be named.
#[test]
fn save_as_when_a_closed_file_is_replaced_should_open_it_for_the_language_host_and_tell_nothing_else() {
    // Arrange
    let (shell, client, mut host) = shell_with_changed_document();
    let replaced = shell.path_of("Other.cs");

    // Act
    shell.run("file.save-as");
    shell.context.simulate_new_path_selection(|_| Some(replaced.clone()));
    let is_saved = is_written(&shell, &replaced);
    shell.settle();

    // Assert
    assert!(is_saved, "the document was not saved as the other file");
    assert_eq!(host.told_changes(&client), Some(Vec::new()));
    let text = |path: &Path| host.mirrored_document(&path.to_string_lossy()).map(|(_, text)| text);
    assert_eq!(text(&replaced), Some(format!("{TYPED}{ORDER}")));
    assert_eq!(text(&shell.path_of("Order.cs")), None, "the document is still open under its old path");
}
