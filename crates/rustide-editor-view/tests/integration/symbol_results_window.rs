//! Integration tests for the Find Symbol Results window's look and mouse, with the window drawn in a dock area (GODEF-004, GODEF-014, GODEF-016 to
//! GODEF-018).

use std::{path::Path, sync::Arc};

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, point, px};
use rustide_commands::CommandOutcome;
use rustide_language::{DescriptionPart, SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_syntax::Classification;
use rustide_theme::Theme;
use rustide_user_interface::{StateRegistry, to_color};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// Returns a place in `path` with the declaration label `code`, selecting the name of column 7 through 10 on line 1.
fn location(path: &Path, code: &str) -> SymbolLocation {
    SymbolLocation {
        path: path.to_path_buf(),
        start_line: 1,
        start_column: 7,
        end_line: 1,
        end_column: 10,
        code: vec![DescriptionPart { text: code.to_owned(), classification: None }],
    }
}

/// Returns a place in `path` whose declaration label is the keyword `class` and the class name `name`, as the language host sends it (GODEF-015).
fn class_location(path: &Path, name: &str) -> SymbolLocation {
    let part = |text: &str, classification: Option<Classification>| DescriptionPart { text: text.to_owned(), classification };
    let code = vec![part("class", Some(Classification::KEYWORD)), part(" ", None), part(name, Some(Classification::TYPE_CLASS))];
    SymbolLocation { code, ..location(path, "") }
}

/// Returns the title bar's text and the tab's text of the results window, as the docking service has them for the state `shell.docking`.
fn docked_titles(fixture: &EditorFixture) -> Value {
    let docking = fixture.context.read(|app| fixture.docking.read(app).to_json());
    let windows = docking.get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
    let window = windows.iter().find(|window| window.get("id") == Some(&json!("find-symbol-results")));
    ["title", "tabTitle"].map(|field| window.and_then(|found| found.get(field)).cloned()).into_iter().collect()
}

/// Returns the state `symbol-results.window`, as automation reads it.
fn results_state(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null)
}

/// Covers GODEF-004, GODEF-014 and AGENTS.md rule 45: Go To Implementation draws its title, group heading and place rows in the bottom window, and a
/// double-click on a place opens it.
#[test]
fn render_when_go_to_implementation_finds_places_should_show_them_in_the_results_window_and_open_a_place_on_double_click() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let first = fixture.file("First.cs", "class One;\n").expect("the first file can be written");
    let second = fixture.file("Second.cs", "class Two;\n").expect("the second file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    service.set_symbol_name("ValueObject");
    service.set_symbol_locations(SymbolRelation::Implementation, vec![location(&first, "class One"), location(&second, "class Two")]);
    let mut window = fixture.open_dock_window();

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    window.run_until_parked();
    let state = results_state(&fixture);
    let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let first_row = window.debug_bounds("symbol-results-row-1").expect("the first place row is drawn");
    let position = first_row.center();
    window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers: Modifiers::none(), click_count: 2, first_mouse: false });
    window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers: Modifiers::none(), click_count: 2 });
    window.run_until_parked();
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(state.get("isShown"), Some(&json!(true)));
    assert_eq!(rows.len(), 3, "one heading and two places are drawn: {rows:?}");
    assert_eq!(rows.first().and_then(|row| row.get("code")), Some(&json!("Miscellaneous Files (2)")));
    assert_eq!(rows.get(1).and_then(|row| row.get("code")), Some(&json!("class One")));
    assert_eq!(rows.get(1).and_then(|row| row.get("file")), Some(&json!("First.cs")));
    assert_eq!(rows.get(1).and_then(|row| row.get("line")), Some(&json!("1")));
    assert_eq!(rows.get(1).and_then(|row| row.get("col")), Some(&json!("7")));
    assert_eq!(fixture.active_path(), Some(first.to_string_lossy().into_owned()), "the double-clicked place opens");
    assert_eq!(fixture.selection(), (6, 6), "the caret is before the name One");
}

/// Covers GODEF-004, GODEF-014 and DOCK-047: until its first results the window has the name it was registered with, and afterwards its tab is named
/// after the symbol and its title bar adds the scope. The state says what the tab and the title bar show.
#[test]
fn go_to_implementation_when_places_are_found_should_name_the_tab_after_the_symbol_and_add_the_scope_in_the_title_bar() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let first = fixture.file("First.cs", "class One;\n").expect("the first file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.set_symbol_locations(SymbolRelation::Implementation, vec![class_location(&first, "One"), class_location(&first, "Two")]);
    let titles_of = |shell: &EditorFixture| {
        let state = results_state(shell);
        (json!([state.get("title"), state.get("tabTitle")]), docked_titles(shell))
    };

    // Act
    let before = titles_of(&fixture);
    service.set_symbol_name("ValueObject");
    let first_outcome = fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();
    let named = titles_of(&fixture);
    service.set_symbol_name("It's");
    let second_outcome = fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();
    let renamed = titles_of(&fixture);

    // Assert
    assert_eq!((first_outcome, second_outcome), (CommandOutcome::Completed, CommandOutcome::Completed));
    let registered = json!(["Find Symbol Results", "Find Symbol Results"]);
    assert_eq!(before, (registered.clone(), registered));
    let expected = json!(["'ValueObject' implementations - Entire solution", "'ValueObject' implementations"]);
    assert_eq!(named, (expected.clone(), expected));
    let expected_again = json!(["'It's' implementations - Entire solution", "'It's' implementations"]);
    assert_eq!(renamed, (expected_again.clone(), expected_again));
}

/// Covers GODEF-014, GODEF-015 and GODEF-018: the state has each place's code as a person reads it and in the parts that the Code column colors, and the
/// row of the list shows the joined text.
#[test]
fn go_to_implementation_when_the_code_has_parts_should_list_them_with_their_classifications_in_the_state() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let first = fixture.file("First.cs", "class One;\n").expect("the first file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.set_symbol_name("ValueObject");
    service.set_symbol_locations(
        SymbolRelation::Implementation,
        vec![class_location(&first, "One"), location(&first, ""), SymbolLocation { code: Vec::new(), ..location(&first, "") }],
    );
    let window = fixture.open_dock_window();

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    window.run_until_parked();
    let state = results_state(&fixture);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(state.pointer("/locations/0/code"), Some(&json!("class One")));
    assert_eq!(
        state.pointer("/locations/0/codeParts"),
        Some(&json!([
            { "text": "class", "classification": "keyword" },
            { "text": " ", "classification": null },
            { "text": "One", "classification": "type.class" },
        ]))
    );
    assert_eq!(state.pointer("/locations/1/code"), Some(&json!("")));
    assert_eq!(state.pointer("/locations/1/codeParts"), Some(&json!([{ "text": "", "classification": null }])));
    assert_eq!((state.pointer("/locations/2/code"), state.pointer("/locations/2/codeParts")), (Some(&json!("")), Some(&json!([]))));
    let shown: Vec<_> = state.get("rows").and_then(Value::as_array).map_or_default(|rows| rows.iter().map(|row| row.get("code").cloned()).collect());
    assert_eq!(shown, [Some(json!("Miscellaneous Files (3)")), Some(json!("class One")), Some(json!("")), Some(json!(""))]);
}

/// Covers GODEF-016, GODEF-017, THEMEDARK-336, THEMEDARK-337 and THEMEDARK-339: the rows, the number columns, the Project column and the search box
/// are as large as measured, a group's row has its expander before its text, the places
/// under it have the guide, and the Code heading begins where the code of the places begins. A collapsed group shows the other expander and no guide.
#[test]
fn render_when_places_stand_in_a_group_should_draw_the_expander_the_guide_and_the_heading_behind_the_strip() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let first = fixture.file("First.cs", "class One;\n").expect("the first file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.set_symbol_name("ValueObject");
    service.set_symbol_locations(SymbolRelation::Implementation, vec![class_location(&first, "One"), class_location(&first, "Two")]);
    let mut window = fixture.open_dock_window();
    let theme = Theme::dark();
    let guide = to_color(theme.colors.list_guide);
    let guides_in = |shown: &mut gpui::VisualTestContext| {
        shown.update(|drawn, _| {
            let quads = drawn.painted_quads();
            (quads.iter().filter(|quad| quad.background.as_solid() == Some(guide)).map(|quad| quad.bounds).collect::<Vec<_>>(), drawn.scale_factor())
        })
    };

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    window.run_until_parked();
    let bounds = |shown: &mut gpui::VisualTestContext, name: &'static str| shown.debug_bounds(name);
    let rows = ["symbol-results-row-0", "symbol-results-row-1", "symbol-results-row-2"].map(|name| bounds(&mut window, name));
    let texts = ["symbol-results-heading-code-text", "symbol-results-row-1-code-text", "symbol-results-row-2-code-text"].map(|name| bounds(&mut window, name));
    let (group_text, strip) = (bounds(&mut window, "symbol-results-row-0-code-text"), bounds(&mut window, "symbol-results-heading-strip"));
    let marks_when_open = [bounds(&mut window, "icon-chevron-expanded"), bounds(&mut window, "icon-chevron-collapsed")];
    let sized = ["symbol-results-heading-line", "symbol-results-heading-col", "symbol-results-heading-project"].map(|name| bounds(&mut window, name));
    let search_box = bounds(&mut window, "symbol-results.search-button");
    let (guides, scale) = guides_in(&mut window);
    let toggled = fixture.run("symbol-results.toggle-group", &[("project", "Miscellaneous Files")]);
    window.run_until_parked();
    let marks_when_closed = [bounds(&mut window, "icon-chevron-expanded"), bounds(&mut window, "icon-chevron-collapsed")];
    let (guides_when_collapsed, _) = guides_in(&mut window);

    // Assert
    assert_eq!((outcome, toggled), (CommandOutcome::Completed, CommandOutcome::Completed));
    let metrics = &theme.metrics;
    let [Some(group_row), Some(first_row), Some(second_row)] = rows else { panic!("the group and its two places are drawn: {rows:?}") };
    assert_eq!([group_row, first_row, second_row].map(|row| row.size.height), [px(metrics.find_results_row_height.get()); 3]);
    let [Some(expander), None] = marks_when_open else { panic!("an expanded group shows the expander of one: {marks_when_open:?}") };
    assert!(group_row.contains(&expander.center()), "the expander is in the row of its group");
    assert_eq!(expander.left() - group_row.left(), px(metrics.list_expander_left.get()));
    assert_eq!(group_text.map(|text| text.left()), Some(expander.right()), "the name of the group follows its expander");
    let behind_the_strip = group_row.left() + px(metrics.list_group_indent.get()) + px(metrics.list_cell_inset.get());
    assert_eq!(texts.map(|text| text.map(|found| found.left())), [Some(behind_the_strip); 3]);
    assert_eq!(strip.map(|found| (found.left(), found.size.width)), Some((group_row.left(), px(metrics.list_group_indent.get()))));
    let guide_of = |row: Bounds<Pixels>| {
        let left = row.left() + px(metrics.list_guide_left.get());
        Bounds::from_corners(point(left, row.top()), point(left + px(metrics.list_guide_width.get()), row.bottom())).scale(scale)
    };
    let expected_guides = [guide_of(first_row), guide_of(second_row)];
    assert!(expected_guides.iter().all(|expected| guides.contains(expected)), "each place has a part of the guide, as tall as its row");
    assert!(!guides.contains(&guide_of(group_row)), "the row of the group has none");
    assert!(matches!(marks_when_closed, [None, Some(_)]), "a collapsed group shows the other expander: {marks_when_closed:?}");
    let widths = sized.map(|heading| heading.map(|found| found.size.width));
    let expected_widths = [metrics.find_results_number_width, metrics.find_results_number_width, metrics.symbol_results_project_width];
    assert_eq!(widths, expected_widths.map(|width| Some(px(width.get()))), "THEMEDARK-339: the columns Line, Col and Project");
    assert_eq!(search_box.map(|found| found.size.width), Some(px(metrics.symbol_results_search_box_width.get())), "THEMEDARK-339");
    assert!(expected_guides.iter().all(|expected| !guides_when_collapsed.contains(expected)), "hidden places have no guide");
}
