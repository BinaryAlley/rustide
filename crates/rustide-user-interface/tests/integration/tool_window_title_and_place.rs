//! Integration tests for a tool window whose title changes while its tab stays (specs/git/git-changes.md, GITCHANGES-001) and for one whose default place is a
//! tab after another tool window (GITCHANGES-002).
//!
//! What the specs leave open and the tests need is assumed here: [`DockingService::set_title`] gives the title bar another text, the state `shell.docking` has
//! both as `title` and `tabTitle`, and the place is [`DefaultPlace::TabAfter`] with the window that comes before it. Without that one it gets a pane at the
//! right. The text in the title bar has the debug selector `tool-window-title-text`, and a tab has `tool-window-tab-` or `auto-hide-tab-` with the window's id.

use std::{cell::RefCell, rc::Rc};

use gpui::{AppContext as _, Entity, SharedString, TestAppContext, VisualTestContext, px, size};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOutcome, Guarded, ReadingNeeds};
use rustide_theme::Theme;
use rustide_user_interface::{
    AUTO_HIDE, ActiveTheme, CLOSE_TOOL_WINDOW, CommandDispatcher, DefaultPlace, DockArea, DockSide, DockingError, DockingService, DocumentWell, FLOAT,
    GroupPlace, READ_PROGRAM_OUTPUT, RESET_WINDOW_LAYOUT, SHOW_TOOL_WINDOW, StateRegistry, StatusMessage, ToolWindowEntry, ToolWindowId,
    register_docking_commands, register_tool_window, tool_window,
};
use serde_json::{Value, json};

use crate::docking::{BlankToolWindow, EXPLORER, OUTPUT, run_for};

/// The tool window that stands after the explorer. Its id comes before the explorer's, so that an order by id would be noticed.
const CHANGES: ToolWindowId = ToolWindowId::new("changes");

/// Where [`CHANGES`] is docked.
const AFTER_EXPLORER: DefaultPlace = DefaultPlace::TabAfter(EXPLORER);

/// Creates a docking service with the windows `ids`, registered in that order: the changes after the explorer, the explorer on the right and the output below
/// the documents.
///
/// # Errors
///
/// Returns why a command could not be registered.
fn docking_with(context: &TestAppContext, ids: &[ToolWindowId]) -> Result<Entity<DockingService>, CommandError> {
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let docking = app.new(|_| DockingService::new(0.25));
        register_docking_commands(app, &docking)?;
        for id in ids {
            let (title, place, show) = match *id {
                CHANGES => ("Changes", AFTER_EXPLORER, "test.show-changes"),
                EXPLORER => ("Explorer", DefaultPlace::Edge(DockSide::Right), "test.show-explorer"),
                _ => ("Output", DefaultPlace::BelowDocuments(GroupPlace::new(100)), "test.show-output"),
            };
            let view = app.new(|view_context| BlankToolWindow::new(view_context));
            let entry = ToolWindowEntry::new(title, &view, app);
            register_tool_window(app, &docking, *id, tool_window(entry, place), Command::new(CommandId::new(show), title))?;
        }
        Ok(docking)
    })
}

/// Draws the dock area of `docking` in a window.
fn draw(context: &mut TestAppContext, docking: &Entity<DockingService>) -> VisualTestContext {
    let shown = docking.clone();
    let window_handle =
        context.add_window(move |window, window_context| DockArea::new(shown, window_context.new(|_| DocumentWell::new()), window, window_context));
    let window = VisualTestContext::from_window(window_handle.into(), context);
    window.simulate_resize(size(px(1200.0), px(800.0)));
    window.run_until_parked();
    window
}

/// Returns the state `shell.docking`.
fn docking_state(context: &TestAppContext) -> Value {
    context.update(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default()
}

/// Returns the title and the tab of the window `id` in the state.
fn titles(context: &TestAppContext, id: ToolWindowId) -> Value {
    let state = docking_state(context);
    let windows = state.get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
    let window = windows.iter().find(|window| window.get("id").and_then(Value::as_str) == Some(id.as_str()));
    ["title", "tabTitle"].map(|field| window.and_then(|found| found.get(field)).cloned()).into_iter().collect()
}

/// Returns the tabs of the group that has the window `id`, the one in front, and whether the group is hidden to an edge.
fn group(context: &TestAppContext, docking: &Entity<DockingService>, id: ToolWindowId) -> (Vec<ToolWindowId>, Option<ToolWindowId>, bool) {
    context.read(|app| {
        let layout = docking.read(app).layout();
        layout.group_of(id).map_or_else(Default::default, |group| (layout.open_windows(group), layout.shown_window(group), group.is_auto_hidden))
    })
}

/// Runs the command that puts the windows back to their places.
fn reset(context: &TestAppContext) -> CommandOutcome {
    context.update(|app| CommandDispatcher::run(RESET_WINDOW_LAYOUT, &CommandArguments::default(), app))
}

/// Covers GITCHANGES-001: the title changes and the name on the tab stays, for this window only. A window whose title nobody changes has the same in both.
#[test]
fn set_title_when_called_should_change_the_title_and_not_the_tab() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docking_with(&context, &[EXPLORER, CHANGES]).expect("the commands are new");
    let before = titles(&context, CHANGES);
    let notified = Rc::new(RefCell::new(0));
    let count = Rc::clone(&notified);
    let _subscription = context.update(|app| app.observe(&docking, move |_, _| *count.borrow_mut() += 1));

    // Act
    let outcome = context.update(|app| docking.update(app, |service, docking_context| service.set_title(CHANGES, "Changes - Shop", docking_context)));
    let changed = titles(&context, CHANGES);
    let notified_once = *notified.borrow();
    let again = context.update(|app| docking.update(app, |service, docking_context| service.set_title(CHANGES, "Changes - Shop", docking_context)));

    // Assert
    assert_eq!((outcome, again), (Ok(()), Ok(())));
    assert_eq!(before, json!(["Changes", "Changes"]));
    assert_eq!(changed, json!(["Changes - Shop", "Changes"]));
    assert_eq!(titles(&context, EXPLORER), json!(["Explorer", "Explorer"]));
    assert_eq!((notified_once, *notified.borrow()), (1, 1), "what is drawn already is not drawn again");
}

/// Covers DEBUGRUN-082: a title that repeats a text which is kept from agents is on the title bar, and the state has the name of the window instead, until the
/// window gets a title that everybody may read.
#[test]
fn set_guarded_title_when_the_title_needs_a_permission_should_keep_it_out_of_the_state() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docking_with(&context, &[EXPLORER, CHANGES]).expect("the commands are new");
    let set = |title: Guarded<SharedString>| {
        context.update(|app| docking.update(app, |service, docking_context| service.set_guarded_title(CHANGES, title, docking_context)))
    };

    // Act
    let guarded = set(Guarded::new("Changes - token7413".into(), Some(&READ_PROGRAM_OUTPUT)));
    let while_guarded = titles(&context, CHANGES);
    let open = set(Guarded::open("Changes - Shop".into()));

    // Assert
    assert_eq!((guarded, open), (Ok(()), Ok(())));
    assert_eq!(while_guarded, json!(["Changes", "Changes"]));
    assert_eq!(titles(&context, CHANGES), json!(["Changes - Shop", "Changes"]));
}

/// Covers DOCK-047: a window that is named after what it shows changes the name on its tab, and its title bar keeps its own title until that is set too.
#[test]
fn set_tab_title_when_called_should_change_the_tab_and_not_the_title_bar() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docking_with(&context, &[EXPLORER, CHANGES]).expect("the commands are new");
    let notified = Rc::new(RefCell::new(0));
    let count = Rc::clone(&notified);
    let _subscription = context.update(|app| app.observe(&docking, move |_, _| *count.borrow_mut() += 1));

    // Act
    let outcome = context.update(|app| docking.update(app, |service, docking_context| service.set_tab_title(CHANGES, "'Shop' changes", docking_context)));
    let changed = titles(&context, CHANGES);
    let notified_once = *notified.borrow();
    let again = context.update(|app| docking.update(app, |service, docking_context| service.set_tab_title(CHANGES, "'Shop' changes", docking_context)));
    let with_title = context.update(|app| docking.update(app, |service, docking_context| service.set_title(CHANGES, "'Shop' changes - All", docking_context)));

    // Assert
    assert_eq!((outcome, again, with_title), (Ok(()), Ok(()), Ok(())));
    assert_eq!(changed, json!(["Changes", "'Shop' changes"]));
    assert_eq!(titles(&context, CHANGES), json!(["'Shop' changes - All", "'Shop' changes"]));
    assert_eq!(titles(&context, EXPLORER), json!(["Explorer", "Explorer"]));
    assert_eq!(notified_once, 1, "what is drawn already is not drawn again");
}

/// Covers MCPOPTIONS-054 with DOCK-047: a name on the tab that not everybody may read is drawn, and the state has the one that the window was registered with
/// instead, also in the place of a title that not everybody may read.
#[test]
fn set_guarded_tab_title_when_the_name_is_from_a_closed_file_should_keep_it_out_of_the_state() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docking_with(&context, &[EXPLORER, CHANGES]).expect("the commands are new");
    let guarded = |text: &'static str| Guarded::new(SharedString::from(text), ReadingNeeds::of_closed_file());

    // Act
    let outcome = context.update(|app| {
        docking.update(app, |service, docking_context| {
            service.set_guarded_tab_title(CHANGES, guarded("'Garden' changes"), docking_context)?;
            service.set_guarded_title(CHANGES, guarded("'Garden' changes - All"), docking_context)
        })
    });

    // Assert
    let drawn = context.read(|app| docking.read(app).tool_window(CHANGES).map(|registered| registered.entry.tab_title().clone()));
    assert_eq!(outcome, Ok(()));
    assert_eq!(titles(&context, CHANGES), json!(["Changes", "Changes"]));
    assert_eq!(drawn.as_deref(), Some("'Garden' changes"));
}

/// Covers DOCK-047: a tab's name for a window that is not there is an error, as everywhere in the docking service.
#[test]
fn set_tab_title_when_the_window_is_unknown_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docking_with(&context, &[EXPLORER]).expect("the commands are new");

    // Act
    let outcome = context.update(|app| docking.update(app, |service, docking_context| service.set_tab_title(CHANGES, "'Shop' changes", docking_context)));

    // Assert
    assert_eq!(outcome, Err(DockingError::UnknownToolWindow { id: "changes".to_owned() }));
    assert_eq!(titles(&context, EXPLORER), json!(["Explorer", "Explorer"]));
}

/// Covers DOCK-047 and GODEF-004: the tab in a tab strip and the name on the edge of the main window are as wide as the new name needs.
#[test]
fn set_tab_title_when_the_window_is_a_tab_or_hidden_to_an_edge_should_draw_the_new_name_as_wide_as_it_needs() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docking_with(&context, &[EXPLORER, CHANGES]).expect("the commands are new");
    let mut window = draw(&mut context, &docking);
    let tab_before = window.debug_bounds("tool-window-tab-changes").expect("the tab is drawn").size.width;

    // Act
    let outcome = window
        .update(|_, app| docking.update(app, |service, docking_context| service.set_tab_title(CHANGES, "'ValueObject' implementations", docking_context)));
    window.run_until_parked();
    let tab_after = window.debug_bounds("tool-window-tab-changes").expect("the tab is drawn").size.width;
    let hidden = run_for(&window, AUTO_HIDE, CHANGES);
    window.run_until_parked();
    let edge_name = window.debug_bounds("auto-hide-tab-changes").expect("the name on the edge is drawn").size;

    // Assert
    assert_eq!((outcome, hidden), (Ok(()), CommandOutcome::Completed));
    assert!(tab_after > tab_before, "the tab grew with its name: {tab_before:?} to {tab_after:?}");
    assert!(edge_name.width.max(edge_name.height) > tab_before, "the name on the edge is the new one: {edge_name:?}");
}

/// Covers GITCHANGES-001: a title for a window that is not there is an error, as everywhere in the docking service.
#[test]
fn set_title_when_the_window_is_unknown_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docking_with(&context, &[EXPLORER]).expect("the commands are new");

    // Act
    let outcome = context.update(|app| docking.update(app, |service, docking_context| service.set_title(CHANGES, "Changes - Shop", docking_context)));

    // Assert
    assert_eq!(outcome, Err(DockingError::UnknownToolWindow { id: "changes".to_owned() }));
}

/// Covers GITCHANGES-001: the title outlives whatever happens to the place of the window, and shows nothing of it in the focus or the layout.
#[test]
fn set_title_when_the_window_is_moved_should_keep_the_title() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docking_with(&context, &[EXPLORER, CHANGES]).expect("the commands are new");
    let layout_before = docking_state(&context)["layout"].clone();
    context
        .update(|app| docking.update(app, |service, docking_context| service.set_title(CHANGES, "Changes - Shop", docking_context)))
        .expect("the window is registered");
    let layout_after = docking_state(&context)["layout"].clone();

    for command in [FLOAT, CLOSE_TOOL_WINDOW, SHOW_TOOL_WINDOW] {
        // Act
        let outcome = run_for(&context, command, CHANGES);

        // Assert
        assert_eq!((outcome, titles(&context, CHANGES)), (CommandOutcome::Completed, json!(["Changes - Shop", "Changes"])), "after {command}");
    }
    assert_eq!(reset(&context), CommandOutcome::Completed);
    assert_eq!(titles(&context, CHANGES), json!(["Changes - Shop", "Changes"]), "after resetting the layout");
    assert_eq!(layout_after, layout_before, "a title moves nothing");
}

/// Covers GITCHANGES-001, DOCK-002 and DOCK-005: the title bar shows the new title at once, and the tab below keeps its width. The tab at the edge does too.
#[test]
fn render_when_the_title_changes_should_draw_it_in_the_title_bar_only() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docking_with(&context, &[EXPLORER, CHANGES]).expect("the commands are new");
    let mut window = draw(&mut context, &docking);
    let shown = run_for(&context, SHOW_TOOL_WINDOW, CHANGES);
    window.run_until_parked();
    let places =
        |drawn: &mut VisualTestContext| ["tool-window-title-text", "tool-window-tab-changes", "tool-window-tab-explorer"].map(|part| drawn.debug_bounds(part));
    let [Some(title), Some(tab), Some(other_tab)] = places(&mut window) else { panic!("there are a title and two tabs") };

    // Act
    context
        .update(|app| docking.update(app, |service, docking_context| service.set_title(CHANGES, "Changes - a long name", docking_context)))
        .expect("the window is registered");
    window.run_until_parked();

    // Assert
    let [Some(new_title), new_tab, new_other_tab] = places(&mut window) else { panic!("the title is still there") };
    assert_eq!(shown, CommandOutcome::Completed);
    assert!(new_title.size.width > title.size.width && new_title.left() == title.left(), "before: {title:?}, after: {new_title:?}");
    assert_eq!((new_tab, new_other_tab), (Some(tab), Some(other_tab)));
    assert_eq!(run_for(&context, AUTO_HIDE, CHANGES), CommandOutcome::Completed);
    window.run_until_parked();
    let at_the_edge = window.debug_bounds("auto-hide-tab-changes").expect("it is hidden to the edge");
    assert!(at_the_edge.size.height < new_title.size.width, "its label is the name on the tab: {at_the_edge:?}, {new_title:?}");
}

/// Covers GITCHANGES-002 and DOCK-036: the window is the tab after the other one, which stays in front, whichever is registered first. It is so again after
/// Reset Window Layout, wherever the two were.
#[test]
fn register_tool_window_when_its_place_is_after_another_should_be_a_tab_behind_it() {
    for order in [[EXPLORER, CHANGES, OUTPUT], [CHANGES, EXPLORER, OUTPUT], [OUTPUT, CHANGES, EXPLORER], [CHANGES, OUTPUT, EXPLORER]] {
        // Arrange
        let context = TestAppContext::single();
        let docking = docking_with(&context, &order).expect("the commands are new");
        let expected = (vec![EXPLORER, CHANGES], Some(EXPLORER), false);
        let registered = group(&context, &docking, CHANGES);
        let output = group(&context, &docking, OUTPUT);

        for moves in [&[(SHOW_TOOL_WINDOW, CHANGES)][..], &[(FLOAT, CHANGES)], &[(FLOAT, EXPLORER), (CLOSE_TOOL_WINDOW, CHANGES)], &[(AUTO_HIDE, EXPLORER)]] {
            for (command, id) in moves {
                assert_eq!(run_for(&context, *command, *id), CommandOutcome::Completed, "{command} for {id}");
            }
            let moved = group(&context, &docking, CHANGES);

            // Act
            let outcome = reset(&context);

            // Assert
            assert_eq!(outcome, CommandOutcome::Completed);
            assert_ne!(moved, expected, "{moves:?} changes something, order: {order:?}");
            assert_eq!(group(&context, &docking, CHANGES), expected, "after {moves:?} and resetting, order: {order:?}");
        }
        assert_eq!(registered, expected, "order: {order:?}");
        assert_eq!(output, (vec![OUTPUT], Some(OUTPUT), false), "another place is not touched, order: {order:?}");
    }
}

/// Covers GITCHANGES-002: the pane with both is where the explorer alone would be, and as wide, whichever is registered first.
#[test]
fn register_tool_window_when_its_place_is_after_another_should_not_change_the_pane() {
    // Arrange
    let shape = |ids: &[ToolWindowId]| {
        let context = TestAppContext::single();
        let docking = docking_with(&context, ids).expect("the commands are new");
        let pane = docking_state(&context)["layout"]["docked"].clone();
        let weights: Vec<Value> = pane["children"].as_array().into_iter().flatten().map(|child| json!([child["weight"], child["node"]["kind"]])).collect();
        (pane["axis"].clone(), weights, context.read(|app| docking.read(app).layout().root().groups().len()))
    };

    // Act
    let (alone, after, before) = (shape(&[EXPLORER]), shape(&[EXPLORER, CHANGES]), shape(&[CHANGES, EXPLORER]));

    // Assert
    assert_eq!(after, alone);
    assert_eq!(before, alone);
}

/// Covers GITCHANGES-002 and AGENTS.md rule 60: without the other window, which belongs to another feature, the window has a pane of its own at the edge.
#[test]
fn register_tool_window_when_the_other_is_not_there_should_dock_at_the_edge() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let docking = docking_with(&context, &[CHANGES, OUTPUT]).expect("the commands are new");

    // Assert
    let side = || context.read(|app| docking.read(app).layout().group_of(CHANGES).map(|group| docking.read(app).layout().auto_hide_side(group.id)));
    assert_eq!((group(&context, &docking, CHANGES), side()), ((vec![CHANGES], Some(CHANGES), false), Some(DockSide::Right)));
    assert_eq!(reset(&context), CommandOutcome::Completed);
    assert_eq!((group(&context, &docking, CHANGES), side()), ((vec![CHANGES], Some(CHANGES), false), Some(DockSide::Right)), "after resetting");
}
