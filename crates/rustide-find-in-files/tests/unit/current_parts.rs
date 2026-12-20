//! Unit tests for [`CurrentParts`]: when it looks for the blocks of the active document.

use std::time::Duration;

use gpui::{App, AppContext as _, Entity, TestAppContext};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DocumentWell, SolutionService, StatusMessage, register_shell_commands};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};

use super::{active_text, pause_after};
use crate::{chosen_part::ChosenPart, current_parts::CurrentParts, look_in::LookIn, search_choices::SearchChoices};

/// Runs the command `id` with `arguments`, and lets what it starts come to its end.
fn run(context: &TestAppContext, id: &'static str, arguments: &CommandArguments) {
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new(id), arguments, app));
    assert!(matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{id}: {outcome:?}");
    settle(context);
}

/// Types a letter into the active document.
fn edit(context: &TestAppContext) {
    run(context, "editor.insert-text", &CommandArguments::default().with("text", "x"));
}

/// Lets everything that waits happen.
fn settle(context: &TestAppContext) {
    context.run_until_parked();
    context.executor().advance_clock(Duration::from_secs(1));
    context.run_until_parked();
}

/// Returns the parts of the active document, which is a file with one paragraph, and what keeps that file. The next search looks in the current document, and
/// in all of it.
fn parts_of_an_open_file(context: &TestAppContext) -> (Entity<CurrentParts>, SolutionOnDisk) {
    let files = SolutionOnDisk::new();
    let path = files.write("Shop/notes.txt", "Total 1\n");
    let options = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
    let parts = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        SearchChoices::register_settings(app).expect("nothing is registered twice");
        let solution = app.new(|_| SolutionService::new(options));
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &documents).expect("nothing is registered twice");
        register_text_editor(app).expect("nothing is registered twice");
        SearchChoices::keep_look_in(app, LookIn::CurrentDocument);
        app.new(|parts_context| CurrentParts::new(&documents, parts_context))
    });
    run(context, "file.open-file", &CommandArguments::default().with("path", path.to_string_lossy()));
    (parts, files)
}

/// Returns whether the blocks of the text as it is now are known.
fn knows_blocks(parts: &Entity<CurrentParts>, app: &App) -> bool {
    let this = parts.read(app);
    active_text(&this.documents, app).is_some_and(|(_, surface)| this.blocks_of(&surface, app).is_some())
}

/// A long document is not looked through for a window that nobody has opened (AGENTS.md rules 24 and 46).
#[test]
fn follow_when_nobody_needs_the_blocks_should_not_look_for_them() {
    // Arrange
    let context = TestAppContext::single();
    let (parts, _files) = parts_of_an_open_file(&context);

    // Act
    edit(&context);

    // Assert
    context.read(|app| {
        let this = parts.read(app);
        assert!(active_text(&this.documents, app).is_some(), "the document has no text");
        assert!(this.blocks.is_none() && this.finding.is_none(), "{this:?}");
    });
}

/// Covers FINDFILES-087: the window shows the name of the block, so that it is known after every change while the window is there.
#[test]
fn set_window_shown_when_the_document_is_searched_should_follow_the_text_until_the_window_is_gone() {
    // Arrange
    let context = TestAppContext::single();
    let (parts, _files) = parts_of_an_open_file(&context);
    let show = |is_shown| context.update(|app| parts.update(app, |this, parts_context| this.set_window_shown(is_shown, parts_context)));
    let knows_after_an_edit = || {
        edit(&context);
        context.read(|app| knows_blocks(&parts, app))
    };

    // Act
    show(true);
    let with_window = knows_after_an_edit();
    show(false);
    let without_window = knows_after_an_edit();

    // Assert
    assert_eq!((with_window, without_window), (true, false));
}

/// Covers FINDFILES-087: the next search looks in the block when that is chosen, with or without a window, but only while it looks in the current document.
#[test]
fn follow_when_the_block_is_chosen_should_look_for_it_only_in_the_current_document() {
    for (look_in, expected) in [(LookIn::CurrentDocument, true), (LookIn::EntireSolution, false)] {
        // Arrange
        let context = TestAppContext::single();
        let (parts, _files) = parts_of_an_open_file(&context);

        // Act
        context.update(|app| {
            SearchChoices::keep_look_in(app, look_in.clone());
            ChosenPart::CurrentBlock.keep(app);
        });
        settle(&context);

        // Assert
        assert_eq!(context.read(|app| knows_blocks(&parts, app)), expected, "{look_in:?}");
    }
}

/// Covers FINDFILES-087: who asks for the block although nobody needed it until then has it the next time, and nobody looks for it after later changes.
#[test]
fn find_once_when_nobody_needs_the_blocks_should_look_for_those_of_the_text_as_it_is() {
    // Arrange
    let context = TestAppContext::single();
    let (parts, _files) = parts_of_an_open_file(&context);

    // Act
    context.update(|app| parts.update(app, CurrentParts::find_once));
    settle(&context);
    let after_asking = context.read(|app| knows_blocks(&parts, app));
    edit(&context);
    let after_an_edit = context.read(|app| knows_blocks(&parts, app));

    // Assert
    assert_eq!((after_asking, after_an_edit), (true, false));
}

/// Covers FINDFILES-087: who asks in the pause after a look need not wait for its end.
#[test]
fn find_once_when_a_look_has_just_ended_should_look_again_at_once() {
    // Arrange
    let context = TestAppContext::single();
    let (parts, _files) = parts_of_an_open_file(&context);
    let ask = || {
        context.update(|app| parts.update(app, CurrentParts::find_once));
        context.run_until_parked();
    };
    ask();
    context.update(|app| CommandDispatcher::run(CommandId::new("editor.insert-text"), &CommandArguments::default().with("text", "x"), app));
    context.run_until_parked();
    let after_an_edit = context.read(|app| (knows_blocks(&parts, app), parts.read(app).is_pausing));

    // Act
    ask();

    // Assert
    assert_eq!(after_an_edit, (false, true), "the pause is over already");
    assert!(context.read(|app| knows_blocks(&parts, app)));
}

/// A look at a very long document takes at most a fifth of a thread, however fast somebody types (AGENTS.md rule 46), and one at an ordinary document is
/// followed by the shortest pause.
#[test]
fn pause_after_when_a_look_takes_long_should_be_a_multiple_of_it() {
    // Arrange
    let [short, long] = [1, 1_200].map(Duration::from_millis);

    // Act
    let [after_short, after_long] = [short, long].map(pause_after);

    // Assert
    assert!(after_short > short * 4, "{after_short:?}");
    assert_eq!(after_long, long * 4);
}
