//! Unit tests for the edits of a committed item that come while an input method composes text (COMPLETION-185 in specs/editor/completion-list.md).

use std::{fs, sync::Arc};

use gpui::{Context, EntityInputHandler as _, TestAppContext, VisualTestContext, Window};
use rustide_commands::CommandArguments;
use rustide_editor::Selection;
use rustide_language::{
    CompletionInsertion, LanguageService,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, TextEdit};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, StatusMessage};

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
        register(&context, &service);
        let folder = tempfile::tempdir().expect("a temporary folder can be made");
        let path = folder.path().join("Use.cs");
        fs::write(&path, "Pl").expect("the file can be written");
        let editor = context.update(|app| EditorView::open(path, app));
        context.run_until_parked();
        let empty = context.add_empty_window();
        let update = |test_window: &mut VisualTestContext, work: &dyn Fn(&mut EditorView, &mut Window, &mut Context<'_, EditorView>)| {
            test_window.update(|window, app| editor.update(app, |view, view_context| work(view, window, view_context)));
            test_window.run_until_parked();
        };
        update(empty, &|view, _, view_context| {
            view.model_mut().expect("the text is open").set_selection(Selection::caret(ByteOffset::new(2)));
            view.run_completion_action(CompletionAction::ListMembers, &CommandArguments::default(), view_context).expect("the list is asked for");
        });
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
