//! Unit tests for [`FollowedPlaces`], [`FollowedFiles`] and [`Asker`].

use std::{fs, path::Path, sync::Arc};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, FileAccess, FolderPlace, OUTSIDE_REFUSAL};
use tempfile::TempDir;

use crate::{
    ChangeKind, CommitFile, RepositoryPath,
    changes_filter::ChangesFilter,
    compared_commits_access::{Asker, FollowedFiles, FollowedPlaces},
};

/// The agent of these tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));

/// Returns what an agent may use whose connection was given `folder`, and nothing else.
fn access_of_an_agent_given(folder: &Path) -> FileAccess {
    TestAppContext::single().update(|app| {
        AgentFolders::give(app, AgentConnectionId::new(1), vec![FolderPlace::new(folder).follow()]);
        FileAccess::of(app, AGENT)
    })
}

/// Returns the file at `path`, which was at `old_path` before if that is given.
fn file(old_path: Option<&str>, path: &str) -> CommitFile {
    let place = |text: &str| RepositoryPath::from_bytes(text.as_bytes().to_vec());
    CommitFile { path: place(path), old_path: old_path.map(place), kind: ChangeKind::Modified }
}

/// Returns a repository with the folder `App`, in which `Lane` and the place of the file `Linked.cs` are links to the folder `Outside` beside `App`.
fn repository_with_links() -> TempDir {
    let repository = TempDir::new().expect("a temporary folder can be created");
    let (application, outside) = (repository.path().join("App"), repository.path().join("Outside"));
    fs::create_dir_all(application.join("Plain")).expect("the folder is new");
    fs::create_dir_all(&outside).expect("the folder is new");
    for link in ["Lane", "Linked.cs"] {
        link_folder(&outside, &application.join(link)).expect("a link can be made");
    }
    repository
}

#[test]
fn check_told_when_links_lead_outside_should_close_what_is_behind_them() {
    // Arrange
    let repository = repository_with_links();
    let access = access_of_an_agent_given(&repository.path().join("App"));
    let files = [
        file(None, "App/Kept.cs"),
        file(None, "App/Lane/Behind.cs"),
        file(None, "App/Linked.cs"),
        file(None, "App/Plain/Gone.cs"),
        file(None, "App/Removed/Gone.cs"),
        file(Some("Outside/Was.cs"), "App/Moved.cs"),
    ];
    let cases = [
        ("a file beside links", "App/Kept.cs", Ok(())),
        ("a file behind a link", "App/Lane/Behind.cs", Err(OUTSIDE_REFUSAL.to_owned())),
        ("a link in the place of a file", "App/Linked.cs", Err(OUTSIDE_REFUSAL.to_owned())),
        ("a file that is not there", "App/Plain/Gone.cs", Ok(())),
        ("a folder that is not there", "App/Removed/Gone.cs", Ok(())),
        ("a name outside", "Outside/Was.cs", Err(OUTSIDE_REFUSAL.to_owned())),
        ("a folder in which no file differs", "App/Other/New.cs", Err(OUTSIDE_REFUSAL.to_owned())),
    ];
    let places = FollowedPlaces::of(repository.path(), &files, &access);

    for (case, path, expected) in cases {
        // Act
        let result = Asker { access: &access, places: Some(&places) }.check_told(&repository.path().join(path));

        // Assert
        assert_eq!(result, expected, "case: {case}");
    }
}

#[test]
fn check_told_when_nobody_has_looked_should_close_every_file_to_an_agent_only() {
    // Arrange
    let repository = repository_with_links();
    let path = repository.path().join("App/Kept.cs");
    let of_agent = access_of_an_agent_given(&repository.path().join("App"));
    let of_person = TestAppContext::single().update(|app| FileAccess::of(app, CommandOrigin::User));

    // Act
    let told = [of_agent, of_person].map(|access| Asker { access: &access, places: None }.check_told(&path));

    // Assert
    assert_eq!(told, [Err(OUTSIDE_REFUSAL.to_owned()), Ok(())]);
}

#[test]
fn check_named_when_a_folder_above_leads_outside_should_refuse_what_no_file_differs_in() {
    // Arrange
    let repository = repository_with_links();
    let access = access_of_an_agent_given(&repository.path().join("App"));
    let places = FollowedPlaces::of(repository.path(), &[file(None, "App/Lane/Behind.cs"), file(None, "App/Kept.cs")], &access);
    let cases = [
        ("behind the link", "App/Lane/Nothing.cs", Err(OUTSIDE_REFUSAL.to_owned())),
        ("deep behind the link", "App/Lane/Deep/Nothing.cs", Err(OUTSIDE_REFUSAL.to_owned())),
        ("beside it", "App/Nothing.cs", Ok(())),
        ("where nobody looked", "App/Plain/Nothing.cs", Ok(())),
    ];

    for (case, path, expected) in cases {
        // Act
        let result = Asker { access: &access, places: Some(&places) }.check_named(&repository.path().join(path));

        // Assert
        assert_eq!(result, expected, "case: {case}");
    }
}

#[test]
fn of_when_a_name_is_closed_to_the_agent_should_not_look_there() {
    // Arrange
    let repository = repository_with_links();
    let access = access_of_an_agent_given(&repository.path().join("App"));

    // Act
    let places = FollowedPlaces::of(repository.path(), &[file(Some("Outside/Was.cs"), "App/Kept.cs")], &access);

    // Assert
    assert!(places.of_file(&repository.path().join("App/Kept.cs")).is_some());
    assert_eq!(places.of_file(&repository.path().join("Outside/Was.cs")), None);
}

#[test]
fn is_same_as_when_a_link_was_put_in_the_place_of_a_folder_should_tell_that() {
    // Arrange
    let repository = repository_with_links();
    let access = access_of_an_agent_given(&repository.path().join("App"));
    let look = || FollowedPlaces::of(repository.path(), &[file(None, "App/Plain/Kept.cs")], &access);
    let (before, unchanged) = (look(), look());
    let plain = repository.path().join("App").join("Plain");
    fs::remove_dir(&plain).expect("the folder is empty");
    link_folder(&repository.path().join("Outside"), &plain).expect("a link can be made");

    // Act
    let is_same = [&unchanged, &look()].map(|now| before.is_same_as(now));

    // Assert
    assert_eq!(is_same, [true, false]);
}

#[test]
fn known_to_when_agents_look_should_give_each_its_own() {
    // Arrange
    let other = CommandOrigin::Agent(Some(AgentConnectionId::new(2)));
    let [of_all, of_agent] = [(), ()].map(|()| Arc::new(FollowedPlaces::default()));
    let mut followed = FollowedFiles::default();
    let is = |known: Option<&Arc<FollowedPlaces>>, expected: &Arc<FollowedPlaces>| known.is_some_and(|places| Arc::ptr_eq(places, expected));

    // Act
    let before = followed.known_to(AGENT).is_some();
    followed.keep(CommandOrigin::User, Arc::clone(&of_all));
    let from_all = is(followed.known_to(AGENT), &of_all);
    followed.begin(AGENT, |_| false);
    let while_looking = (followed.known_to(AGENT).is_some(), is(followed.known_to(other), &of_all));
    followed.keep(AGENT, Arc::clone(&of_agent));
    let afterwards = (is(followed.known_to(AGENT), &of_agent), is(followed.known_to(other), &of_all));
    followed.begin(other, |known| known == AGENT);
    let after_its_end = is(followed.known_to(AGENT), &of_all);

    // Assert
    assert!(!before, "nobody has looked");
    assert!(from_all, "what was found for everybody counts at first");
    assert_eq!(while_looking, (false, true));
    assert_eq!(afterwards, (true, true));
    assert!(after_its_end, "what an agent found that is gone is forgotten");
}

#[test]
fn count_left_when_files_are_closed_should_count_only_those_that_are_open_and_match() {
    // Arrange
    let repository = repository_with_links();
    let access = access_of_an_agent_given(&repository.path().join("App"));
    let files = [file(None, "App/Kept.cs"), file(None, "App/Lane/Kept.cs"), file(None, "Outside/Kept.cs"), file(Some("Outside/Was.cs"), "App/Plain/Kept.cs")];
    let places = FollowedPlaces::of(repository.path(), &files, &access);
    let asker = Asker { access: &access, places: Some(&places) };

    // Act
    let counts = ["kept", "LANE", "outside", "other", ""].map(|text| asker.count_left(repository.path(), &files, &ChangesFilter::new(text)));

    // Assert
    assert_eq!(counts, [1, 0, 0, 0, 1]);
}

#[test]
fn count_for_when_another_one_or_another_filter_was_counted_should_tell_nothing() {
    // Arrange
    let other = CommandOrigin::Agent(Some(AgentConnectionId::new(2)));
    let [counted, newer] = ["closed", "open"].map(ChangesFilter::new);
    let mut followed = FollowedFiles::default();
    followed.keep_count(CommandOrigin::User, counted.clone(), 7);
    followed.keep_count(AGENT, counted.clone(), 1);

    // Act
    let told = [(AGENT, &counted), (AGENT, &newer), (other, &counted)].map(|(asker, filter)| followed.count_for(asker, filter));
    followed.begin(AGENT, |_| false);
    let while_looking = followed.count_for(AGENT, &counted);

    // Assert
    assert_eq!((told, while_looking), ([Some(1), None, None], None));
}
