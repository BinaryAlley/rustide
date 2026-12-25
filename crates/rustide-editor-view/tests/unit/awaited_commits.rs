//! Unit tests for the edits of a committed item that come while an input method composes text, or after the document got another text (COMPLETION-185 in
//! specs/editor/completion-list.md).

use std::{fs, sync::Arc};

use gpui::{Context, Entity, EntityInputHandler as _, TestAppContext, VisualTestContext, Window};
use rustide_commands::CommandArguments;
use rustide_editor::{EditorModel, EditorSettings, Selection};
use rustide_language::{
    CompletionInsertion, LanguageService,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, LineEnding, TextEdit, TextEncoding};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, StatusMessage};
use tempfile::TempDir;

use crate::{EditorView, LanguageSupport, completion_commands::CompletionAction, register_language};

/// Registers `service` for every file.
fn register(context: &TestAppContext, service: &Arc<FakeLanguageService>) {
    let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(service);
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        register_language(
            app,
            LanguageSupport {
                can_handle: |_| true,
                structure_provider: None,
                line_comment: None,
                classifier: None,
                language_service: Some(registered),
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });
}

/// Opens a file with the text `Pl` in the language of `service`, which has the class `Plane` and keeps its edits back, and puts the caret behind that and opens
/// the list. The file is there as long as the folder.
///
/// # Errors
///
/// Returns why the file could not be opened or the list not be asked for.
fn open_with_list(context: &mut TestAppContext, service: &Arc<FakeLanguageService>) -> Result<(TempDir, Entity<EditorView>), String> {
    let plane = CompletionItemFixture::default().create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Plane".to_owned()),
        filter_text: Override::Fixed("Plane".to_owned()),
        insertion: Override::Fixed(CompletionInsertion::Complex),
        is_from_unimported_namespace: Override::Fixed(false),
        ..CompletionItemOverrides::default()
    });
    service.offer_completions(vec![plane.clone()]);
    service.commit_item(plane.id, vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(2), "Plane")], None);
    service.hold_commits();
    register(context, service);
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let path = folder.path().join("Use.cs");
    fs::write(&path, "Pl").map_err(|error| error.to_string())?;
    let editor = context.update(|app| EditorView::open(path, app));
    context.run_until_parked();
    context.update(|app| {
        editor.update(app, |view, view_context| {
            view.model_mut()?.set_selection(Selection::caret(ByteOffset::new(2)));
            view.run_completion_action(CompletionAction::ListMembers, &CommandArguments::default(), view_context)
        })
    })?;
    context.run_until_parked();
    Ok((folder, editor))
}

/// Covers COMPLETION-185: when the document gets another text, an open list closes and an awaited item is dropped.
#[test]
fn show_opened_text_when_a_list_is_open_or_an_item_is_awaited_should_drop_both() {
    for is_committed in [false, true] {
        // Arrange
        let mut context = TestAppContext::single();
        let service = Arc::new(FakeLanguageService::default());
        let (_folder, editor) = open_with_list(&mut context, &service).expect("the list opens");
        let is_open = editor.read_with(&context, |view, _| view.completion_state().is_object());
        if is_committed {
            context.update(|app| editor.update(app, |view, view_context| view.commit_selected(None, view_context))).expect("the item is committed");
        }

        // Act
        let of_the_disk = EditorModel::new("Pl of the disk", LineEnding::LineFeed, EditorSettings::default());
        context.update(|app| editor.update(app, |view, view_context| view.show_opened_text(Ok((of_the_disk, TextEncoding::Utf8)), None, view_context)));
        if is_committed {
            service.answer_commit(0);
        }
        context.run_until_parked();

        // Assert
        assert!(is_open, "committed: {is_committed}");
        let after = editor.read_with(&context, |view, _| (view.completion_state(), view.model().map(|model| model.snapshot().to_text())));
        assert_eq!(after, (serde_json::Value::Null, Some("Pl of the disk".to_owned())), "committed: {is_committed}");
        assert!(editor.read_with(&context, |view, _| view.completion.commits.is_empty()), "committed: {is_committed}");
    }
}

/// Covers COMPLETION-185: the edits wait until the composition has ended, however that happens, and what was composed is there once.
#[test]
fn commit_when_a_composition_is_under_way_should_not_end_it() {
    type End = fn(&mut EditorView, &mut Window, &mut Context<'_, EditorView>);
    let cases: [(&str, End, &str); 2] = [
        ("finished", |view, window, context| view.replace_text_in_range(None, "\u{304b}", window, context), "Plane \u{304b}"),
        ("left as it is", |view, window, context| view.unmark_text(window, context), "Plane ka"),
    ];
    for (case, end, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let service = Arc::new(FakeLanguageService::default());
        let (_folder, editor) = open_with_list(&mut context, &service).expect("the list opens");
        let empty = context.add_empty_window();
        let update = |test_window: &mut VisualTestContext, work: &dyn Fn(&mut EditorView, &mut Window, &mut Context<'_, EditorView>)| {
            test_window.update(|window, app| editor.update(app, |view, view_context| work(view, window, view_context)));
            test_window.run_until_parked();
        };

        update(empty, &|view, _, view_context| {
            view.run_completion_action(CompletionAction::Commit, &CommandArguments::default(), view_context).expect("the item is committed");
        });
        update(empty, &|view, window, view_context| {
            view.replace_text_in_range(None, " ", window, view_context);
            view.replace_and_mark_text_in_range(None, "k", None, window, view_context);
        });

        // Act
        service.answer_commit(0);
        empty.run_until_parked();
        let text = |test_window: &VisualTestContext| editor.read_with(test_window, |view, _| view.model().map(|model| model.snapshot().to_text()));
        let while_composing = text(empty);
        update(empty, &|view, window, view_context| view.replace_and_mark_text_in_range(None, "ka", None, window, view_context));
        update(empty, &|view, window, view_context| end(view, window, view_context));

        // Assert
        assert_eq!(while_composing.as_deref(), Some("Pl k"), "{case}: the edits wait");
        assert_eq!(text(empty).as_deref(), Some(expected), "{case}");
    }
}
