//! Integration tests for [`WindowLayout`]: where the tool windows are after a restart (DOCK-035, DOCK-036, DOCK-049 to DOCK-054, ADR 0008). Every file is in a
//! temporary folder.

use std::{cell::Cell, fs, io, path::Path, rc::Rc, time::Duration};

use gpui::{AnyWindowHandle, AppContext as _, DisplayId, VisualContext as _, VisualTestContext, px, size};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK, DOCK_TOOL_WINDOW, DockArea, DockSide, DocumentWell, ExitProgress, FLOAT, Monitor,
    RESET_WINDOW_LAYOUT, RESIZE_PANE, RESIZE_SLID_OUT_WINDOW, SHOW_TOOL_WINDOW, SLIDE_IN, WindowLayout,
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    finishing_feature::{exit, progress},
    layout_shell::{BROKEN_FILE, CHANGES, COVERAGE, ERRORS, EXPLORER, FILE, FINDER, HISTORY, LayoutShell, OUTPUT, RESULTS, Tool, USUAL, file_in, telling},
    log_lines::LogLines,
};

/// Something that the user does to the tool windows, with its description.
type Arrangement = (&'static str, fn(&LayoutShell));

/// What the user can do to the output.
const ARRANGEMENTS_OF_THE_OUTPUT: [Arrangement; 9] = [
    ("at its first place, while another one floats", |shell| float(shell, EXPLORER, 420)),
    ("docked at the left", |shell| dock_at_left(shell, OUTPUT)),
    ("a tab in front of the explorer", |shell| {
        shell.dock_beside(OUTPUT, EXPLORER);
    }),
    ("a tab behind the explorer", |shell| {
        shell.dock_beside(OUTPUT, EXPLORER);
        shell.run(SHOW_TOOL_WINDOW, EXPLORER, &[]);
    }),
    ("hidden at the left", |shell| {
        dock_at_left(shell, OUTPUT);
        shell.run(AUTO_HIDE, OUTPUT, &[]);
    }),
    ("closed", |shell| {
        shell.run(CLOSE_TOOL_WINDOW, OUTPUT, &[]);
    }),
    ("floating", |shell| float(shell, OUTPUT, 420)),
    ("floating and closed", |shell| {
        float(shell, OUTPUT, 420);
        shell.run(CLOSE_TOOL_WINDOW, OUTPUT, &[]);
    }),
    ("floating, out of a pane of its own", |shell| {
        dock_at_left(shell, OUTPUT);
        float(shell, OUTPUT, 420);
    }),
];

/// Docks `tool` at the left of the main window.
fn dock_at_left(shell: &LayoutShell, tool: Tool) {
    shell.run(DOCK_TOOL_WINDOW, tool, &[("target", "edge:left")]);
}

/// Lets `tool` float at `x` with a size of its own.
pub(crate) fn float(shell: &LayoutShell, tool: Tool, x: i32) {
    shell.run(FLOAT, tool, &[("x", &x.to_string()), ("y", "210"), ("width", "700"), ("height", "610")]);
}

/// Returns a temporary folder in which [`USUAL`] are kept after `arrange`.
///
/// # Errors
///
/// Returns why the folder or the tool windows could not be created.
fn folder_after(arrange: impl FnOnce(&LayoutShell)) -> Result<TempDir, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let shell = LayoutShell::open(folder.path(), &USUAL).map_err(|error| error.to_string())?;
    arrange(&shell);
    shell.settle();
    Ok(folder)
}

/// Returns a temporary folder with a file that has the format 1 and `tool_windows`.
///
/// # Errors
///
/// Returns why the file could not be written.
fn folder_with(tool_windows: &Value) -> io::Result<TempDir> {
    let folder = tempfile::tempdir()?;
    fs::write(folder.path().join(FILE), json!({ "format": 1, "toolWindows": tool_windows }).to_string())?;
    Ok(folder)
}

/// Adds a section that no Rustide knows to the file in `folder`.
///
/// # Errors
///
/// Returns why the file could not be written.
fn add_unknown_section(folder: &Path) -> io::Result<()> {
    let mut sections = file_in(folder).as_object().cloned().unwrap_or_default();
    sections.insert("later".to_owned(), unknown_section());
    fs::write(folder.join(FILE), Value::Object(sections).to_string())
}

/// Returns what [`add_unknown_section`] adds.
fn unknown_section() -> Value {
    json!({ "is": [1, 2] })
}

/// Returns a docked layout with the documents and, at their right, the group `right`.
fn docked_with(right: &Value) -> Value {
    json!({ "kind": "split", "axis": "row", "children": [{ "share": 0.75, "node": { "kind": "documents" } }, { "share": 0.25, "node": right }] })
}

/// Returns a docked group with the explorer.
fn explorer_group() -> Value {
    json!({ "kind": "group", "windows": ["explorer"], "selected": "explorer" })
}

/// Returns the floating groups in the file in `folder`.
fn floating_in(folder: &Path) -> Value {
    file_in(folder).pointer("/toolWindows/floating").cloned().unwrap_or_default()
}

/// Returns the left edge of the window that `tool` floats in.
fn left_of(shell: &LayoutShell, tool: Tool) -> Option<String> {
    shell.place_of(tool).and_then(|place| place.bounds).map(|[x, ..]| x)
}

/// Draws the tool windows of `shell` in a main window. Returns the windows of the floating ones.
pub(crate) fn draw(shell: &mut LayoutShell) -> Vec<AnyWindowHandle> {
    let docking = shell.docking.clone();
    let (_area, window) =
        shell.context.add_window_view(move |window, area_context| DockArea::new(docking, area_context.new(|_| DocumentWell::new()), window, area_context));
    window.run_until_parked();
    let main = window.window_handle();
    shell.context.windows().into_iter().filter(|handle| *handle != main).collect()
}

/// Covers DOCK-035 and DOCK-049: places, order, the selected tab, sizes, and whether a window is hidden or closed.
#[test]
fn start_when_rustide_starts_again_should_have_the_tool_windows_where_they_were() {
    // Arrange
    let more: [Arrangement; 6] = [
        ("nothing at all", |_| {}),
        ("another share", |shell| {
            shell.run(RESIZE_PANE, EXPLORER, &[("split", ""), ("index", "0"), ("share", "0.6")]);
        }),
        ("the second tab in front", |shell| {
            shell.run(SHOW_TOOL_WINDOW, OUTPUT, &[]);
        }),
        ("a whole group hidden", |shell| {
            shell.run(AUTO_HIDE, ERRORS, &[]);
        }),
        ("a floating group of two, with the first in front", |shell| {
            float(shell, EXPLORER, 420);
            shell.dock_beside(OUTPUT, EXPLORER);
            shell.run(SHOW_TOOL_WINDOW, EXPLORER, &[]);
        }),
        ("everything closed", |shell| {
            for tool in [EXPLORER, ERRORS, OUTPUT] {
                shell.run(CLOSE_TOOL_WINDOW, tool, &[]);
            }
        }),
    ];

    for (case, arrange) in ARRANGEMENTS_OF_THE_OUTPUT.into_iter().chain(more) {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let first = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        arrange(&first);
        first.settle();

        // Act
        let second = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");

        // Assert
        assert_eq!(second.layout(), first.layout(), "case: {case}");
    }
}

/// Covers DOCK-049 and DOCK-077: tabs that the user has put in another order, docked or floating, are in that order after a restart.
#[test]
fn start_when_tabs_were_reordered_should_have_them_in_that_order() {
    for is_floating in [false, true] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let first = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        if is_floating {
            float(&first, EXPLORER, 420);
        }
        first.dock_beside(OUTPUT, EXPLORER);
        let before = first.place_of(OUTPUT).map(|place| place.tabs);
        let moved = if before.as_ref().and_then(|tabs| tabs.first()) == Some(&OUTPUT.id) { EXPLORER } else { OUTPUT };
        let group = first.context.read(|app| first.docking.read(app).layout().group_of(moved.id).map_or(0, |group| group.id.0));
        let outcome = first.run(DOCK_TOOL_WINDOW, moved, &[("target", &format!("group:{group}:tab:0"))]);
        first.settle();
        let reordered = first.place_of(OUTPUT).map(|place| place.tabs);

        // Act
        let second = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");

        // Assert
        assert_eq!((outcome, reordered == before), (CommandOutcome::Completed, false), "floating: {is_floating}: {before:?}");
        assert_eq!(second.place_of(OUTPUT).map(|place| place.tabs), reordered, "floating: {is_floating}");
    }
}

/// Covers DOCK-049 and DOCK-023: Dock still knows the last docked place, also of a window that is closed, or that left nothing behind there.
#[test]
fn dock_when_the_window_floated_before_the_restart_should_put_it_back_where_it_was_docked() {
    // Arrange
    let cases: [(Arrangement, DockSide, &[Tool]); 4] = [
        (("a tab", |shell| float(shell, OUTPUT, 420)), DockSide::Bottom, &[ERRORS, OUTPUT]),
        (
            ("a tab of a group where it was not at first", |shell| {
                shell.dock_beside(OUTPUT, EXPLORER);
                float(shell, OUTPUT, 420);
            }),
            DockSide::Right,
            &[EXPLORER, OUTPUT],
        ),
        (
            ("a pane of its own", |shell| {
                dock_at_left(shell, OUTPUT);
                float(shell, OUTPUT, 420);
            }),
            DockSide::Left,
            &[OUTPUT],
        ),
        (
            ("closed while it floats", |shell| {
                dock_at_left(shell, OUTPUT);
                float(shell, OUTPUT, 420);
                shell.run(CLOSE_TOOL_WINDOW, OUTPUT, &[]);
            }),
            DockSide::Left,
            &[OUTPUT],
        ),
    ];

    for ((case, arrange), side, tabs) in cases {
        let folder = folder_after(arrange).expect("the layout is kept");
        let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        shell.run(SHOW_TOOL_WINDOW, OUTPUT, &[]);
        let before = shell.place_of(OUTPUT).and_then(|place| place.side);

        // Act
        let docked = shell.run(DOCK, OUTPUT, &[]);

        // Assert
        let place = shell.place_of(OUTPUT).expect("the output is somewhere");
        assert_eq!((before, docked), (None, CommandOutcome::Completed), "case: {case}");
        assert_eq!((place.side, place.is_open, place.is_auto_hidden), (Some(side), true, false), "case: {case}");
        assert_eq!(place.tabs, tabs.iter().map(|tool| tool.id).collect::<Vec<_>>(), "case: {case}");
    }
}

/// Covers DOCK-049 with the usual case: Find and Replace was moved and closed, and is opened after the restart. One that was open is open again.
#[test]
fn show_when_a_floating_window_was_moved_before_the_restart_should_have_it_at_its_place() {
    for is_closed in [true, false] {
        // Arrange
        let folder = folder_after(|shell| {
            shell.run(SHOW_TOOL_WINDOW, FINDER, &[]);
            float(shell, FINDER, 330);
            if is_closed {
                shell.run(CLOSE_TOOL_WINDOW, FINDER, &[]);
            }
        })
        .expect("the layout is kept");
        let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        let was_open = shell.place_of(FINDER).map(|place| place.is_open);

        // Act
        let shown = shell.run(SHOW_TOOL_WINDOW, FINDER, &[]);

        // Assert
        let place = shell.place_of(FINDER).expect("the finder is somewhere");
        assert_eq!((was_open, shown), (Some(!is_closed), CommandOutcome::Completed));
        assert_eq!((place.is_open, place.bounds), (true, Some(["330", "210", "700", "610"].map(str::to_owned))));
    }
}

/// Covers DOCK-049: a docked Find and Replace that was closed comes back as the same tab.
#[test]
fn show_when_a_docked_window_was_closed_before_the_restart_should_open_it_there() {
    // Arrange
    let folder = folder_after(|shell| {
        shell.run(SHOW_TOOL_WINDOW, FINDER, &[]);
        shell.dock_beside(FINDER, EXPLORER);
        shell.run(CLOSE_TOOL_WINDOW, FINDER, &[]);
    })
    .expect("the layout is kept");
    let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    let before = shell.place_of(FINDER).map(|place| (place.is_open, place.shown));

    // Act
    shell.run(SHOW_TOOL_WINDOW, FINDER, &[]);

    // Assert
    let place = shell.place_of(FINDER).expect("the finder is somewhere");
    assert_eq!(before, Some((false, Some(EXPLORER.id))));
    assert_eq!((place.side, place.tabs, place.shown), (Some(DockSide::Right), vec![EXPLORER.id, FINDER.id], Some(FINDER.id)));
}

/// Covers DOCK-049: which window is active and which one is slid into view is not kept.
#[test]
fn start_when_a_window_was_active_and_slid_out_should_forget_that() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    first.run(AUTO_HIDE, EXPLORER, &[]);
    first.run(SHOW_TOOL_WINDOW, EXPLORER, &[]);
    first.settle();

    // Act
    let second = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");

    // Assert
    let in_use = |shell: &LayoutShell| shell.context.read(|app| (shell.docking.read(app).active(), shell.docking.read(app).slid_out()));
    assert_eq!(in_use(&first), (Some(EXPLORER.id), Some(EXPLORER.id)));
    assert_eq!(in_use(&second), (None, None));
    assert_eq!(second.place_of(EXPLORER).map(|place| place.is_auto_hidden), Some(true));
}

/// Covers DOCK-060 with DOCK-049: each window slides into view with the size that it had before the restart, also when it was docked or closed then. The file
/// has the sizes of the windows that were resized, and of no other one.
#[test]
fn start_when_windows_slid_into_view_were_resized_should_have_their_sizes() {
    let cases: [(&str, &[CommandId]); 3] = [("hidden", &[]), ("docked", &[AUTO_HIDE]), ("closed", &[CLOSE_TOOL_WINDOW])];
    for (case, afterwards) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let first = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        for (tool, size) in [(ERRORS, "389.4"), (EXPLORER, "310")] {
            first.run(AUTO_HIDE, tool, &[]);
            first.run(SHOW_TOOL_WINDOW, tool, &[]);
            let resized = first.run_with(RESIZE_SLID_OUT_WINDOW, &CommandArguments::default().with("size", size));
            assert_eq!(resized, CommandOutcome::Completed, "case: {case}");
        }
        for command in afterwards {
            first.run(*command, ERRORS, &[]);
        }
        first.settle();

        // Act
        let second = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");

        // Assert
        let size_of = |tool: Tool| {
            second.run(SHOW_TOOL_WINDOW, tool, &[]);
            if second.place_of(tool).is_some_and(|place| !place.is_auto_hidden) {
                second.run(AUTO_HIDE, tool, &[]);
                second.run(SHOW_TOOL_WINDOW, tool, &[]);
            }
            second.context.read(|app| second.docking.read(app).slid_out_size())
        };
        assert_eq!([ERRORS, EXPLORER, OUTPUT].map(size_of), [Some(389.0), Some(310.0), None], "case: {case}");
        assert_eq!(file_in(folder.path())["toolWindows"]["slidOutSizes"], json!({ "errors": { "height": 389 }, "explorer": { "width": 310 } }), "case: {case}");
    }
}

/// Covers DOCK-060 with DOCK-050: the size of a window that does not exist any more stays in the file, as its place does.
#[test]
fn start_when_a_resized_window_is_gone_for_a_while_should_have_its_size_back() {
    // Arrange
    let hidden = json!({ "kind": "group", "windows": ["explorer", "changes"], "isAutoHidden": true });
    let sizes = json!({ "changes": { "width": 402 }, "nowhere": { "width": 5 } });
    let folder = folder_with(&json!({ "docked": docked_with(&hidden), "slidOutSizes": sizes })).expect("the file can be written");
    let without = LayoutShell::open(folder.path(), &[EXPLORER]).expect("the commands are new");
    without.run(CLOSE_TOOL_WINDOW, EXPLORER, &[]);
    without.settle();

    // Act
    let with = LayoutShell::open(folder.path(), &[EXPLORER, CHANGES]).expect("the commands are new");

    // Assert
    with.run(SHOW_TOOL_WINDOW, CHANGES, &[]);
    assert_eq!(with.context.read(|app| with.docking.read(app).slid_out_size()), Some(402.0));
    assert_eq!(file_in(folder.path())["toolWindows"]["slidOutSizes"], json!({ "changes": { "width": 402 } }), "one that is nowhere says nothing");
}

/// Covers ADR 0008: what is in the file, with places and sizes in whole logical pixels. The closed window still stands in its group.
#[test]
fn run_when_a_tool_window_is_moved_should_write_the_layout_as_the_decision_describes_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let shell = LayoutShell::open(folder.path(), &[EXPLORER, HISTORY, FINDER]).expect("the commands are new");
    shell.dock_beside(FINDER, EXPLORER);
    shell.run(SHOW_TOOL_WINDOW, EXPLORER, &[]);
    shell.run(AUTO_HIDE, HISTORY, &[]);

    // Act
    shell.run(FLOAT, FINDER, &[("x", "300.4"), ("y", "-20.6"), ("width", "538"), ("height", "569.3")]);

    // Assert
    shell.run(CLOSE_TOOL_WINDOW, FINDER, &[]);
    shell.settle();
    let mut written = telling(&file_in(folder.path()));
    let mut shares = Vec::new();
    for child in written.pointer_mut("/toolWindows/docked/children").and_then(Value::as_array_mut).into_iter().flatten() {
        shares.push(child["share"].take().as_f64());
    }
    let expected = json!({
        "format": 1,
        "toolWindows": {
            "docked": {
                "kind": "split",
                "axis": "row",
                "children": [
                    { "share": null, "node": { "kind": "group", "windows": ["history"], "selected": "history", "isAutoHidden": true } },
                    { "share": null, "node": { "kind": "documents" } },
                    { "share": null, "node": { "kind": "group", "windows": ["explorer"], "selected": "explorer", "lastDockedHere": ["finder"] } },
                ],
            },
            "floating": [{ "windows": ["finder"], "selected": "finder", "x": 300, "y": -21, "width": 538, "height": 569 }],
            "closed": ["finder"],
        },
    });
    assert_eq!(written, expected);
    assert!(shares.iter().all(|share| share.is_some_and(|part| part > 0.0)), "{shares:?}");
}

/// Covers DOCK-049: half a second after the last change, so that moving something for a while writes once.
#[test]
fn run_when_changes_follow_each_other_should_write_half_a_second_after_the_last_one() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    let path = folder.path().join(FILE);

    // Act
    let is_written_meanwhile = [1, 2, 3].map(|step| {
        float(&shell, FINDER, 100 * step);
        shell.pass(Duration::from_millis(400));
        path.exists()
    });
    shell.pass(Duration::from_millis(200));

    // Assert
    assert_eq!(is_written_meanwhile, [false; 3]);
    assert_eq!(floating_in(folder.path())[0]["x"], json!(300));
}

/// Covers DOCK-049 and EXITING-013: what is still due is written before Rustide ends, without a pause.
#[test]
fn exit_rustide_when_a_change_is_not_written_yet_should_write_it_first() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    float(&shell, FINDER, 300);
    let (was_written, started_at) = (folder.path().join(FILE).exists(), shell.context.executor().now());

    // Act
    exit(&shell.context);

    // Assert
    assert!(!was_written);
    assert_eq!(progress(&shell.context), ExitProgress::Ended);
    assert_eq!(shell.context.executor().now(), started_at);
    assert_eq!(floating_in(folder.path())[0]["x"], json!(300));
}

/// Covers DOCK-049: a floating window that closes because Rustide ends is open the next time.
#[test]
fn exit_rustide_when_a_window_floats_should_keep_it_open() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let mut shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    float(&shell, FINDER, 300);
    let floating_count = draw(&mut shell).len();

    // Act
    exit(&shell.context);

    // Assert
    for window in shell.context.windows() {
        window.update(&mut shell.context, |_, closing, _| closing.remove_window()).expect("the window is open");
    }
    shell.settle();
    let next = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    assert_eq!(floating_count, 1);
    assert_eq!(next.place_of(FINDER).map(|place| place.is_open), Some(true));
}

/// Covers DOCK-049: only a different content is a change. Reading the layout is none either.
#[test]
fn run_when_nothing_is_different_afterwards_should_write_nothing() {
    // Arrange
    let cases: [Arrangement; 5] = [
        ("only a restart", |_| {}),
        ("the focus", |shell| {
            shell.run(SHOW_TOOL_WINDOW, EXPLORER, &[]);
            shell.run(SHOW_TOOL_WINDOW, ERRORS, &[]);
        }),
        ("slid out and in", |shell| {
            shell.run(SHOW_TOOL_WINDOW, HISTORY, &[]);
            shell.run_alone(SLIDE_IN);
        }),
        ("hidden and back", |shell| {
            shell.run(AUTO_HIDE, EXPLORER, &[]);
            shell.run(AUTO_HIDE, EXPLORER, &[]);
        }),
        ("closed and shown again", |shell| {
            shell.run(CLOSE_TOOL_WINDOW, EXPLORER, &[]);
            shell.run(SHOW_TOOL_WINDOW, EXPLORER, &[]);
        }),
    ];

    for (case, act) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let tools = [EXPLORER, ERRORS, HISTORY];
        let first = LayoutShell::open(folder.path(), &tools).expect("the commands are new");
        first.run(AUTO_HIDE, HISTORY, &[]);
        first.settle();
        let shell = LayoutShell::open(folder.path(), &tools).expect("the commands are new");
        // A file that is written again would be back.
        let was_there = fs::remove_file(folder.path().join(FILE)).is_ok();

        // Act
        act(&shell);

        // Assert
        shell.settle();
        exit(&shell.context);
        assert!(was_there, "case: {case}");
        assert!(!folder.path().join(FILE).exists(), "case: {case}");
    }
}

/// Covers DOCK-050: the neighbors of a window that does not exist any more get its room, and it is back at its place when it exists again, although the layout
/// was written in between.
#[test]
fn start_when_a_window_is_gone_for_a_while_should_leave_it_out_and_have_it_back_at_its_place() {
    for (case, arrange) in ARRANGEMENTS_OF_THE_OUTPUT {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let first = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        arrange(&first);
        first.settle();

        // Act
        let without = LayoutShell::open(folder.path(), &[EXPLORER, ERRORS, FINDER]).expect("the commands are new");

        // Assert
        let is_known = without.place_of(OUTPUT).is_some() || without.layout().to_string().contains("output");
        float(&without, FINDER, 333);
        without.settle();
        let with = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        assert!(!is_known, "case: {case}");
        assert_eq!(left_of(&with, FINDER).as_deref(), Some("333"), "case: {case}: the change in between is there");
        assert_eq!(with.place_of(OUTPUT), first.place_of(OUTPUT), "case: {case}");
        assert_eq!(with.panes(), first.panes(), "case: {case}");
        for shell in [&with, &first] {
            shell.run(SHOW_TOOL_WINDOW, OUTPUT, &[]);
            shell.run(DOCK, OUTPUT, &[]);
        }
        assert_eq!(with.place_of(OUTPUT), first.place_of(OUTPUT), "case: {case}: its last docked place is known, too");
    }
}

/// Covers DOCK-050: a window that is closed by default stays closed, and opens at its default place.
#[test]
fn start_when_a_new_window_is_closed_by_default_should_leave_it_closed() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let old = LayoutShell::open(folder.path(), &[EXPLORER, ERRORS]).expect("the commands are new");
    dock_at_left(&old, EXPLORER);
    old.settle();

    // Act
    let new = LayoutShell::open(folder.path(), &[EXPLORER, ERRORS, RESULTS, FINDER]).expect("the commands are new");

    // Assert
    let is_open = |shell: &LayoutShell| [RESULTS, FINDER].map(|tool| shell.place_of(tool).is_some_and(|place| place.is_open));
    let at_first = (is_open(&new), new.panes());
    new.run(SHOW_TOOL_WINDOW, RESULTS, &[]);
    new.run(SHOW_TOOL_WINDOW, FINDER, &[]);
    assert_eq!(at_first, ([false, false], old.panes()));
    assert_eq!(is_open(&new), [true, true]);
    assert_eq!(new.place_of(RESULTS).map(|place| (place.side, place.is_auto_hidden)), Some((Some(DockSide::Bottom), false)));
    assert_eq!(new.place_of(FINDER).map(|place| place.side), Some(None));
}

/// Covers DOCK-050 and DOCK-046: the tab behind another one takes no room away.
#[test]
fn start_when_a_new_window_belongs_behind_a_docked_one_should_add_the_tab_there() {
    // Arrange
    let folder = folder_after(|shell| dock_at_left(shell, EXPLORER)).expect("the layout is kept");

    // Act
    let shell = LayoutShell::open(folder.path(), &[CHANGES, EXPLORER, ERRORS, OUTPUT, FINDER]).expect("the commands are new");

    // Assert
    let place = shell.place_of(CHANGES).expect("the new window is somewhere");
    assert_eq!((place.is_open, place.is_auto_hidden, place.side), (true, false, Some(DockSide::Left)));
    assert_eq!((place.tabs, place.shown), (vec![EXPLORER.id, CHANGES.id], Some(EXPLORER.id)));
}

/// Covers DOCK-050: something new never takes room away, so what would have a pane of its own is hidden at the edge where that would be.
#[test]
fn start_when_a_new_window_would_have_a_pane_of_its_own_should_hide_it_at_its_edge() {
    // Arrange
    let cases: [(Arrangement, Tool, DockSide); 3] = [
        (("at the left", |_| {}), HISTORY, DockSide::Left),
        (("behind one that floats", |shell| float(shell, EXPLORER, 420)), CHANGES, DockSide::Right),
        (
            ("behind one that is hidden", |shell| {
                shell.run(AUTO_HIDE, EXPLORER, &[]);
            }),
            CHANGES,
            DockSide::Right,
        ),
    ];

    for ((case, arrange), new, side) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let old = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        arrange(&old);
        float(&old, FINDER, 300);
        old.settle();

        // Act
        let shell = LayoutShell::open(folder.path(), &[new, EXPLORER, ERRORS, OUTPUT, FINDER]).expect("the commands are new");

        // Assert
        let place = shell.place_of(new).expect("the new window is somewhere");
        assert_eq!((place.is_open, place.is_auto_hidden, place.side), (true, true, Some(side)), "case: {case}");
        assert_eq!(place.tabs, [new.id], "case: {case}");
        assert_eq!(shell.panes(), old.panes(), "case: {case}");
        assert_eq!(shell.place_of(EXPLORER), old.place_of(EXPLORER), "case: {case}");
    }
}

/// Covers DOCK-050 and BUILDBASE-002: in the order of their places, whichever is registered first, and apart from what the user has docked there.
#[test]
fn start_when_several_new_windows_belong_below_the_documents_should_hide_them_there_in_one_group() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let old = LayoutShell::open(folder.path(), &[EXPLORER, ERRORS]).expect("the commands are new");
    dock_at_left(&old, EXPLORER);
    old.settle();

    // Act
    let new = LayoutShell::open(folder.path(), &[OUTPUT, COVERAGE, EXPLORER, ERRORS]).expect("the commands are new");

    // Assert
    for tool in [COVERAGE, OUTPUT] {
        let place = new.place_of(tool).expect("the new window is somewhere");
        assert_eq!((place.is_open, place.is_auto_hidden, place.side), (true, true, Some(DockSide::Bottom)), "{}", tool.id);
        assert_eq!(place.tabs, [COVERAGE.id, OUTPUT.id], "{}", tool.id);
    }
    assert_eq!(new.place_of(ERRORS), old.place_of(ERRORS));
    assert_eq!(new.panes(), old.panes());
}

/// Covers DOCK-051: what cannot be reached opens where it can, and its stored place stays until the user moves it, so that it is back once the monitor is.
#[test]
fn draw_when_the_monitor_of_a_window_is_gone_should_open_it_in_reach_and_keep_its_place() {
    // Arrange
    let place = json!({ "windows": ["finder"], "selected": "finder", "x": 5000, "y": 3000, "width": 538, "height": 569, "monitor": "gone" });
    let folder = folder_with(&json!({ "docked": docked_with(&explorer_group()), "floating": [place] })).expect("the file can be written");
    let mut shell = LayoutShell::open(folder.path(), &[EXPLORER, FINDER]).expect("the commands are new");

    // Act
    let windows = draw(&mut shell);

    // Assert
    let window = windows.first().copied().expect("the finder has a window");
    let mut floating = VisualTestContext::from_window(window, &shell.context);
    let (shown, usable) = floating.update(|opened, app| (opened.bounds(), Monitor::all(app).first().map(|monitor| monitor.usable)));
    assert!(usable.is_some_and(|monitor| monitor.union(&shown) == monitor), "{shown:?} in {usable:?}");
    assert_eq!(shown.size, size(px(538.0), px(569.0)));
    shell.run(CLOSE_TOOL_WINDOW, EXPLORER, &[]);
    shell.settle();
    assert_eq!(file_in(folder.path())["toolWindows"]["closed"], json!(["explorer"]));
    assert_eq!(floating_in(folder.path()), json!([place]), "another change leaves the place alone");
    shell.context.simulate_window_resize(window, size(px(600.0), px(500.0)));
    shell.settle();
    let known = shell.context.read(Monitor::all).first().map(|monitor| monitor.id.as_str().to_owned());
    let moved = floating_in(folder.path())[0].clone();
    assert_eq!((&moved["width"], &moved["height"], moved["monitor"].as_str()), (&json!(600), &json!(500), known.as_deref()));
    assert!(moved["x"].as_f64().is_some_and(|x| x < 1920.0) && moved["y"].as_f64().is_some_and(|y| y < 1080.0), "{moved}");
}

/// Covers DOCK-051 and DOCK-049: that Rustide opens a window somewhere else than stored is no change.
#[test]
fn draw_when_a_window_opens_where_it_can_be_reached_should_write_nothing() {
    // Arrange
    let place = json!({ "windows": ["finder"], "selected": "finder", "x": 1900, "y": -300, "width": 538, "height": 569, "monitor": "gone" });
    let folder = folder_with(&json!({ "docked": docked_with(&explorer_group()), "floating": [place] })).expect("the file can be written");
    let mut shell = LayoutShell::open(folder.path(), &[EXPLORER, FINDER]).expect("the commands are new");
    let was_there = fs::remove_file(folder.path().join(FILE)).is_ok();

    // Act
    let windows = draw(&mut shell);

    // Assert
    shell.settle();
    exit(&shell.context);
    assert_eq!((was_there, windows.len()), (true, 1));
    assert!(!folder.path().join(FILE).exists());
}

/// Covers DOCK-051: where the desktop does not let a program choose places, [`Monitor::all`] knows no monitor, and only sizes are kept.
#[test]
fn draw_when_no_places_can_be_chosen_should_keep_only_sizes() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let mut shell = LayoutShell::open(folder.path(), &[EXPLORER, FINDER]).expect("the commands are new");
    let displays: Vec<DisplayId> = shell.context.read(|app| app.displays().iter().map(|display| display.id()).collect());
    for display in displays {
        shell.context.simulate_display_removed(display);
    }
    shell.run(SHOW_TOOL_WINDOW, FINDER, &[]);
    let window = draw(&mut shell).first().copied().expect("the finder has a window");

    // Act
    shell.context.simulate_window_resize(window, size(px(600.0), px(500.0)));

    // Assert
    shell.settle();
    let next = LayoutShell::open(folder.path(), &[EXPLORER, FINDER]).expect("the commands are new");
    let next_size = next.place_of(FINDER).and_then(|place| place.bounds).map(|[_, _, width, height]| [width, height]);
    assert_eq!(floating_in(folder.path()), json!([{ "windows": ["finder"], "selected": "finder", "width": 600, "height": 500 }]));
    assert_eq!(next_size, Some(["600", "500"].map(str::to_owned)));
}

/// Returns docked layouts that cannot be, each with what is wrong with it.
fn impossible_docked_layouts() -> Vec<(&'static str, Value)> {
    let documents = json!({ "kind": "documents" });
    let explorer = explorer_group();
    let split = |children: Value| json!({ "kind": "split", "axis": "row", "children": children });
    let with_share = |share: Value| split(json!([{ "share": 0.75, "node": documents }, { "share": share, "node": explorer }]));
    let left_by_the_finder = |window: &str| json!({ "kind": "group", "windows": [window], "lastDockedHere": ["finder"] });
    vec![
        ("nothing", Value::Null),
        ("no document area", explorer.clone()),
        ("two document areas", split(json!([{ "share": 0.5, "node": documents }, { "share": 0.5, "node": documents }]))),
        ("a window in two groups", split(json!([{ "share": 1, "node": explorer }, { "share": 1, "node": documents }, { "share": 1, "node": explorer }]))),
        ("a window twice in a group", docked_with(&json!({ "kind": "group", "windows": ["explorer", "explorer"] }))),
        (
            "a window that was last docked at two places",
            split(json!([
                { "share": 1, "node": left_by_the_finder("errors") },
                { "share": 1, "node": documents },
                { "share": 1, "node": left_by_the_finder("output") },
            ])),
        ),
        ("no share", split(json!([{ "share": 0.75, "node": documents }, { "node": explorer }]))),
        ("a share of zero", with_share(json!(0))),
        ("a share below zero", with_share(json!(-0.25))),
        ("a share that is no number", with_share(json!("0.25"))),
        ("a split without children", split(json!([]))),
        ("a split with one child", split(json!([{ "share": 1, "node": documents }]))),
        ("an unknown kind", docked_with(&json!({ "kind": "carousel" }))),
        ("an unknown axis", json!({ "kind": "split", "axis": "diagonal", "children": [{ "share": 1, "node": documents }, { "share": 1, "node": explorer }] })),
    ]
}

/// Returns floating groups that cannot be beside a docked explorer, each with what is wrong with it.
fn impossible_floating_groups() -> Vec<(&'static str, Value)> {
    vec![
        ("no windows", json!({ "windows": [], "x": 1, "y": 2, "width": 300, "height": 200 })),
        ("a window that is docked", json!({ "windows": ["explorer"], "x": 1, "y": 2, "width": 300, "height": 200 })),
        ("no width", json!({ "windows": ["finder"], "x": 1, "y": 2, "height": 200 })),
        ("no height", json!({ "windows": ["finder"], "x": 1, "y": 2, "width": 300 })),
        ("a width of zero", json!({ "windows": ["finder"], "x": 1, "y": 2, "width": 0, "height": 200 })),
        ("a height below zero", json!({ "windows": ["finder"], "x": 1, "y": 2, "width": 300, "height": -200 })),
    ]
}

/// Returns sizes of windows slid into view that cannot be, each with what is wrong with it.
fn impossible_slid_out_sizes() -> Vec<(&'static str, Value)> {
    vec![
        ("a slid-out width of zero", json!({ "explorer": { "width": 0 } })),
        ("a slid-out height below zero", json!({ "explorer": { "width": 300, "height": -5 } })),
        ("a slid-out size that is no number", json!({ "explorer": { "width": "wide" } })),
        ("no slid-out sizes but a number", json!(300)),
    ]
}

/// Covers DOCK-052: one impossible part sets the whole file aside, and the next change starts a new one.
#[test]
fn start_when_the_layout_is_impossible_should_set_the_file_aside_and_have_the_default_one() {
    // Arrange
    let default = LayoutShell::start(None, &USUAL).expect("the commands are new").layout();
    let docked = impossible_docked_layouts().into_iter().map(|(case, docked)| (case, json!({ "docked": docked })));
    let floating =
        impossible_floating_groups().into_iter().map(|(case, group)| (case, json!({ "docked": docked_with(&explorer_group()), "floating": [group] })));

    let sizes = impossible_slid_out_sizes().into_iter().map(|(case, sizes)| (case, json!({ "docked": docked_with(&explorer_group()), "slidOutSizes": sizes })));

    for (case, tool_windows) in docked.chain(floating).chain(sizes).chain([("no object", json!("docked")), ("empty", json!({}))]) {
        let folder = folder_with(&tool_windows).expect("the file can be written");
        let before = file_in(folder.path());

        // Act
        let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");

        // Assert
        let kept_aside = fs::read(folder.path().join(BROKEN_FILE)).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        assert_eq!(shell.layout(), default, "case: {case}");
        assert_eq!((file_in(folder.path()), kept_aside), (Value::Null, Some(before)), "case: {case}");
        float(&shell, FINDER, 300);
        shell.settle();
        assert_eq!(floating_in(folder.path())[0]["x"], json!(300), "case: {case}");
    }
}

/// Covers DOCK-052: what merely is left out, or a selected window that is not in its group, makes nothing impossible.
#[test]
fn start_when_the_file_leaves_out_what_is_not_needed_should_use_it() {
    // Arrange
    let other = json!({ "kind": "group", "windows": ["explorer", "output"], "selected": "finder", "later": true });
    let none = json!({ "kind": "group", "windows": ["explorer", "output"] });

    for (case, group) in [("another one is selected", other), ("none is selected", none)] {
        let folder = folder_with(&json!({ "docked": docked_with(&group), "later": { "is": true } })).expect("the file can be written");

        // Act
        let shell = LayoutShell::open(folder.path(), &[EXPLORER, OUTPUT]).expect("the commands are new");

        // Assert
        let place = shell.place_of(OUTPUT).expect("the output is somewhere");
        assert_eq!((place.tabs, place.shown, place.is_open), (vec![EXPLORER.id, OUTPUT.id], Some(EXPLORER.id), true), "case: {case}");
        assert!(folder.path().join(FILE).exists(), "case: {case}");
    }
}

/// Prepares the folder of the layout.
type Preparation = fn(&Path) -> io::Result<()>;

/// What a newer Rustide could write.
const NEWER_FILE: &str = r#"{ "format": 2, "toolWindows": "in another way" }"#;

/// Covers DOCK-052: a file that Rustide cannot use does not keep the user from arranging the windows. The reason is logged once, however much changes.
#[test]
fn run_when_the_file_cannot_be_used_should_go_on_in_memory_and_log_it_once() {
    // Arrange
    let cases: [(&str, Preparation); 4] = [
        ("a newer Rustide wrote it", |folder| fs::create_dir_all(folder).and_then(|()| fs::write(folder.join(FILE), NEWER_FILE))),
        ("it is damaged", |folder| fs::create_dir_all(folder).and_then(|()| fs::write(folder.join(FILE), "{ damaged"))),
        ("a folder has its name", |folder| fs::create_dir_all(folder.join(FILE))),
        ("a file has the name of its folder", |folder| fs::write(folder, "a file, not a folder")),
    ];

    for (case, prepare) in cases {
        let parent = tempfile::tempdir().expect("a temporary folder can be created");
        let folder = parent.path().join("Rustide");
        prepare(&folder).expect("the folder can be prepared");
        let log = LogLines::collect();
        let shell = LayoutShell::open(&folder, &USUAL).expect("the commands are new");

        // Act
        for x in [300, 310, 320] {
            float(&shell, FINDER, x);
            shell.settle();
        }

        // Assert
        exit(&shell.context);
        let lines: Vec<String> = log.take().into_iter().filter(|line| line.contains("layout")).collect();
        assert_eq!(left_of(&shell, FINDER).as_deref(), Some("320"), "case: {case}");
        assert_eq!(progress(&shell.context), ExitProgress::Ended, "case: {case}");
        assert_eq!(lines.len(), 1, "case: {case}, {lines:?}");
    }
}

/// Covers DOCK-052: what a newer Rustide wrote is neither used nor changed nor set aside.
#[test]
fn run_when_a_newer_rustide_wrote_the_file_should_leave_it_as_it_is() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(folder.path().join(FILE), NEWER_FILE).expect("the file can be written");
    let default = LayoutShell::start(None, &USUAL).expect("the commands are new").layout();
    let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    let at_first = shell.layout();

    // Act
    float(&shell, FINDER, 300);

    // Assert
    shell.settle();
    exit(&shell.context);
    assert_eq!(at_first, default);
    assert_eq!(fs::read_to_string(folder.path().join(FILE)).ok().as_deref(), Some(NEWER_FILE));
    assert!(!folder.path().join(BROKEN_FILE).exists());
}

/// Covers DOCK-053: the layout that was changed last counts, whoever started or ended last, and the other sections of the file stay.
#[test]
fn run_when_several_rustides_run_should_keep_the_layout_that_was_changed_last() {
    // Arrange
    let folder = folder_with(&json!({ "docked": docked_with(&explorer_group()) })).expect("the file can be written");
    add_unknown_section(folder.path()).expect("the file can be written");
    let [first, second, idle] = [(); 3].map(|()| LayoutShell::open(folder.path(), &[EXPLORER, FINDER]).expect("the commands are new"));

    // Act
    float(&second, FINDER, 200);
    second.settle();
    float(&first, FINDER, 100);

    // Assert
    first.settle();
    for shell in [&first, &second, &idle] {
        exit(&shell.context);
    }
    assert_eq!(floating_in(folder.path())[0]["x"], json!(100));
    assert_eq!(file_in(folder.path())["later"], unknown_section());
}

/// Covers DOCK-052: without a folder for it, the layout is in memory only.
#[test]
fn start_when_there_is_no_folder_should_change_the_layout_in_memory() {
    // Arrange
    let shell = LayoutShell::start(None, &USUAL).expect("the commands are new");

    // Act
    float(&shell, FINDER, 300);

    // Assert
    shell.settle();
    exit(&shell.context);
    assert_eq!(left_of(&shell, FINDER).as_deref(), Some("300"));
    assert_eq!(progress(&shell.context), ExitProgress::Ended);
}

/// Covers DOCK-054: the main window waits until what was stored is in force, and not at all when nothing is kept.
#[test]
fn loaded_when_the_file_was_read_should_end_without_a_pause() {
    // Arrange
    let folder = folder_after(|shell| dock_at_left(shell, EXPLORER)).expect("the layout is kept");

    for (layout_folder, expected) in [(Some(folder.path()), DockSide::Left), (None, DockSide::Right)] {
        let shell = LayoutShell::start(layout_folder, &USUAL).expect("the commands are new");
        let started_at = shell.context.executor().now();
        let side: Rc<Cell<Option<DockSide>>> = Rc::default();
        let (found, docking) = (Rc::clone(&side), shell.docking.clone());

        // Act
        let loaded = shell.context.update(WindowLayout::loaded);

        // Assert
        let look = move |app: &mut gpui::App| {
            let layout = docking.read(app).layout();
            found.set(layout.group_of(EXPLORER.id).map(|group| layout.auto_hide_side(group.id)));
        };
        shell.context.update(|app| {
            app.spawn(async move |task_app| {
                loaded.await;
                task_app.update(look);
            })
            .detach();
        });
        shell.context.run_until_parked();
        assert_eq!(side.get(), Some(expected));
        assert_eq!(shell.context.executor().now(), started_at);
    }
}

/// Covers DOCK-054: what the user changes before the file was read counts, and replaces only that section.
#[test]
fn run_when_the_file_is_still_being_read_should_keep_the_users_change() {
    // Arrange
    let close_errors = CommandArguments::default().with("toolWindow", ERRORS.id.as_str());
    let changes: [(CommandId, CommandArguments); 2] = [(CLOSE_TOOL_WINDOW, close_errors), (RESET_WINDOW_LAYOUT, CommandArguments::default())];

    for (command, arguments) in changes {
        let folder = folder_after(|shell| dock_at_left(shell, EXPLORER)).expect("the layout is kept");
        add_unknown_section(folder.path()).expect("the file can be written");
        let shell = LayoutShell::start(Some(folder.path()), &USUAL).expect("the commands are new");

        // Act
        shell.context.update(|app| CommandDispatcher::run(command, &arguments, app));

        // Assert
        shell.settle();
        let next = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
        assert_eq!(shell.place_of(EXPLORER).and_then(|place| place.side), Some(DockSide::Right), "{command:?}");
        assert_eq!(next.layout(), shell.layout(), "{command:?}");
        assert_eq!(file_in(folder.path())["later"], unknown_section(), "{command:?}");
    }
}

/// Covers DOCK-054: what an agent does to the windows is kept, and needs no permission.
#[test]
fn run_when_an_agent_changes_the_layout_should_keep_that() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let shell = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");

    // Act
    let outcome = shell.run_as_agent(AUTO_HIDE, EXPLORER);

    // Assert
    shell.settle();
    let next = LayoutShell::open(folder.path(), &USUAL).expect("the commands are new");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(next.place_of(EXPLORER).map(|place| place.is_auto_hidden), Some(true));
}

/// Covers DOCK-036: the default layout is kept like any other change, and nothing is left of the last docked places and of windows that do not exist.
#[test]
fn reset_when_the_windows_were_moved_should_keep_the_default_layout_and_forget_the_rest() {
    // Arrange
    let folder = folder_after(|shell| {
        shell.dock_beside(OUTPUT, EXPLORER);
        float(shell, OUTPUT, 420);
        float(shell, FINDER, 300);
    })
    .expect("the layout is kept");
    let tools = [EXPLORER, OUTPUT, FINDER];
    let shell = LayoutShell::open(folder.path(), &tools).expect("the commands are new");

    // Act
    let reset = shell.run_alone(RESET_WINDOW_LAYOUT);

    // Assert
    shell.settle();
    let written = file_in(folder.path()).to_string();
    let default = LayoutShell::start(None, &tools).expect("the commands are new");
    let next = LayoutShell::open(folder.path(), &tools).expect("the commands are new");
    assert_eq!(reset, CommandOutcome::Completed);
    assert_eq!((shell.layout(), next.layout()), (default.layout(), default.layout()));
    assert!(written.contains("explorer") && !written.contains("errors") && !written.contains("lastDockedHere\":[\""), "{written}");
}

/// Covers DOCK-036 and DOCK-050: a window that was hidden because it was new is at its default place afterwards, also after the next start.
#[test]
fn reset_when_a_new_window_is_hidden_should_put_it_at_its_default_place() {
    // Arrange
    let folder = folder_after(|shell| float(shell, FINDER, 300)).expect("the layout is kept");
    let tools = [HISTORY, EXPLORER, ERRORS, OUTPUT, FINDER];
    let shell = LayoutShell::open(folder.path(), &tools).expect("the commands are new");
    let was_hidden = shell.place_of(HISTORY).map(|place| place.is_auto_hidden);

    // Act
    shell.run_alone(RESET_WINDOW_LAYOUT);

    // Assert
    shell.settle();
    let next = LayoutShell::open(folder.path(), &tools).expect("the commands are new");
    assert_eq!(was_hidden, Some(true));
    for (when, rustide) in [("at once", &shell), ("after a restart", &next)] {
        let place = rustide.place_of(HISTORY).expect("the new window is somewhere");
        assert_eq!((place.is_open, place.is_auto_hidden, place.side), (true, false, Some(DockSide::Left)), "{when}");
    }
}
