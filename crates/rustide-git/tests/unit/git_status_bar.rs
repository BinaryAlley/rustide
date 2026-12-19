//! Unit tests for the glyphs of Git's items in the status bar, which nothing but a person can see (GITBAR-002, GITBAR-004).

use std::path::Path;

use rustide_testkit::Override;

use crate::{
    FollowedBranch,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
    git_status_bar::{BRANCH_ICON, CHANGED_FILES_ICON, COMMITS_ICON, FOLLOWING_BRANCH_ICON, REPOSITORY_ICON, branch_icon, repository_text},
};

/// Covers GITBAR-004. A branch on the server that was deleted is none to follow.
#[test]
fn branch_icon_when_the_branch_follows_one_on_the_server_should_have_the_badge() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let followed = |is_gone| Some(FollowedBranch { name: "origin/main".to_owned(), is_gone });

    for (followed_branch, expected) in [(followed(false), FOLLOWING_BRANCH_ICON), (followed(true), BRANCH_ICON), (None, BRANCH_ICON)] {
        let snapshot = snapshot_fixture
            .create_with(RepositorySnapshotOverrides { followed_branch: Override::Fixed(followed_branch), ..RepositorySnapshotOverrides::default() });

        // Act
        let icon = branch_icon(&snapshot);

        // Assert
        assert_eq!(icon, expected, "case: {:?}", snapshot.followed_branch);
    }
}

/// Covers AGENTS.md rule 16 and the table of glyphs: each was drawn by us, and no two items share one.
#[test]
fn branch_icon_when_the_glyphs_of_all_items_are_listed_should_be_drawn_like_the_others() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let mut icons = [BRANCH_ICON, CHANGED_FILES_ICON, COMMITS_ICON, FOLLOWING_BRANCH_ICON, REPOSITORY_ICON];
    icons.sort_unstable();

    // Act
    let missing: Vec<&str> = icons.into_iter().filter(|icon| !sources.join(format!("{icon}.pcraft")).is_file()).collect();

    // Assert
    assert_eq!(missing, [""; 0]);
    assert!(icons.iter().zip(icons.iter().skip(1)).all(|(one, next)| one != next), "two are the same: {icons:?}");
}

/// Covers GITBAR-002 for a folder whose name holds line breaks, which the status bar, a single line, cannot show.
#[test]
fn repository_text_when_the_name_of_the_folder_has_line_breaks_should_be_one_line() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(Path::new("work").join("My\nown\rShop")),
        ..RepositorySnapshotOverrides::default()
    });

    // Act
    let text = repository_text(&snapshot);

    // Assert
    assert_eq!(text, "My own Shop");
}
