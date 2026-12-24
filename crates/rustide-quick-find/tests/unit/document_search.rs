//! Unit tests for how many searches run in a document while somebody types (QUICKFIND-016). Outside, only what they find can be seen.

use std::fs;

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome, Guarded};
use rustide_editor_view::register_text_editor;
use rustide_text_search::TextQuery;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DocumentWell, SharedSearch, SolutionService, StatusMessage, register_shell_commands};
use rustide_workspace::HostLaunchOptions;
use tempfile::TempDir;

use super::DocumentSearch;

/// Returns the query for `text` without options.
fn query_for(text: &str) -> Guarded<TextQuery> {
    Guarded::open(TextQuery { text: text.to_owned(), should_match_case: false, should_match_whole_word: false, should_use_expressions: false })
}

/// Opens a document with `text` and returns the search in it, with the folder that has to live as long.
fn search_in(text: &str, context: &TestAppContext) -> (Entity<DocumentSearch>, TempDir) {
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Shop.txt");
    fs::write(&path, text).expect("the file can be written");
    let documents = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let solution = app.new(|_| SolutionService::new(HostLaunchOptions::new("no-such-program".into(), "Rustide.Host.dll".into())));
        let well = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &well).expect("the commands are free");
        register_text_editor(app).expect("the editor is free");
        SharedSearch::register(app).expect("the settings are free");
        well
    });
    let arguments = CommandArguments::default().with("path", path.display().to_string());
    let opened = context.update(|app| CommandDispatcher::run(CommandId::new("file.open-file"), &arguments, app));
    assert_eq!(opened, CommandOutcome::Completed);
    context.run_until_parked();
    let search = context.update(|app| {
        let entry = documents.read(app).active().cloned().expect("the document is open");
        let surface = entry.text_surface(app).expect("the user may use it").expect("it shows a text");
        app.new(|search_context| DocumentSearch::new(&entry, surface, &documents, search_context))
    });
    (search, folder)
}

/// Returns what the search that runs in `search` looks for.
fn running_text(search: &Entity<DocumentSearch>, context: &TestAppContext) -> Option<String> {
    context.read(|app| search.read(app).running.as_ref().map(|running| running.query.text.clone()))
}

/// Lets everything that waits happen, and returns what the searches looked for that ran meanwhile, one after the other.
fn texts_searched_for(search: &Entity<DocumentSearch>, context: &TestAppContext) -> Vec<String> {
    let mut texts: Vec<String> = running_text(search, context).into_iter().collect();
    while context.executor().tick() {
        texts.extend(running_text(search, context));
        texts.dedup();
    }
    texts
}

/// Covers QUICKFIND-016: however fast the letters come, one search runs, and then only the one for the newest text.
#[gpui::test]
fn look_for_when_many_letters_come_at_once_should_run_the_first_and_the_last_search_only(context: &mut TestAppContext) {
    // Arrange
    let (search, _folder) = search_in("a cart and another cart\n", context);
    context.update(|app| search.update(app, |this, search_context| this.open(query_for(""), None, false, search_context)));
    context.run_until_parked();

    // Act
    let mut while_typing = Vec::new();
    for typed in ["c", "ca", "car", "cart"] {
        context.update(|app| search.update(app, |this, search_context| this.look_for(query_for(typed), true, search_context)));
        while_typing.extend(running_text(&search, context));
    }
    let afterwards = texts_searched_for(&search, context);

    // Assert
    assert_eq!(while_typing, ["c"; 4]);
    assert_eq!(afterwards, ["c", "cart"]);
    let number = context.read(|app| search.read(app).look(app)).and_then(|look| look.number).expect("the matches are counted");
    assert_eq!((number.count, number.is_complete), (2, true));
}

/// Covers QUICKFIND-016: many edits are followed by one search, which starts only when none runs.
#[gpui::test]
fn follow_text_when_many_edits_come_at_once_should_search_again_once(context: &mut TestAppContext) {
    // Arrange
    let (search, _folder) = search_in("a cart\n", context);
    context.update(|app| search.update(app, |this, search_context| this.open(query_for("cart"), None, false, search_context)));
    context.run_until_parked();
    let insert = CommandArguments::default().with("text", "cart ");

    // Act
    for _ in 0..3 {
        context.update(|app| CommandDispatcher::run(CommandId::new("editor.insert-text"), &insert, app));
    }
    let at_once = texts_searched_for(&search, context);
    // The clock goes from timer to timer, because letting more time pass at once would run the search unseen.
    let mut afterwards = Vec::new();
    for _ in 0..5 {
        context.dispatcher.advance_clock_to_next_timer();
        afterwards.extend(texts_searched_for(&search, context));
    }

    // Assert
    assert_eq!((at_once, afterwards), (Vec::new(), vec!["cart".to_owned()]));
    let number = context.read(|app| search.read(app).look(app)).and_then(|look| look.number).expect("the matches are counted");
    assert_eq!(number.count, 4);
}
