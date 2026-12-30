//! The drawn window and what the mouse and the keys do in it: DIAGTOOLS-003, DIAGTOOLS-011 to DIAGTOOLS-061, DIAGTOOLS-072, DIAGTOOLS-075.

use std::time::Duration;

use gpui::{point, px, size};
use rustide_diagnostic_tools_window::{DiagnosticTool, PauseKind, Resumption};
use serde_json::{Value, json};

use crate::diagnostic_shell::{DiagnosticShell, click, drag, drawn, hover};

/// Covers DIAGTOOLS-003, DIAGTOOLS-101: the command shows the window, which says that nothing was collected yet.
#[test]
fn window_when_shown_without_a_session_should_say_that_nothing_was_collected() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");

    // Act
    let mut window = shell.open_window();

    // Assert
    drawn(&mut window, "diagnostic-tools-message");
    assert!(window.debug_bounds("diagnostic-tools-ruler").is_none());
}

/// Covers DIAGTOOLS-101, DIAGTOOLS-008: in a narrow window the sentence in place of the data, and the one in place of a graph, break into lines, so that
/// neither is cut off.
#[test]
fn sentences_when_the_window_is_narrow_should_break_into_lines() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    let mut window = shell.open_window();
    let on_one_line = drawn(&mut window, "diagnostic-tools-message");

    // Act
    window.simulate_resize(size(px(800.0), px(900.0)));
    window.run_until_parked();
    let without_data = (drawn(&mut window, "diagnostic-tools-message"), drawn(&mut window, "diagnostic-tools-without-data"));
    shell.run_session(1_000);
    let reason = "The system does not say how much memory the program uses, and nothing else on this computer knows it.";
    shell.collect(|tools, context| tools.cannot_collect(DiagnosticTool::MemoryUsage, reason, context));
    let at_the_graph = (drawn(&mut window, "diagnostic-tools-problem-memory"), drawn(&mut window, "diagnostic-tools-graph-memory"));

    // Assert
    assert!(on_one_line.size.width > without_data.1.size.width, "{on_one_line:?} {without_data:?}");
    for (sentence, room) in [without_data, at_the_graph] {
        assert!(sentence.left() >= room.left() && sentence.right() <= room.right(), "{sentence:?} {room:?}");
    }
}

/// Covers DIAGTOOLS-110: a window that is so narrow that the graphs have no room at all is drawn once, and not again and again without an end.
#[test]
fn window_when_the_graphs_have_no_room_should_come_to_rest() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);
    let mut window = shell.open_window();

    // Act
    window.simulate_resize(size(px(250.0), px(900.0)));
    window.run_until_parked();

    // Assert
    let ruler = drawn(&mut window, "diagnostic-tools-ruler");
    assert!(ruler.size.width < px(1.0), "{ruler:?}");
}

/// Covers DIAGTOOLS-011, DIAGTOOLS-016: from top to bottom stand the information, the toolbar, the session time, the ruler, the graphs, the scroll bar, the
/// splitter and the tabs.
#[test]
fn window_when_a_session_runs_should_have_its_parts_in_order() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(200_000);
    shell.run("diagnostic-tools.toggle-memory-usage", &[]);

    // Act
    let mut window = shell.open_window();

    // Assert
    let parts = [
        "diagnostic-tools-information",
        "diagnostic-tools.zoom-in-button",
        "diagnostic-tools-session",
        "diagnostic-tools-ruler",
        "diagnostic-tools-graph-events",
        "diagnostic-tools-graph-memory",
        "diagnostic-tools-graph-processor",
        "diagnostic-tools-scroll-bar",
        "diagnostic-tools-splitter",
        "diagnostic-tools.show-summary-tab",
    ];
    let tops: Vec<_> = parts.into_iter().map(|part| drawn(&mut window, part)).collect();
    // Places between two pixels are rounded.
    assert!(tops.iter().zip(tops.iter().skip(1)).all(|(above, below)| above.bottom() <= below.top() + px(1.0)), "{tops:?}");

    // Act
    click(&mut window, "diagnostic-tools.close-information-button");

    // Assert
    assert!(window.debug_bounds("diagnostic-tools-information").is_none());
}

/// Covers DIAGTOOLS-021: a window as wide as it is drawn decides how much time is in the view.
#[test]
fn window_when_drawn_should_show_as_much_time_as_it_is_wide() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(5_000);

    // Act
    let mut window = shell.open_window();

    // Assert
    let width = f64::from(drawn(&mut window, "diagnostic-tools-ruler").size.width);
    let end = shell.collected("/view/endMilliseconds").as_f64().unwrap_or_default();
    assert!((end - width * 10_000.0 / 140.0).abs() < 2.0, "{width} {end}");
}

/// Covers DIAGTOOLS-030, DIAGTOOLS-031: dragging over a graph selects, dragging a handle moves that end, and a click without a drag selects nothing.
#[test]
fn drag_when_over_a_graph_should_select_the_stretch() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(20_000);
    let mut window = shell.open_window();
    let graph = drawn(&mut window, "diagnostic-tools-graph-memory");
    let at = |x: f32| point(graph.left() + px(x), graph.center().y);

    // Act
    drag(&mut window, at(20.0), at(20.0));

    // Assert
    assert_eq!(shell.collected("/selection"), Value::Null);

    // Act
    drag(&mut window, at(70.0), at(140.0));

    // Assert
    assert_eq!(shell.collected("/selection"), json!({ "startMilliseconds": 5_000, "endMilliseconds": 10_000 }));
    drawn(&mut window, "diagnostic-tools-cover-start");
    drawn(&mut window, "diagnostic-tools-cover-end");

    // Act
    let handle = drawn(&mut window, "diagnostic-tools-handle-end").center();
    drag(&mut window, handle, point(handle.x + px(70.0), handle.y));

    // Assert
    assert_eq!(shell.collected("/selection/startMilliseconds"), 5_000);
    assert!(shell.collected("/selection/endMilliseconds").as_f64().is_some_and(|end| (end - 15_000.0).abs() < 400.0));
}

/// Covers DIAGTOOLS-137: a click without a drag neither selects nor drops a selection nor stops the view from following.
#[test]
fn click_when_on_a_graph_should_change_nothing() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(20_000);
    let mut window = shell.open_window();

    for is_selected in [false, true] {
        if is_selected {
            shell.run("diagnostic-tools.select-time", &[("start", "5000"), ("end", "10000")]);
            window.run_until_parked();
        }
        for graph in ["diagnostic-tools-graph-memory", "diagnostic-tools-graph-processor", "diagnostic-tools-graph-events"] {
            let before = (shell.collected("/selection"), shell.collected("/view"));

            // Act
            click(&mut window, graph);

            // Assert
            assert_eq!((shell.collected("/selection"), shell.collected("/view")), before, "{graph}, selected: {is_selected}");
        }
    }
}

/// Covers DIAGTOOLS-145: a collection that is told late is marked where it happened.
#[test]
fn hover_when_over_a_collection_that_was_told_late_should_show_when_it_was() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(21_000);
    shell.collect(|tools, context| tools.add_collection(Duration::from_secs(20), 1, context));
    let mut window = shell.open_window();
    let graph = drawn(&mut window, "diagnostic-tools-graph-memory");

    // Act
    hover(&mut window, point(graph.left() + px(280.0), graph.top() + px(4.0)));

    // Assert
    assert_eq!(shell.window("/box"), json!(["Garbage collection", "Generation: 1", "Time: 20.000s"]));
}

/// Covers DIAGTOOLS-047, DIAGTOOLS-051, DIAGTOOLS-132: with the pointer over a graph a box says the time and the value there, over a collection its
/// generation, and over a bar what ended it; away from them there is none.
#[test]
fn hover_when_over_a_graph_should_show_a_box() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(20_000);
    shell.collect(|tools, context| tools.add_collection(Duration::from_secs(20), 1, context));
    shell.pause(21_000, PauseKind::Breakpoint, 20);
    shell.collect(|tools, context| tools.go_on(Resumption::Continue, context));
    let mut window = shell.open_window();
    let graph = drawn(&mut window, "diagnostic-tools-graph-memory");

    // Act
    hover(&mut window, point(graph.left() + px(140.0), graph.center().y));

    // Assert
    drawn(&mut window, "diagnostic-tools-box");
    assert_eq!(shell.window("/box"), json!(["Time: 10.000s", "Value: 100 MB"]));

    // Act
    hover(&mut window, point(graph.left() + px(280.0), graph.top() + px(4.0)));

    // Assert
    assert_eq!(shell.window("/box"), json!(["Garbage collection", "Generation: 1", "Time: 20.000s"]));

    // Act
    let track = drawn(&mut window, "diagnostic-tools-graph-events");
    hover(&mut window, point(track.left() + px(100.0), track.center().y));

    // Assert
    assert_eq!(shell.window("/box"), json!(["Breakpoint", "Orders.cs line 20", "Time: 0.00 seconds", "Duration: 21,000 milliseconds elapsed"]));

    // Act
    hover(&mut window, point(px(5.0), px(5.0)));

    // Assert
    assert_eq!(shell.window("/box"), Value::Null);
}

/// Covers DIAGTOOLS-052: a click on a bar selects its stretch.
#[test]
fn click_when_on_a_bar_should_select_its_stretch() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(4_000);
    shell.pause(5_000, PauseKind::Requested, 20);
    shell.collect(|tools, context| tools.go_on(Resumption::Continue, context));
    let mut window = shell.open_window();
    let track = drawn(&mut window, "diagnostic-tools-graph-events");
    let place = point(track.left() + px(30.0), track.center().y);

    // Act
    drag(&mut window, place, place);

    // Assert
    assert_eq!(shell.collected("/selection"), json!({ "startMilliseconds": 0, "endMilliseconds": 5_000 }));
}

/// Covers DIAGTOOLS-040, DIAGTOOLS-011: a click on a heading folds its graph, and the splitter shares the height.
#[test]
fn click_when_on_a_heading_should_fold_the_graph() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(4_000);
    let mut window = shell.open_window();

    // Act
    click(&mut window, "diagnostic-tools-heading-memory");

    // Assert
    assert!(window.debug_bounds("diagnostic-tools-graph-memory").is_none());
    assert_eq!(shell.window("/graphs/1/isFolded"), true);

    // Act
    let splitter = drawn(&mut window, "diagnostic-tools-splitter");
    drag(&mut window, splitter.center(), point(splitter.center().x, splitter.center().y - px(100.0)));

    // Assert
    assert!(drawn(&mut window, "diagnostic-tools-splitter").top() < splitter.top());
}

/// Covers DIAGTOOLS-025: a press beside the thumb of the scroll bar scrolls there by a page, and dragging the thumb to the end follows again.
#[test]
fn scroll_bar_when_used_should_scroll_the_view() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(200_000);
    let mut window = shell.open_window();
    let bar = drawn(&mut window, "diagnostic-tools-scroll-bar");
    let before = shell.collected("/view/startMilliseconds").as_f64();

    // Act
    let beside = point(drawn(&mut window, "diagnostic-tools-scroll-arrow-left").right() + px(2.0), bar.center().y);
    drag(&mut window, beside, beside);

    // Assert
    assert!(shell.collected("/view/startMilliseconds").as_f64() < before);
    assert_eq!(shell.collected("/view/isFollowing"), false);

    // Act
    let thumb = drawn(&mut window, "diagnostic-tools-scroll-thumb").center();
    drag(&mut window, thumb, point(bar.right() + px(50.0), thumb.y));

    // Assert
    assert_eq!(shell.collected("/view/isFollowing"), true);
}

/// Covers DIAGTOOLS-025, SCROLLBAR-010 and SCROLLBAR-011: an arrow scrolls the view by much less than a press beside the thumb, there and back.
#[test]
fn scroll_bar_when_an_arrow_is_clicked_should_scroll_the_view_by_a_little() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(200_000);
    let mut window = shell.open_window();
    let start = |read: &DiagnosticShell| read.collected("/view/startMilliseconds").as_f64().expect("the view begins somewhere");
    // A view that goes along with the session can begin behind the last place that the scroll bar goes to.
    shell.run("diagnostic-tools.scroll-to", &[("start", "100000")]);
    window.run_until_parked();
    let beside = drawn(&mut window, "diagnostic-tools-scroll-arrow-left").center() + point(px(20.0), px(0.0));

    // Act
    let at_first = start(&shell);
    click(&mut window, "diagnostic-tools-scroll-arrow-left");
    let after_an_arrow = start(&shell);
    click(&mut window, "diagnostic-tools-scroll-arrow-right");
    let back = start(&shell);
    drag(&mut window, beside, beside);
    let after_a_page = start(&shell);

    // Assert
    assert!(after_an_arrow < at_first && (back - at_first).abs() <= 1.0, "{at_first}, {after_an_arrow}, {back}");
    assert!((at_first - after_an_arrow) * 5.0 < at_first - after_a_page, "{at_first}, {after_an_arrow}, {after_a_page}");
}

/// Covers DIAGTOOLS-013, DIAGTOOLS-028, DIAGTOOLS-074: the gear, a right-click on a graph and Filter open their menus.
#[test]
fn menus_when_asked_for_should_open() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(4_000);
    let mut window = shell.open_window();

    // Act
    click(&mut window, "diagnostic-tools.open-tools-menu-button");

    // Assert
    assert_eq!(shell.window("/openMenu/kind"), "tools");
    assert_eq!(shell.window("/openMenu/rows").as_array().map(Vec::len), Some(5));

    // Act
    window.simulate_keystrokes("escape");
    let graph = drawn(&mut window, "diagnostic-tools-graph-memory").center();
    window.simulate_mouse_down(graph, gpui::MouseButton::Right, gpui::Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(shell.window("/openMenu/kind"), "graphs");
    assert_eq!(shell.window("/openMenu/rows").as_array().map(Vec::len), Some(4));

    // Act
    window.simulate_keystrokes("escape");
    shell.run("diagnostic-tools.show-events", &[]);
    window.run_until_parked();
    click(&mut window, "diagnostic-tools.open-filter-menu-button");

    // Assert
    assert_eq!(shell.window("/openMenu/kind"), "filter");
}

/// Covers DIAGTOOLS-060, DIAGTOOLS-072, DIAGTOOLS-075: the link of Summary opens Events, a selected pause gets a row with its link below it, and what is
/// typed into the box is searched for until Esc empties it.
#[test]
fn events_tab_when_used_should_select_and_search() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);
    shell.pause(2_000, PauseKind::Breakpoint, 20);
    let mut window = shell.open_window();

    // Act
    click(&mut window, "diagnostic-tools.show-events-link");
    let before = window.debug_bounds("diagnostic-events-row-1");
    click(&mut window, "diagnostic-events-row-0");

    // Assert
    assert_eq!(shell.window("/selectedTab"), "events");
    assert!(before.is_none());
    assert!(window.debug_bounds("diagnostic-events-row-1").is_some());
    assert_eq!(shell.part("debug.diagnostic-events", 0, 1).pointer("/events/0/isSelected"), Some(&json!(true)));

    // Act
    click(&mut window, "diagnostic-tools.search-events-button");
    window.simulate_input("nowhere");
    window.run_until_parked();

    // Assert
    assert_eq!(shell.events(), Vec::<String>::new());

    // Act
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    assert_eq!(shell.events().len(), 1);
}

/// Covers DIAGTOOLS-072: the arrow keys go from event to event past the row with the link, Enter opens the source at the line of the event, and so does a
/// click on the link.
#[test]
fn events_when_used_with_the_keys_should_skip_the_link_and_go_to_the_source() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);
    for (time, line) in [(2_000, 20), (3_000, 30), (4_000, 40)] {
        shell.pause(time, PauseKind::Step, line);
        shell.collect(|tools, context| tools.go_on(Resumption::Continue, context));
    }
    shell.run("diagnostic-tools.show-events", &[]);
    let mut window = shell.open_window();
    let selected = |opened: &DiagnosticShell| {
        let rows = opened.part("debug.diagnostic-events", 0, 10);
        (0..3).find(|row| rows.pointer(&format!("/events/{row}/isSelected")) == Some(&json!(true)))
    };

    // Act
    click(&mut window, "diagnostic-events-row-0");
    window.simulate_keystrokes("down");
    window.run_until_parked();

    // Assert
    assert_eq!((selected(&shell), shell.opened_line()), (Some(1), None));

    // Act
    window.simulate_keystrokes("down");
    window.simulate_keystrokes("up");
    window.simulate_keystrokes("enter");
    window.run_until_parked();

    // Assert
    assert_eq!((selected(&shell), shell.opened_line()), (Some(1), Some(30)));

    // Act
    click(&mut window, "diagnostic-events-row-0");
    click(&mut window, "diagnostic-events-row-1");

    // Assert
    assert_eq!((selected(&shell), shell.opened_line()), (Some(0), Some(20)));
}

/// Covers DIAGTOOLS-041: the legend has its names where they have room, and only the marks in a narrow window.
#[test]
fn legend_when_the_window_is_narrow_should_have_no_names() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);
    let mut window = shell.open_window();
    let before = window.debug_bounds("diagnostic-tools-legend-names");

    // Act
    window.simulate_resize(size(px(700.0), px(900.0)));
    window.run_until_parked();

    // Assert
    assert!(before.is_some());
    assert!(window.debug_bounds("diagnostic-tools-legend-names").is_none());
    drawn(&mut window, "diagnostic-tools-graph-memory");
}

/// Covers SCROLLBAR-001 and SCROLLBAR-006: Summary has a scroll bar with an arrow at each end in a window that is too low for it, and none in a high one.
#[test]
fn summary_when_the_window_is_too_low_should_have_a_scroll_bar_with_arrows() {
    // Arrange
    let mut shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(5_000);
    let mut window = shell.open_window();
    let parts = ["diagnostic-tools-summary-scroll-arrow-up", "diagnostic-tools-summary-scroll-thumb", "diagnostic-tools-summary-scroll-arrow-down"];
    let mut drawn_at = |height: f32| {
        window.simulate_resize(size(px(2_000.0), px(height)));
        window.run_until_parked();
        parts.map(|part| window.debug_bounds(part).is_some())
    };

    // Act
    let (high, low) = (drawn_at(2_400.0), drawn_at(400.0));

    // Assert
    assert_eq!((high, low), ([false; 3], [true; 3]));
}
