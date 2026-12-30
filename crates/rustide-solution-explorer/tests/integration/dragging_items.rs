//! Integration tests for dragging files and folders in the tree (specs/solution-explorer/file-operations.md, FILEOP-150 to FILEOP-154 and FILEOP-214), in a
//! headless window. The files, the recycle bin and the clipboard are those of the test alone.

use std::{path::PathBuf, time::Duration};

use gpui::{ExternalPaths, FileDropEvent, InputEvent as _, Modifiers, MouseButton, Pixels, Point, VisualTestContext};
use rustide_platform::HeldKeys;
use rustide_theme::Theme;
use rustide_user_interface::{FileDragKeys, to_color};
use serde_json::{Value, json};

use crate::{
    deleting_items::{answer, question},
    excluding_items::{EXCLUDE, is_excluded, shell_with_order},
    file_shell::FileShell,
    pasting_items::Desk,
    search_shell::{bounds_of, look_of, row_selector, wait},
    selecting_several::SELECT_NODES,
};

/// The command that expands a node.
const EXPAND_NODE: &str = "solution-explorer.expand-node";

/// The file that most of these tests drag.
const CUSTOMER: &str = "Sample.Library/Models/Customer.cs";

/// Another file of the same project.
const SERVICE: &str = "Sample.Library/Services/OrderService.cs";

/// The folder that the first file is in.
const MODELS: &str = "Sample.Library/Models";

/// Another folder of the same project.
const SERVICES: &str = "Sample.Library/Services";

/// Another project.
const STANDARD: &str = "Sample.Standard";

/// The solution on the disk in a window, with the folders of the first project expanded.
struct DragDesk {
    /// The files, the clipboard and the recycle bin.
    desk: Desk,
    /// The window.
    window: VisualTestContext,
}

impl DragDesk {
    /// Opens the solution in a window.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn new() -> Result<Self, String> {
        Ok(Self::with(FileShell::new()?))
    }

    /// Opens the solution of `files` in a window.
    fn with(files: FileShell) -> Self {
        let mut desk = Desk::new(files);
        for place in ["Sample.Library", MODELS, SERVICES, STANDARD] {
            desk.files.shell.run(EXPAND_NODE, &[("node", &desk.files.key(place))]);
        }
        let window = desk.files.shell.open_window();
        Self { desk, window }
    }

    /// Returns the index of the row of `place`, or one that no row has.
    fn row_of(&self, place: &str) -> usize {
        let key = json!(self.desk.files.key(place));
        let state = self.desk.files.shell.state();
        let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.iter().position(|row| row.get("key") == Some(&key)).unwrap_or(usize::MAX)
    }

    /// Returns the middle of the row of `place`.
    fn middle_of(&mut self, place: &str) -> Point<Pixels> {
        let index = self.row_of(place);
        bounds_of(&mut self.window, row_selector(index)).center()
    }

    /// Presses the button on the row of `from` and moves the pointer to that of `to`, with the keys `modifiers` held on the way.
    fn drag(&mut self, from: &str, to: &str, modifiers: Modifiers) {
        let (start, end) = (self.middle_of(from), self.middle_of(to));
        self.window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        self.window.run_until_parked();
        self.move_to(end, modifiers);
    }

    /// Moves the pointer to `position` with the button down.
    fn move_to(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.window.simulate_mouse_move(position, MouseButton::Left, modifiers);
        self.window.run_until_parked();
    }

    /// Releases the button on the row of `place`, and lets everything that follows from it happen.
    fn release(&mut self, place: &str, modifiers: Modifiers) {
        let position = self.middle_of(place);
        self.window.simulate_mouse_up(position, MouseButton::Left, modifiers);
        self.window.run_until_parked();
        self.desk.wait_a_moment();
    }

    /// Lets another program drag `paths` over the row of `place`, with the keys `keys` held if the system tells them. Returns what the state says then.
    fn drag_files(&mut self, paths: Vec<PathBuf>, place: &str, keys: Option<HeldKeys>) -> Value {
        let position = self.middle_of(place);
        self.window.update(|_, app| FileDragKeys::use_reader(app, move || keys));
        self.tell(FileDropEvent::Entered { position, paths: ExternalPaths(paths.into_iter().collect()) });
        self.tell(FileDropEvent::Pending { position });
        self.drag_state()
    }

    /// Lets the system tell `event` of the drag of another program.
    fn tell(&mut self, event: FileDropEvent) {
        self.window.update(|window, app| {
            window.dispatch_event(event.to_platform_input(), app);
        });
        self.window.run_until_parked();
    }

    /// Returns the keys that copy.
    fn copy_keys(&mut self) -> Modifiers {
        self.window.update(|_, app| Modifiers::secondary_key(app))
    }

    /// Returns what the state says of the drag.
    fn drag_state(&self) -> Value {
        self.desk.files.shell.state().get("drag").cloned().unwrap_or_default()
    }

    /// Returns what the state says when one item is dragged and would come to `place` by `effect`.
    fn one_item(&self, place: &str, effect: &str) -> Value {
        json!({ "count": 1, "target": self.desk.files.key(place), "effect": effect })
    }
}

/// What the state says when one item is dragged where it cannot be dropped.
fn nowhere() -> Value {
    json!({ "count": 1, "target": null, "effect": null })
}

/// Covers FILEOP-151, FILEOP-152 and FILEOP-154: inside of a project a file moves, over a file its folder is the target while the row of the file is marked,
/// and the clipboard has nothing to do with it.
#[test]
fn drop_when_the_target_is_in_the_same_project_should_move() {
    for over in [SERVICES, SERVICE] {
        // Arrange
        let mut drag = DragDesk::new().expect("the shell can be set up");

        // Act
        drag.drag(CUSTOMER, over, Modifiers::none());
        let state = drag.drag_state();
        let rows = [SERVICES, SERVICE].map(|place| drag.row_of(place));
        let fills = rows.map(|row| look_of(&mut drag.window, row_selector(row)).fill);
        let while_dragging = drag.desk.files.path_exists(CUSTOMER);
        drag.release(over, Modifiers::none());

        // Assert
        assert_eq!(state, drag.one_item(SERVICES, "move"), "{over}");
        let marked = Some(to_color(Theme::dark().colors.drop_target_fill));
        assert_eq!(fills.map(|fill| fill == marked), [over == SERVICES, over == SERVICE], "{over}: only the row under the pointer is marked");
        assert!(while_dragging, "{over}");
        assert_eq!([drag.desk.last("kind"), drag.desk.last("result")], [json!("move-to"), json!("succeeded")], "{over}");
        assert_eq!([CUSTOMER, "Sample.Library/Services/Customer.cs"].map(|name| drag.desk.files.path_exists(name)), [false, true], "{over}");
        assert_eq!(drag.drag_state(), Value::Null, "{over}");
    }
}

/// Covers FILEOP-152: into another project a file is copied, with Shift it moves, with Ctrl it is copied inside of its project, and with both it is linked.
#[test]
fn drop_when_keys_are_held_should_go_by_them() {
    for (keys, target, effect, is_left, is_there) in [
        ("", STANDARD, "copy", true, true),
        ("shift", STANDARD, "move", false, true),
        ("ctrl", SERVICES, "copy", true, true),
        ("ctrl-shift", STANDARD, "link", true, false),
    ] {
        // Arrange
        let mut drag = DragDesk::new().expect("the shell can be set up");
        let mut modifiers = if keys.contains("ctrl") { drag.copy_keys() } else { Modifiers::none() };
        modifiers.shift = keys.contains("shift");

        // Act
        drag.drag(CUSTOMER, target, modifiers);
        let state = drag.drag_state();
        drag.release(target, modifiers);

        // Assert
        assert_eq!(state, drag.one_item(target, effect), "{keys}");
        assert_eq!([drag.desk.last("kind"), drag.desk.last("result")], [json!(format!("{effect}-to")), json!("succeeded")], "{keys}");
        assert_eq!(drag.desk.files.path_exists(CUSTOMER), is_left, "{keys}");
        assert_eq!(drag.desk.files.path_exists(&format!("{target}/Customer.cs")), is_there, "{keys}");
    }
}

/// Covers FILEOP-152: a key that is pressed or let go while the pointer rests changes what a drop does.
#[test]
fn drag_when_a_key_changes_on_the_way_should_change_the_effect() {
    // Arrange
    let mut drag = DragDesk::new().expect("the shell can be set up");
    drag.drag(CUSTOMER, SERVICES, Modifiers::none());
    let copy_keys = drag.copy_keys();

    // Act
    let effects = [copy_keys, Modifiers::none()].map(|modifiers| {
        drag.window.simulate_modifiers_change(modifiers);
        drag.window.run_until_parked();
        drag.drag_state()
    });

    // Assert
    assert_eq!(effects, [drag.one_item(SERVICES, "copy"), drag.one_item(SERVICES, "move")]);
}

/// Covers FILEOP-150: all selected files are dragged when the button is pressed on one of them, and one that is not selected goes alone.
#[test]
fn drag_when_several_files_are_selected_should_take_all_of_them_or_the_other_one() {
    for (from, count) in [(CUSTOMER, 2), ("Sample.Library/Nothing", 1)] {
        // Arrange
        let mut drag = DragDesk::new().expect("the shell can be set up");
        let nodes = [CUSTOMER, SERVICE].map(|place| drag.desk.files.key(place)).join(";");
        drag.desk.files.shell.run(SELECT_NODES, &[("nodes", &nodes)]);

        // Act
        drag.drag(from, STANDARD, Modifiers::none());
        let state = drag.drag_state();
        drag.release(STANDARD, Modifiers::none());

        // Assert
        assert_eq!(state.get("count"), Some(&json!(count)), "{from}");
        let are_there = ["Customer.cs", "OrderService.cs"].map(|name| drag.desk.files.path_exists(&format!("Sample.Standard/{name}")));
        assert_eq!(are_there, [count == 2; 2], "{from}");
        assert_eq!(drag.desk.files.path_exists("Sample.Standard/Nothing"), count == 1, "{from}");
    }
}

/// Covers FILEOP-123, FILEOP-152 and FILEOP-154: where a drop changes nothing or is not possible no row is marked and nothing happens, and with Ctrl a file is
/// copied in its own folder.
#[test]
fn drop_when_it_is_not_possible_should_change_nothing() {
    // Arrange
    let mut drag = DragDesk::new().expect("the shell can be set up");
    let before = drag.desk.files.everything_on_disk();
    let copy_keys = drag.copy_keys();
    let mut link_keys = copy_keys;
    link_keys.shift = true;
    let cases = [
        (CUSTOMER, MODELS, Modifiers::none()),
        (CUSTOMER, SERVICES, link_keys),
        (MODELS, CUSTOMER, Modifiers::none()),
        (MODELS, CUSTOMER, copy_keys),
        (MODELS, STANDARD, link_keys),
    ];

    for (from, to, modifiers) in cases {
        // Act
        drag.drag(from, to, modifiers);
        let state = drag.drag_state();
        drag.release(to, modifiers);

        // Assert
        assert_eq!(state, nowhere(), "{from} to {to}, {modifiers:?}");
        assert_eq!(drag.desk.files.everything_on_disk(), before, "{from} to {to}, {modifiers:?}");
    }
    drag.drag(CUSTOMER, MODELS, copy_keys);
    drag.release(MODELS, copy_keys);
    assert!(drag.desk.files.path_exists("Sample.Library/Models/Customer - Copy.cs"));
}

/// Covers FILEOP-150: what is no file or folder of a project cannot be dropped anywhere.
#[test]
fn drag_when_a_project_is_dragged_should_have_no_target() {
    // Arrange
    let mut drag = DragDesk::new().expect("the shell can be set up");

    // Act
    drag.drag(STANDARD, SERVICES, Modifiers::none());

    // Assert
    assert_eq!(drag.drag_state(), nowhere());
}

/// Covers FILEOP-154: Esc changes nothing, and the release after it neither.
#[test]
fn drag_when_esc_is_pressed_should_change_nothing() {
    // Arrange
    let mut drag = DragDesk::new().expect("the shell can be set up");
    let before = drag.desk.files.everything_on_disk();
    drag.drag(CUSTOMER, SERVICES, Modifiers::none());

    // Act
    drag.window.simulate_keystrokes("escape");
    drag.window.run_until_parked();
    let state = drag.drag_state();
    drag.release(SERVICES, Modifiers::none());

    // Assert
    assert_eq!(state, Value::Null);
    assert_eq!(drag.desk.files.everything_on_disk(), before);
}

/// Covers FILEOP-151: a collapsed folder stays collapsed however long the pointer rests on it, and a drop goes into it.
#[test]
fn drag_when_the_pointer_rests_on_a_collapsed_folder_should_leave_it_collapsed() {
    // Arrange
    let mut drag = DragDesk::new().expect("the shell can be set up");
    drag.desk.files.shell.run("solution-explorer.collapse-node", &[("node", &drag.desk.files.key(SERVICES))]);
    let is_expanded = |desk: &DragDesk| desk.row_of(SERVICE) != usize::MAX;
    drag.drag(CUSTOMER, SERVICES, Modifiers::none());

    // Act
    wait(&drag.window, Duration::from_secs(10));
    let after_resting = (is_expanded(&drag), drag.drag_state());
    drag.release(SERVICES, Modifiers::none());

    // Assert
    assert_eq!(after_resting, (false, drag.one_item(SERVICES, "move")));
    assert!(drag.desk.files.path_exists("Sample.Library/Services/Customer.cs"));
}

/// Covers FILEOP-153: files and folders from the file manager are copied, with Shift moved, and linked with Ctrl and Shift.
#[test]
fn drop_when_files_come_from_the_file_manager_should_copy_move_or_link() {
    let held = |is_command_held, is_shift_held| Some(HeldKeys { is_command_held, is_shift_held });
    for (keys, effect, is_left, is_there) in [
        (None, "copy", true, true),
        (held(false, false), "copy", true, true),
        (held(false, true), "move", false, true),
        (held(true, true), "link", true, false),
    ] {
        // Arrange
        let mut drag = DragDesk::new().expect("the shell can be set up");
        let source = drag.desk.write("elsewhere/Other.cs", "other");
        let position = drag.middle_of(MODELS);

        // Act
        let state = drag.drag_files(vec![source.clone()], MODELS, keys);
        drag.tell(FileDropEvent::Submit { position });
        drag.desk.wait_a_moment();

        // Assert
        assert_eq!(state, drag.one_item(MODELS, effect), "{keys:?}");
        assert_eq!([drag.desk.last("kind"), drag.desk.last("result")], [json!(format!("{effect}-to")), json!("succeeded")], "{keys:?}");
        assert_eq!((source.exists(), drag.desk.files.path_exists("Sample.Library/Models/Other.cs")), (is_left, is_there), "{keys:?}");
        assert_eq!(drag.drag_state(), Value::Null, "{keys:?}");
    }
}

/// Covers FILEOP-153: a folder from the file manager comes with everything in it, and nothing happens when the files leave the window again.
#[test]
fn drop_when_a_folder_comes_or_leaves_should_copy_it_or_change_nothing() {
    for is_dropped in [true, false] {
        // Arrange
        let mut drag = DragDesk::new().expect("the shell can be set up");
        let inside = drag.desk.write("elsewhere/Parts/Wheel.cs", "wheel");
        let folder = inside.parent().expect("it is in a folder").to_path_buf();
        let position = drag.middle_of(MODELS);

        // Act
        drag.drag_files(vec![folder], MODELS, None);
        drag.tell(if is_dropped { FileDropEvent::Submit { position } } else { FileDropEvent::Exited });
        drag.desk.wait_a_moment();

        // Assert
        assert_eq!(drag.desk.files.path_exists("Sample.Library/Models/Parts/Wheel.cs"), is_dropped);
        assert_eq!(drag.drag_state(), Value::Null);
        assert!(inside.exists());
    }
}

/// Covers FILEOP-154: a drop asks what Paste asks before it replaces a file.
#[test]
fn drop_when_a_file_has_the_name_already_should_ask() {
    // Arrange
    let mut drag = DragDesk::new().expect("the shell can be set up");
    drag.desk.write("Sample.Library/Services/Customer.cs", "old");

    // Act
    drag.drag(CUSTOMER, SERVICES, Modifiers::none());
    drag.release(SERVICES, Modifiers::none());
    let asked = question(&drag.desk.files);
    let while_asking = drag.desk.files.path_exists(CUSTOMER);
    answer(&drag.desk.files, "cancel");
    drag.desk.wait_a_moment();

    // Assert
    assert_eq!((asked.get("title"), while_asking), (Some(&json!("Replace Files")), true));
    assert_eq!(drag.desk.files.text("Sample.Library/Services/Customer.cs").as_deref(), Some("old"));
    assert!(drag.desk.files.path_exists(CUSTOMER));
}

/// Covers SECTX-041, FILEOP-152 and FILEOP-223: rows that are not in the project are dragged as any other, and what they stand for is not in it afterwards
/// either.
#[test]
fn drop_when_the_rows_are_not_in_the_project_should_keep_them_out() {
    for (is_copied, effect) in [(false, "move"), (true, "copy")] {
        // Arrange
        let files = shell_with_order(true);
        let nodes = [CUSTOMER, "Sample.Library/Models/Order.cs"].map(|place| files.key(place)).join(";");
        files.shell.run(SELECT_NODES, &[("nodes", &nodes)]);
        files.shell.run(EXCLUDE, &[]);
        let mut drag = DragDesk::with(files);
        drag.desk.files.shell.run(SELECT_NODES, &[("nodes", &nodes)]);
        let keys = if is_copied { drag.copy_keys() } else { Modifiers::none() };

        // Act
        drag.drag(CUSTOMER, SERVICES, keys);
        let state = drag.drag_state();
        drag.release(SERVICES, keys);

        // Assert
        assert_eq!(state, json!({ "count": 2, "target": drag.desk.files.key(SERVICES), "effect": effect }));
        assert_eq!([drag.desk.last("kind"), drag.desk.last("result")], [json!(format!("{effect}-to")), json!("succeeded")], "{effect}");
        let text = drag.desk.files.text("Sample.Library/Sample.Library.csproj").unwrap_or_default();
        for name in ["Customer.cs", "Order.cs"] {
            assert_eq!(drag.desk.files.path_exists(&format!("{MODELS}/{name}")), is_copied, "{effect}: {name}");
            assert!(drag.desk.files.path_exists(&format!("{SERVICES}/{name}")), "{effect}: {name}");
            assert!(text.contains(&format!("<Compile Remove=\"Services\\{name}\" />")), "{effect}: {text}");
            assert_eq!(text.contains(&format!("<Compile Remove=\"Models\\{name}\" />")), is_copied, "{effect}: {text}");
            assert_eq!(is_excluded(&drag.desk.files, name), json!(true), "{effect}: {name}");
        }
    }
}
