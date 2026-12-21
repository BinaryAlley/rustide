//! Behavior tests for how the Git Changes window is drawn (specs/git/git-changes.md, GITCHANGES-003 to GITCHANGES-006, and specs/git/shared-behavior.md,
//! GITBASE-015, GITBASE-020 and GITBASE-022).

use std::time::Duration;

use gpui::{Bounds, Pixels, px};
use rustide_git::{ChangedFile, CommitCounts, fixtures::RepositorySnapshotOverrides};
use rustide_testkit::Override;
use rustide_theme::Theme;

use crate::changes_window::{
    BRANCH_BOX, COMMIT_BUTTON, COMMIT_MENU_BUTTON, COMMITS_LINE, CONTENT, ChangesWindow, DONE, MESSAGE_BOX, PROGRESS_LINE, WINDOW_SCROLL_BAR, header, modified,
    row_part, row_selector, sample_files, snapshot_of, snapshot_with, staged, tree,
};

/// Returns `count` files in the top folder that `make` makes.
fn many(count: usize, make: fn(&str) -> ChangedFile) -> Vec<ChangedFile> {
    (0..count).map(|index| make(&format!("{index:05}.txt"))).collect()
}

/// Returns the places of the rows among the first `count` of `section` that are laid out, each with its top.
fn drawn_rows(changes: &mut ChangesWindow, section: &str, count: usize) -> Vec<(usize, Pixels)> {
    (0..count).filter_map(|index| changes.git.window.debug_bounds(row_selector(section, index)).map(|bounds| (index, bounds.top()))).collect()
}

/// Covers GITCHANGES-003, GITCHANGES-004, GITCHANGES-006 and GITREMOTE-001: the parts stand one below the other, and the header of Stashes is at the bottom.
#[test]
fn render_when_a_repository_is_shown_should_draw_the_parts_from_top_to_bottom() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    let parts = [BRANCH_BOX, COMMITS_LINE, MESSAGE_BOX, COMMIT_BUTTON, header("related-items"), header("changes"), tree("changes"), header("stashes")];
    let buttons = ["git.fetch-button", "git.pull-button", "git.push-button", "git.sync-button", "git-additional-operations-button"];

    // Act
    let content = changes.bounds(CONTENT);
    let drawn = parts.map(|part| changes.bounds(part));
    let places = buttons.map(|button| changes.bounds(button));

    // Assert
    for ((upper, lower), part) in drawn.iter().zip(drawn.iter().skip(1)).zip(parts) {
        assert!(upper.bottom() <= lower.top(), "{part} is above the next one: {upper:?}, {lower:?}");
    }
    for (part, bounds) in parts.iter().zip(drawn) {
        assert!(content.left() <= bounds.left() && bounds.right() <= content.right(), "{part} is inside: {bounds:?}, {content:?}");
    }
    let [branch_box, .., changes_tree, stashes] = drawn;
    assert!(content.bottom() - stashes.bottom() <= px(12.0), "Stashes is at the bottom: {stashes:?}, {content:?}");
    assert!(changes_tree.size.height > content.size.height / 2.0, "Changes fills what is left: {changes_tree:?}");
    assert!(places[0].left() >= branch_box.right() && places[0].top() < branch_box.bottom(), "right of the branch box: {places:?}");
    assert!(places.iter().zip(places.iter().skip(1)).all(|(left, right)| left.right() <= right.left()), "left to right: {places:?}");
}

/// Covers GITCHANGES-045 and GITCHANGES-048 and the measurements of the tree: each level is indented by the same step, and the letters are in one column at the
/// right. A long name ends before its letter.
#[test]
fn render_when_rows_are_drawn_should_indent_them_and_keep_the_letters_in_one_column() {
    // Arrange
    let long_name = format!("{}.cs", "long-name".repeat(30));
    let files = sample_files().into_iter().chain([modified(&format!("src/{long_name}"))]).collect();
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let metrics = Theme::dark().metrics;
    let [folder, file, at_top, long_row] =
        ["src", "Cart.cs", "app.txt", &long_name].map(|name| changes.index_of("changes", name).expect("the row is in the tree"));

    // Act
    let texts = [0, folder, file].map(|index| changes.bounds(row_part("changes", index, "text")).left());
    let letters = [file, at_top, long_row].map(|index| changes.bounds(row_part("changes", index, "letter")));
    let long_text = changes.bounds(row_part("changes", long_row, "text"));
    let rows = [0, 1].map(|index| changes.bounds(row_selector("changes", index)).top());

    // Assert
    assert_eq!([texts[1] - texts[0], texts[2] - texts[1]], [px(metrics.git_changes_tree_indent.get()); 2]);
    assert!(letters.iter().all(|letter| letter.center().x == letters[0].center().x), "one column: {letters:?}");
    assert!(long_text.right() <= letters[2].left(), "the name ends before the letter: {long_text:?}, {:?}", letters[2]);
    assert_eq!(rows[1] - rows[0], px(metrics.git_changes_tree_row_height.get()));
}

/// The widths of the window's parts.
#[derive(Debug, PartialEq)]
struct Widths {
    /// The branch box, the message box and the tree.
    boxes: [Pixels; 3],
    /// The Commit button and Sync.
    buttons: [Pixels; 2],
    /// What is right of Sync.
    right_of_sync: Pixels,
}

/// Covers GITCHANGES-005: the boxes follow the width and the buttons do not. Below 250 px the content keeps its width.
#[test]
fn render_when_the_window_gets_wider_or_narrower_should_change_the_boxes_only() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");

    // Act
    let [wide, usual, narrow, narrower] = [2_400.0, 1_600.0, 900.0, 700.0].map(|main_window_width| {
        changes.resize(main_window_width, 1_000.0);
        let content = changes.bounds(CONTENT);
        let sync = changes.bounds("git.sync-button");
        Widths {
            boxes: [BRANCH_BOX, MESSAGE_BOX, tree("changes")].map(|part| changes.bounds(part).size.width),
            buttons: [changes.bounds(COMMIT_BUTTON).size.width, sync.size.width],
            right_of_sync: content.right() - sync.right(),
        }
    });

    // Assert
    assert!(wide.boxes.iter().zip(&usual.boxes).all(|(more, less)| more > less), "the boxes grow: {wide:?}, {usual:?}");
    assert_eq!((wide.buttons, wide.right_of_sync), (usual.buttons, usual.right_of_sync), "the buttons keep their size and stay at the right");
    assert_eq!((narrower.boxes, narrower.buttons), (narrow.boxes, narrow.buttons), "the content keeps its width of 250 px");
    assert!(usual.boxes.iter().zip(&narrow.boxes).all(|(more, less)| more > less), "which is less than the usual one: {usual:?}, {narrow:?}");
}

/// Covers GITCHANGES-004: two trees share the room by the number of their rows, and a small one is shown as a whole.
#[test]
fn render_when_two_sections_are_open_should_share_the_room_by_their_rows() {
    // Arrange
    let row_height = px(Theme::dark().metrics.git_changes_tree_row_height.get());

    // Act
    let [equal, more_staged, few_staged] = [(300, 300), (300, 100), (2, 300)].map(|(staged_count, changes_count)| {
        let files = many(staged_count, staged).into_iter().chain(many(changes_count, modified)).collect();
        let mut changes = ChangesWindow::with_files(files).expect("the window opens");
        ["staged", "changes"].map(|section| changes.bounds(tree(section)).size.height)
    });

    // Assert
    assert!((equal[0] - equal[1]).abs() <= row_height, "the same for both: {equal:?}");
    assert!(more_staged[0] > more_staged[1] * 2.0, "more room for more rows: {more_staged:?}");
    assert!(few_staged[0] >= row_height * 3.0 && few_staged[0] < row_height * 5.0, "three rows need no more: {few_staged:?}");
    assert!(few_staged[1] > few_staged[0] * 3.0, "the other one gets the rest: {few_staged:?}");
}

/// Covers GITCHANGES-004: when the window is too low for three rows in each tree, it scrolls as a whole.
#[test]
fn render_when_the_window_is_too_low_should_scroll_as_a_whole() {
    // Arrange
    let files = many(50, staged).into_iter().chain(many(50, modified)).collect();
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let is_bar_drawn_at_first = changes.is_drawn(WINDOW_SCROLL_BAR);
    changes.resize(1_800.0, 300.0);
    let is_bar_drawn_later = changes.is_drawn(WINDOW_SCROLL_BAR);
    let before = changes.bounds(BRANCH_BOX).top();

    // Act
    changes.scroll(COMMIT_BUTTON, 60.0);
    let after = changes.bounds(BRANCH_BOX).top();
    let heights = ["staged", "changes"].map(|section| changes.bounds(tree(section)).size.height);

    // Assert
    let least = px(Theme::dark().metrics.git_changes_tree_row_height.get()) * 3.0;
    assert_eq!((is_bar_drawn_at_first, is_bar_drawn_later), (false, true));
    assert_eq!(before - after, px(60.0));
    assert!(heights.iter().all(|height| *height >= least), "both trees have three rows: {heights:?}");
}

/// Covers GITBASE-020: of 10,000 files only those in view are laid out, at the top and after scrolling far down.
#[test]
fn render_when_there_are_10_000_files_should_lay_out_only_the_visible_rows() {
    // Arrange
    let mut changes = ChangesWindow::with_files(many(10_000, modified)).expect("the window opens");
    let row_height = Theme::dark().metrics.git_changes_tree_row_height.get();

    // Act
    let at_top = drawn_rows(&mut changes, "changes", 10_001);
    changes.scroll(tree("changes"), row_height * 5_000.0);
    let in_the_middle = drawn_rows(&mut changes, "changes", 10_001);

    // Assert
    let in_view = changes.bounds(tree("changes")).size.height / px(row_height);
    for rows in [&at_top, &in_the_middle] {
        let count = u16::try_from(rows.len()).map(f32::from).expect("there are few");
        assert!((in_view - 2.0..=in_view + 3.0).contains(&count), "{count} rows are laid out where {in_view} are in view");
    }
    assert_eq!(at_top.first().map(|(index, _)| *index), Some(0));
    assert!(in_the_middle.first().is_some_and(|(index, _)| (4_998..=5_000).contains(index)), "first: {:?}", in_the_middle.first());
}

/// Covers GITCHANGES-055 and GITBASE-015: reading again moves nothing that is in view, also when files came and went elsewhere, and the selected row stays in
/// view.
#[test]
fn render_when_the_state_is_read_again_should_not_scroll() {
    // Arrange
    let mut changes = ChangesWindow::with_files(many(500, modified)).expect("the window opens");
    changes.scroll(tree("changes"), 2_005.0);
    let before = drawn_rows(&mut changes, "changes", 501);

    // Act
    changes.read_again(many(500, modified)).expect("the repository is read");
    let unchanged = drawn_rows(&mut changes, "changes", 501);
    changes.run_on("git.select-change", "changes", "00110.txt");
    let with_selection = drawn_rows(&mut changes, "changes", 501);
    let files = many(500, modified).into_iter().skip(1).chain([modified("zzz.txt")]).collect();
    changes.read_again(files).expect("the repository is read");

    // Assert
    let selected = changes.index_of("changes", "00110.txt").expect("it is still there");
    assert!(before.first().is_some_and(|(index, _)| *index >= 99), "it is scrolled: {:?}", before.first());
    assert_eq!(unchanged, before);
    assert_eq!(with_selection, before, "the selected row is in view already");
    assert_eq!(selected, 110, "one row above it has gone");
    assert!(changes.is_drawn(row_selector("changes", selected)), "the selected file stays in view");
}

/// Covers GITCHANGES-006 and GITCHANGES-008: a click on a header collapses the section and opens it again, unless the section comes in a later stage.
#[test]
fn header_when_clicked_should_collapse_and_expand_the_section() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    let top = changes.bounds(header("changes")).top();

    // Act
    changes.click(header("changes"));
    let collapsed = (changes.is_drawn(tree("changes")), changes.bounds(header("changes")).top());
    changes.click(header("changes"));
    let is_expanded = changes.is_drawn(tree("changes"));
    for section in ["related-items", "stashes"] {
        changes.click(header(section));
    }

    // Assert
    assert_eq!((collapsed, is_expanded), ((false, top), true));
    assert_eq!(["related-items", "stashes"].map(|section| changes.is_drawn(tree(section))), [false; 2], "these come later");
}

/// Covers GITBASE-022: a read shows the progress line only once it has taken a second, along the top of the window.
#[test]
fn progress_line_when_a_read_takes_long_should_show_until_it_ends() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    let top = changes.bounds(CONTENT).top();
    changes.git.shell.refresh();

    // Act
    changes.git.shell.pass(Duration::from_millis(900));
    let early = changes.git.bounds(PROGRESS_LINE);
    changes.git.shell.pass(Duration::from_millis(200));
    let late = changes.bounds(PROGRESS_LINE);
    changes.git.shell.answer_reads(&snapshot_with(sample_files()));

    // Assert
    assert_eq!((early, changes.git.bounds(PROGRESS_LINE)), (None, None));
    assert!((late.top() - top).abs() <= px(2.0), "it is at the top: {late:?}, {top:?}");
}

/// Covers GITBASE-031: an operation shows the line after half a second.
#[test]
fn progress_line_when_an_operation_takes_long_should_show_until_it_ends() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    changes.run("git.stage-all", &[]);

    // Act
    changes.git.shell.pass(Duration::from_millis(400));
    let early = changes.is_drawn(PROGRESS_LINE);
    changes.git.shell.pass(Duration::from_millis(200));
    let late = changes.is_drawn(PROGRESS_LINE);
    changes.git.shell.end_next_operation(DONE, &snapshot_with(Vec::new())).expect("the operation ran");

    // Assert
    assert_eq!((early, late, changes.is_drawn(PROGRESS_LINE)), (false, true, false));
}

/// Covers GITBASE-070, GITCHANGES-020 and GITREMOTE-003: what comes later is marked where it is drawn, and what works is not.
#[test]
fn render_when_the_window_opens_should_mark_what_comes_later() {
    // Arrange
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        files: Override::Fixed(vec![modified("one.txt")]),
        commit_counts: Override::Fixed(Some(CommitCounts { outgoing: 1, incoming: 0 })),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    let later: [&str; 0] = [];
    let now = [
        COMMIT_BUTTON,
        COMMIT_MENU_BUTTON,
        "git.stage-all-button",
        "git-additional-operations-button",
        "git-branch-box-arrow",
        "git.fetch-button",
        "git.pull-button",
        "git.push-button",
        "git.sync-button",
    ];

    // Act
    let washes = changes.git.boxes_painted(Theme::dark().colors.not_implemented_icon_wash);
    let is_marked = |bounds: Bounds<Pixels>| washes.iter().any(|wash| wash.intersects(&bounds));

    // Assert
    for part in later {
        assert!(is_marked(changes.bounds(part)), "{part} is marked: {washes:?}");
    }
    for part in now {
        assert!(!is_marked(changes.bounds(part)), "{part} works: {washes:?}");
    }
}

/// Covers GITCHANGES-045 and the measurements of the tree in specs/git/git-changes.md: the rows of the Git Changes tree are 20 px high and each level is
/// indented by 16 px.
#[test]
fn render_when_git_rows_are_drawn_should_use_the_measured_row_height_and_indent() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("src/Cart.cs")]).expect("the window opens");
    let [folder, file] = ["src", "Cart.cs"].map(|name| changes.index_of("changes", name).expect("the row is in the tree"));

    // Act
    let tops = [folder, file].map(|index| changes.bounds(row_selector("changes", index)).top());
    let texts = [folder, file].map(|index| changes.bounds(row_part("changes", index, "text")).left());

    // Assert
    assert_eq!(tops[1] - tops[0], px(20.0), "the measured height of a row");
    assert_eq!(texts[1] - texts[0], px(16.0), "the measured indent of a level");
}

/// Covers GITCHANGES-030 and the measurements of the message box: the strip below the text holds the "#" button at its right end.
#[test]
fn message_box_when_drawn_should_have_the_issue_button_in_its_strip() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");

    // Act
    let (message_box, issue) = (changes.bounds(MESSAGE_BOX), changes.bounds("git-issue-reference"));

    // Assert
    assert_eq!((issue.size.width, issue.size.height), (px(14.0), px(14.0)), "the measured size of the glyph");
    assert!(issue.top() >= message_box.bottom(), "it stands in the strip below the text area: {issue:?}, {message_box:?}");
    assert!((px(5.0)..=px(9.0)).contains(&(message_box.right() - issue.right())), "it ends before the box's right border: {issue:?}");
    assert!(issue.left() > message_box.left() + message_box.size.width / 2.0, "it is at the right end: {issue:?}, {message_box:?}");
}

/// Covers GITCHANGES-006 and THEMEDARK-170: while the pointer rests on a section's header, a 1 px line runs along its top across the whole width
/// of the window.
#[test]
fn header_when_the_pointer_rests_on_it_should_mark_its_top_across_the_window() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    let header_bounds = changes.bounds(header("changes"));
    let content = changes.bounds(CONTENT);

    // Act
    changes.git.point_at(header("changes"));
    let lines = changes.git.boxes_painted(Theme::dark().colors.git_section_hover_line);

    // Assert
    let line = lines.iter().find(|line| (line.top() - header_bounds.top()).abs() <= px(1.0)).copied();
    let line = line.unwrap_or_else(|| panic!("the header under the pointer has a line: {lines:?}"));
    assert!((line.left() - content.left()).abs() <= px(1.0), "it starts at the window's left border: {line:?}, {content:?}");
    assert!((line.right() - content.right()).abs() <= px(1.0), "it ends at the window's right border: {line:?}, {content:?}");
}

/// Covers THEMEDARK-168 and GITCHANGES-007: a header button under the pointer gets the lighter fill and border, and loses them when the pointer leaves it.
#[test]
fn header_button_when_the_pointer_rests_on_it_should_show_its_hover_fill_and_border() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    changes.show();
    let theme = Theme::dark();
    let button = changes.bounds("git.stage-all-button");

    // Act
    changes.git.point_at("git.stage-all-button");
    let hovered = [
        changes.git.boxes_painted(theme.colors.git_header_button_hover_fill).iter().any(|fill| fill.intersects(&button)),
        changes.git.boxes_painted(theme.colors.git_header_button_hover_border).iter().any(|border| border.intersects(&button)),
    ];
    changes.git.point_at(MESSAGE_BOX);
    let left = changes.git.boxes_painted(theme.colors.git_header_button_hover_fill).iter().any(|fill| fill.intersects(&button));

    // Assert
    assert_eq!((hovered, left), ([true, true], false), "the hover fill and border belong to the button under the pointer");
}
