//! Integration tests for floating tool windows that the user makes windows of the desktop where floating ones are panels inside the main window, and back
//! (DOCK-071). That the desktop moves, maximizes and lists such a window can only be seen on that desktop.

use std::{collections::BTreeSet, fs};

use gpui::{
    App, AppContext as _, Context, Decorations, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _, Render,
    Styled as _, TestAppContext, Tiling, VisualTestContext, Window, div, point, px, size, white,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    ACTIVATE_DOCUMENT, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK, DOCK_TOOL_WINDOW, DockSide, FLOAT, PLACE_FLOATING_TOOL_WINDOW, POSITION_MENU,
    RESET_WINDOW_LAYOUT, RETURN_TO_MAIN_WINDOW, SHOW_TOOL_WINDOW, TextField, TextFieldStyle, ToolWindowArrangement, ToolWindowEntry, ToolWindowId,
    ToolWindowInUse, UNDOCK_TO_WINDOW, register_tool_window, tool_window,
};
use serde_json::{Value, json};

use crate::{
    docking::{docked_tool_windows, refusal, run_for},
    document_well::bounds_of,
    feature_dialogs::FeatureDialogs,
    file_command_shell::{EXPLORER, OUTPUT},
    layout_shell::{FILE, file_in},
    panel_shell::{PAD, PanelShell},
    shell_outline::menu_at,
};

/// A tool window with a text field.
const NOTES: ToolWindowId = ToolWindowId::new("notes");

/// The arrangement of a feature.
const DEBUGGING: ToolWindowArrangement = ToolWindowArrangement { name: "debugging", opens: &[] };

/// The content of [`NOTES`].
struct Notes {
    /// Its focus handle.
    focus_handle: FocusHandle,
    /// The text field in it.
    field: Entity<TextField>,
}

impl Focusable for Notes {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Notes {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle).child(self.field.clone())
    }
}

/// Registers [`NOTES`] at the left of the main window of `shell` and returns its text field.
///
/// # Errors
///
/// Returns why that cannot be.
fn add_notes(shell: &mut PanelShell) -> Result<Entity<TextField>, String> {
    let docking = shell.shell.docking.clone();
    let field = shell.window.update(|_, app| {
        let style = TextFieldStyle { caret: white(), caret_width: px(1.0), selection: white() };
        let field = app.new(|field_context| TextField::new("", style, field_context));
        let view = app.new(|view_context| Notes { focus_handle: view_context.focus_handle(), field: field.clone() });
        let registration = tool_window(ToolWindowEntry::new("Notes", &view, app), DockSide::Left);
        register_tool_window(app, &docking, NOTES, registration, Command::new(CommandId::new("test.show-notes"), "Notes")).map(|()| field)
    });
    shell.window.run_until_parked();
    field.map_err(|error| error.to_string())
}

/// Returns whether the tool window `id` has the focus of `window`.
fn has_focus(shell: &PanelShell, window: &mut VisualTestContext, id: ToolWindowId) -> bool {
    let docking = shell.shell.docking.clone();
    window.update(|opened, app| docking.read(app).tool_window(id).is_some_and(|registered| registered.entry.focus_handle().contains_focused(opened, app)))
}

/// Returns whether `window` is the one that the desktop gives the keys to.
fn is_in_front(window: &mut VisualTestContext) -> bool {
    window.update(|opened, app| app.active_window() == Some(opened.window_handle()))
}

/// Clicks the middle of the element with the debug selector `selector` in `window`.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that clicks it")]
fn click(window: &mut VisualTestContext, selector: &str) {
    let position = bounds_of(window, selector.to_owned()).unwrap_or_else(|| panic!("{selector} is not drawn")).center();
    window.simulate_click(position, Modifiers::none());
    window.run_until_parked();
}

/// Docks the tool window `id` as the last tab of the group of `neighbor`.
fn dock_beside(shell: &PanelShell, id: ToolWindowId, neighbor: ToolWindowId) {
    let group = shell.shell.context.read(|app| shell.shell.docking.read(app).layout().group_of(neighbor).map_or(0, |found| found.id.0));
    assert_eq!(shell.run(DOCK_TOOL_WINDOW, id, &[("target", &format!("group:{group}:center"))]), CommandOutcome::Completed);
}

/// Returns the labels of the rows of the Window menu that are about the place of the tool window in use.
fn place_rows(shell: &PanelShell) -> Vec<String> {
    let rows = menu_at(&shell.shell, &["Window"]).get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let labels = rows.iter().take_while(|row| row.get("kind") != Some(&json!("separator")));
    labels.filter_map(|row| row.get("label").and_then(Value::as_str)).map(str::to_owned).collect()
}

/// Covers DOCK-071: the button of the panel makes the whole group a window with the name of the tab in view, and the one there makes it a panel again, where it
/// was. The focus goes along both ways.
#[test]
fn render_when_the_buttons_are_clicked_should_change_between_a_panel_and_a_window() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(EXPLORER, ("400", "200"));
    dock_beside(&shell, PAD, EXPLORER);
    let undock = shell.drawn("title-undock-to-window-pad").expect("the panel has the button");
    let maximize = shell.drawn("title-maximize-pad").expect("the panel can be maximized");
    let before = shell.place(PAD);

    // Act
    shell.click(undock.center());
    let state = shell.state("/layout/floating/0");
    let (panel, window_count) = (shell.panel(PAD), shell.own_windows().len());

    // Assert
    assert!(undock.right() <= maximize.left(), "{undock:?} is not at the left of {maximize:?}");
    assert_eq!((panel, window_count), (None, 1));
    let own = &mut shell.new_window().expect("there is a window");
    assert_eq!(own.window_title().as_deref(), Some("Pad"));
    assert_eq!((has_focus(&shell, own, PAD), is_in_front(own)), (true, true));
    assert_eq!((state.pointer("/shownIn"), state.pointer("/windowSize")), (Some(&json!("own-window")), Some(&json!({ "width": 300.0, "height": 200.0 }))));
    assert!(bounds_of(own, "title-undock-to-window-pad".to_owned()).is_none());

    // The title follows the tab in view.
    click(own, "tool-window-tab-explorer");
    let title = own.window_title();
    click(own, "tool-window-tab-pad");
    click(own, "title-return-to-main-window-pad");
    assert_ne!(title.as_deref(), Some("Pad"));
    assert_eq!((shell.place(PAD), shell.own_windows().len()), (before, 0));
    assert!(shell.has_focus(PAD), "the focus did not come along");
    let returned = shell.state("/layout/floating/0");
    assert_eq!((returned.pointer("/shownIn"), returned.pointer("/windowSize")), (Some(&json!("main-window")), Some(&Value::Null)));
    assert_eq!(returned.pointer("/group/windows"), Some(&json!([EXPLORER.as_str(), PAD.as_str()])));
}

/// Covers DOCK-071 with DOCK-021 and DOCK-037: the row after Dock says what can be done where the tool window is, and a docked one goes straight to a window.
#[test]
fn position_menu_when_the_window_is_docked_should_have_a_row_that_makes_it_a_window() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    dock_beside(&shell, OUTPUT, PAD);
    shell.run(SHOW_TOOL_WINDOW, PAD, &[]);
    let docked = place_rows(&shell);
    shell.run(POSITION_MENU, PAD, &[]);

    // Act
    let row = shell.drawn("menu-0-row-2").expect("the menu has the row");
    shell.click(row.center());

    // Assert
    let mut own = shell.new_window().expect("the pad has a window");
    let in_window = place_rows(&shell);
    assert_eq!((docked.get(2).map(String::as_str), in_window.get(2).map(String::as_str)), (Some("Undock to Window"), Some("Return to Main Window")));
    assert!(has_focus(&shell, &mut own, PAD));
    assert!(!shell.is_floating(OUTPUT), "the other tab went along");
    assert_eq!(shell.run(RETURN_TO_MAIN_WINDOW, PAD, &[]), CommandOutcome::Completed);
    let place = shell.place(PAD);
    assert_eq!((shell.run(DOCK, PAD, &[]), shell.run(FLOAT, PAD, &[])), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(place, shell.place(PAD), "it is not where Float puts one");
}

/// Covers DOCK-071: what there is nothing to do for is refused with a reason, and nothing changes. An agent needs no permission.
#[test]
fn undock_to_window_when_there_is_nothing_to_do_should_say_why() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(EXPLORER, ("400", "200"));
    shell.float(PAD, ("450", "250"));
    let as_agent = |command: CommandId, id: ToolWindowId| {
        let arguments = CommandArguments::default().with("toolWindow", id.as_str());
        let outcome = shell.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), BTreeSet::new(), |agent_app| {
                CommandDispatcher::run(command, &arguments, agent_app)
            })
        });
        shell.shell.context.run_until_parked();
        outcome
    };
    let undocked = as_agent(UNDOCK_TO_WINDOW, PAD);
    let before = shell.state("/layout");
    let cases = [
        (UNDOCK_TO_WINDOW, PAD, "is a window of the desktop already"),
        (RETURN_TO_MAIN_WINDOW, EXPLORER, "has no window of its own"),
        (RETURN_TO_MAIN_WINDOW, OUTPUT, "has no window of its own"),
        (PLACE_FLOATING_TOOL_WINDOW, PAD, "only the desktop can move"),
    ];

    for (command, id, reason) in cases {
        // Act
        let outcome = shell.run(command, id, &[]);

        // Assert
        assert!(refusal(&outcome).is_some_and(|told| told.contains(reason)), "{command} {id}: {outcome:?}");
        assert_eq!(shell.state("/layout"), before, "{command} {id}");
    }
    assert_eq!((undocked, as_agent(RETURN_TO_MAIN_WINDOW, PAD)), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(shell.panel(PAD).is_some());
}

/// Covers DOCK-071: where floating groups are windows of the desktop anyway, neither command does anything, and the state says where they are.
#[test]
fn undock_to_window_when_floating_windows_are_windows_of_the_desktop_should_refuse() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    run_for(&context, FLOAT, EXPLORER);
    let before = context.read(|app| docking.read(app).to_json());

    for command in [UNDOCK_TO_WINDOW, RETURN_TO_MAIN_WINDOW] {
        for id in [EXPLORER, OUTPUT] {
            // Act
            let outcome = run_for(&context, command, id);

            // Assert
            assert!(refusal(&outcome).is_some_and(|told| told.contains("windows of the desktop here")), "{command} {id}: {outcome:?}");
        }
    }
    assert_eq!(context.read(|app| docking.read(app).to_json()), before);
    assert_eq!(
        (before.pointer("/layout/floating/0/shownIn"), before.pointer("/layout/floating/0/windowSize")),
        (Some(&json!("own-window")), Some(&Value::Null))
    );
}

/// Covers DOCK-071: a window docks with the commands for that directly, and the focus comes along.
#[test]
fn dock_when_the_group_is_a_window_should_dock_it_in_the_main_window() {
    for (command, arguments) in [(DOCK, &[][..]), (DOCK_TOOL_WINDOW, &[("target", "edge:left")])] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.run(SHOW_TOOL_WINDOW, PAD, &[]);
        shell.undock(PAD);

        // Act
        let outcome = shell.run(command, PAD, arguments);

        // Assert
        assert_eq!((outcome, shell.is_floating(PAD), shell.own_windows().len()), (CommandOutcome::Completed, false, 0), "{command}");
        assert!(shell.has_focus(PAD), "{command}: the focus is elsewhere");
    }
}

/// Covers DOCK-071 with DOCK-045: a command that shows a tool window in such a window brings it forward and gives it the keys, and one that shows a document
/// does the same with the main window.
#[test]
fn show_tool_window_when_the_group_is_a_window_should_bring_that_window_forward() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    let path = shell.shell.open("first.txt");
    shell.run(SHOW_TOOL_WINDOW, PAD, &[]);
    let mut own = shell.undock(PAD);
    shell.shell.run(ACTIVATE_DOCUMENT.as_str(), &[("path", &path.to_string_lossy())]);
    shell.window.update(|window, _| window.activate_window());
    shell.window.run_until_parked();
    let was_in_front = is_in_front(&mut own);

    // Act
    let shown = shell.run(SHOW_TOOL_WINDOW, PAD, &[]);

    // Assert
    assert_eq!((was_in_front, shown), (false, CommandOutcome::Completed));
    assert_eq!((is_in_front(&mut own), has_focus(&shell, &mut own, PAD)), (true, true));
    assert_eq!(shell.shell.context.read(ToolWindowInUse::current), Some(PAD));
    own.simulate_keystrokes("a");
    assert_eq!(shell.heard().keys, 1);
}

/// Covers DOCK-071: the text field in use goes with its group, so that the user goes on typing where they were.
#[test]
fn undock_to_window_when_a_text_field_is_in_use_should_let_the_user_go_on_in_it() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.shell.open("first.txt");
    let field = add_notes(&mut shell).expect("the tool window is new");
    shell.float(NOTES, ("400", "200"));
    let focus = shell.window.update(|_, app| field.focus_handle(app));
    shell.window.update(|window, app| window.focus(&focus, app));
    shell.window.run_until_parked();

    // Act
    let mut own = shell.undock(NOTES);
    let is_in_window = own.update(|window, _| focus.is_focused(window));
    shell.run(RETURN_TO_MAIN_WINDOW, NOTES, &[]);
    let is_in_panel = shell.window.update(|window, _| focus.is_focused(window));

    // Assert
    assert_eq!((is_in_window, is_in_panel), (true, true));
    shell.run(SHOW_TOOL_WINDOW, NOTES, &[]);
    assert!(!shell.window.update(|window, _| focus.is_focused(window)), "showing the window goes to the window, as always");
}

/// Covers DOCK-071: when the user works elsewhere, a group that returns leaves the focus there.
#[test]
fn return_to_main_window_when_the_user_works_in_a_document_should_leave_the_focus_there() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    shell.undock(PAD);
    shell.shell.open("first.txt");
    shell.window.update(|window, _| window.activate_window());
    shell.window.run_until_parked();

    // Act
    let returned = shell.run(RETURN_TO_MAIN_WINDOW, PAD, &[]);

    // Assert
    let documents = shell.shell.documents.clone();
    let is_in_document = shell.window.update(|window, app| documents.read(app).active().is_some_and(|entry| entry.focus_handle().is_focused(window)));
    assert_eq!((returned, shell.panel(PAD).is_some(), is_in_document), (CommandOutcome::Completed, true, true));
}

/// Covers DOCK-071: closing the window from the desktop closes every tool window in it, and showing one opens it in a window again.
#[test]
fn simulate_close_when_the_window_has_tabs_should_close_all_of_them() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(EXPLORER, ("400", "200"));
    dock_beside(&shell, PAD, EXPLORER);
    let mut own = shell.undock(PAD);

    // Act
    let closes_by_itself = own.simulate_close();
    own.run_until_parked();

    // Assert
    let is_open = |id| shell.shell.context.read(|app| shell.shell.docking.read(app).layout().is_open(id));
    assert_eq!((closes_by_itself, is_open(PAD), is_open(EXPLORER)), (false, false, false));
    assert_eq!((shell.own_windows().len(), shell.window_count()), (0, 1));
    shell.run(SHOW_TOOL_WINDOW, PAD, &[]);
    assert_eq!((shell.own_windows().len(), shell.panel(PAD)), (1, None));
}

/// Covers DOCK-071 with QUESTION-035: nothing closes while a dialog waits for an answer.
#[test]
fn simulate_close_when_a_dialog_is_open_should_close_nothing() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    let mut own = shell.undock(PAD);
    let dialog = shell.window.update(|_, app| FeatureDialogs::register(app).ok().and_then(|dialogs| dialogs.open("Waiting", app)));
    shell.window.run_until_parked();

    // Act
    let closes_by_itself = own.simulate_close();
    own.run_until_parked();

    // Assert
    assert!(dialog.is_some(), "the dialog did not open");
    assert!(!closes_by_itself && shell.shell.context.read(|app| shell.shell.docking.read(app).layout().is_open(PAD)));
}

/// Covers DOCK-071 with DOCK-049: after a restart the group is a window with the size that the user gave it, and goes back to its place as a panel. Reset
/// Window Layout forgets it.
#[test]
fn render_when_rustide_starts_again_should_have_the_window_with_its_size() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let mut first = PanelShell::with_layout(Some(folder.path())).expect("the main window can be opened");
    first.float(PAD, ("400", "210"));
    let own = first.undock(PAD);
    own.simulate_resize(size(px(640.0), px(480.0)));
    own.run_until_parked();
    first.shell.settle();
    let kept = file_in(folder.path()).pointer("/toolWindows/floating/0").cloned();

    // Act
    let mut second = PanelShell::with_layout(Some(folder.path())).expect("the main window can be opened");

    // Assert
    let expected =
        json!({ "windows": ["pad"], "selected": "pad", "x": 400, "y": 210, "width": 300, "height": 200, "ownWindow": { "width": 640, "height": 480 } });
    assert_eq!(kept, Some(expected));
    let mut windows = second.own_windows();
    let sizes: Vec<_> = windows.iter_mut().map(|window| window.update(|opened, _| opened.viewport_size())).collect();
    assert_eq!((sizes, second.panel(PAD)), (vec![size(px(640.0), px(480.0))], None));
    assert_eq!(second.run(RETURN_TO_MAIN_WINDOW, PAD, &[]), CommandOutcome::Completed);
    assert_eq!(second.place(PAD), Some([400.0, 210.0, 300.0, 200.0]));
    second.undock(PAD);
    second.shell.run(RESET_WINDOW_LAYOUT.as_str(), &[]);
    assert_eq!((second.own_windows().len(), second.is_floating(PAD)), (0, false));
}

/// Covers DOCK-071 with DOCK-052: a size that no window can have makes the file one that makes no sense, as every other size does.
#[test]
fn render_when_the_kept_size_makes_no_sense_should_start_with_the_default_layout() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let floating = json!({ "windows": ["pad"], "x": 1, "y": 1, "width": 300, "height": 200, "ownWindow": { "width": -5, "height": 480 } });
    let layout = json!({ "format": 1, "toolWindows": { "docked": { "kind": "documents" }, "floating": [floating] } });
    fs::write(folder.path().join(FILE), layout.to_string()).expect("the file can be written");

    // Act
    let mut shell = PanelShell::with_layout(Some(folder.path())).expect("the main window can be opened");

    // Assert
    assert_eq!((shell.own_windows().len(), shell.is_floating(PAD)), (0, false));
}

/// Covers DOCK-071 with DOCK-064: a window that both arrangements have stays open with its size, also when the panel places differ. A panel in one that is a
/// window in the other changes, with the focus.
#[test]
fn use_arrangement_when_a_group_is_a_window_should_keep_it_open_or_change_it() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    let mut own = shell.undock(PAD);
    let opened_first = own.update(|window, _| window.window_handle());
    shell.switch(DEBUGGING, true);
    own.simulate_window_resize(opened_first, size(px(640.0), px(480.0)));
    own.run_until_parked();

    // Act
    shell.switch(DEBUGGING, false);
    let stayed: Vec<_> = shell.own_windows().iter_mut().map(|found| found.update(|window, _| window.window_handle())).collect();
    let size_there = shell.state("/layout/floating/0/windowSize");
    shell.run(RETURN_TO_MAIN_WINDOW, PAD, &[]);
    shell.switch(DEBUGGING, true);
    let in_debugging = (shell.own_windows().len(), shell.panel(PAD).is_some());
    let has_focus_there = shell.new_window().is_some_and(|mut window| has_focus(&shell, &mut window, PAD));
    shell.switch(DEBUGGING, false);

    // Assert
    assert_eq!((stayed, size_there), (vec![opened_first], json!({ "width": 640.0, "height": 480.0 })));
    assert_eq!((in_debugging, has_focus_there), ((1, false), true));
    assert_eq!((shell.own_windows().len(), shell.panel(PAD).is_some(), shell.has_focus(PAD)), (0, true, true));
}

/// Covers DOCK-071 with DOCK-055: a panel that becomes a window while the user drags it ends the drag, and no guides stay.
#[test]
fn undock_to_window_when_the_panel_is_dragged_should_end_the_drag() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    let title = shell.title(PAD);
    shell.press(title);
    shell.move_to(title + point(px(60.0), px(30.0)), Modifiers::none());
    let guided_before = shell.has_guides();

    // Act
    shell.undock(PAD);
    let guides_stay = shell.has_guides();
    shell.move_to(title + point(px(90.0), px(60.0)), Modifiers::none());
    shell.release(title + point(px(90.0), px(60.0)), Modifiers::none());

    // Assert
    assert_eq!((guided_before, guides_stay, shell.has_guides()), (true, false, false));
    assert_eq!((shell.state("/layout/floating/0/bounds/x"), shell.own_windows().len()), (json!(400.0), 1));
}

/// Covers DOCK-071: where the desktop draws no frame, the borders of the window resize it; where it insists on its own, that one does.
#[test]
fn render_when_the_desktop_draws_the_frame_or_not_should_have_edges_only_without_it() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    let mut own = shell.undock(PAD);
    let handle = own.update(|window, _| window.window_handle());

    for (decorations, expected) in [(Decorations::Client { tiling: Tiling::default() }, true), (Decorations::Server, false)] {
        // Act
        own.simulate_window_decorations_change(handle, decorations);
        own.run_until_parked();

        // Assert
        assert_eq!(bounds_of(&mut own, "own-window-edges".to_owned()).is_some(), expected, "{decorations:?}");
    }
}

/// Covers DOCK-071 with DOCK-002: the close button and the command close what they close elsewhere, and the window goes with its last tab.
#[test]
fn close_tool_window_when_it_is_the_last_tab_should_close_the_window_and_go_on_in_the_main_window() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(EXPLORER, ("400", "200"));
    dock_beside(&shell, PAD, EXPLORER);
    shell.undock(PAD);

    // Act
    shell.run(CLOSE_TOOL_WINDOW, PAD, &[]);
    let after_one = shell.own_windows().len();
    shell.run(CLOSE_TOOL_WINDOW, EXPLORER, &[]);

    // Assert
    assert_eq!((after_one, shell.own_windows().len()), (1, 0));
    assert!(is_in_front(&mut shell.window));
}
