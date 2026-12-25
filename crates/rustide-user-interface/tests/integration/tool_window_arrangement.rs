//! Integration tests for [`ToolWindowArrangement`]: what a feature that switches to an arrangement of its own finds, what the user finds afterwards and after a
//! restart, and what happens to the focus, a drag and an open menu (DOCK-064 with DOCK-036, DOCK-044, DOCK-050, DOCK-052, DEBUGRUN-003, ADR 0008).

use std::{cmp::Ordering, fs};

use gpui::{App, Entity, TestAppContext, point, px};
use rustide_user_interface::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, DOCK_TOOL_WINDOW, DockSide, DockingService, FLOAT, POSITION_MENU, RESET_WINDOW_LAYOUT, SHOW_TOOL_WINDOW,
    ToolWindowArrangement, ToolWindowId, ToolWindowInUse,
};
use serde_json::{Value, json};

use crate::{
    auto_hidden_windows::{FIRST, GroupShell},
    file_command_shell,
    focus_after_closing::{FocusShell, Holder},
    layout_shell::{BROKEN_FILE, ERRORS, EXPLORER, FILE, FINDER, HISTORY, LayoutShell, OUTPUT, Tool, USUAL, file_in},
    window_layout::{draw, float},
};

/// The arrangement of the tests. One of the windows that it names does not exist.
const DEBUGGING: ToolWindowArrangement = ToolWindowArrangement { name: "debugging", opens: &[OUTPUT.id, ToolWindowId::new("not-built-yet")] };

/// Another arrangement, which names no window.
const COMPARING: ToolWindowArrangement = ToolWindowArrangement { name: "comparing", opens: &[] };

/// The section of the file with the arrangements.
const SECTION: &str = "toolWindowArrangements";

/// Does something with the focus shell before or during an arrangement.
type Step = fn(&mut FocusShell);

/// A drag of something in the main window, with its description.
type DragCase = (&'static str, fn(&mut GroupShell));

/// Lets a feature switch to `arrangement`.
pub(crate) fn begin(docking: &Entity<DockingService>, arrangement: ToolWindowArrangement, app: &mut App) {
    docking.update(app, |service, context| service.use_arrangement(arrangement, context));
}

/// Lets a feature switch back from `arrangement`.
pub(crate) fn end(docking: &Entity<DockingService>, arrangement: ToolWindowArrangement, app: &mut App) {
    docking.update(app, |service, context| service.leave_arrangement(arrangement, context));
}

/// Switches `shell` to [`DEBUGGING`], or back when it is not to be `in_force`.
fn switch(shell: &LayoutShell, in_force: bool) {
    shell.context.update(|app| if in_force { begin(&shell.docking, DEBUGGING, app) } else { end(&shell.docking, DEBUGGING, app) });
    shell.context.run_until_parked();
}

/// Switches the focus shell to [`DEBUGGING`], or back when it is not to be `in_force`.
fn switch_focused(focus_shell: &mut FocusShell, in_force: bool) {
    let docking = focus_shell.shell.docking.clone();
    focus_shell.shell.context.update(|app| if in_force { begin(&docking, DEBUGGING, app) } else { end(&docking, DEBUGGING, app) });
    focus_shell.window.run_until_parked();
}

/// Returns the name of the arrangement in force, as agents read it.
fn in_force(shell: &LayoutShell) -> Value {
    shell.context.read(|app| shell.docking.read(app).to_json()).get("arrangement").cloned().unwrap_or_else(|| json!("no such entry"))
}

/// Returns whether each of `tools` is open.
fn are_open<const COUNT: usize>(shell: &LayoutShell, tools: [Tool; COUNT]) -> [bool; COUNT] {
    tools.map(|tool| shell.place_of(tool).is_some_and(|place| place.is_open))
}

/// Changes several things of the arrangement in force: what is closed, docked, floating and hidden. The user works in the finder at last, which is closed in
/// the others, so that no switch brings a tool window into view for them.
fn change_everything(shell: &LayoutShell) {
    shell.run(DOCK_TOOL_WINDOW, OUTPUT, &[("target", "edge:left")]);
    shell.run(CLOSE_TOOL_WINDOW, EXPLORER, &[]);
    float(shell, FINDER, 420);
    shell.run(AUTO_HIDE, ERRORS, &[]);
    shell.run(SHOW_TOOL_WINDOW, FINDER, &[]);
}

/// Covers DOCK-064 and DEBUGRUN-003: the first time everything is as it was, and the window that the feature names is open behind the tab in view. One that is
/// not there is not made up. The state names the arrangement.
#[test]
fn use_arrangement_when_it_is_used_for_the_first_time_should_begin_with_what_there_is_and_the_named_windows() {
    // Arrange
    let shell = LayoutShell::start(None, &USUAL).expect("the commands are new");
    shell.run(DOCK_TOOL_WINDOW, EXPLORER, &[("target", "edge:left")]);
    float(&shell, FINDER, 420);
    let with_output = shell.layout();
    shell.run(CLOSE_TOOL_WINDOW, OUTPUT, &[]);
    let (before, named_before) = (shell.layout(), in_force(&shell));

    // Act
    switch(&shell, true);
    let (during, named_during) = (shell.layout(), in_force(&shell));
    switch(&shell, false);

    // Assert
    assert_ne!(before, with_output);
    assert_eq!(during, with_output, "the output is there again behind the errors, and nothing else is different");
    assert_eq!((shell.layout(), in_force(&shell)), (before, Value::Null));
    assert_eq!((named_before, named_during), (Value::Null, json!("debugging")));
}

/// Covers DOCK-064: what is changed in one arrangement changes no other one, and is there again when that one is.
#[test]
fn use_arrangement_when_it_is_used_again_should_have_what_the_user_left_in_it() {
    // Arrange
    let shell = LayoutShell::start(None, &USUAL).expect("the commands are new");
    let at_first = shell.layout();
    switch(&shell, true);
    change_everything(&shell);
    let changed = shell.layout();

    // Act
    switch(&shell, false);
    let usual = shell.layout();
    shell.run(CLOSE_TOOL_WINDOW, ERRORS, &[]);
    let usual_changed = shell.layout();
    switch(&shell, true);
    let again = shell.layout();
    switch(&shell, false);

    // Assert
    assert_ne!(changed, at_first);
    assert_eq!((usual, again), (at_first, changed));
    assert_eq!(shell.layout(), usual_changed);
}

/// Covers DOCK-064: one arrangement is in force at a time. Asking for the one that is, or leaving one that is not, changes nothing.
#[test]
fn use_arrangement_when_another_one_is_in_force_should_keep_all_of_them_apart() {
    // Arrange
    let shell = LayoutShell::start(None, &USUAL).expect("the commands are new");
    let usual = shell.layout();
    let change = |action: fn(&Entity<DockingService>, ToolWindowArrangement, &mut App), arrangement| {
        shell.context.update(|app| action(&shell.docking, arrangement, app));
        (in_force(&shell), shell.layout())
    };

    // Act
    let left_too_early = change(end, DEBUGGING);
    change(begin, DEBUGGING);
    shell.run(CLOSE_TOOL_WINDOW, EXPLORER, &[]);
    let debugging = shell.layout();
    let used_twice = change(begin, DEBUGGING);
    change(begin, COMPARING);
    shell.run(CLOSE_TOOL_WINDOW, ERRORS, &[]);
    let comparing = shell.layout();
    let other_left = change(end, DEBUGGING);
    let back = change(begin, DEBUGGING);
    let after = change(end, DEBUGGING);

    // Assert
    assert_eq!(left_too_early, (Value::Null, usual.clone()));
    assert_eq!(used_twice, (json!("debugging"), debugging.clone()));
    assert_eq!(other_left, (json!("comparing"), comparing));
    assert_eq!((back, after), ((json!("debugging"), debugging), (Value::Null, usual)));
}

/// Covers DOCK-064 with DOCK-036: only the arrangement in force is put back. The one of a feature has the windows then that the feature names, also when they
/// are closed by default.
#[test]
fn reset_window_layout_when_there_are_two_arrangements_should_put_back_the_one_in_force() {
    for resets_debugging in [true, false] {
        // Arrange
        let finding = ToolWindowArrangement { name: "finding", opens: &[FINDER.id] };
        let shell = LayoutShell::start(None, &USUAL).expect("the commands are new");
        let default = shell.layout();
        shell.run(DOCK_TOOL_WINDOW, EXPLORER, &[("target", "edge:left")]);
        let usual = shell.layout();
        shell.context.update(|app| begin(&shell.docking, finding, app));
        change_everything(&shell);
        let changed = shell.layout();
        if !resets_debugging {
            shell.context.update(|app| end(&shell.docking, finding, app));
        }

        // Act
        shell.run_alone(RESET_WINDOW_LAYOUT);

        // Assert
        if resets_debugging {
            let sides = [EXPLORER, OUTPUT].map(|tool| shell.place_of(tool).and_then(|place| place.side));
            assert_eq!(are_open(&shell, USUAL), [true; 4], "the finder is named, so it is open");
            assert_eq!(sides, [Some(DockSide::Right), Some(DockSide::Bottom)]);
            shell.context.update(|app| end(&shell.docking, finding, app));
            assert_eq!(shell.layout(), usual, "the usual one stays as it was");
        } else {
            assert_eq!(shell.layout(), default);
            shell.context.update(|app| begin(&shell.docking, finding, app));
            assert_eq!(shell.layout(), changed, "the one of the feature stays as it was");
        }
    }
}

/// Covers DOCK-064 with DOCK-035: both arrangements are there after a restart, which shows the usual one, also when Rustide ended while the other one was in
/// force.
#[test]
fn start_when_there_were_two_arrangements_should_have_both_and_show_the_usual_one() {
    for ends_in_force in [true, false] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let first = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        first.run(DOCK_TOOL_WINDOW, EXPLORER, &[("target", "edge:left")]);
        let usual = first.layout();
        switch(&first, true);
        change_everything(&first);
        let changed = first.layout();
        if !ends_in_force {
            switch(&first, false);
        }
        first.settle();

        // Act
        let second = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");

        // Assert
        let case = format!("ended while it was in force: {ends_in_force}");
        assert_eq!((second.layout(), in_force(&second)), (usual, Value::Null), "{case}");
        switch(&second, true);
        assert_eq!(second.layout(), changed, "{case}");
    }
}

/// Covers DOCK-064 with ADR 0008: a file of an earlier Rustide has no arrangements. It is used as it is, and gets the section when there is one.
#[test]
fn start_when_the_file_has_no_arrangements_should_use_it_and_add_them_later() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let old = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    old.run(DOCK_TOOL_WINDOW, EXPLORER, &[("target", "edge:left")]);
    old.settle();
    let file_before = file_in(folder.path());

    // Act
    let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    let at_first = shell.layout();
    switch(&shell, true);
    shell.run(CLOSE_TOOL_WINDOW, EXPLORER, &[]);
    shell.settle();

    // Assert
    let file = file_in(folder.path());
    assert_eq!((file_before.get("toolWindows").is_some(), file_before.get(SECTION)), (true, None), "without a feature that uses one there is no section");
    assert_eq!(at_first, old.layout());
    assert_eq!((file.get("format"), file.get("toolWindows")), (file_before.get("format"), file_before.get("toolWindows")));
    assert_eq!(file[SECTION]["debugging"]["closed"], json!(["explorer", "finder"]));
}

/// Covers DOCK-064 with DOCK-052: an arrangement that cannot be sets the whole file aside, as every other impossible part does.
#[test]
fn start_when_an_arrangement_is_impossible_should_set_the_file_aside_and_have_the_default_one() {
    // Arrange
    let default = LayoutShell::start(None, &USUAL).expect("the commands are new").layout();
    let at_the_left = json!({ "kind": "group", "windows": ["explorer"] });
    let children = json!([{ "share": 0.3, "node": at_the_left }, { "share": 0.7, "node": { "kind": "documents" } }]);
    let usual = json!({ "docked": { "kind": "split", "axis": "row", "children": children } });
    let cases = [
        ("no object", json!(7)),
        ("a list", json!([usual])),
        ("an arrangement that is nothing", json!({ "debugging": null })),
        ("no document area", json!({ "debugging": { "docked": at_the_left } })),
        ("one of two", json!({ "comparing": usual, "debugging": { "docked": { "kind": "carousel" } } })),
    ];

    for (case, arrangements) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let content = json!({ "format": 1, "toolWindows": usual, SECTION: arrangements });
        fs::write(folder.path().join(FILE), content.to_string()).expect("the file can be written");

        // Act
        let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");

        // Assert
        let kept_aside = fs::read(folder.path().join(BROKEN_FILE)).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        assert_eq!(shell.layout(), default, "case: {case}");
        assert_eq!((file_in(folder.path()), kept_aside), (Value::Null, Some(content)), "case: {case}");
        switch(&shell, true);
        assert_eq!(shell.layout(), default, "case: {case}: the arrangement begins anew");
    }
}

/// Covers DOCK-064 with ADR 0008: the arrangement of a feature that is not there stays in the file when another one changes.
#[test]
fn run_when_the_file_has_an_arrangement_that_nobody_uses_should_keep_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    first.context.update(|app| begin(&first.docking, COMPARING, app));
    change_everything(&first);
    first.settle();
    let kept = file_in(folder.path())[SECTION]["comparing"].clone();

    // Act
    let second = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    switch(&second, true);
    second.run(CLOSE_TOOL_WINDOW, ERRORS, &[]);
    second.settle();

    // Assert
    let arrangements = file_in(folder.path())[SECTION].clone();
    assert!(kept.is_object(), "{kept}");
    assert_eq!(arrangements["comparing"], kept);
    assert_eq!(arrangements["debugging"]["closed"], json!(["errors", "finder"]));
}

/// Covers DOCK-064 with DOCK-049: only a different content is a change, so a switch to an arrangement that the file has, and back, writes nothing.
#[test]
fn use_arrangement_when_nothing_is_different_afterwards_should_write_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    switch(&first, true);
    change_everything(&first);
    first.settle();
    let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    let was_there = fs::remove_file(folder.path().join(FILE)).is_ok();

    // Act
    switch(&shell, true);
    shell.settle();
    switch(&shell, false);
    shell.settle();

    // Assert
    assert!(was_there);
    assert!(!folder.path().join(FILE).exists());
}

/// Covers DOCK-064 with DOCK-050: a window that is new since the arrangement was kept takes no room away in it.
#[test]
fn use_arrangement_when_a_window_is_new_since_it_was_kept_should_hide_it_at_its_edge() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let old = LayoutShell::open(folder.path(), &[EXPLORER, ERRORS]).expect("the commands are new");
    switch(&old, true);
    old.run(DOCK_TOOL_WINDOW, EXPLORER, &[("target", "edge:left")]);
    let panes = old.panes();
    old.settle();
    let new = LayoutShell::open(folder.path(), &[EXPLORER, ERRORS, HISTORY]).expect("the commands are new");

    // Act
    switch(&new, true);

    // Assert
    let place = new.place_of(HISTORY).expect("the new window is somewhere");
    assert_eq!((place.is_open, place.is_auto_hidden, place.side), (true, true, Some(DockSide::Left)));
    assert_eq!(new.panes(), panes);
}

/// Covers DOCK-064, DEBUGRUN-003 and DIAGTOOLS-002: a window that the feature names since a newer version opens in an arrangement that was kept before, and
/// once the user has closed it there it stays closed.
#[test]
fn use_arrangement_when_the_feature_names_a_window_since_it_was_kept_should_open_it_until_it_is_closed() {
    // Arrange
    let newer = ToolWindowArrangement { name: DEBUGGING.name, opens: &[OUTPUT.id, HISTORY.id] };
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let old = LayoutShell::open(folder.path(), &[EXPLORER, ERRORS]).expect("the commands are new");
    switch(&old, true);
    old.run(CLOSE_TOOL_WINDOW, EXPLORER, &[]);
    old.settle();
    let new = LayoutShell::open(folder.path(), &[EXPLORER, ERRORS, HISTORY]).expect("the commands are new");

    // Act
    new.context.update(|app| begin(&new.docking, newer, app));
    let at_first = new.place_of(HISTORY).expect("the new window is somewhere");
    let is_explorer_open = are_open(&new, [EXPLORER]);
    new.run(CLOSE_TOOL_WINDOW, HISTORY, &[]);
    new.context.update(|app| end(&new.docking, newer, app));
    new.context.update(|app| begin(&new.docking, newer, app));
    let closed = are_open(&new, [HISTORY]);
    new.settle();
    let later = LayoutShell::open(folder.path(), &[EXPLORER, ERRORS, HISTORY]).expect("the commands are new");
    later.context.update(|app| begin(&later.docking, newer, app));

    // Assert
    assert_eq!((at_first.is_open, at_first.is_auto_hidden, at_first.side), (true, false, Some(DockSide::Left)));
    assert_eq!(is_explorer_open, [false], "what the user closed stays closed");
    assert_eq!((closed, are_open(&later, [HISTORY])), ([false], [false]));
}

/// Covers DOCK-064: a window that floats in one arrangement only has a window of the operating system only there. One that floats at the same place in both
/// keeps its window, and one that floats elsewhere is at the place that it has in each.
#[test]
fn use_arrangement_when_windows_float_should_open_and_close_only_what_is_different() {
    // Arrange
    let mut shell = LayoutShell::start(None, &USUAL).expect("the commands are new");
    float(&shell, FINDER, 420);
    let at_first = draw(&mut shell);
    let left_edges = |shown: &mut LayoutShell| {
        let main = shown.context.windows().into_iter().next();
        let mut edges: Vec<_> = Vec::new();
        for handle in shown.context.windows().into_iter().filter(|handle| Some(*handle) != main) {
            edges.push((handle, handle.update(&mut shown.context, |_, window, _| window.bounds().origin.x).ok()));
        }
        edges
    };
    let finder = *at_first.first().expect("the finder floats");

    // Act
    switch(&shell, true);
    let same_place = left_edges(&mut shell);
    float(&shell, EXPLORER, 500);
    let with_explorer = left_edges(&mut shell);
    switch(&shell, false);
    let usual = left_edges(&mut shell);
    float(&shell, FINDER, 300);
    switch(&shell, true);
    let other_places = left_edges(&mut shell);

    // Assert
    assert_eq!(same_place, [(finder, Some(px(420.0)))], "the window of the finder stays");
    assert_eq!((with_explorer.len(), with_explorer.contains(&(finder, Some(px(420.0))))), (2, true));
    assert_eq!(usual, [(finder, Some(px(420.0)))], "the window of the explorer is gone, and that of the finder stays");
    let mut edges: Vec<_> = other_places.iter().map(|(_, left)| *left).collect();
    edges.sort_by(|one, other| one.partial_cmp(other).unwrap_or(Ordering::Equal));
    assert_eq!(edges, [Some(px(420.0)), Some(px(500.0))], "both are where they are in this arrangement");
}

/// Covers DOCK-064 and DEBUGRUN-003: documents stay as they are, and a user who works in one goes on there, also when a floating window opens for the
/// arrangement whose tool window had the focus last.
#[test]
fn use_arrangement_when_the_user_works_in_a_document_should_leave_the_documents_and_the_focus() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    let first = focus_shell.shell.open("first.txt");
    let _second = focus_shell.shell.open("second.txt");
    switch_focused(&mut focus_shell, true);
    focus_shell.run_for(SHOW_TOOL_WINDOW, file_command_shell::EXPLORER);
    focus_shell.run_for(FLOAT, file_command_shell::EXPLORER);
    switch_focused(&mut focus_shell, false);
    focus_shell.shell.show(file_command_shell::EXPLORER);
    focus_shell.shell.open("first.txt");
    let main_window = focus_shell.window.update(|window, _| window.window_handle());
    let tabs = focus_shell.shell.tabs();

    for is_in_force in [true, false] {
        // Act
        switch_focused(&mut focus_shell, is_in_force);

        // Assert
        let floats = focus_shell.shell.context.windows().len() == 2;
        assert_eq!(floats, is_in_force, "the explorer floats in the arrangement only");
        assert_eq!(focus_shell.shell.tabs(), tabs, "in force: {is_in_force}");
        assert_eq!(focus_shell.shell.context.update(|app| app.active_window()), Some(main_window), "in force: {is_in_force}");
        focus_shell.check(Some(&first), &format!("in force: {is_in_force}"));
    }
}

/// Covers DOCK-064: the focus stays in a tool window that is open in both arrangements. Where it cannot be seen in the other one, it comes into view.
#[test]
fn use_arrangement_when_the_window_with_the_focus_is_open_in_both_should_keep_the_focus_there() {
    let explorer = file_command_shell::EXPLORER;
    let cases: [(&str, Step); 4] = [
        ("at the same place", |_| {}),
        ("at another edge", |focus_shell| {
            focus_shell.shell.run(DOCK_TOOL_WINDOW.as_str(), &[("toolWindow", "explorer"), ("target", "edge:left")]);
        }),
        ("hidden at an edge", |focus_shell| focus_shell.run_for(AUTO_HIDE, file_command_shell::EXPLORER)),
        ("behind another tab", |focus_shell| {
            let docking = focus_shell.shell.docking.clone();
            let group = focus_shell.shell.context.read(|app| docking.read(app).layout().group_of(file_command_shell::EXPLORER).map_or(0, |group| group.id.0));
            let target = format!("group:{group}:center");
            focus_shell.shell.run(DOCK_TOOL_WINDOW.as_str(), &[("toolWindow", "output"), ("target", &target)]);
        }),
    ];
    for (case, arrange) in cases {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        focus_shell.shell.open("first.txt");
        switch_focused(&mut focus_shell, true);
        arrange(&mut focus_shell);
        switch_focused(&mut focus_shell, false);
        focus_shell.shell.show(explorer);

        // Act
        switch_focused(&mut focus_shell, true);
        let during = (focus_shell.holder(), focus_shell.window.debug_bounds(explorer.as_str()).is_some());
        switch_focused(&mut focus_shell, false);

        // Assert
        assert_eq!(during, (Holder::ToolWindow(explorer), true), "case: {case}");
        assert_eq!(focus_shell.holder(), Holder::ToolWindow(explorer), "case: {case}: back again");
    }
}

/// Covers DOCK-064 with DOCK-044: a tool window that is not open in the other arrangement gives the focus to the active document, also when its list was open.
#[test]
fn use_arrangement_when_the_window_with_the_focus_is_closed_there_should_give_it_to_the_document() {
    let explorer = file_command_shell::EXPLORER;
    let cases: [(&str, Step); 2] = [("its content", |_| {}), ("its open menu", |focus_shell| focus_shell.run_for(POSITION_MENU, file_command_shell::EXPLORER))];
    for (case, work) in cases {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        let document = focus_shell.shell.open("first.txt");
        switch_focused(&mut focus_shell, true);
        focus_shell.run_for(CLOSE_TOOL_WINDOW, explorer);
        switch_focused(&mut focus_shell, false);
        focus_shell.shell.show(explorer);
        work(&mut focus_shell);

        // Act
        switch_focused(&mut focus_shell, true);

        // Assert
        assert!(!focus_shell.is_open(explorer), "case: {case}");
        assert!(focus_shell.window.debug_bounds("menu-0").is_none(), "case: {case}: the menu is still open");
        focus_shell.check(Some(&document), case);
    }
}

/// Covers DOCK-064: a tool window that floats in one of the arrangements only keeps the focus, in the window of the operating system where it is then.
#[test]
fn use_arrangement_when_the_window_with_the_focus_floats_in_one_only_should_move_the_focus_with_it() {
    // Arrange
    let explorer = file_command_shell::EXPLORER;
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.shell.open("first.txt");
    let main_window = focus_shell.window.update(|window, _| window.window_handle());
    switch_focused(&mut focus_shell, true);
    focus_shell.shell.show(explorer);
    focus_shell.run_for(FLOAT, explorer);
    switch_focused(&mut focus_shell, false);
    focus_shell.shell.show(explorer);
    let focus_handle = focus_shell.shell.explorer_focus();

    // Act
    switch_focused(&mut focus_shell, true);
    let floating = focus_shell.shell.context.windows().into_iter().find(|handle| *handle != main_window).expect("the explorer floats");
    let has_focus = floating.update(&mut focus_shell.shell.context, |_, window, _| {
        // The system does this with a window that opens with the keys.
        window.activate_window();
        focus_handle.is_focused(window)
    });
    focus_shell.window.run_until_parked();
    let in_use = focus_shell.shell.context.read(ToolWindowInUse::current);
    let active_during = focus_shell.shell.docking.read_with(&focus_shell.shell.context, |service, _| service.active());
    switch_focused(&mut focus_shell, false);

    // Assert
    assert_eq!((has_focus.ok(), active_during, in_use), (Some(true), Some(explorer), Some(explorer)));
    assert_eq!(focus_shell.shell.context.windows(), [main_window]);
    assert_eq!(focus_shell.shell.context.update(|app| app.active_window()), Some(main_window));
    assert_eq!(focus_shell.holder(), Holder::ToolWindow(explorer));
}

/// Covers DOCK-064: an open window position menu closes with the switch, and the focus is back in the tool window.
#[test]
fn use_arrangement_when_a_position_menu_is_open_should_close_it() {
    // Arrange
    let explorer = file_command_shell::EXPLORER;
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.shell.show(explorer);
    focus_shell.run_for(POSITION_MENU, explorer);
    let was_open = focus_shell.window.debug_bounds("menu-0").is_some();

    // Act
    switch_focused(&mut focus_shell, true);

    // Assert
    assert_eq!((was_open, focus_shell.window.debug_bounds("menu-0").is_some()), (true, false));
    assert_eq!(focus_shell.holder(), Holder::ToolWindow(explorer));
}

/// Covers DOCK-064: a drag of a docked window or of a splitter ends with the switch, and letting go afterwards changes nothing.
#[test]
fn use_arrangement_when_something_is_dragged_should_end_the_drag_without_a_change() {
    let cases: [DragCase; 2] = [
        ("a title bar", |shell| {
            let title = shell.window.debug_bounds("tool-window-title-text").map_or_default(|bounds| bounds.center());
            shell.press(title);
            shell.drag_to(point(px(30.0), px(120.0)));
            shell.drag_to(point(px(30.0), px(120.0)));
        }),
        ("a splitter", |shell| {
            let splitter = shell.window.debug_bounds("splitter-[]-0").map_or_default(|bounds| bounds.center());
            shell.press(splitter);
            shell.drag_to(point(splitter.x, splitter.y - px(60.0)));
            shell.drag_to(point(splitter.x, splitter.y - px(60.0)));
        }),
    ];
    for (case, drag) in cases {
        for is_in_force in [true, false] {
            // Arrange
            let mut context = TestAppContext::single();
            let mut shell = GroupShell::new(&mut context, DockSide::Bottom, 2).expect("the windows can be docked");
            let docking = shell.docking.clone();
            let switch = |shown: &mut GroupShell, is_used: bool| {
                shown.window.update(|_, app| if is_used { begin(&docking, DEBUGGING, app) } else { end(&docking, DEBUGGING, app) });
                shown.window.run_until_parked();
            };
            if !is_in_force {
                switch(&mut shell, true);
            }
            drag(&mut shell);
            let parts = ["dock-target-edge:left", "splitter-line"];
            let was_dragging = parts.iter().any(|part| shell.window.debug_bounds(part).is_some());

            // Act
            switch(&mut shell, is_in_force);
            let before = shell.docking_state();
            let is_dragging = parts.iter().any(|part| shell.window.debug_bounds(part).is_some());
            shell.release(point(px(30.0), px(120.0)));

            // Assert
            assert_eq!((was_dragging, is_dragging), (true, false), "case: {case}, in force: {is_in_force}");
            assert_eq!(shell.docking_state(), before, "case: {case}, in force: {is_in_force}: letting go changed something");
            assert!(shell.contents().iter().any(|(id, _)| *id == FIRST), "case: {case}, in force: {is_in_force}");
        }
    }
}
