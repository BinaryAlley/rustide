//! Hostile-input tests for the help of a quick action that an agent opens (specs/editor/quick-actions.md: QUICKACT-010; AGENTS.md rule 63; ADR 0006): it starts
//! the browser, so it needs the permission Run Programs, and it opens only the address that belongs to the diagnostic. No test starts a browser: the pages are
//! written down.

use std::{error::Error, io, iter, sync::Arc};

use async_channel::{Receiver, Sender};
use rustide_automation::RunOutcome;
use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics, QuickAction, QuickActionDiagnostic, QuickActionId, QuickActionKind};
use rustide_text::ByteOffset;
use rustide_user_interface::{WebPageOpener, WebPages};

use crate::{
    mcp_shell::{PERMISSIONS, refused_for},
    quick_action_shell::ActionShell,
};

/// The command that opens the help.
const OPEN_HELP: &str = "edit.open-quick-action-help";

/// The permission that it needs.
const RUN_PROGRAMS: &str = "Run Programs";

/// The address of the help about the diagnostic that the first action fixes.
const HELP: &str = "https://example.com/first-help";

/// The address of the help about another diagnostic of the same line.
const OTHER_HELP: &str = "https://example.com/other-help";

/// The place of the diagnostic that the first action fixes, the name of the class.
const PLACE: (usize, usize) = (6, 10);

/// An opener that only passes on what it is told to open.
#[derive(Debug)]
struct RecordedPages(Sender<String>);

impl WebPageOpener for RecordedPages {
    fn open(&self, address: &str) -> io::Result<()> {
        self.0.try_send(address.to_owned()).map_err(io::Error::other)
    }
}

/// Returns an error of the kind `id` at `place` with the help address `help`.
fn error_at(id: &str, place: (usize, usize), help: Option<&str>) -> Diagnostic {
    Diagnostic {
        range: ByteOffset::new(place.0)..ByteOffset::new(place.1),
        severity: DiagnosticSeverity::Error,
        id: id.into(),
        message: "Something is wrong.".into(),
        help_address: help.map(Into::into),
    }
}

/// Starts the app where agents have `permissions`. The first action fixes the error with the help address `help`, and the second one is a refactoring. Returns
/// it with the pages that are opened.
///
/// # Errors
///
/// Returns why the app could not be started, or that the errors did not get known.
fn shell_with_help(permissions: &[&str], help: Option<&str>) -> Result<(ActionShell, Receiver<String>), Box<dyn Error>> {
    let action = |id: u32, kind: QuickActionKind, diagnostic: Option<QuickActionDiagnostic>| QuickAction {
        id: QuickActionId::new(id),
        title: format!("Action {id}"),
        group: id,
        kind,
        diagnostic,
        children: Vec::new(),
    };
    let range = ByteOffset::new(PLACE.0)..ByteOffset::new(PLACE.1);
    let fixed = QuickActionDiagnostic { id: "CS0246".to_owned(), message: "Something is wrong.".to_owned(), range };
    let offered = vec![action(1, QuickActionKind::Error, Some(fixed)), action(2, QuickActionKind::Refactoring, None)];
    let diagnostics = vec![error_at("CS0103", (0, 5), Some(OTHER_HELP)), error_at("CS0246", PLACE, help)];
    let found = DocumentDiagnostics { diagnostics, ..DocumentDiagnostics::default() };
    let shell = ActionShell::with(permissions, offered, found)?;
    let (sender, pages) = async_channel::unbounded();
    shell.shell.context.update(|app| WebPages::use_opener(app, Arc::new(RecordedPages(sender))));
    let has_diagnostics = shell.shell.wait_until(|own| own.state("shell.documents").to_string().contains("CS0246"));
    if has_diagnostics { Ok((shell, pages)) } else { Err("the errors are not known".into()) }
}

/// Opens the help of the action `action` of `Cart.cs` as the agent, with `more` arguments, and lets everything happen that comes of it.
fn open_help(shell: &ActionShell, action: &str, more: &[(&str, &str)]) -> Option<RunOutcome> {
    let (path, list) = (shell.cart().to_string_lossy().into_owned(), shell.list_of(&shell.cart()));
    let arguments: Vec<(&str, &str)> = [("path", path.as_str()), ("list", list.as_str()), ("action", action)].into_iter().chain(more.iter().copied()).collect();
    let outcome = shell.shell.run_as(&shell.agent, OPEN_HELP, &arguments);
    shell.shell.settle();
    outcome
}

/// Returns the pages that were opened since this was asked last.
fn opened(pages: &Receiver<String>) -> Vec<String> {
    iter::from_fn(|| pages.try_recv().ok()).collect()
}

/// Covers QUICKACT-010 and MCPOPTIONS-043: without the permission nothing is opened, also with every other one, and the answer names it.
#[test]
fn open_help_when_the_agent_may_not_run_programs_should_open_nothing() {
    let others: Vec<&str> = PERMISSIONS.iter().map(|permission| permission.name).filter(|name| *name != RUN_PROGRAMS).collect();
    for permissions in [Vec::new(), others] {
        // Arrange
        let (shell, pages) = shell_with_help(&permissions, Some(HELP)).expect("the app starts");

        // Act
        let outcome = open_help(&shell, "1", &[]);

        // Assert
        assert_eq!(outcome, Some(refused_for(RUN_PROGRAMS)), "with {permissions:?}");
        assert_eq!(opened(&pages), Vec::<String>::new(), "with {permissions:?}");
    }
}

/// Covers QUICKACT-010: with the permission the page about the very diagnostic is opened, once, also while the menu is open, which stays so.
#[test]
fn open_help_when_the_agent_may_run_programs_should_open_the_page_of_the_diagnostic() {
    // Arrange
    let (shell, pages) = shell_with_help(&[RUN_PROGRAMS], Some(HELP)).expect("the app starts");
    shell.rest_on_the_first_row(true).expect("the changes are asked for");
    shell.answer(0, vec![shell.cart_change(0)]);

    // Act
    let outcome = open_help(&shell, "1", &[]);

    // Assert
    assert!(!matches!(outcome, None | Some(RunOutcome::Failed { .. })), "{outcome:?}");
    assert_eq!(opened(&pages), [HELP]);
    assert!(!shell.preview_for(Some(&shell.agent)).is_null(), "the menu stays open");
}

/// Covers QUICKACT-010: an address that the agent names is never opened, under whatever name it is given.
#[test]
fn open_help_when_the_agent_names_an_address_should_not_open_it() {
    // Arrange
    let (shell, pages) = shell_with_help(&[RUN_PROGRAMS], Some(HELP)).expect("the app starts");
    let named = "https://example.com/named-by-the-agent";
    for name in ["address", "url", "uri", "href", "link", "page", "help", "helpAddress", "help-address", "id", "diagnostic"] {
        // Act
        let outcome = open_help(&shell, "1", &[(name, named)]);

        // Assert
        let pages_opened = opened(&pages);
        assert!(pages_opened.iter().all(|page| page == HELP), "{name}: {pages_opened:?}, {outcome:?}");
    }
    for argument in ["path", "list", "action"] {
        let (path, list) = (shell.cart().to_string_lossy().into_owned(), shell.list_of(&shell.cart()));
        let fitting = [("path", path.as_str()), ("list", list.as_str()), ("action", "1")];
        let replaced = fitting.map(|(name, value)| (name, if name == argument { named } else { value }));
        let outcome = shell.shell.run_as(&shell.agent, OPEN_HELP, &replaced);
        shell.shell.settle();
        assert!(opened(&pages).iter().all(|page| page == HELP), "{argument}: {outcome:?}");
    }
}

/// Covers QUICKACT-010: a diagnostic whose help is no address of a web page starts nothing, and the agent is told so.
#[test]
fn open_help_when_the_address_is_no_web_page_should_refuse_it() {
    let addresses = [
        "file:///C:/Windows/notepad.exe",
        "C:\\Windows\\notepad.exe",
        "notepad.exe",
        "\\\\server\\share\\page.html",
        "javascript:alert(1)",
        "ms-settings:",
        "mailto:somebody@example.com",
        "ftp://example.com/help",
        "--help https://example.com",
        " https://example.com",
        "",
    ];
    for address in addresses {
        // Arrange
        let (shell, pages) = shell_with_help(&[RUN_PROGRAMS], Some(address)).expect("the app starts");

        // Act
        let outcome = open_help(&shell, "1", &[]);

        // Assert
        assert_eq!(opened(&pages), Vec::<String>::new(), "address: {address:?}, {outcome:?}");
        assert!(matches!(&outcome, Some(RunOutcome::Failed { message }) if !message.is_empty()), "address: {address:?}: {outcome:?}");
    }
}

/// Covers QUICKACT-010: what begins like an address of a web page and is none, because it has a space, a quotation mark or a line break, or names no computer,
/// is not handed to the program that opens pages.
#[test]
fn open_help_when_the_address_only_begins_like_a_web_page_should_refuse_it() {
    // Arrange
    let addresses = [
        "https://example.com/a b",
        "https://example.com/\" --flag",
        "https://example.com/\nnotepad.exe",
        "https://example.com/\0",
        "https://",
        "https:///help",
    ];
    let mut opened_ones = Vec::new();
    for address in addresses {
        let (shell, pages) = shell_with_help(&[RUN_PROGRAMS], Some(address)).expect("the app starts");

        // Act
        let outcome = open_help(&shell, "1", &[]);
        if !opened(&pages).is_empty() || !matches!(outcome, Some(RunOutcome::Failed { .. })) {
            opened_ones.push(address);
        }
    }

    // Assert
    assert_eq!(opened_ones, Vec::<&str>::new());
}
/// Covers QUICKACT-010 and QUICKACT-018: an action without a diagnostic, a diagnostic without an address, and an action that is not offered are refused with a
/// reason and open nothing, not even the help of another diagnostic.
#[test]
fn open_help_when_there_is_none_should_refuse_it() {
    for (case, help, action) in [("a refactoring", Some(HELP), "2"), ("no address", None, "1"), ("no such action", Some(HELP), "9")] {
        // Arrange
        let (shell, pages) = shell_with_help(&[RUN_PROGRAMS], help).expect("the app starts");

        // Act
        let outcome = open_help(&shell, action, &[]);

        // Assert
        assert!(matches!(&outcome, Some(RunOutcome::Failed { message }) if !message.is_empty()), "{case}: {outcome:?}");
        assert_eq!(opened(&pages), Vec::<String>::new(), "{case}");
    }
}

/// Covers MCPOPTIONS-044: a permission that the user has taken away again does not open anything any more.
#[test]
fn open_help_when_the_permission_was_taken_away_should_open_nothing() {
    // Arrange
    let (shell, pages) = shell_with_help(&[RUN_PROGRAMS], Some(HELP)).expect("the app starts");
    let setting =
        PERMISSIONS.iter().find(|permission| permission.name == RUN_PROGRAMS).map(|permission| permission.setting).expect("there is such a permission");
    shell.shell.switch(setting, false);
    shell.shell.settle();

    // Act
    let outcome = open_help(&shell, "1", &[]);

    // Assert
    assert_eq!(outcome, Some(refused_for(RUN_PROGRAMS)));
    assert_eq!(opened(&pages), Vec::<String>::new());
}

/// Opens the help of the diagnostic `id` of `Cart.cs` as the agent, and lets everything happen that comes of it.
fn open_diagnostic_help(shell: &ActionShell, id: &str) -> Option<RunOutcome> {
    let path = shell.cart().to_string_lossy().into_owned();
    let outcome = shell.shell.run_as(&shell.agent, "edit.open-diagnostic-help", &[("path", path.as_str()), ("id", id)]);
    shell.shell.settle();
    outcome
}

/// Covers DIAG-064 and MCPOPTIONS-043: the command of the id in the box at the pointer needs the same permission.
#[test]
fn open_diagnostic_help_when_the_agent_may_not_run_programs_should_open_nothing() {
    let others: Vec<&str> = PERMISSIONS.iter().map(|permission| permission.name).filter(|name| *name != RUN_PROGRAMS).collect();
    for permissions in [Vec::new(), others] {
        // Arrange
        let (shell, pages) = shell_with_help(&permissions, Some(HELP)).expect("the app starts");

        // Act
        let outcome = open_diagnostic_help(&shell, "CS0246");

        // Assert
        assert_eq!(outcome, Some(refused_for(RUN_PROGRAMS)), "with {permissions:?}");
        assert_eq!(opened(&pages), Vec::<String>::new(), "with {permissions:?}");
    }
}

/// Covers DIAG-064: with the permission the page of the named diagnostic is opened, and nothing for an id that the document does not have, such as an address.
#[test]
fn open_diagnostic_help_when_the_agent_may_run_programs_should_open_only_the_page_of_the_id() {
    for (id, expected) in [("CS0246", Some(HELP)), ("CS0103", Some(OTHER_HELP)), ("CS9999", None), ("https://example.com/named-by-the-agent", None)] {
        // Arrange
        let (shell, pages) = shell_with_help(&[RUN_PROGRAMS], Some(HELP)).expect("the app starts");

        // Act
        let outcome = open_diagnostic_help(&shell, id);

        // Assert
        assert_eq!(opened(&pages), expected.map(ToOwned::to_owned).into_iter().collect::<Vec<_>>(), "{id}");
        assert_eq!(matches!(outcome, Some(RunOutcome::Failed { .. })), expected.is_none(), "{id}: {outcome:?}");
    }
}
