//! Unit tests for [`FollowedPaths`].

use std::path::{Path, PathBuf};

use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_platform::PathDestination;

use crate::comparison_access::{FollowedPaths, FoundPaths};

/// Returns what a look finds for the paths called `names`, which lead where they say.
fn found(names: [&str; 2]) -> FoundPaths {
    names.map(|name| (PathBuf::from(name), PathDestination::by_name(Path::new(name))))
}

#[test]
fn keep_when_an_older_look_ends_last_should_keep_what_the_newer_one_found() {
    // Arrange
    let mut followed = FollowedPaths::default();
    let [first, second] = [1, 2].map(|number| CommandOrigin::Agent(Some(AgentConnectionId::new(number))));
    let (older, newer) = (followed.begin_look(), followed.begin_look());
    followed.keep(newer, found(["New.cs", "Now.cs"]), Some(second));

    // Act
    followed.keep(older, found(["Old.cs", "Now.cs"]), Some(first));

    // Assert
    assert!(followed.are_of(&["New.cs", "Now.cs"].map(PathBuf::from)), "commands go by the newer look");
    assert_eq!(followed.use_up(first), Some(found(["Old.cs", "Now.cs"])), "the reading that waited for the older look has it");
    assert_eq!((followed.use_up(first), followed.use_up(second)), (None, Some(found(["New.cs", "Now.cs"]))));
}
