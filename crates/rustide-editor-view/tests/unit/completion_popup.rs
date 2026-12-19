//! Unit tests for drawing the completion list in a headless window, and for the pointer input it turns into the list's
//! commands.

use std::{fs, sync::Arc, time::Duration};

use gpui::{
    AppContext as _, Bounds, Context, Entity, IntoElement, Modifiers, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Render, ScrollDelta,
    ScrollEvent, Styled as _, TestAppContext, TouchPhase, VisualTestContext, Window, div, point,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_language::{
    Accessibility, CompletionDescription, CompletionItem, CompletionItemKind, DescriptionPart, LanguageService,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_syntax::Classification;
use rustide_testkit::Override;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DocumentWell, SolutionService, StatusMessage, register_shell_commands};
use rustide_workspace::HostLaunchOptions;
use serde_json::Value;
use tempfile::TempDir;

use crate::{EditorView, LanguageSupport, editor_commands::target_editor, register_language, register_text_editor};

/// A window's root view that shows an editor.
struct EditorHost {
    /// The editor shown.
    editor: Entity<EditorView>,
}

impl Render for EditorHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().child(self.editor.clone())
    }
}

/// An editor shown in a window, with the language service that serves its file.
struct Shown {
    /// The window.
    window: VisualTestContext,
    /// The editor.
    editor: Entity<EditorView>,
    /// The folder of the file; removed when dropped.
    _folder: TempDir,
}

impl Shown {
    /// Runs the command `id` with `arguments` on the active document, and lets what it started run.
    fn run(&mut self, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let outcome = self.window.update(|_, app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.window.run_until_parked();
        outcome
    }

    /// Types `text` one character at a time, then lets the list open and be drawn.
    fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            self.run("editor.insert-text", &[("text", &character.to_string())]);
        }
        self.wait(Duration::from_millis(200));
    }

    /// Lets `time` pass, then draws.
    fn wait(&mut self, time: Duration) {
        self.window.executor().advance_clock(time);
        self.window.run_until_parked();
    }

    /// Returns where the element with the debug selector `selector` was drawn last, if it was.
    fn bounds(&mut self, selector: &'static str) -> Option<Bounds<Pixels>> {
        self.window.run_until_parked();
        self.window.debug_bounds(selector)
    }

    /// Returns the completion list as automation reads it.
    fn list(&mut self) -> Value {
        self.editor.read_with(&self.window, |view, _| view.completion_state())
    }

    /// Returns the top of the caret's line in the window.
    fn caret_line_top(&mut self) -> Pixels {
        self.editor.read_with(&self.window, |view, _| {
            let (Some(model), Some(geometry), Some(bounds)) = (view.model(), view.geometry, view.text_bounds.get()) else { return Pixels::default() };
            let snapshot = model.snapshot();
            let row = model.outlining().display_map().row_of_line(snapshot.line_of(model.selection().head));
            bounds.origin.y + gpui::px(geometry.y_of_row(row, view.scroll_top))
        })
    }

    /// Presses the left button in the middle of `bounds` with `click_count` clicks.
    fn press(&mut self, bounds: Bounds<Pixels>, click_count: usize) {
        let position = bounds.center();
        self.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers: Modifiers::none(), click_count, first_mouse: false });
        self.window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
        self.window.run_until_parked();
    }
}

/// Returns a public item named `text` of the kind `kind`, written as its name.
fn named(item_fixture: &mut CompletionItemFixture, text: &str, kind: CompletionItemKind, accessibility: Accessibility, is_unimported: bool) -> CompletionItem {
    item_fixture.create_with(CompletionItemOverrides {
        display_text: Override::Fixed(text.to_owned()),
        display_suffix: Override::Fixed(String::new()),
        secondary_text: Override::Fixed(if is_unimported { "Garden.Tools".to_owned() } else { String::new() }),
        kind: Override::Fixed(kind),
        accessibility: Override::Fixed(accessibility),
        is_from_unimported_namespace: Override::Fixed(is_unimported),
        is_preselected: Override::Fixed(false),
        ..CompletionItemOverrides::default()
    })
}

/// Returns the items the tests offer: a dozen locals named `plot…`, a private method, a protected field, an internal
/// property and a structure from a namespace not imported, so the list scrolls and shows every overlay.
fn garden_items() -> Vec<CompletionItem> {
    let mut item_fixture = CompletionItemFixture::default();
    let mut items: Vec<CompletionItem> = (0..12)
        .map(|number| named(&mut item_fixture, &format!("plot{number:02}"), CompletionItemKind::LocalOrParameter, Accessibility::Public, false))
        .collect();
    items.push(named(&mut item_fixture, "Plant", CompletionItemKind::Method, Accessibility::Private, false));
    items.push(named(&mut item_fixture, "Plough", CompletionItemKind::Field, Accessibility::Protected, false));
    items.push(named(&mut item_fixture, "Plenty", CompletionItemKind::Property, Accessibility::Internal, false));
    items.push(named(&mut item_fixture, "Planter", CompletionItemKind::Structure, Accessibility::Public, true));
    items
}

/// Opens `text` as a C# file served by a language service that offers `items` and describes the first, shows it in a
/// window, and puts the caret at `caret`.
///
/// # Errors
///
/// Returns why the shell could not be set up or the file opened.
fn show(context: &mut TestAppContext, text: &str, caret: usize, items: Vec<CompletionItem>) -> Result<Shown, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let path = folder.path().join("Garden.cs");
    fs::write(&path, text).map_err(|error| error.to_string())?;
    let service = Arc::new(FakeLanguageService::default());
    if let Some(first) = items.first() {
        let parts = vec![
            DescriptionPart { text: "(local variable) ".to_owned(), classification: None },
            DescriptionPart { text: "int".to_owned(), classification: Some(Classification::new("keyword")) },
            DescriptionPart { text: " plot\nA bed of the garden.".to_owned(), classification: None },
        ];
        service.describe_item(first.id, CompletionDescription { parts });
    }
    service.offer_completions(items);
    let registered: Arc<dyn LanguageService> = service;
    let opened = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &documents).and_then(|()| register_text_editor(app)).map_err(|error| error.to_string())?;
        register_language(
            app,
            LanguageSupport {
                can_handle: |file| file.extension().is_some_and(|extension| extension == "cs"),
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
        let outcome = CommandDispatcher::run(CommandId::new("file.open-file"), &CommandArguments::default().with("path", path.to_string_lossy()), app);
        if outcome == CommandOutcome::Completed { Ok(()) } else { Err(format!("{outcome:?}")) }
    });
    opened?;
    context.run_until_parked();
    let editor = context.update(|app| target_editor(None, app))?;
    let hosted = editor.clone();
    let (_, window) = context.add_window_view(|_, _| EditorHost { editor: hosted });
    let mut shown = Shown { window: window.clone(), editor, _folder: folder };
    shown.run("editor.set-selection", &[("anchor", &caret.to_string())]);
    Ok(shown)
}

/// A C# file with an empty line in a method body, near its top.
const GARDEN: &str = "class Garden\n{\n    void Grow()\n    {\n        \n    }\n}\n";

/// Returns the offset of the end of the empty line's indentation in [`GARDEN`].
fn body() -> usize {
    GARDEN.find("        \n").map_or(0, |start| start + 8)
}

#[test]
fn render_completion_list_when_a_list_is_open_should_draw_its_rows_under_the_word_above_its_filter_bar() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");

    // Act
    shown.type_text("p");

    // Assert
    let first_row = shown.bounds("completion-row-0").expect("the first row is drawn");
    let filter_bar = shown.bounds("completion-filter-bar").expect("the filter bar is drawn");
    let line_top = shown.caret_line_top();
    assert!(first_row.top() > line_top, "the list opens below the line: {first_row:?} {line_top:?}");
    assert!(filter_bar.top() >= first_row.bottom(), "the filter bar is below the rows");
    assert!(shown.bounds("completion-row-12").is_none(), "only the rows in view are drawn");
    assert!(shown.bounds("completion.filter-methods").is_some(), "a button for each kind present");
    assert!(shown.bounds("completion-expander").is_some(), "the expander, as items of namespaces not imported exist");
}

#[test]
fn render_completion_list_when_the_selection_stays_still_should_draw_the_description_beside_the_list() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");
    shown.type_text("plot0");

    // Act
    shown.wait(Duration::from_secs(1));

    // Assert
    let description = shown.bounds("completion-description").expect("the description is drawn");
    let first_row = shown.bounds("completion-row-0").expect("the first row is drawn");
    assert!(description.left() >= first_row.right() - gpui::px(2.0), "the description is beside the list: {description:?} {first_row:?}");
}

#[test]
fn render_completion_list_when_the_mode_is_suggestion_should_draw_the_typed_text_above_the_rows() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");
    shown.run("edit.toggle-completion-mode", &[]);

    // Act
    shown.type_text("pl");

    // Assert
    let typed = shown.bounds("completion-typed-text").expect("the typed text row is drawn");
    let first_row = shown.bounds("completion-row-0").expect("the first row is drawn");
    assert!(typed.bottom() <= first_row.top() + gpui::px(1.0), "the typed text is above the rows");
}

#[test]
fn render_completion_list_when_the_line_is_at_the_bottom_of_the_window_should_open_the_list_above_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut text = "        int field;\n".repeat(400);
    let caret = text.len();
    text.push_str("        \n");
    let mut shown = show(&mut context, &text, caret + 8, garden_items()).expect("the file opens");

    // Act
    shown.type_text("p");

    // Assert
    let last_row = shown.bounds("completion-row-8").expect("the last row in view is drawn");
    let line_top = shown.caret_line_top();
    assert!(last_row.bottom() <= line_top, "the list is above the line: {last_row:?} {line_top:?}");
}

#[test]
fn pointer_when_a_row_is_clicked_or_double_clicked_should_select_or_commit_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");
    shown.type_text("p");
    let third = shown.bounds("completion-row-2").expect("the third row is drawn");

    // Act
    shown.press(third, 1);
    let clicked = shown.list().pointer("/selection").cloned();
    shown.press(third, 2);

    // Assert
    assert_eq!(clicked, Some(serde_json::json!({ "index": 2, "isSoft": false })));
    assert_eq!(shown.list(), Value::Null, "the double click committed the item");
    let text = shown.editor.read_with(&shown.window, |view, _| view.model().map_or_else(String::new, |model| model.snapshot().to_text()));
    assert!(text.contains("        plot02\n"), "the item was written: {text:?}");
}

#[test]
fn pointer_when_the_wheel_turns_over_the_rows_should_scroll_them_by_three() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");
    shown.type_text("p");
    let rows = shown.bounds("completion-row-1").expect("a row is drawn");

    // Act
    shown.window.simulate_event(ScrollEvent {
        position: rows.center(),
        delta: ScrollDelta::Lines(point(0.0, -1.0)),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        ..ScrollEvent::default()
    });
    shown.window.run_until_parked();
    let scrolled_down = shown.list().get("firstVisibleRow").cloned();
    shown.window.simulate_event(ScrollEvent {
        position: rows.center(),
        delta: ScrollDelta::Pixels(point(gpui::px(0.0), gpui::px(60.0))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        ..ScrollEvent::default()
    });
    shown.window.run_until_parked();

    // Assert
    assert_eq!(scrolled_down, Some(serde_json::json!(3)));
    assert_eq!(shown.list().get("firstVisibleRow"), Some(&serde_json::json!(0)));
}

#[test]
fn pointer_when_a_filter_button_or_the_expander_is_clicked_should_run_its_command() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");
    shown.type_text("pl");
    let methods = shown.bounds("completion.filter-methods").expect("the methods button is drawn");

    // Act
    shown.press(methods, 1);
    let filtered: Vec<String> = shown
        .list()
        .get("items")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| items.iter().filter_map(|item| item.get("text").and_then(Value::as_str).map(str::to_owned)).collect());
    let methods_after_filtering = shown.bounds("completion.filter-methods").expect("the methods button is drawn where the shorter list put it");
    shown.press(methods_after_filtering, 1);
    let expander = shown.bounds("completion-expander").expect("the expander is drawn");
    shown.press(expander, 1);

    // Assert
    assert_eq!(filtered, ["Plant"]);
    assert_eq!(shown.list().pointer("/expander/isEnabled"), Some(&serde_json::json!(false)));
}
