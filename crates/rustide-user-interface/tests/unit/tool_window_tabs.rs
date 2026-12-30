//! Unit tests for the tab strip inside a tool window.

use std::{cell::Cell, rc::Rc};

use gpui::{Context, IntoElement, Modifiers, ParentElement as _, Render, TestAppContext, Window, div};
use rustide_commands::{Command, CommandId, CommandParameter, ParameterKind};
use rustide_theme::Theme;
use serde_json::json;

use crate::{ActiveTheme, CommandDispatcher, CommandHandler, ToolWindowTab, to_color, tool_window_tabs, tool_window_tabs::text_color, tool_window_tabs_state};

/// The command of the first tab.
const FIRST: CommandId = CommandId::new("test.first");

/// The command of the second tab.
const SECOND: CommandId = CommandId::new("test.second");

/// The command of a tab whose content is not built.
const PLANNED: CommandId = CommandId::new("test.planned");

/// A tool window with nothing but a tab strip.
struct TabOwner {
    /// The command of the selected tab.
    selected: CommandId,
}

impl Render for TabOwner {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        div().child(tool_window_tabs(tabs(self.selected), context))
    }
}

/// Returns the three tabs, with the one of `selected` selected.
fn tabs(selected: CommandId) -> Vec<ToolWindowTab> {
    [(FIRST, "First"), (SECOND, "Second"), (PLANNED, "Planned")]
        .into_iter()
        .map(|(command, label)| ToolWindowTab::new(command, label).selected(command == selected))
        .collect()
}

/// Registers the commands of the tabs in `context`, the first two of which count their runs in the returned cell.
fn register_commands(context: &mut TestAppContext) -> Rc<Cell<usize>> {
    let run_count = Rc::new(Cell::new(0));
    let handler_count = Rc::clone(&run_count);
    let handler: CommandHandler = Rc::new(move |_, _| {
        handler_count.set(handler_count.get() + 1);
        Ok(())
    });
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        CommandDispatcher::register(app, Command::new(FIRST, "First"), Some(Rc::clone(&handler))).expect("the id is new");
        CommandDispatcher::register(app, Command::new(SECOND, "Second"), Some(handler)).expect("the id is new");
        CommandDispatcher::register(app, Command::new(PLANNED, "Planned").not_implemented(), None).expect("the id is new");
    });
    run_count
}

/// Covers CONTAINERS-004 and NOTDONE-006.
#[test]
fn tool_window_tabs_state_when_called_should_list_the_tabs_in_order_with_the_selected_one_and_whether_each_is_implemented() {
    // Arrange
    let mut context = TestAppContext::single();
    let _run_count = register_commands(&mut context);

    // Act
    let state = context.read(|app| tool_window_tabs_state(&tabs(SECOND), app));

    // Assert
    assert_eq!(
        state,
        json!([
            { "command": "test.first", "label": "First", "isSelected": false, "isImplemented": true },
            { "command": "test.second", "label": "Second", "isSelected": true, "isImplemented": true },
            { "command": "test.planned", "label": "Planned", "isSelected": false, "isImplemented": false },
        ])
    );
}

/// Covers CONTAINERS-004: a click selects a tab by running its command.
#[test]
fn tool_window_tabs_when_a_tab_is_clicked_should_run_its_command() {
    // Arrange
    let mut context = TestAppContext::single();
    let run_count = register_commands(&mut context);
    let (_owner, window) = context.add_window_view(|_, _| TabOwner { selected: FIRST });
    let position = window.debug_bounds("test.second-tab").expect("the tab is drawn").center();

    // Act
    window.simulate_click(position, Modifiers::none());

    // Assert
    assert_eq!(run_count.get(), 1);
}

/// Covers COVERAGE-050: tabs of one command are told apart by its argument, which a click passes on and the state names.
#[test]
fn tool_window_tabs_when_one_command_selects_them_all_should_run_it_with_the_argument_of_the_clicked_one() {
    // Arrange
    const VIEW_PARAMETERS: &[CommandParameter] =
        &[CommandParameter { name: "view", description: "The tab to select.", kind: ParameterKind::Text, is_required: false }];
    struct ViewOwner;
    impl Render for ViewOwner {
        fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
            div().child(tool_window_tabs(["one", "two"].map(|view| ToolWindowTab::new(FIRST, view).with_argument("view", view)).to_vec(), context))
        }
    }
    let mut context = TestAppContext::single();
    let chosen = Rc::new(Cell::new(false));
    let noted = Rc::clone(&chosen);
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        let handler: CommandHandler = Rc::new(move |arguments, _| {
            noted.set(arguments.get("view") == Some("two"));
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(FIRST, "First").with_parameters(VIEW_PARAMETERS), Some(handler)).expect("the id is new");
    });
    let state = context.read(|app| tool_window_tabs_state(&[ToolWindowTab::new(FIRST, "Two").with_argument("view", "two")], app));
    let (_owner, window) = context.add_window_view(|_, _| ViewOwner);
    let position = window.debug_bounds("test.first-two-tab").expect("the tab is drawn").center();

    // Act
    window.simulate_click(position, Modifiers::none());

    // Assert
    assert!(chosen.get());
    assert_eq!(state.pointer("/0/arguments/view"), Some(&json!("two")));
}

/// Covers CONTAINERS-004: the tabs stand side by side, all of one height, and only the selected one has a frame.
#[test]
fn tool_window_tabs_when_drawn_should_put_the_frame_around_the_selected_tab_only() {
    // Arrange
    let frame = to_color(Theme::dark().colors.tool_window_tab_frame);
    let mut context = TestAppContext::single();
    let _run_count = register_commands(&mut context);

    // Act
    let (_owner, window) = context.add_window_view(|_, _| TabOwner { selected: SECOND });
    window.run_until_parked();

    // Assert
    let [first, second, planned] = ["test.first-tab", "test.second-tab", "test.planned-tab"].map(|selector| window.debug_bounds(selector));
    let (first, second, planned) = (first.expect("drawn"), second.expect("drawn"), planned.expect("drawn"));
    assert!(first.right() <= second.left() && second.right() <= planned.left(), "{first:?}, {second:?}, {planned:?}");
    assert_eq!((first.size.height, first.top()), (second.size.height, second.top()));
    let (quads, scale) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let mut framed: Vec<_> = quads.iter().filter(|quad| quad.border_color == frame).map(|quad| quad.bounds).collect();
    framed.dedup();
    assert_eq!(framed, [second.scale(scale)]);
}

/// Covers CONTAINERS-004 and NOTDONE-005: a tab whose content is not built is red whether it is selected or not, and the selected one is the brighter of the
/// others.
#[test]
fn text_color_when_called_should_mark_what_is_not_built_and_make_the_selected_tab_the_brighter_one() {
    // Arrange
    let colors = Theme::dark().colors;

    // Act
    let [planned, planned_selected, selected, other] =
        [(false, false), (false, true), (true, true), (true, false)].map(|(is_implemented, is_selected)| text_color(is_implemented, is_selected, &colors));

    // Assert
    assert_eq!((planned, planned_selected), (colors.not_implemented_text, colors.not_implemented_text));
    assert!(selected.brightness() > other.brightness(), "{selected:?} and {other:?}");
    assert_ne!(other, colors.not_implemented_text);
}
