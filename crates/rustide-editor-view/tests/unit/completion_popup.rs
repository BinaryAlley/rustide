//! Unit tests for drawing the completion list in a headless window, and for the pointer input it turns into the list's
//! commands.

use std::{fs, sync::Arc, time::Duration};

use gpui::{
    AppContext as _, Bounds, Context, Entity, IntoElement, Modifiers, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Render, ScrollDelta,
    ScrollEvent, Styled as _, TestAppContext, TouchPhase, VisualTestContext, Window, div, point, px, size,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_language::{
    Accessibility, CompletionDescription, CompletionItem, CompletionItemId, CompletionItemKind, DescriptionPart, LanguageService,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_syntax::Classification;
use rustide_testkit::Override;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DocumentWell, SettingsRegistry, SolutionService, StatusMessage, register_shell_commands};
use rustide_workspace::HostLaunchOptions;
use serde_json::Value;
use tempfile::TempDir;

use crate::{
    EditorView, LanguageSupport, completion_popup::dimmed_glyph_opacity, completion_settings::SHOW_ITEM_FILTERS, editor_commands::target_editor,
    register_language, register_text_editor,
};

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
    /// The language service that offers the items.
    service: Arc<FakeLanguageService>,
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
            bounds.origin.y + px(geometry.y_of_row(row, view.scroll_top))
        })
    }

    /// Returns the left edge of the column `column` of the text in the window.
    fn column_left(&mut self, column: u16) -> Pixels {
        self.editor.read_with(&self.window, |view, _| {
            let (Some(geometry), Some(bounds)) = (view.geometry, view.text_bounds.get()) else { return Pixels::default() };
            bounds.origin.x + px(geometry.x_of_column(f32::from(column), view.scroll_left))
        })
    }

    /// Returns the height of a line of the text.
    fn line_height(&mut self) -> Pixels {
        self.editor.read_with(&self.window, |view, _| view.geometry.map_or_else(Pixels::default, |geometry| px(geometry.line_height)))
    }

    /// Returns where the completion list was drawn last, which it was.
    fn list_bounds(&mut self) -> Bounds<Pixels> {
        self.bounds("completion-list").expect("the completion list is drawn")
    }

    /// Returns where the description box was drawn last, which it was.
    fn description_bounds(&mut self) -> Bounds<Pixels> {
        self.bounds("completion-description").expect("the description is drawn")
    }

    /// Lets the language service describe `item` with the plain text `text`.
    fn describe(&self, item: CompletionItemId, text: &str) {
        let parts = vec![DescriptionPart { text: text.to_owned(), classification: None }];
        self.service.describe_item(item, CompletionDescription { parts });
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

/// Returns twenty short methods, `A01` to `A20`, and one named `last_name`, which comes after them in the alphabet.
fn numbered_items_and(last_name: &str) -> Vec<CompletionItem> {
    let mut item_fixture = CompletionItemFixture::default();
    let names = (1..=20).map(|number| format!("A{number:02}")).chain([last_name.to_owned()]);
    names.map(|name| named(&mut item_fixture, &name, CompletionItemKind::Method, Accessibility::Public, false)).collect()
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
    let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&service);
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
    let mut shown = Shown { window: window.clone(), editor, service, _folder: folder };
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

/// Covers SPLIT-038: in the left one of two panes side by side the list moves to the left to end at the edge of the pane's text, and not beyond the pane's left
/// edge.
#[test]
fn render_completion_list_when_the_editor_is_split_side_by_side_should_stay_in_its_pane() {
    // Arrange
    let mut context = TestAppContext::single();
    let line = format!("{}p", " ".repeat(40));
    let mut shown = show(&mut context, &line, line.len(), garden_items()).expect("the file opens");
    shown.run("window.split-editor", &[("direction", "side-by-side"), ("share", "0.4")]);
    shown.wait(Duration::from_millis(50));

    // Act
    shown.type_text("l");

    // Assert
    let list = shown.list_bounds();
    let text = shown.editor.read_with(&shown.window, |view, _| view.text_bounds.get()).expect("the text area was drawn");
    assert!(list.left() < shown.column_left(40), "the list begins left of the word: {list:?} in {text:?}");
    assert!(list.left() >= text.left(), "{list:?} in {text:?}");
    assert!(list.right() <= text.right() || list.left() == text.left(), "{list:?} in {text:?}");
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
    assert!(description.left() >= first_row.right() - px(2.0), "the description is beside the list: {description:?} {first_row:?}");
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
    assert!(typed.bottom() <= first_row.top() + px(1.0), "the typed text is above the rows");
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

/// Covers COMPLETION-101 and COMPLETION-102.
#[test]
fn render_completion_list_when_a_list_is_open_should_place_its_edges_at_the_word_and_its_line() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");

    // Act
    shown.type_text("p");

    // Assert
    let list = shown.list_bounds();
    let line_bottom = shown.caret_line_top() + shown.line_height();
    let word_left = shown.column_left(8);
    assert!((list.left() - word_left).abs() < px(1.0), "the list's edge is at the word's start: {:?} and {word_left:?}", list.left());
    assert_eq!(list.top(), line_bottom + px(4.0), "4 px are between the line and the list");
}

/// Covers COMPLETION-102.
#[test]
fn render_completion_list_when_it_opens_above_the_line_should_touch_the_line() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut text = "        int field;\n".repeat(400);
    let caret = text.len();
    text.push_str("        \n");
    let mut shown = show(&mut context, &text, caret + 8, garden_items()).expect("the file opens");

    // Act
    shown.type_text("p");

    // Assert
    assert_eq!(shown.list_bounds().bottom(), shown.caret_line_top());
}

/// Covers COMPLETION-102, COMPLETION-103, COMPLETION-105, COMPLETION-106, COMPLETION-107, COMPLETION-109 and COMPLETION-160: the sizes observed at 90%, 100%
/// and 200%.
#[test]
fn render_completion_list_when_the_editor_is_zoomed_should_draw_all_of_it_as_large_as_the_zoom_says() {
    // Arrange
    let cases = [("90", 18.0, 182.0, 14.0, 22.0), ("100", 20.0, 202.0, 16.0, 24.0), ("200", 40.0, 404.0, 32.0, 48.0)];

    for (percent, row_height, list_height, icon_side, button_side) in cases {
        let mut context = TestAppContext::single();
        let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");
        shown.window.simulate_resize(size(px(1_600.0), px(1_200.0)));
        shown.run("editor.set-zoom", &[("percent", percent)]);

        // Act
        shown.type_text("p");

        // Assert
        let list = shown.list_bounds();
        let row = shown.bounds("completion-row-0").expect("the first row is drawn");
        let button = shown.bounds("completion.filter-methods").expect("the methods button is drawn");
        let icon = shown.bounds("icon-completion-local").expect("the icon of a local is drawn");
        assert_eq!(row.size.height, px(row_height), "{percent}%: a row");
        assert!((list.size.height - px(list_height)).abs() <= px(1.0), "{percent}%: the list is {:?} tall", list.size.height);
        assert_eq!(icon.size.height, px(icon_side), "{percent}%: an icon");
        assert_eq!(button.size, size(px(button_side), px(button_side)), "{percent}%: a filter button");
        assert!(shown.bounds("completion-row-8").is_some() && shown.bounds("completion-row-9").is_none(), "{percent}%: 8½ rows");
    }
}

/// Covers COMPLETION-109: the texts grow with the zoom too, and an open list follows it.
#[test]
fn render_completion_list_when_the_zoom_changes_while_it_is_open_should_grow_with_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), numbered_items_and(&"Z".repeat(40))).expect("the file opens");
    shown.window.simulate_resize(size(px(1_600.0), px(1_200.0)));
    shown.run("edit.complete-word", &[]);
    shown.run("completion.select-previous", &[]);
    shown.run("completion.select-next-page", &[]);
    shown.run("completion.select-next-page", &[]);
    shown.run("completion.select-next-page", &[]);
    let before = shown.list_bounds();

    // Act
    shown.run("editor.set-zoom", &[("percent", "200")]);

    // Assert
    let after = shown.list_bounds();
    assert!((after.size.width - before.size.width * 2.0).abs() <= px(4.0), "{before:?} became {after:?}");
}

/// Covers COMPLETION-104.
#[test]
fn render_completion_list_when_a_longer_name_comes_into_view_should_grow_and_stay_as_wide() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), numbered_items_and(&"Z".repeat(60))).expect("the file opens");
    shown.run("edit.complete-word", &[]);
    let opened = shown.list_bounds().size.width;

    // Act
    shown.run("completion.scroll", &[("rows", "30")]);
    let at_the_long_name = shown.list_bounds().size.width;
    shown.run("completion.scroll", &[("rows", "-30")]);
    let back_at_the_top = shown.list_bounds().size.width;
    shown.type_text("A1");
    let filtered = shown.list_bounds().size.width;
    shown.run("completion.close", &[]);
    shown.run("editor.insert-text", &[("text", " ")]);
    shown.run("edit.complete-word", &[]);
    let next_list = shown.list_bounds().size.width;

    // Assert
    assert!(at_the_long_name > opened * 2.0, "a name that is not in view yet does not count: {opened:?}, then {at_the_long_name:?}");
    assert_eq!((back_at_the_top, filtered), (at_the_long_name, at_the_long_name), "the list only grows");
    assert_eq!(next_list, opened, "the next list starts anew");
}

/// Covers COMPLETION-104: the filter bar is the least width.
#[test]
fn render_completion_list_when_the_names_are_short_should_be_as_wide_as_the_filter_bar() {
    // Arrange
    let kinds =
        [CompletionItemKind::Class, CompletionItemKind::Structure, CompletionItemKind::Interface, CompletionItemKind::Method, CompletionItemKind::Keyword];
    let mut item_fixture = CompletionItemFixture::default();
    let items = kinds.map(|kind| named(&mut item_fixture, "a", kind, Accessibility::Public, false)).into();
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), items).expect("the file opens");

    // Act
    shown.run("edit.complete-word", &[]);

    // Assert
    let list = shown.list_bounds();
    let last_button = shown.bounds("completion.filter-keywords").expect("the last button is drawn");
    assert!(last_button.right() < list.right(), "the buttons are inside the list: {last_button:?} in {list:?}");
    assert!(list.right() - last_button.right() < last_button.size.width, "the list is no wider than its buttons need");
}

/// Covers COMPLETION-104.
#[test]
fn render_completion_list_when_a_name_is_longer_than_the_window_should_be_as_wide_as_the_window() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), numbered_items_and(&"Z".repeat(2_000))).expect("the file opens");
    shown.window.simulate_resize(size(px(900.0), px(700.0)));
    shown.run("edit.complete-word", &[]);

    // Act
    shown.run("completion.scroll", &[("rows", "30")]);
    let list = shown.list_bounds();
    shown.window.simulate_resize(size(px(600.0), px(700.0)));
    let in_a_narrower_window = shown.list_bounds();

    // Assert
    assert_eq!((list.left(), list.right()), (px(0.0), px(900.0)));
    assert_eq!((in_a_narrower_window.left(), in_a_narrower_window.right()), (px(0.0), px(600.0)));
}

/// Covers COMPLETION-141 and COMPLETION-142: a box that fits beside the list on the right.
#[test]
fn render_completion_list_when_the_description_fits_on_the_right_should_draw_it_unwrapped_at_the_selected_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");
    shown.type_text("plot0");

    // Act
    shown.wait(Duration::from_secs(1));

    // Assert
    let (list, description) = (shown.list_bounds(), shown.description_bounds());
    let first_row = shown.bounds("completion-row-0").expect("the first row is drawn");
    assert_eq!((description.left(), description.top()), (list.right(), first_row.top()));
    assert_eq!(description.size.height, px(40.0), "two lines");
}

/// Covers COMPLETION-141 and COMPLETION-142: the side the box takes, and that it wraps only when it fits on neither.
#[test]
fn render_completion_list_when_the_description_does_not_fit_on_the_right_should_take_the_left_or_the_larger_side() {
    // Arrange
    let word = "garden ";
    // The column of the word, how many words the description has, whether it is on the left, and whether it wraps.
    let cases = [(8, 200, false, true), (90, 12, true, false), (90, 200, true, true)];

    for (column, words, is_on_the_left, is_wrapped) in cases {
        let items = garden_items();
        let first = items.first().map(|item| item.id).expect("there are items");
        let mut context = TestAppContext::single();
        let text = format!("{}\n", " ".repeat(column));
        let mut shown = show(&mut context, &text, column, items).expect("the file opens");
        shown.window.simulate_resize(size(px(1_100.0), px(700.0)));
        shown.describe(first, word.repeat(words).trim_end());

        // Act
        shown.type_text("plot0");
        shown.wait(Duration::from_secs(1));

        // Assert
        let (list, description) = (shown.list_bounds(), shown.description_bounds());
        let what = format!("{words} words at column {column}: {description:?} beside {list:?}");
        if is_on_the_left {
            assert!((description.right() - list.left()).abs() <= px(1.0), "{what}");
        } else {
            assert_eq!(description.left(), list.right(), "{what}");
        }
        assert_eq!(description.size.height > px(24.0), is_wrapped, "{what}");
        assert!(description.left() >= px(0.0) && description.right() <= px(1_100.0), "{what}");
    }
}

/// Covers COMPLETION-141: a box as tall as the room below the row does not have moves up.
#[test]
fn render_completion_list_when_the_description_is_taller_than_the_room_below_should_keep_it_in_the_window() {
    // Arrange
    let items = garden_items();
    let first = items.first().map(|item| item.id).expect("there are items");
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), items).expect("the file opens");
    shown.window.simulate_resize(size(px(1_100.0), px(700.0)));
    shown.describe(first, &"A line about it.\n".repeat(39));

    // Act
    shown.type_text("plot0");
    shown.wait(Duration::from_secs(1));

    // Assert
    let description = shown.description_bounds();
    assert_eq!(description.bottom(), px(700.0));
    assert!(description.top() >= px(0.0), "{description:?}");
}

/// Covers COMPLETION-141: a list as wide as the window leaves no room for the box.
#[test]
fn render_completion_list_when_no_side_has_room_for_the_description_should_leave_it_out() {
    // Arrange
    let items = numbered_items_and(&"Z".repeat(2_000));
    let first = items.first().map(|item| item.id).expect("there are items");
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), items).expect("the file opens");
    shown.describe(first, "A bed of the garden.");
    shown.run("edit.complete-word", &[]);
    shown.wait(Duration::from_secs(1));
    let is_drawn_at_first = shown.bounds("completion-description").is_some();

    // Act
    shown.run("completion.scroll", &[("rows", "30")]);

    // Assert
    assert!(is_drawn_at_first, "there is room beside the list as it opens");
    assert!(shown.bounds("completion-description").is_none(), "there is none beside the wide list");
    assert!(shown.list().pointer("/description/parts/0").is_some(), "its text can still be read");
}

/// Covers COMPLETION-064 and COMPLETION-141: the box stays at its place while the list or the text scrolls.
#[test]
fn render_completion_list_when_the_list_or_the_view_scrolls_should_keep_the_description() {
    // Arrange
    let mut context = TestAppContext::single();
    let text = format!("{}        \n{}", "        int field;\n".repeat(20), "        int field;\n".repeat(200));
    let caret = 20 * "        int field;\n".len() + 8;
    let mut shown = show(&mut context, &text, caret, garden_items()).expect("the file opens");
    shown.type_text("p");
    shown.run("completion.select-item", &[("index", "0")]);
    shown.wait(Duration::from_secs(1));
    let before = (shown.list_bounds(), shown.description_bounds());

    // Act
    shown.run("completion.scroll", &[("rows", "3")]);
    let after_the_list_scrolled = (shown.list_bounds(), shown.description_bounds());
    shown.run("editor.scroll-line-down", &[]);
    let after_the_view_scrolled = (shown.list_bounds(), shown.description_bounds());

    // Assert
    assert_eq!(after_the_list_scrolled, before);
    let moved = before.0.top() - after_the_view_scrolled.0.top();
    assert!(moved > px(0.0), "the list moved with its word");
    assert_eq!(before.1.top() - after_the_view_scrolled.1.top(), moved, "the description moved with the list");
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
        delta: ScrollDelta::Pixels(point(px(0.0), px(60.0))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        ..ScrollEvent::default()
    });
    shown.window.run_until_parked();

    // Assert
    assert_eq!(scrolled_down, Some(serde_json::json!(3)));
    assert_eq!(shown.list().get("firstVisibleRow"), Some(&serde_json::json!(0)));
}

/// Covers COMPLETION-163: a button acts when the mouse button is let go on it, and only there.
#[test]
fn pointer_when_a_button_of_the_filter_bar_is_held_down_should_act_only_when_let_go_on_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");
    shown.type_text("pl");
    let states = |window: &mut Shown| {
        let list = window.list();
        let is_any_on = list.get("kindButtons").and_then(Value::as_array).is_some_and(|all| all.iter().any(|one| one.get("isOn") == Some(&true.into())));
        (is_any_on, list.pointer("/expander/isEnabled").and_then(Value::as_bool))
    };

    for (selector, expected) in [("completion-expander", (false, Some(false))), ("completion.filter-methods", (true, Some(false)))] {
        let button = shown.bounds(selector).expect("the button is drawn").center();
        let outside = shown.bounds("completion-row-0").expect("a row is drawn").center();
        let before = states(&mut shown);

        // Act
        shown.window.simulate_mouse_down(button, MouseButton::Left, Modifiers::none());
        let held_down = states(&mut shown);
        shown.window.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
        let let_go_elsewhere = states(&mut shown);
        shown.window.simulate_mouse_down(button, MouseButton::Left, Modifiers::none());
        shown.window.simulate_mouse_up(button, MouseButton::Left, Modifiers::none());
        shown.window.run_until_parked();

        // Assert
        assert_eq!((held_down, let_go_elsewhere), (before, before), "{selector}");
        assert_eq!(states(&mut shown), expected, "{selector}");
    }
}

/// Covers COMPLETION-161 and THEMEDARK-098: a glyph in the color of the items' text gets the color of a dimmed glyph over the list.
#[test]
fn dimmed_glyph_opacity_when_drawn_over_the_list_should_give_the_dimmed_color() {
    // Arrange
    let colors = Theme::dark().colors;

    // Act
    let opacity = dimmed_glyph_opacity(&colors);

    // Assert
    let brightness = |color: ThemeColor| f64::from(color.brightness());
    let (fill, glyph) = (brightness(colors.completion_list_fill), brightness(colors.completion_item_text));
    let drawn = fill + (glyph - fill) * f64::from(opacity);
    assert!((drawn - brightness(colors.completion_filter_button_dimmed)).abs() < 1.0, "{opacity} draws {drawn}");
}

/// Covers COMPLETION-165: without the bar the list is as wide as its rows need, and the commands of the buttons still work.
#[test]
fn render_completion_list_when_the_filter_bar_is_not_wanted_should_draw_none() {
    for is_wanted in [true, false] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shown = show(&mut context, GARDEN, body(), garden_items()).expect("the file opens");
        shown.type_text("pl");
        let with_the_bar = shown.list_bounds();

        // Act
        shown.window.update(|_, app| SettingsRegistry::set(app, &SHOW_ITEM_FILTERS, is_wanted));

        // Assert
        assert_eq!(shown.bounds("completion-filter-bar").is_some(), is_wanted);
        assert_eq!(shown.list_bounds().size.height == with_the_bar.size.height, is_wanted);
        shown.run("completion.filter-methods", &[]);
        assert_eq!(shown.list().pointer("/items").and_then(Value::as_array).map(Vec::len), Some(1), "{is_wanted}: the command filters");
    }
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
