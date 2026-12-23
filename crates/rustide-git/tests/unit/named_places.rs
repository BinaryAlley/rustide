//! Unit tests for [`NamedPlaces`].

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_testkit::{Override, link_folder};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FileAccess, FolderPlace, GIT_FOLDER_REFUSAL};

use crate::{
    ChangeKind, ChangeSection, ChangedFile, GitOperation, RepositoryPath, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
    named_places::{NamedPlaces, refusal_on_disk},
};

/// What an agent is told about a file in none of the folders it may use (MCPOPTIONS-059).
const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// Returns the top folder of the repository of these tests. Nothing is read from it.
fn top_folder() -> PathBuf {
    PathBuf::from(if cfg!(windows) { r"C:\work" } else { "/work" })
}

/// Returns the path on disk of `name`, whose parts are separated by slashes, below the top folder.
fn path_of(name: &str) -> PathBuf {
    name.split('/').fold(top_folder(), |path, part| path.join(part))
}

/// Returns the path of `name` below the top folder as a command takes it.
fn text_of(name: &str) -> String {
    path_of(name).to_string_lossy().into_owned()
}

/// Returns the path in the repository that is written `name`.
fn place(name: &str) -> RepositoryPath {
    RepositoryPath::from_bytes(name.as_bytes().to_vec())
}

/// Returns the repository in [`top_folder`]: changed files in the folder `Shop`, in the folder `Other` beside it and in the top folder, and in `Shop/moved`
/// a staged file that was renamed from one in `Other`.
fn snapshot() -> RepositorySnapshot {
    let changed = |path: &str, section: ChangeSection, kind: ChangeKind| ChangedFile { path: place(path), old_path: None, section, kind };
    let renamed =
        ChangedFile { path: place("Shop/moved/in.txt"), old_path: Some(place("Other/was.txt")), section: ChangeSection::Staged, kind: ChangeKind::Renamed };
    RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(top_folder()),
        files: Override::Fixed(vec![
            changed("Other/outside.txt", ChangeSection::Changes, ChangeKind::Modified),
            changed("Shop/inside.txt", ChangeSection::Changes, ChangeKind::Modified),
            renamed,
            changed("Shop/src/deep.txt", ChangeSection::Changes, ChangeKind::Modified),
            changed("top.txt", ChangeSection::Changes, ChangeKind::Modified),
        ]),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns what an agent may use whose connection was given the folder `given` of the repository, and nothing else.
fn access_of_an_agent_in(given: &str) -> FileAccess {
    access_of_an_agent_given(&if given.is_empty() { top_folder() } else { path_of(given) })
}

/// Returns what an agent may use whose connection was given `folder`, and nothing else.
fn access_of_an_agent_given(folder: &Path) -> FileAccess {
    let context = TestAppContext::single();
    let connection = AgentConnectionId::new(1);
    context.update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(folder.to_path_buf())]);
        CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(connection)), |agent_app| FileAccess::now(agent_app))
    })
}

/// Returns what a person may use.
fn access_of_a_person() -> FileAccess {
    TestAppContext::single().update(|app| CommandDispatcher::run_for(app, CommandOrigin::User, |user_app| FileAccess::now(user_app)))
}

/// Covers GITBASE-085: a person names every place of the repository, in the solution's folder or not, and the top folder itself.
#[test]
fn named_when_a_person_names_places_should_return_them_wherever_they_lie() {
    // Arrange
    let (snapshot, access) = (snapshot(), access_of_a_person());
    let places = NamedPlaces::new(&snapshot, &access);
    let cases =
        [(text_of("Shop/inside.txt"), Some("Shop/inside.txt")), (text_of("Other/outside.txt"), Some("Other/outside.txt")), (text_of("Other"), Some("Other"))];

    for (text, expected) in cases {
        // Act
        let named = places.named(&text);

        // Assert
        assert_eq!(named, Ok(expected.map(place)), "path: {text}");
    }
    assert_eq!(places.named(&top_folder().to_string_lossy()), Ok(None));
    assert_eq!(places.snapshot().top_folder, top_folder());
}

/// Covers GITBASE-085: an agent names a file in its folders, changed or not, and a folder there whose changed files all lie in its folders.
#[test]
fn named_when_an_agent_names_places_in_its_folders_should_return_them() {
    // Arrange
    let (snapshot, access) = (snapshot(), access_of_an_agent_in("Shop"));
    let places = NamedPlaces::new(&snapshot, &access);

    for name in ["Shop/inside.txt", "Shop/unchanged.txt", "Shop/src"] {
        // Act
        let named = places.named(&text_of(name));

        // Assert
        assert_eq!(named, Ok(Some(place(name))), "path: {name}");
    }
}

/// Covers GITBASE-085 and MCPOPTIONS-059, "it does not matter how the file was named": an agent gets the sentence for files outside for a file and a folder
/// beside its folder, for the top folder and a file in it, and for a path that leads outside through a parent segment, in the quoted form or out of the
/// repository.
#[test]
fn named_when_an_agent_names_places_outside_its_folders_should_return_the_sentence_for_files_outside() {
    // Arrange
    let (snapshot, access) = (snapshot(), access_of_an_agent_in("Shop"));
    let places = NamedPlaces::new(&snapshot, &access);
    let through_a_parent_segment = path_of("Shop").join("..").join("Other").join("outside.txt").to_string_lossy().into_owned();
    let quoted = format!("\"{}\"", text_of("Other/outside.txt").replace('\\', "\\\\"));
    let elsewhere = top_folder().with_file_name("elsewhere").join("file.txt").to_string_lossy().into_owned();
    let cases = [
        ("a file beside the folder", text_of("Other/outside.txt")),
        ("a folder beside the folder", text_of("Other")),
        ("the top folder", top_folder().to_string_lossy().into_owned()),
        ("a file in the top folder", text_of("top.txt")),
        ("through a parent segment", through_a_parent_segment),
        ("the quoted form", quoted),
        ("out of the repository", elsewhere),
    ];

    for (case, text) in cases {
        // Act
        let named = places.named(&text);

        // Assert
        assert_eq!(named, Err(OUTSIDE_REFUSAL.to_owned()), "case: {case}: {text}");
    }
}

/// Covers GITBASE-085, "a folder containing such a changed file": a file that was renamed from a name outside the agent's folders is refused, since a command
/// on it names the old name too, and so is every folder above it.
#[test]
fn named_when_an_agent_names_a_file_renamed_from_outside_its_folders_or_a_folder_above_it_should_refuse_it() {
    // Arrange
    let (snapshot, access) = (snapshot(), access_of_an_agent_in("Shop"));
    let places = NamedPlaces::new(&snapshot, &access);

    for name in ["Shop/moved/in.txt", "Shop/moved", "Shop"] {
        // Act
        let named = places.named(&text_of(name));

        // Assert
        assert_eq!(named, Err(OUTSIDE_REFUSAL.to_owned()), "path: {name}");
    }
}

/// Covers GITBASE-085, "A path in a folder that is closed to agents", and GITBASE-098: an agent gets the sentence of Git's own data folder for a path in it,
/// also in a folder that the agent may use.
#[test]
fn named_when_an_agent_names_a_path_in_gits_data_folder_should_return_the_sentence_of_that_folder() {
    // Arrange
    let (snapshot, access) = (snapshot(), access_of_an_agent_in("Shop"));
    let places = NamedPlaces::new(&snapshot, &access);

    // Act
    let named = places.named(&text_of("Shop/.git/config"));

    // Assert
    assert_eq!(named, Err(GIT_FOLDER_REFUSAL.to_owned()));
}

/// Covers GITBASE-093: a text that names no place of the repository is answered as before, for an agent in its folders and for a person: a path that is not
/// absolute, and for a person one that lies outside of the repository.
#[test]
fn named_when_the_text_names_no_place_should_say_why() {
    // Arrange
    let snapshot = snapshot();
    let (agent, person) = (access_of_an_agent_in("Shop"), access_of_a_person());
    let elsewhere = top_folder().with_file_name("elsewhere").join("file.txt").to_string_lossy().into_owned();

    // Act
    let relative_for_agent = NamedPlaces::new(&snapshot, &agent).named("Shop/inside.txt");
    let relative_for_person = NamedPlaces::new(&snapshot, &person).named("Shop/inside.txt");
    let elsewhere_for_person = NamedPlaces::new(&snapshot, &person).named(&elsewhere);

    // Assert
    let absolute = Err("The path has to be absolute, and \"Shop/inside.txt\" is not.".to_owned());
    assert_eq!((relative_for_agent, relative_for_person), (absolute.clone(), absolute));
    assert!(elsewhere_for_person.is_err_and(|problem| problem.contains("is not in the repository")));
}

/// Covers GITBASE-085, "A command that is left to take its path from the selected row names that row's path": a place that a command has from elsewhere is
/// checked like one it was given. A person may use each; an agent may use those in its folders, and the top folder only when it was given that.
#[test]
fn check_when_a_command_has_the_place_from_elsewhere_should_refuse_an_agent_what_it_may_not_name() {
    // Arrange
    let snapshot = snapshot();
    let (person, in_shop, in_top_folder) = (access_of_a_person(), access_of_an_agent_in("Shop"), access_of_an_agent_in(""));
    let refused = Err(OUTSIDE_REFUSAL.to_owned());
    let (inside, outside) = (place("Shop/inside.txt"), place("Other/outside.txt"));

    for (case, access, expected) in [
        ("a person", &person, [Ok(()), Ok(()), Ok(())]),
        ("an agent", &in_shop, [Ok(()), refused.clone(), refused]),
        ("an agent with the top folder", &in_top_folder, [Ok(()), Ok(()), Ok(())]),
    ] {
        let places = NamedPlaces::new(&snapshot, access);

        // Act
        let checked = [places.check(Some(&inside)), places.check(Some(&outside)), places.check(None)];

        // Assert
        assert_eq!(checked, expected, "case: {case}");
    }
}

/// Covers GITBASE-085, "`.gitignore`", and GITCHANGES-065: an operation that changes a file which the agent may not use is refused with the sentence and
/// that file after it. A person, and an agent that may use the file, are not refused; an operation that changes only files of the agent is not either.
#[test]
fn check_changed_by_when_an_operation_changes_a_file_the_agent_may_not_use_should_name_the_file_after_the_sentence() {
    // Arrange
    let snapshot = snapshot();
    let (person, in_shop, in_top_folder) = (access_of_a_person(), access_of_an_agent_in("Shop"), access_of_an_agent_in(""));
    let ignore = GitOperation::Ignore { entries: vec!["/Shop/inside.txt".to_owned()], untrack: None };
    let delete = GitOperation::DeleteFile { path: place("Shop/inside.txt") };

    // Act
    let refused = NamedPlaces::new(&snapshot, &in_shop).check_changed_by(&ignore);
    let allowed = [
        NamedPlaces::new(&snapshot, &person).check_changed_by(&ignore),
        NamedPlaces::new(&snapshot, &in_top_folder).check_changed_by(&ignore),
        NamedPlaces::new(&snapshot, &in_shop).check_changed_by(&delete),
    ];

    // Assert
    let sentence = refused.expect_err("the agent may not use the .gitignore in the top folder");
    assert!(sentence.starts_with(OUTSIDE_REFUSAL) && sentence.contains(&text_of(".gitignore")), "{sentence}");
    assert_eq!(allowed, [Ok(()), Ok(()), Ok(())]);
}

/// Covers GITBASE-085, "Other spellings": the value keeps the path and the changed files below it that an agent was allowed by their names, so that they are
/// looked up on disk, and keeps nothing for a person, whose commands wait for no disk.
#[test]
fn into_allowed_when_places_were_checked_should_return_them_for_an_agent_only() {
    // Arrange
    let snapshot = snapshot();
    let (agent, person) = (access_of_an_agent_in("Shop"), access_of_a_person());

    for (case, access, expected) in [("an agent", &agent, vec![path_of("Shop/src"), path_of("Shop/src/deep.txt")]), ("a person", &person, Vec::new())] {
        let places = NamedPlaces::new(&snapshot, access);
        let checked = places.check(Some(&place("Shop/src")));

        // Act
        let allowed = places.into_allowed();

        // Assert
        assert_eq!((checked, allowed), (Ok(()), expected.into_iter().collect()), "case: {case}");
    }
}

/// Covers GITBASE-085, "So is a path that a link leads outside": the first path that a link leads out of the agent's folder is refused with the sentence and
/// the path as it was named, and paths that stay in the folder are not.
#[test]
fn refusal_on_disk_when_a_link_leads_a_path_outside_should_return_the_sentence_and_the_path() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shop, outside) = (root.path().join("Shop"), root.path().join("Outside"));
    fs::create_dir_all(shop.join("Real")).expect("the folder can be made");
    fs::create_dir_all(&outside).expect("the folder can be made");
    link_folder(&outside, &shop.join("Linked")).expect("the link can be made");
    link_folder(&shop.join("Real"), &shop.join("Near")).expect("the link can be made");
    let access = access_of_an_agent_given(&shop);
    let near = shop.join("Near").join("inside.txt");
    let linked = shop.join("Linked").join("outside.txt");

    // Act
    let refusals = [BTreeSet::new(), BTreeSet::from([near.clone()]), BTreeSet::from([near, linked.clone()])].map(|paths| refusal_on_disk(&access, &paths));

    // Assert
    assert_eq!(refusals, [None, None, Some(format!("{OUTSIDE_REFUSAL} It is {}.", linked.display()))]);
}
