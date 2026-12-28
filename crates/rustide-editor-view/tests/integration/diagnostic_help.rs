//! Integration tests for the help of a diagnostic, which a click on its id in the box at the pointer opens (specs/editor/diagnostics.md, DIAG-064). No test
//! starts a browser: the pages are written down.

use std::sync::Arc;

use gpui::{Modifiers, point};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics, QuickActionKind, fixtures::FakeLanguageService};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, WebPages};
use serde_json::json;

use crate::{
    quick_action_menu::AgentInFolder,
    quick_action_preview::RecordedPages,
    quick_actions::action,
    symbol_information::{CART, PointerShell, SAMPLE},
    text_surface_shell::offsets,
};

/// The debug selector of the box that tells what is wrong.
const BOX: &str = "symbol-information";

/// The debug selector of the id that is a link.
const LINK: &str = "symbol-information-help";

/// The debug selector of the message.
const MESSAGE: &str = "symbol-information-diagnostic";

/// The command that opens the help.
const OPEN_HELP: &str = "edit.open-diagnostic-help";

/// The address of the help.
const HELP: &str = "https://example.com/help";

/// The place on which the pointer rests.
const PLACE: usize = 20;

/// Returns the window in which `message` tells what is wrong at [`CART`], with the help address `help`, after the pointer has rested there, and the pages that
/// are opened.
fn shell_with_help(help: Option<&str>, message: &str) -> (PointerShell, Arc<RecordedPages>) {
    let service = FakeLanguageService::default();
    let wrong = Diagnostic {
        range: offsets(CART.0..CART.1),
        severity: DiagnosticSeverity::Error,
        id: "CS0246".into(),
        message: message.into(),
        help_address: help.map(Into::into),
    };
    service.report_diagnostics(DocumentDiagnostics { diagnostics: vec![wrong], ..DocumentDiagnostics::default() });
    service.offer_quick_actions(vec![action(1, "Rename it", 1, QuickActionKind::Refactoring)]);
    let mut shell = PointerShell::with_service(SAMPLE, service);
    let pages = Arc::new(RecordedPages::default());
    let used = Arc::<RecordedPages>::clone(&pages);
    shell.shell.fixture.context.update(|app| WebPages::use_opener(app, used));
    shell.wait(1_000);
    shell.rest_on(PLACE);
    shell.shell.draw();
    (shell, pages)
}

/// Covers DIAG-064: a click on the id opens the page and closes the box. The link is on the id only, so that a click on the message opens nothing.
#[test]
fn box_when_its_id_is_clicked_should_open_the_help_and_close() {
    for (case, is_on_id) in [("the id", true), ("the message", false)] {
        // Arrange
        let (mut shell, pages) = shell_with_help(Some(HELP), "Nothing is called so.");
        let link = shell.drawn(LINK).expect("the id is a link");
        let message = shell.drawn(MESSAGE).expect("the message is drawn");
        let selection = shell.shell.fixture.selection();
        let place = if is_on_id { link.center() } else { point(link.right() + link.size.width / 2.0, link.center().y) };

        // Act
        shell.shell.window.simulate_click(place, Modifiers::none());
        shell.shell.draw();

        // Assert
        assert!(message.contains(&place) && link.right() < message.right(), "case: {case}, {link:?} in {message:?}");
        assert_eq!(pages.0.lock().as_slice(), if is_on_id { [HELP].as_slice() } else { &[] }, "case: {case}");
        assert_eq!((shell.drawn(BOX), shell.shell.fixture.selection()), (None, selection), "case: {case}");
    }
}

/// Covers DIAG-064: without an address that can be opened the id is plain text, and the command refuses with a reason.
#[test]
fn box_when_there_is_no_help_should_have_a_plain_id() {
    for help in [None, Some("https://example.com/a b"), Some("file:///C:/help.html")] {
        // Arrange
        let (mut shell, pages) = shell_with_help(help, "Nothing is called so.");

        // Act
        let link = shell.drawn(LINK);
        let outcome =
            shell.shell.fixture.context.update(|app| CommandDispatcher::run(CommandId::new(OPEN_HELP), &CommandArguments::default().with("id", "CS0246"), app));
        shell.shell.fixture.settle();

        // Assert
        assert!(shell.drawn(MESSAGE).is_some() && link.is_none(), "help: {help:?}, {link:?}");
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("CS0246")), "help: {help:?}, {outcome:?}");
        assert!(pages.0.lock().is_empty(), "help: {help:?}");
    }
}

/// Covers DIAG-064: the message wraps as it does without the link, and the state has the same text.
#[test]
fn box_when_the_message_is_long_should_wrap_as_without_the_link() {
    // Arrange
    let message = "The name that stands here is not known in this place. ".repeat(12);

    // Act
    let (mut with_link, _) = shell_with_help(Some(HELP), &message);
    let (mut without_link, _) = shell_with_help(None, &message);

    // Assert
    let drawn = with_link.drawn(MESSAGE).expect("the message is drawn");
    assert_eq!(Some(drawn), without_link.drawn(MESSAGE));
    assert!(drawn.size.height.as_f32() > Theme::dark().metrics.symbol_information_line_height.get() * 1.5, "it wraps: {drawn:?}");
    assert_eq!(with_link.shown(), without_link.shown());
    assert_eq!(with_link.shown().pointer("/sections/0/text"), Some(&json!(format!("CS0246: {message}"))));
}

/// Covers DIAG-064 and AGENTS.md rule 63: it starts a browser, so an agent needs a permission that it does not have at first.
#[test]
fn open_diagnostic_help_when_an_agent_asks_for_it_should_be_refused() {
    // Arrange
    let (shell, pages) = shell_with_help(Some(HELP), "Nothing is called so.");
    let agent = AgentInFolder::new(&shell.shell.fixture);

    // Act
    let outcome = agent.run(&shell.shell.fixture, OPEN_HELP);
    shell.shell.fixture.settle();

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert!(pages.0.lock().is_empty());
}
