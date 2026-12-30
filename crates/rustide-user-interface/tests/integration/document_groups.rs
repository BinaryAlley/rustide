//! Integration tests for the groups of documents in the well, their commands and their rows in the menu of a tab (DOCWELL-077 to DOCWELL-085, SOLSTATE-037).

use std::path::{Path, PathBuf};

use gpui::Modifiers;
use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    document_well::{bounds_of, tab_bounds},
    file_command_shell::FileCommandShell,
    reopening_shell::ReopeningShell,
    window_menu::row_text,
};

/// Shows a document at the left of its neighbor.
const NEW_VERTICAL: &str = "window.new-vertical-document-group";

/// Shows a document above its neighbor.
const NEW_HORIZONTAL: &str = "window.new-horizontal-document-group";

/// Moves a tab into the group after its own.
const MOVE_TO_NEXT: &str = "window.move-to-next-document-group";

/// Moves a tab into the group before its own.
const MOVE_TO_PREVIOUS: &str = "window.move-to-previous-document-group";

/// Moves all tabs of a group into the one after it.
const MOVE_ALL_TO_NEXT: &str = "window.move-all-to-next-document-group";

/// Moves all tabs of a group into the one before it.
const MOVE_ALL_TO_PREVIOUS: &str = "window.move-all-to-previous-document-group";

/// Returns the name of the file at `path`, a text in a state, without its extension.
fn name_of(path: &Value) -> String {
    path.as_str().map(Path::new).and_then(Path::file_stem).map_or_default(|name| name.to_string_lossy().into_owned())
}

/// Returns the groups in `documents`, the state of that name, as one text: `[a] b | >[c]` are two groups, of which the first shows `a` and the second, which
/// has the focus, shows `c`.
fn layout(documents: &Value) -> String {
    let groups = documents.get("groups").and_then(Value::as_array).cloned().unwrap_or_default();
    let texts = groups.iter().map(|group| {
        let shown = group.get("shown").map_or_default(name_of);
        let paths = group.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let tabs: Vec<String> = paths.iter().map(name_of).map(|name| if name == shown { format!("[{name}]") } else { name }).collect();
        let focus = if group.get("hasFocus") == Some(&json!(true)) { ">" } else { "" };
        format!("{focus}{}", tabs.join(" "))
    });
    texts.collect::<Vec<_>>().join(" | ")
}

/// Returns the groups that `shell` has now, as [`layout`] does.
fn groups(shell: &FileCommandShell) -> String {
    layout(&shell.state("shell.documents"))
}

/// Returns a shell with the text files `names`, given without their extension, whose tabs stand in this order, of which the first is active, and their paths.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that works in it")]
fn shell_with(names: &[&str]) -> (FileCommandShell, Vec<PathBuf>) {
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let mut paths: Vec<PathBuf> = names.iter().rev().map(|name| shell.open(&format!("{name}.txt"))).collect();
    paths.reverse();
    (shell, paths)
}

/// Runs the command `id` for the document at `path`, which has to work.
fn run_for(shell: &FileCommandShell, id: &'static str, path: &Path) {
    assert_eq!(shell.run(id, &[("path", &path.to_string_lossy())]), CommandOutcome::Completed, "{id} for {}", path.display());
}

/// Returns the rows about document groups in the menu of the active tab.
fn group_rows(shell: &FileCommandShell) -> Vec<String> {
    let menu = shell.state("shell.documents").get("tabMenu").and_then(Value::as_array).cloned().unwrap_or_default();
    menu.iter().map(row_text).filter(|row| row.contains("Document Group")).collect()
}

/// Covers DOCWELL-079, DOCWELL-080 and DOCWELL-081: the clicked tab stays, and its right neighbor alone goes into the new group; the last tab takes its left
/// one.
#[test]
fn new_group_when_a_tab_is_chosen_should_put_its_neighbor_into_the_group_behind_it() {
    for (command, direction) in [(NEW_VERTICAL, "side-by-side"), (NEW_HORIZONTAL, "one-above-the-other")] {
        for (chosen, expected) in [(0, ">[a] c d | [b]"), (1, ">a [b] d | [c]"), (3, ">a b [d] | [c]")] {
            // Arrange
            let (shell, paths) = shell_with(&["a", "b", "c", "d"]);

            // Act
            run_for(&shell, command, &paths[chosen]);

            // Assert
            let state = shell.state("shell.documents");
            assert_eq!(layout(&state), expected, "{command} for tab {chosen}");
            assert_eq!(state.get("groupDirection"), Some(&json!(direction)));
            assert_eq!(state.pointer("/groups/0/share"), state.pointer("/groups/1/share"), "each has half of the room: {state}");
            assert_eq!(shell.tabs().1.as_ref(), Some(&paths[chosen]));
        }
    }
}

/// Covers DOCWELL-081: the new group stands directly beside the one it came from and gets half of the room of that one only.
#[test]
fn new_group_when_there_are_groups_already_should_take_half_of_its_own_group() {
    // Arrange
    let (shell, paths) = shell_with(&["a", "b", "c", "d"]);
    run_for(&shell, NEW_VERTICAL, &paths[0]);

    // Act
    run_for(&shell, NEW_VERTICAL, &paths[2]);

    // Assert
    let state = shell.state("shell.documents");
    assert_eq!(layout(&state), ">a [c] | [d] | [b]");
    let share = |index: usize| state.pointer(&format!("/groups/{index}/share")).and_then(Value::as_f64).unwrap_or_default();
    assert!(share(0) < share(2) && (share(0) - share(1)).abs() < 0.001, "{state}");
}

/// Covers DOCWELL-081: pinned tabs and the preview count as neighbors; a pinned one stays pinned, and a preview becomes an ordinary document.
#[test]
fn new_group_when_the_neighbor_is_pinned_or_a_preview_should_take_it_along() {
    // Arrange
    let (shell, paths) = shell_with(&["a", "b", "c"]);
    let preview = paths[0].with_file_name("p.txt");
    run_for(&shell, "window.pin-tab", &paths[1]);
    run_for(&shell, "window.pin-tab", &paths[0]);
    shell.run("file.open-file", &[("path", &preview.to_string_lossy()), ("preview", "true")]);
    let before = groups(&shell);

    // Act
    run_for(&shell, NEW_VERTICAL, &paths[1]);
    run_for(&shell, NEW_VERTICAL, &paths[2]);

    // Assert
    assert_eq!(before, ">b a c [p]");
    let state = shell.state("shell.documents");
    assert_eq!(layout(&state), ">b [c] | [p] | [a]");
    let documents = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let marks: Vec<_> = documents.iter().map(|document| (document.get("isPinned").cloned(), document.get("isPreview").cloned())).collect();
    let marks_of = |is_pinned: bool| (Some(json!(is_pinned)), Some(json!(false)));
    assert_eq!(marks, [marks_of(true), marks_of(false), marks_of(false), marks_of(true)], "{state}");
}

/// Covers DOCWELL-077 and DOCWELL-081: a tab without a neighbor cannot part its group, a floating one has no group, and all groups stand in one direction.
#[test]
fn new_group_when_it_is_not_possible_should_say_why_and_change_nothing() {
    // Arrange
    let (alone, only) = shell_with(&["a"]);
    let (parted, paths) = shell_with(&["a", "b", "c", "d"]);
    run_for(&parted, NEW_VERTICAL, &paths[0]);
    run_for(&parted, "window.float-document", &paths[3]);
    let before = groups(&parted);

    // Act
    let outcomes = [
        alone.run(NEW_VERTICAL, &[("path", &only[0].to_string_lossy())]),
        parted.run(NEW_HORIZONTAL, &[("path", &paths[0].to_string_lossy())]),
        parted.run(NEW_VERTICAL, &[("path", &paths[3].to_string_lossy())]),
        parted.run(NEW_VERTICAL, &[("path", &paths[1].to_string_lossy())]),
    ];

    // Assert
    assert!(outcomes.iter().all(|outcome| !matches!(outcome, CommandOutcome::Completed | CommandOutcome::NotImplemented { .. })), "{outcomes:?}");
    assert_eq!((groups(&alone), groups(&parted)), (">[a]".to_owned(), before));
}

/// Covers DOCWELL-082 and DOCWELL-083: a moved tab becomes the first one behind the pinned ones there, with the focus, and a group without tabs goes.
#[test]
fn move_to_group_when_there_is_one_should_put_the_tab_first_there_and_close_an_empty_group() {
    // Arrange
    let (shell, paths) = shell_with(&["a", "b", "c"]);
    run_for(&shell, NEW_VERTICAL, &paths[0]);
    run_for(&shell, "window.pin-tab", &paths[1]);
    let mut layouts = Vec::new();

    // Act
    for (command, path) in [(MOVE_TO_NEXT, &paths[0]), (MOVE_TO_PREVIOUS, &paths[1]), (MOVE_TO_NEXT, &paths[1]), (MOVE_TO_NEXT, &paths[2])] {
        run_for(&shell, command, path);
        layouts.push(groups(&shell));
    }

    // Assert
    assert_eq!(layouts, ["[c] | >b [a]", ">[b] c | [a]", "[c] | >[b] a", ">b [c] a"]);
    let state = shell.state("shell.documents");
    assert_eq!(state.get("groupDirection"), Some(&Value::Null));
    assert_eq!(state.pointer("/groups/0/share").and_then(Value::as_f64), Some(1.0), "the group that is left has all of the room");
}

/// Covers DOCWELL-082: all tabs of a group move in their order, and the clicked one is in front there.
#[test]
fn move_all_to_group_when_there_is_one_should_keep_the_order_of_the_tabs() {
    // Arrange
    let expected = [(MOVE_ALL_TO_NEXT, 0, ">[a] c b"), (MOVE_ALL_TO_PREVIOUS, 1, ">[b] a c")];
    for (command, chosen, layout_after) in expected {
        let (shell, paths) = shell_with(&["a", "b", "c"]);
        run_for(&shell, NEW_HORIZONTAL, &paths[0]);

        // Act
        run_for(&shell, command, &paths[chosen]);

        // Assert
        assert_eq!(groups(&shell), layout_after, "{command}");
    }
}

/// Covers DOCWELL-082: without a group in that direction there is nowhere to move to.
#[test]
fn move_to_group_when_there_is_none_should_fail_and_change_nothing() {
    // Arrange
    let (shell, paths) = shell_with(&["a", "b"]);
    run_for(&shell, NEW_VERTICAL, &paths[0]);

    // Act
    let outcomes = [(MOVE_TO_PREVIOUS, &paths[0]), (MOVE_ALL_TO_PREVIOUS, &paths[0]), (MOVE_TO_NEXT, &paths[1]), (MOVE_ALL_TO_NEXT, &paths[1])]
        .map(|(command, path)| shell.run(command, &[("path", &path.to_string_lossy())]));

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{outcomes:?}");
    assert_eq!(groups(&shell), ">[a] | [b]");
}

/// Covers DOCWELL-078: a tab has the rows that can do something with it, and none of them is red.
#[test]
fn tab_menu_when_there_are_groups_should_have_the_rows_that_apply_to_the_tab() {
    // Arrange
    let (shell, paths) = shell_with(&["a", "b", "c"]);
    let activate = |path: &Path| run_for(&shell, "window.activate-document", path);

    // Act
    let of_the_only_group = group_rows(&shell);
    run_for(&shell, NEW_VERTICAL, &paths[0]);
    let of_the_left = group_rows(&shell);
    activate(&paths[1]);
    let of_the_right = group_rows(&shell);
    run_for(&shell, "window.float-document", &paths[1]);
    let of_the_floating = group_rows(&shell);
    run_for(&shell, "window.close-document", &paths[2]);
    activate(&paths[0]);
    let of_the_only_tab = group_rows(&shell);

    // Assert
    assert_eq!(of_the_only_group, ["New Horizontal Document Group", "New Vertical Document Group"]);
    assert_eq!(of_the_left, ["New Vertical Document Group", "Move to Next Document Group", "Move All to Next Document Group"]);
    assert_eq!(of_the_right, ["Move to Previous Document Group"]);
    assert_eq!((of_the_floating.len(), of_the_only_tab.len()), (0, 0), "{of_the_floating:?} {of_the_only_tab:?}");
}

/// Covers DOCWELL-083 and DOCWELL-084: a file opens in the group with the focus, and after the active tab is closed the next one of its group is active; only a
/// group without tabs gives the focus to another.
#[test]
fn close_document_when_its_group_has_other_tabs_should_stay_in_the_group() {
    // Arrange
    let (shell, paths) = shell_with(&["a", "b", "c"]);
    run_for(&shell, NEW_VERTICAL, &paths[0]);
    run_for(&shell, "window.activate-document", &paths[1]);
    let opened = shell.open("d.txt");
    let after_opening = groups(&shell);
    run_for(&shell, "window.activate-document", &paths[0]);
    run_for(&shell, "window.activate-document", &opened);

    // Act
    run_for(&shell, "window.close-document", &opened);
    let after_one = groups(&shell);
    run_for(&shell, "window.close-document", &paths[1]);

    // Assert
    assert_eq!(after_opening, "[a] c | >[d] b");
    assert_eq!(after_one, "[a] c | >[b]");
    assert_eq!(groups(&shell), ">[a] c");
}

/// Covers DOCWELL-084: a floating document goes back into the group that is named, at the place among its tabs, and into the one with the focus without a name.
#[test]
fn dock_document_when_a_group_is_named_should_put_the_tab_there() {
    // Arrange
    let (shell, paths) = shell_with(&["a", "b", "c"]);
    run_for(&shell, NEW_VERTICAL, &paths[0]);
    let path = paths[2].to_string_lossy();
    run_for(&shell, "window.float-document", &paths[2]);

    // Act
    let unknown = shell.run("window.dock-document", &[("path", &path), ("group", "7")]);
    let named = shell.run("window.dock-document", &[("path", &path), ("group", "1"), ("index", "1")]);

    // Assert
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
    assert_eq!((named, groups(&shell)), (CommandOutcome::Completed, "[a] | >b [c]".to_owned()));
}

/// Covers DOCWELL-077: the groups are drawn side by side or one above the other, equally large, each with its own tabs, and a click on a tab moves the focus.
#[test]
fn render_when_there_are_groups_should_draw_each_with_its_own_tabs() {
    for (command, is_side_by_side) in [(NEW_VERTICAL, true), (NEW_HORIZONTAL, false)] {
        // Arrange
        let (mut shell, paths) = shell_with(&["a", "b", "c"]);
        let mut window = shell.open_window();

        // Act
        run_for(&shell, command, &paths[0]);
        window.run_until_parked();
        let [first, second] = [0, 1].map(|index| bounds_of(&mut window, format!("document-group-{index}")).expect("the group is drawn"));
        let [first_tab, second_tab] = ["a.txt", "b.txt"].map(|name| tab_bounds(&mut window, name).expect("the tab is drawn"));
        window.simulate_click(second_tab.center(), Modifiers::none());
        window.run_until_parked();

        // Assert
        assert!(first.contains(&first_tab.center()) && second.contains(&second_tab.center()), "{first:?} {second:?}");
        if is_side_by_side {
            assert!(first.right() < second.left() && first.top() == second.top(), "{first:?} {second:?}");
        } else {
            assert!(first.bottom() < second.top() && first.left() == second.left(), "{first:?} {second:?}");
        }
        let difference = [first.size.width - second.size.width, first.size.height - second.size.height].map(|size| f32::from(size).abs());
        assert!(difference.iter().all(|size| *size < 2.0), "{first:?} {second:?}");
        assert_eq!(groups(&shell), "[a] c | >[b]");
    }
}

/// Covers SOLSTATE-037: the groups come back with their solution, with their tabs, what each showed, their direction and their room.
#[test]
fn open_solution_when_there_were_groups_should_bring_them_back() {
    // Arrange
    let files = SolutionOnDisk::new();
    let paths = ["Shop/a.txt", "Shop/b.txt", "Shop/c.txt", "Shop/d.txt"].map(|name| files.write(name, "text\n"));
    let before = ReopeningShell::new(&files);
    before.open_solution(&files);
    before.open(&paths.iter().rev().map(PathBuf::as_path).collect::<Vec<_>>());
    for path in [&paths[0], &paths[2]] {
        before.run(NEW_HORIZONTAL, &[("path", &path.to_string_lossy())]);
    }
    let left = before.state("shell.documents");
    before.close_solution();
    let after = ReopeningShell::new(&files);

    // Act
    after.open_solution(&files);

    // Assert
    let returned = after.state("shell.documents");
    assert_eq!(layout(&left), ">a [c] | [d] | [b]");
    assert_eq!(layout(&returned), layout(&left));
    assert_eq!(returned.get("groupDirection"), Some(&json!("one-above-the-other")));
    let shares = |state: &Value| [0, 1, 2].map(|index| state.pointer(&format!("/groups/{index}/share")).and_then(Value::as_f64).unwrap_or_default());
    assert!(shares(&left).iter().zip(shares(&returned)).all(|(old, new)| (old - new).abs() < 0.001), "{left} {returned}");
}

/// Covers SOLSTATE-031 and SOLSTATE-037: for an agent that opens the solution, the documents in its folders come back in their groups, a group without any of
/// them is left out, and what is remembered stays as it is for the user.
#[test]
fn open_solution_when_an_agent_opens_it_should_bring_back_groups_of_its_documents_and_leave_what_is_remembered() {
    // Arrange
    let files = SolutionOnDisk::new();
    let paths = ["Shop/a.txt", "Outside/b.txt", "Shop/c.txt"].map(|name| files.write(name, "text\n"));
    let before = ReopeningShell::new(&files);
    before.open_solution(&files);
    before.open(&paths.iter().rev().map(PathBuf::as_path).collect::<Vec<_>>());
    before.run(NEW_VERTICAL, &[("path", &paths[0].to_string_lossy())]);
    before.run(NEW_VERTICAL, &[("path", &paths[2].to_string_lossy())]);
    let left = layout(&before.state("shell.documents"));
    before.close_solution();
    let of_agent = ReopeningShell::new(&files);

    // Act
    of_agent.open_solution_as_agent(&files);

    // Assert
    let told = layout(&of_agent.state("shell.documents"));
    assert_eq!(left.matches(" | ").count(), 2, "{left}");
    assert!(told.matches(" | ").count() == 1 && !told.contains("b.txt"), "{told}");
    of_agent.close_solution();
    let after = ReopeningShell::new(&files);
    after.open_solution(&files);
    assert_eq!(layout(&after.state("shell.documents")), left);
}
