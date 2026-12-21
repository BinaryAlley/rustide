//! Unit tests for [`BranchList`] and how Git's output becomes it.

use std::{collections::BTreeMap, fmt::Write as _};

use crate::{
    Branch, BranchCommit, BranchList, UniqueCommits,
    branch_list::{parse_refs, sort_branches, unique_commits},
};

/// Returns a branch with the given name and commit, local or remote.
fn branch(name: &str, is_remote: bool, commit: &str) -> Branch {
    Branch {
        name: name.to_owned(),
        is_remote,
        commit_id: commit.to_owned(),
        date: "2026-12-19T10:30:00+00:00".to_owned(),
        author: "Ada Example <ada@example.invalid>".to_owned(),
        message: "A commit".to_owned(),
        follows: None,
        outgoing: None,
        incoming: None,
    }
}

/// Returns the fields of one line that `for-each-ref` prints, divided by the field separator.
fn ref_line(fields: &[&str]) -> String {
    fields.join("\u{1f}")
}

#[test]
fn parse_refs_when_git_prints_local_and_remote_branches_should_read_their_fields_and_sort_them() {
    // Arrange
    let text = [
        ref_line(&["refs/remotes/origin/main", "bbbb", "Ada", "ada@example.invalid", "2026-12-19T10:30:00+00:00", "Remote work", "", "", ""]),
        ref_line(&[
            "refs/remotes/origin/HEAD",
            "bbbb",
            "Ada",
            "ada@example.invalid",
            "2026-12-19T10:30:00+00:00",
            "Remote work",
            "",
            "",
            "refs/remotes/origin/main",
        ]),
        ref_line(&[
            "refs/heads/Topic",
            "cccc",
            "Grace",
            "grace@example.invalid",
            "2026-12-20T08:00:00+00:00",
            "Topic line\nsecond",
            "refs/remotes/origin/topic",
            "[ahead 2, behind 1]",
            "",
        ]),
        ref_line(&["refs/heads/main", "aaaa", "Ada", "ada@example.invalid", "2026-12-18T09:00:00+00:00", "First line\r\nsecond", "", "", ""]),
        ref_line(&["refs/heads/gone", "dddd", "Ada", "", "2026-12-18T09:00:00+00:00", "Gone", "refs/remotes/origin/gone", "[gone]", ""]),
    ]
    .join("\0\n");

    // Act
    let branches = parse_refs(&text);

    // Assert
    let names: Vec<(&str, bool)> = branches.iter().map(|branch| (branch.name.as_str(), branch.is_remote)).collect();
    assert_eq!(names, [("gone", false), ("main", false), ("Topic", false), ("origin/main", true)]);
    let topic = branches.get(2).expect("the topic branch is there");
    assert_eq!(topic.commit_id, "cccc");
    assert_eq!(topic.author, "Grace <grace@example.invalid>");
    assert_eq!(topic.message, "Topic line");
    assert_eq!(topic.follows.as_deref(), Some("origin/topic"));
    assert_eq!((topic.outgoing, topic.incoming), (Some(2), Some(1)));
    assert_eq!(branches.first().and_then(|branch| branch.follows.as_deref()), None, "a branch that is gone follows none");
    assert_eq!(branches.first().map(|branch| branch.author.as_str()), Some("Ada"));
    let remote = branches.get(3).expect("the remote branch is there");
    assert_eq!((remote.follows.clone(), remote.outgoing, remote.incoming), (None, None, None));
}

/// Covers GITBRANCH-003, GITBRANCH-004 and GITBRANCH-071: a commit subject that holds the field separator 0x1f keeps its whole message, and the branches
/// around it keep their upstream and stay in the list.
#[test]
fn parse_refs_when_a_subject_holds_the_field_separator_should_keep_the_message_and_follows() {
    // Arrange
    let text = [
        ref_line(&[
            "refs/heads/main",
            "aaaa",
            "Ada",
            "ada@example.invalid",
            "2026-12-18T09:00:00+00:00",
            "first\u{1f}second",
            "refs/remotes/origin/main",
            "[ahead 1]",
            "",
        ]),
        ref_line(&["refs/heads/topic", "bbbb", "Ada", "ada@example.invalid", "2026-12-18T09:00:00+00:00", "left\u{1f}right", "", "", ""]),
    ]
    .join("\0\n");

    // Act
    let branches = parse_refs(&text);
    let main = branches.iter().find(|branch| branch.name == "main");
    let topic = branches.iter().find(|branch| branch.name == "topic");

    // Assert
    let main = main.expect("the branch with an upstream stays in the list");
    assert!(main.message.contains("first") && main.message.contains("second"), "the first part and the second are kept: {:?}", main.message);
    assert_eq!(main.follows.as_deref(), Some("origin/main"));
    let topic = topic.expect("the other branch stays in the list");
    assert!(topic.message.contains("left") && topic.message.contains("right"), "the whole message is kept: {:?}", topic.message);
    assert_eq!(topic.follows, None);
}

#[test]
fn parse_refs_when_a_branch_follows_its_upstream_exactly_should_have_zero_counts() {
    // Arrange
    let text = ref_line(&["refs/heads/main", "aaaa", "Ada", "ada@example.invalid", "2026-12-18T09:00:00+00:00", "First", "refs/remotes/origin/main", "", ""]);

    // Act
    let branches = parse_refs(&text);

    // Assert
    let branch = branches.first().expect("one branch is read");
    assert_eq!((branch.outgoing, branch.incoming), (Some(0), Some(0)));
}

#[test]
fn sort_branches_when_names_differ_in_case_should_put_locals_first_and_sort_by_name_without_case() {
    // Arrange
    let mut branches = vec![
        branch("origin/b", true, "1"),
        branch("beta", false, "2"),
        branch("origin/A", true, "3"),
        branch("Alpha", false, "4"),
        branch("alpha", false, "5"),
    ];

    // Act
    sort_branches(&mut branches);

    // Assert
    let names: Vec<&str> = branches.iter().map(|branch| branch.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "alpha", "beta", "origin/A", "origin/b"]);
}

#[test]
fn named_when_a_local_and_a_remote_branch_share_a_name_should_return_the_local_one() {
    // Arrange
    let local = branch("origin/main", false, "1");
    let remote = branch("origin/main", true, "2");
    let list = BranchList::new(vec![remote, local.clone()], BTreeMap::default());

    // Act
    let found = list.named("origin/main").cloned();

    // Assert
    assert_eq!(found, Some(local));
}

#[test]
fn unique_commits_when_a_commit_is_only_reachable_from_one_local_branch_should_list_it_newest_first() {
    // Arrange
    // main -> base
    // topic -> two -> base
    // other -> base
    let branches = vec![branch("main", false, "base"), branch("other", false, "base"), branch("topic", false, "two")];
    let log = ["two\u{1f}base\u{1f}Second on topic\0", "base\u{1f}\u{1f}The base commit\0"].concat();

    // Act
    let unique = unique_commits(&branches, &log);

    // Assert
    let topic = unique.get("topic").expect("topic has an entry");
    assert_eq!(topic.count, 1);
    assert_eq!(topic.newest, vec![BranchCommit { id: "two".to_owned(), message: "Second on topic".to_owned() }]);
    assert_eq!(unique.get("main").map(|entry| entry.count), Some(0));
}

#[test]
fn unique_commits_when_a_remote_branch_reaches_the_commit_should_not_count_it() {
    // Arrange
    let branches = vec![branch("main", false, "shared"), branch("origin/main", true, "shared")];
    let log = "shared\u{1f}\u{1f}Shared\0";

    // Act
    let unique = unique_commits(&branches, log);

    // Assert
    assert_eq!(unique.get("main"), Some(&UniqueCommits { count: 0, newest: Vec::new() }));
}

#[test]
fn unique_commits_when_a_branch_has_many_commits_of_its_own_should_keep_the_newest_five_and_count_all() {
    // Arrange
    let branches = vec![branch("topic", false, "c6")];
    let mut log = String::new();
    for number in (1..=6_i64).rev() {
        let _written = write!(log, "c{number}\u{1f}c{}\u{1f}Commit {number}\0", number.saturating_sub(1));
    }

    // Act
    let unique = unique_commits(&branches, &log);

    // Assert
    let topic = unique.get("topic").expect("topic has an entry");
    assert_eq!(topic.count, 6);
    let ids: Vec<&str> = topic.newest.iter().map(|commit| commit.id.as_str()).collect();
    assert_eq!(ids, ["c6", "c5", "c4", "c3", "c2"]);
}

#[test]
fn unique_commits_when_a_merge_commit_brings_another_branch_in_should_count_nothing_shared() {
    // Arrange
    // main: base
    // topic: merge (parents: own, base) -> own
    let branches = vec![branch("main", false, "base"), branch("topic", false, "merge")];
    let log = "merge\u{1f}own base\u{1f}Merge\0own\u{1f}base\u{1f}Own\0base\u{1f}\u{1f}Base\0";

    // Act
    let unique = unique_commits(&branches, log);

    // Assert
    let topic = unique.get("topic").expect("topic has an entry");
    assert_eq!(topic.count, 2);
    let ids: Vec<&str> = topic.newest.iter().map(|commit| commit.id.as_str()).collect();
    assert_eq!(ids, ["merge", "own"]);
}
