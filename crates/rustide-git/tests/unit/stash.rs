//! Unit tests for [`Stash`] and what its message, branch, age and tooltip say.

use std::{collections::BTreeMap, env::temp_dir};

use crate::{
    ChangeKind, ChangeSection, ChangedFile, RepositoryPath, RepositorySnapshot, Stash,
    stash::{age_text, stash_message_and_branch, stashed_file_count},
};

/// Returns a stash with the given values, and the rest pinned to fixed ones.
fn stash(timestamp: i64) -> Stash {
    Stash {
        id: "5478b3d420532cd6049f80d7c1bc3e39a8be4a50".to_owned(),
        subject: "On main: cart rounding".to_owned(),
        message: "cart rounding".to_owned(),
        branch: "feature/cart-total".to_owned(),
        date: "2026-12-21 09:29:03 +0200".to_owned(),
        timestamp,
        place: "stash@{0}".to_owned(),
        base_commit: "16908a2237807f041f596c456f4598b23adef5a6".to_owned(),
        file_count: 4,
    }
}

/// Covers GITSTASH-011 and GITSTASH-002: a message the user gave is the stash's message with its branch, and Git's own description stays when there was
/// none.
#[test]
fn stash_message_and_branch_when_message_is_given_by_the_user_should_take_it_off_the_git_description() {
    // Arrange
    let cases = [
        ("On main: cart rounding", "cart rounding", "main"),
        ("On feature/cart-total: first line\nsecond line", "first line\nsecond line", "feature/cart-total"),
        ("WIP on main: 16908a2 start", "WIP on main: 16908a2 start", "main"),
        ("A message Git did not make", "A message Git did not make", ""),
    ];

    for (raw, message, branch) in cases {
        // Act
        let (shown_message, shown_branch) = stash_message_and_branch(raw);

        // Assert
        assert_eq!((shown_message.as_str(), shown_branch.as_str()), (message, branch), "case: {raw}");
    }
}

/// Covers GITSTASH-002: the age is written in the unit that fits, with the singular for one.
#[test]
fn age_text_when_times_differ_should_name_the_largest_unit() {
    // Arrange
    let now = 1_800_000_000_i64;
    let cases = [
        (0, "just now"),
        (59, "just now"),
        (60, "1 minute ago"),
        (125, "2 minutes ago"),
        (7_200, "2 hours ago"),
        (86_400, "1 day ago"),
        (3 * 86_400, "3 days ago"),
        (31 * 86_400, "1 month ago"),
        (400 * 86_400, "1 year ago"),
        (-50, "just now"),
    ];

    for (seconds_ago, expected) in cases {
        // Act
        let text = age_text(now - seconds_ago, now);

        // Assert
        assert_eq!(text, expected, "case: {seconds_ago}");
    }
}

/// Covers GITSTASH-002: the dimmer text of a row names the branch and the age, and the tooltip the message, the date and the number of files.
#[test]
fn stash_when_shown_in_a_row_should_name_branch_age_and_files() {
    // Arrange
    let now = 1_800_000_000_i64;
    let shown = stash(now - 7_200);

    // Act
    let detail = shown.row_detail(now);
    let tooltip = shown.tooltip();

    // Assert
    assert_eq!(detail, " · feature/cart-total · 2 hours ago");
    assert!(tooltip.contains("cart rounding") && tooltip.contains("2026-12-21 09:29:03 +0200") && tooltip.contains("4 files"), "tooltip: {tooltip}");
    assert_eq!(shown.first_line(), "cart rounding");
}

/// Covers GITSTASH-011: the number of files a stash sets aside counts unique paths, and new unstaged files stay out of Stash All and Keep Staged.
#[test]
fn stashed_file_count_when_files_are_staged_and_new_should_count_what_goes_aside() {
    // Arrange
    let file = |name: &str, section, kind| ChangedFile { path: RepositoryPath::from_bytes(name.as_bytes().to_vec()), old_path: None, section, kind };
    let snapshot = RepositorySnapshot {
        top_folder: temp_dir(),
        data_folders: Vec::new(),
        branch: Some("main".to_owned()),
        commit: Some("16908a2237807f041f596c456f4598b23adef5a6".to_owned()),
        followed_branch: None,
        commit_counts: None,
        ongoing_operation: None,
        prepared_message: None,
        last_commit: None,
        files: vec![
            file("a.txt", ChangeSection::Changes, ChangeKind::Modified),
            file("a.txt", ChangeSection::Staged, ChangeKind::Modified),
            file("new.txt", ChangeSection::Changes, ChangeKind::Added),
            file("staged.txt", ChangeSection::Staged, ChangeKind::Added),
        ],
        ignored_folders: Vec::new(),
        all_ignored_folders: Vec::new(),
        ignored_files: Vec::new(),
        stashes: Vec::new(),
        tags: Vec::new(),
        remotes: Vec::new(),
        push_remote: None,
        server_ahead: Vec::new(),
        conflict_hashes: BTreeMap::new(),
        conflict_markers: BTreeMap::new(),
        local_branch_names: Vec::new(),
        remote_branch_names: Vec::new(),
    };

    // Act
    let all = stashed_file_count(&snapshot, false);
    let keeps_staged = stashed_file_count(&snapshot, true);

    // Assert
    assert_eq!(all, 3, "a.txt, new.txt and staged.txt");
    assert_eq!(keeps_staged, 2, "a.txt and staged.txt, as new.txt stays where it is");
}

/// Covers GITBASE-097: a stash whose date is none has no age in its row and no line for the date in its tooltip.
#[test]
fn stash_when_it_has_no_date_should_leave_out_age_and_date() {
    // Arrange
    let shown = Stash { date: String::new(), ..stash(0) };

    // Act
    let texts = (shown.row_detail(1_800_000_000), shown.tooltip());

    // Assert
    assert_eq!(texts, (" · feature/cart-total".to_owned(), "cart rounding\n4 files".to_owned()));
}
