//! Unit tests for [`DockingService`].

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render, TestAppContext, Window, div, px, white};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use serde_json::json;

use crate::{
    CommandDispatcher, DefaultPlace, DockSide, DockingError, DockingService, FloatingBounds, FloatingHost, RegisteredToolWindow, TextField, TextFieldStyle,
    ToolWindowArrangement, ToolWindowEntry, ToolWindowId, register_tool_window, show_tool_window, stored_tool_windows::StoredToolWindows,
    text_field_in_use::TextFieldInUse, tool_window, tool_window_in_use::ToolWindowInUse,
};

/// The tool window that floats.
const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// The tool window the user works in.
const FILES: ToolWindowId = ToolWindowId::new("files");

/// Something done with the tool windows.
type DockingAction = dyn Fn(&mut DockingService, &mut Context<'_, DockingService>) -> Result<(), DockingError>;

/// A tool window with nothing in it.
struct BlankToolWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for BlankToolWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for BlankToolWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

/// Registers the tool window `id` at `place`.
fn register(docking: &Entity<DockingService>, id: ToolWindowId, place: impl Into<DefaultPlace>, app: &mut App) {
    let view = app.new(|view_context| BlankToolWindow { focus_handle: view_context.focus_handle() });
    let entry = ToolWindowEntry::new(id.as_str(), &view, app);
    docking.update(app, |service, docking_context| service.register(id, tool_window(entry, place), docking_context));
}

/// Covers BUILD-052 for a floating window that opens: it is in front of the others only when the user asked for it.
#[test]
fn takes_focus_when_opened_when_a_floating_window_opens_should_be_so_only_when_the_user_asked_for_it() {
    let cases: [(&str, &DockingAction, bool); 2] = [
        ("shown by the user", &|service, context| service.show(OUTPUT, context), true),
        ("brought forward", &|service, context| service.bring_forward(OUTPUT, context), false),
    ];
    for (name, action, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        let docking = context.update(|app| {
            let docking = app.new(|_| DockingService::new(0.25));
            for (id, side) in [(FILES, DockSide::Right), (OUTPUT, DockSide::Bottom)] {
                register(&docking, id, side, app);
            }
            docking
        });
        let bounds = FloatingBounds { x: 10.0, y: 10.0, width: 300.0, height: 200.0 };

        // Act
        let result = context.update(|app| {
            docking.update(app, |service, docking_context| {
                service.float(OUTPUT, bounds, docking_context)?;
                service.close(OUTPUT, docking_context)?;
                service.show(FILES, docking_context)?;
                action(service, docking_context)
            })
        });

        // Assert
        let takes_focus = context.read(|app| {
            let service = docking.read(app);
            service.layout().group_of(OUTPUT).map(|group| service.takes_focus_when_opened(group.id))
        });
        assert_eq!(result, Ok(()), "{name}");
        assert_eq!(takes_focus, Some(expected), "{name}");
    }
}

/// Covers DOCK-023 and DOCK-036: a window that the reset closes is not the one that commands act on any more.
#[test]
fn reset_when_the_window_in_use_floats_by_default_should_leave_it() {
    // Arrange
    let context = TestAppContext::single();
    let docking = context.update(|app| {
        let docking = app.new(|_| DockingService::new(0.25));
        register(&docking, FILES, DockSide::Right, app);
        register(&docking, OUTPUT, DefaultPlace::Floating { width: 300, height: 200, dock_beside: FILES }, app);
        docking
    });
    let shown = context.update(|app| docking.update(app, |service, docking_context| service.show(OUTPUT, docking_context)));
    let used_before = context.read(|app| (docking.read(app).active(), ToolWindowInUse::current(app)));

    // Act
    context.update(|app| docking.update(app, DockingService::reset));

    // Assert
    assert_eq!(shown, Ok(()));
    assert_eq!(used_before, (Some(OUTPUT), Some(OUTPUT)));
    assert_eq!(context.read(|app| (docking.read(app).active(), ToolWindowInUse::current(app))), (None, None));
}

/// Covers DOCK-064 with DOCK-054: a layout that was read while the arrangement of a feature is in force is that of the usual one, which is there once the
/// feature leaves. An arrangement that was read does not replace the one of the same name that is in use already.
#[test]
fn restore_when_an_arrangement_of_a_feature_is_in_force_should_place_the_windows_of_the_usual_one() {
    // Arrange
    let arrangement = ToolWindowArrangement { name: "comparing", opens: &[] };
    let context = TestAppContext::single();
    let docking = context.update(|app| {
        let docking = app.new(|_| DockingService::new(0.25));
        register(&docking, FILES, DockSide::Right, app);
        docking.update(app, |service, docking_context| service.use_arrangement(arrangement, docking_context));
        docking
    });
    let stored = |axis: &str| {
        let group = json!({ "kind": "group", "windows": ["files"] });
        let children = json!([{ "share": 1, "node": group }, { "share": 1, "node": { "kind": "documents" } }]);
        StoredToolWindows::read(&json!({ "docked": { "kind": "split", "axis": axis, "children": children } })).expect("the layout can be")
    };
    let side = || context.read(|app| docking.read(app).layout().group_of(FILES).map(|group| docking.read(app).layout().auto_hide_side(group.id)));

    // Act
    context.update(|app| {
        docking.update(app, |service, docking_context| {
            service.restore(stored("row"), docking_context);
            service.adopt_arrangements(BTreeMap::from([("comparing".to_owned(), stored("column"))]));
        });
    });
    let in_the_arrangement = side();
    context.update(|app| docking.update(app, |service, docking_context| service.leave_arrangement(arrangement, docking_context)));

    // Assert
    assert_eq!((in_the_arrangement, side()), (Some(DockSide::Right), Some(DockSide::Left)));
}

/// Covers DOCK-064: the text field in use stays that while its tool window stays where it is, and no longer when the window is in another window of the
/// operating system or closed.
#[test]
fn use_arrangement_when_a_text_field_is_in_use_should_keep_it_while_its_window_stays_in_place() {
    const BOUNDS: FloatingBounds = FloatingBounds { x: 10.0, y: 10.0, width: 300.0, height: 200.0 };
    let cases: [(&str, &DockingAction, bool); 3] = [
        ("hidden at the edge", &|service, context| service.toggle_auto_hide(FILES, context), true),
        ("floating", &|service, context| service.float(FILES, BOUNDS, context), false),
        ("closed", &|service, context| service.close(FILES, context), false),
    ];
    for (case, arrange, stays) in cases {
        // Arrange
        let arrangement = ToolWindowArrangement { name: "comparing", opens: &[] };
        let context = TestAppContext::single();
        let style = TextFieldStyle { caret: white(), caret_width: px(1.0), selection: white() };
        let field = context.update(|app| app.new(|field_context| TextField::new("text", style, field_context)));
        let docking = context.update(|app| {
            let docking = app.new(|_| DockingService::new(0.25));
            register(&docking, FILES, DockSide::Right, app);
            docking
        });
        let arranged = context.update(|app| {
            docking.update(app, |service, docking_context| {
                service.use_arrangement(arrangement, docking_context);
                let arranged = arrange(service, docking_context);
                service.leave_arrangement(arrangement, docking_context);
                arranged.and_then(|()| service.show(FILES, docking_context))
            })
        });
        context.update(|app| TextFieldInUse::enter(app, field.downgrade()));

        // Act
        context.update(|app| docking.update(app, |service, docking_context| service.use_arrangement(arrangement, docking_context)));

        // Assert
        assert_eq!(arranged, Ok(()), "{case}");
        assert_eq!(context.read(|app| TextFieldInUse::current(app).is_some()), stays, "{case}");
    }
}

/// Returns a tool window that is docked at the right and closed at first.
fn closed_tool_window(app: &mut App) -> RegisteredToolWindow {
    let view = app.new(|view_context| BlankToolWindow { focus_handle: view_context.focus_handle() });
    tool_window(ToolWindowEntry::new("Output", &view, app), DockSide::Right).closed_at_first()
}

/// Covers FINDFILES-034: such a window is closed at first and after Reset Window Layout, and opens at its default place.
#[test]
fn register_when_the_window_is_closed_at_first_should_open_it_only_when_it_is_shown() {
    // Arrange
    let context = TestAppContext::single();
    let docking = context.update(|app| app.new(|_| DockingService::new(0.25)));
    let is_open = || context.read(|app| docking.read(app).layout().is_open(OUTPUT));

    // Act
    context.update(|app| {
        let registered = closed_tool_window(app);
        docking.update(app, |service, docking_context| service.register(OUTPUT, registered, docking_context));
    });
    let at_first = is_open();
    let shown = context.update(|app| docking.update(app, |service, docking_context| service.bring_forward(OUTPUT, docking_context)));
    let after_showing = is_open();
    context.update(|app| docking.update(app, DockingService::reset));

    // Assert
    assert_eq!((at_first, shown, after_showing, is_open()), (false, Ok(()), true, false));
    assert!(!context.read(|app| docking.read(app).layout().is_floating(OUTPUT)));
}

/// Covers FINDFILES-005: the window is prepared while the user is still where they come from, and only by its command.
#[test]
fn register_tool_window_when_there_is_a_preparation_should_prepare_before_the_command_shows_it() {
    // Arrange
    let context = TestAppContext::single();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let show = CommandId::new("test.show-output");
    let docking = context.update(|app| {
        let docking = app.new(|_| DockingService::new(0.25));
        let (prepared, recorded) = (docking.clone(), Rc::clone(&seen));
        let preparation = Rc::new(move |prepared_app: &mut App| recorded.borrow_mut().push(prepared.read(prepared_app).layout().is_open(OUTPUT)));
        let registered = closed_tool_window(app).with_preparation(preparation);
        register_tool_window(app, &docking, OUTPUT, registered, Command::new(show, "Output")).expect("the command is new");
        docking
    });

    // Act
    let outcome = context.update(|app| CommandDispatcher::run(show, &CommandArguments::default(), app));
    let shown = context.update(|app| show_tool_window(&docking, OUTPUT, app));

    // Assert
    assert_eq!((outcome, shown), (CommandOutcome::Completed, Ok(())));
    assert_eq!(*seen.borrow(), [false], "the window was open already, or was prepared without its command");
    assert!(context.read(|app| docking.read(app).layout().is_open(OUTPUT)));
}

/// Covers DOCK-050 with DOCK-046: of several new windows, one that belongs beside another one finds it, whatever they are called. Windows that belong beside
/// each other are there all the same.
#[test]
fn restore_when_new_windows_belong_beside_each_other_should_place_all_of_them() {
    // Arrange
    let [first, second, third, fourth] = ["a", "b", "c", "d"].map(ToolWindowId::new);
    let context = TestAppContext::single();
    let docking = context.update(|app| {
        let docking = app.new(|_| DockingService::new(0.25));
        register(&docking, FILES, DockSide::Left, app);
        for (id, neighbor) in [(first, second), (second, FILES), (third, fourth), (fourth, third)] {
            register(&docking, id, DefaultPlace::TabAfter(neighbor), app);
        }
        docking
    });
    let group = json!({ "kind": "group", "windows": ["files"] });
    let children = json!([{ "share": 1, "node": { "kind": "documents" } }, { "share": 1, "node": group }]);
    let stored = StoredToolWindows::read(&json!({ "docked": { "kind": "split", "axis": "row", "children": children } })).expect("the layout can be");

    // Act
    context.update(|app| docking.update(app, |service, docking_context| service.restore(stored, docking_context)));

    // Assert
    context.read(|app| {
        let layout = docking.read(app).layout();
        assert_eq!(layout.group_of(FILES).map(|found| found.windows.clone()), Some(vec![FILES, second, first]));
        assert!(layout.is_auto_hidden(third) && layout.is_auto_hidden(fourth));
    });
}

/// Creates a service in which [`FILES`] and [`OUTPUT`] are one tab group that is auto-hidden at the right, with [`FILES`] slid out.
fn slid_out_group(context: &TestAppContext) -> Entity<DockingService> {
    context.update(|app| {
        let docking = app.new(|_| DockingService::new(0.25));
        register(&docking, FILES, DockSide::Right, app);
        register(&docking, OUTPUT, DefaultPlace::TabAfter(FILES), app);
        let slid_out = docking.update(app, |service, docking_context| {
            service.toggle_auto_hide(FILES, docking_context)?;
            service.show(FILES, docking_context)
        });
        assert_eq!((slid_out, docking.read(app).slid_out()), (Ok(()), Some(FILES)));
        docking
    })
}

/// Covers DOCK-060: without a window that is slid out there is nothing to resize, and nothing is kept for the one that slides out next.
#[test]
fn resize_slid_out_when_no_window_is_slid_out_should_return_no_slid_out_window() {
    // Arrange
    let context = TestAppContext::single();
    let docking = slid_out_group(&context);
    context.update(|app| docking.update(app, DockingService::slide_in));

    // Act
    let result = context.update(|app| docking.update(app, |service, docking_context| service.resize_slid_out(300.0, docking_context)));

    // Assert
    let shown = context.update(|app| docking.update(app, |service, docking_context| service.show(FILES, docking_context)));
    assert_eq!((result, shown), (Err(DockingError::NoSlidOutWindow), Ok(())));
    assert_eq!(context.read(|app| (docking.read(app).slid_out(), docking.read(app).slid_out_size())), (Some(FILES), None));
}

/// Covers DOCK-060 with DOCK-036: the default layout begins without the size that a window slid out was given.
#[test]
fn reset_when_a_slid_out_window_was_resized_should_forget_its_size() {
    // Arrange
    let context = TestAppContext::single();
    let docking = slid_out_group(&context);
    let resized = context.update(|app| docking.update(app, |service, docking_context| service.resize_slid_out(300.0, docking_context)));
    let kept = context.read(|app| docking.read(app).slid_out_size());

    // Act
    context.update(|app| docking.update(app, DockingService::reset));

    // Assert
    let shown = context.update(|app| {
        docking.update(app, |service, docking_context| {
            service.toggle_auto_hide(FILES, docking_context)?;
            service.show(FILES, docking_context)
        })
    });
    assert_eq!((resized, kept, shown), (Ok(()), Some(300.0), Ok(())));
    assert_eq!(context.read(|app| (docking.read(app).slid_out(), docking.read(app).slid_out_size())), (Some(FILES), None));
}

/// Covers DOCK-060: the size is kept for the window that is slid out and no other one, in whole pixels, and is never less than the least one.
#[test]
fn resize_slid_out_when_a_window_is_slid_out_should_keep_the_size_for_that_window() {
    let cases = [
        ("a size", 300.0_f32, 300.0_f32),
        ("rounded", 300.6, 301.0),
        ("the least", 27.0, 27.0),
        ("below the least", 26.0, 27.0),
        ("far below", f32::MIN, 27.0),
        ("far above", f32::MAX, 65_535.0),
        ("without end", f32::INFINITY, 65_535.0),
    ];
    for (case, size, kept) in cases {
        // Arrange
        let context = TestAppContext::single();
        let docking = slid_out_group(&context);
        let at_first = context.read(|app| docking.read(app).slid_out_size());

        // Act
        let result = context.update(|app| docking.update(app, |service, docking_context| service.resize_slid_out(size, docking_context)));

        // Assert
        let (of_first, state) = context.read(|app| (docking.read(app).slid_out_size(), docking.read(app).to_json()));
        let shown = context.update(|app| docking.update(app, |service, docking_context| service.show(OUTPUT, docking_context)));
        let of_second = context.read(|app| (docking.read(app).slid_out(), docking.read(app).slid_out_size()));
        assert_eq!((at_first, result, shown), (None, Ok(()), Ok(())), "{case}");
        assert_eq!((of_first, of_second), (Some(kept), (Some(OUTPUT), None)), "{case}");
        assert_eq!(state.get("slidOutSize"), Some(&json!(kept)), "{case}");
    }
}

/// Covers DOCK-060 with DOCK-049: a stored layout brings the sizes that it was stored with, in place of those that there are.
#[test]
fn restore_when_a_slid_out_window_was_resized_should_have_the_size_of_the_stored_layout() {
    let cases = [("one is stored", json!({ "files": { "width": 412, "height": 99 } }), Some(412.0)), ("none is stored", json!({}), None)];
    for (case, sizes, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        let docking = slid_out_group(&context);
        let resized = context.update(|app| docking.update(app, |service, docking_context| service.resize_slid_out(300.0, docking_context)));
        let group = json!({ "kind": "group", "windows": ["files", "output"], "isAutoHidden": true });
        let children = json!([{ "share": 1, "node": { "kind": "documents" } }, { "share": 1, "node": group }]);
        let docked = json!({ "kind": "split", "axis": "row", "children": children });
        let stored = StoredToolWindows::read(&json!({ "docked": docked, "slidOutSizes": sizes })).expect("the layout can be");

        // Act
        context.update(|app| docking.update(app, |service, docking_context| service.restore(stored, docking_context)));

        // Assert
        let shown = context.update(|app| docking.update(app, |service, docking_context| service.show(FILES, docking_context)));
        assert_eq!((resized, shown), (Ok(()), Ok(())), "{case}");
        assert_eq!(context.read(|app| (docking.read(app).slid_out(), docking.read(app).slid_out_size())), (Some(FILES), expected), "{case}");
    }
}

/// Covers DOCK-070: only panels inside the main window have an order that a press changes. Windows of the desktop are put in front by the desktop.
#[test]
fn bring_panel_to_front_when_floating_windows_are_panels_or_not_should_change_the_order_or_not() {
    for (host, expected) in [(FloatingHost::MainWindow, [FILES, OUTPUT]), (FloatingHost::OwnWindow, [OUTPUT, FILES])] {
        // Arrange
        let context = TestAppContext::single();
        let docking = context.update(|app| {
            let docking = app.new(|_| DockingService::new(0.25).with_floating_host(host));
            for id in [OUTPUT, FILES] {
                register(&docking, id, DefaultPlace::Floating { width: 300, height: 200, dock_beside: FILES }, app);
            }
            docking
        });
        let group = context.read(|app| docking.read(app).layout().group_of(OUTPUT).map(|group| group.id)).expect("the output floats");

        // Act
        context.update(|app| docking.update(app, |service, docking_context| service.bring_panel_to_front(group, docking_context)));

        // Assert
        let order: Vec<ToolWindowId> =
            context.read(|app| docking.read(app).layout().floating().iter().flat_map(|floating| floating.group.windows.clone()).collect());
        assert_eq!(order, expected, "{host:?}");
    }
}
