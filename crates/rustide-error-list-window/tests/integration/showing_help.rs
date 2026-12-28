//! Integration tests for the documentation page of a code (ERRORLIST-030, ERRORLIST-063).

use std::{io, mem, sync::Arc};

use parking_lot::Mutex;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{StatusMessage, WebPageOpener, WebPages};
use rustide_workspace::{ErrorListEntry, Severity};

use crate::error_list_shell::{ErrorListShell, cell_selector, click, homeless, press, row_selector};

/// The command that opens the page.
const SHOW_HELP: &str = "error-list.show-help";

/// The addresses that a browser was told to open.
type OpenedAddresses = Arc<Mutex<Vec<String>>>;

/// A browser that only keeps the addresses it was told to open.
#[derive(Debug)]
struct RecordedPages(OpenedAddresses);

impl WebPageOpener for RecordedPages {
    fn open(&self, address: &str) -> io::Result<()> {
        self.0.lock().push(address.to_owned());
        Ok(())
    }
}

/// A browser that does not start.
#[derive(Debug)]
struct NoBrowser;

impl WebPageOpener for NoBrowser {
    fn open(&self, _address: &str) -> io::Result<()> {
        Err(io::Error::other("no browser is installed"))
    }
}

/// Returns an entry that says `description`, with `code` and `help_address`.
fn entry(description: &str, code: &str, help_address: Option<&str>) -> ErrorListEntry {
    ErrorListEntry { code: Some(code.to_owned()), help_address: help_address.map(str::to_owned), ..homeless(Severity::Error, description) }
}

/// Returns the shell with `added`, and the addresses that its browser opens.
fn shell_with(added: impl IntoIterator<Item = ErrorListEntry>) -> Result<(ErrorListShell, OpenedAddresses), String> {
    let shell = ErrorListShell::with_entries(added)?;
    let opened = OpenedAddresses::default();
    let seen = Arc::clone(&opened);
    shell.context.update(|app| WebPages::use_opener(app, Arc::new(RecordedPages(seen))));
    Ok((shell, opened))
}

/// Returns the addresses opened so far, and forgets them.
fn take(opened: &Mutex<Vec<String>>) -> Vec<String> {
    mem::take(&mut *opened.lock())
}

/// Covers ERRORLIST-030: the address of the entry comes first, a known code has a page of its own, and only addresses of the web are opened.
#[test]
fn show_help_when_an_entry_has_a_page_should_open_its_address() {
    // Arrange
    let cases = [
        ("OWN01", Some("https://example.com/rules/own01"), Some("https://example.com/rules/own01")),
        ("CS0103", Some("http://example.com/cs0103"), Some("http://example.com/cs0103")),
        ("CS0103", None, Some("https://learn.microsoft.com/dotnet/csharp/language-reference/compiler-messages/cs0103")),
        ("NU1605", None, Some("https://learn.microsoft.com/nuget/reference/errors-and-warnings/nu1605")),
        ("NETSDK1045", None, Some("https://learn.microsoft.com/dotnet/core/tools/sdk-errors/netsdk1045")),
        ("MSB3277", None, Some("https://learn.microsoft.com/visualstudio/msbuild/errors/msb3277")),
        ("OWN01", None, None),
        ("CSHARP", None, None),
        ("OWN01", Some("file:///C:/Windows/System32/calc.exe"), None),
        ("OWN01", Some("https://example.com/\" & calc"), None),
        ("CS0103", Some("javascript:alert(1)"), None),
    ];

    for (code, help_address, expected) in cases {
        let (shell, opened) = shell_with([entry("an error", code, help_address)]).expect("the shell can be set up");
        shell.select("an error", "only");

        // Act
        let outcome = shell.run(SHOW_HELP, &[]);

        // Assert
        assert_eq!(take(&opened), expected.map(str::to_owned).into_iter().collect::<Vec<_>>(), "case: {code} {help_address:?}");
        assert_eq!(outcome == CommandOutcome::Completed, expected.is_some(), "case: {code} {help_address:?}, outcome: {outcome:?}");
    }
}

/// Covers ERRORLIST-030: F1 opens the page of the selected entry, and a click on a code that of its entry. A click on another code selects the row only.
#[test]
fn code_when_clicked_should_open_the_page_only_when_there_is_one() {
    // Arrange
    let (mut shell, opened) = shell_with([entry("known", "CS0103", None), entry("unknown", "OWN01", None)]).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    click(&mut window, cell_selector(0, "code"));
    let by_link = take(&opened);
    click(&mut window, cell_selector(1, "code"));
    let by_plain_text = (take(&opened), shell.selected());
    click(&mut window, row_selector(0));
    press(&mut window, "f1");
    let by_key = take(&opened);

    // Assert
    let page = "https://learn.microsoft.com/dotnet/csharp/language-reference/compiler-messages/cs0103";
    assert_eq!((by_link, by_key), (vec![page.to_owned()], vec![page.to_owned()]));
    assert_eq!(by_plain_text, (Vec::new(), vec!["unknown".to_owned()]));
}

/// Covers ERRORLIST-063: without a browser that the program was given nothing is started and the command says so, and a browser that does not start is told in
/// the status bar.
#[test]
fn show_help_when_no_browser_starts_should_say_so() {
    // Arrange
    let shell = ErrorListShell::with_entries([entry("an error", "CS0103", None)]).expect("the shell can be set up");
    shell.select("an error", "only");

    // Act
    let without = shell.run(SHOW_HELP, &[]);
    shell.context.update(|app| WebPages::use_opener(app, Arc::new(NoBrowser)));
    let failing = shell.run(SHOW_HELP, &[]);

    // Assert
    assert!(matches!(without, CommandOutcome::Failed { .. }), "outcome: {without:?}");
    assert_eq!(failing, CommandOutcome::Completed);
    assert!(shell.context.read(StatusMessage::text).contains("no browser is installed"));
}
