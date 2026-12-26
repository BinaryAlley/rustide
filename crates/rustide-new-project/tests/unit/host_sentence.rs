//! Unit tests for the sentences about what a language host for projects says.

use std::path::{Path, PathBuf};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::{CreationRefusal, MissingOffer};
use rustide_user_interface::{AgentFolders, FileAccess, FolderPlace};

use crate::host_sentence::{broken_off, no_kind, no_sdk, refused, sdk_failed, tells_of_kind};

/// The agent of these tests.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(7);

/// Returns what a person may use, and what an agent may use whose only folder is `mine`.
fn accesses(mine: &Path) -> [FileAccess; 2] {
    TestAppContext::single().update(|app| {
        AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(mine)]);
        [CommandOrigin::User, CommandOrigin::Agent(Some(CONNECTION))].map(|origin| FileAccess::of(app, origin))
    })
}

/// Covers NEWPROJ-046, NEWPROJ-057 and NEWPROJ-100: a person reads the place that a refusal names, and so does an agent whose place it is. Another agent reads
/// the same without it, with the version of the SDK.
#[test]
fn refused_when_it_names_a_place_should_tell_it_only_to_whom_may_use_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let place = folder.path().join("Zanzibar").join("a.cs").to_string_lossy().into_owned();
    let not_offered =
        |missing| CreationRefusal::NotOffered { missing, name: "wild".to_owned(), sdk_version: "11.0.101".to_owned(), global_json_path: Some(place.clone()) };
    let refusals = [
        (CreationRefusal::NoSdk { requested_version: Some("99.0.100".to_owned()), global_json_path: Some(place.clone()) }, "99.0.100"),
        (CreationRefusal::SdkBroughtAlong { global_json_path: place.clone() }, "only with an installed SDK"),
        (not_offered(MissingOffer::Kind), "the kind of project wild"),
        (not_offered(MissingOffer::Framework), "the framework wild"),
        (not_offered(MissingOffer::Option), "the option wild"),
        (not_offered(MissingOffer::Option), "11.0.101"),
        (CreationRefusal::InvalidFolder { path: place.clone() }, "folder of a project"),
        (CreationRefusal::OutsideFolder { path: place.clone() }, "outside"),
        (CreationRefusal::AlreadyExists { path: place.clone() }, "already"),
    ];
    let elsewhere = PathBuf::from(folder.path()).join("Elsewhere");
    let ([person, outside], [_, inside]) = (accesses(&elsewhere), accesses(folder.path()));
    for (refusal, said) in refusals {
        // Act
        let text = refused(refusal.clone());

        // Assert
        for (access, is_told) in [(&person, true), (&inside, true), (&outside, false)] {
            let read = text.for_reader(access);
            assert!(read.contains(said), "case: {refusal:?}: {read}");
            assert_eq!(read.contains(&place), is_told, "case: {refusal:?}: {read}");
        }
    }
}

/// Covers NEWPROJ-046 and NEWPROJ-094: a refusal that names no place is told to everybody, with what it is about.
#[test]
fn refused_when_it_names_no_place_should_say_what_it_is_about() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [person, agent] = accesses(folder.path());
    let name = || "Warm".to_owned();
    let cases = [
        (refused(CreationRefusal::NoSdk { requested_version: None, global_json_path: None }), "needed to create projects"),
        (no_sdk(Some("99.0.100"), None), "99.0.100"),
        (refused(CreationRefusal::NotOffered { missing: MissingOffer::Kind, name: name(), sdk_version: name(), global_json_path: None }), "Warm"),
        (refused(CreationRefusal::InvalidOptionValue { name: name() }), "Warm"),
        (refused(CreationRefusal::MissingOption { name: name() }), "Warm"),
        (refused(CreationRefusal::InvalidName { name: name() }), "Warm"),
        (refused(CreationRefusal::TooManyFiles), "more files"),
        (refused(CreationRefusal::TooManyFiles), "256 MB"),
        (refused(CreationRefusal::NoProject), "no project file"),
        (no_kind("console", None, "11.0.101"), "no kind of project called console"),
        (no_kind("console", Some("Fern"), "11.0.101"), "not for Fern"),
    ];
    for (text, said) in cases {
        // Act
        let read = [&person, &agent].map(|access| text.for_reader(access));

        // Assert
        assert!(read.iter().all(|sentence| sentence.contains(said)), "case: {said}: {read:?}");
    }
}

/// Covers NEWPROJ-100: what the SDK or the system said can name any place, so no agent reads it, not even one with the whole disk.
#[test]
fn sdk_failed_and_broken_off_when_an_agent_reads_should_not_repeat_the_words() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [person, agent] = accesses(folder.path());

    for text in [sdk_failed("Zanzibar is full"), broken_off("Zanzibar is full".to_owned())] {
        // Act
        let (by_a_person, by_an_agent) = (text.for_reader(&person), text.for_reader(&agent));

        // Assert
        assert!(by_a_person.contains("Zanzibar is full"), "{by_a_person}");
        assert!(!by_an_agent.contains("Zanzibar") && by_an_agent.contains("Only the user can read"), "{by_an_agent}");
    }
}

/// Covers NEWPROJ-097 and NEWPROJ-099: what depends on the kind itself is known, because the kind can be one of the user's own.
#[test]
fn tells_of_kind_when_the_reason_is_in_the_kind_should_say_so() {
    // Arrange
    let name = String::new;
    let cases = [
        (CreationRefusal::NotOffered { missing: MissingOffer::Option, name: name(), sdk_version: name(), global_json_path: None }, true),
        (CreationRefusal::InvalidOptionValue { name: name() }, true),
        (CreationRefusal::MissingOption { name: name() }, true),
        (CreationRefusal::NoSdk { requested_version: None, global_json_path: None }, false),
        (CreationRefusal::SdkBroughtAlong { global_json_path: name() }, false),
        (CreationRefusal::InvalidName { name: name() }, false),
        (CreationRefusal::AlreadyExists { path: name() }, false),
        (CreationRefusal::NoProject, false),
    ];
    for (refusal, expected) in cases {
        // Act
        let is_told = tells_of_kind(&refusal);

        // Assert
        assert_eq!(is_told, expected, "case: {refusal:?}");
    }
}
