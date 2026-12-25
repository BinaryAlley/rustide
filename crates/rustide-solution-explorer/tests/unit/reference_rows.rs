//! Unit tests for [`ReferenceRows`].

use std::path::{Path, PathBuf};

use rustide_user_interface::ListRows as _;

use super::{BlockedReason, OtherProject, ReferenceRows};
use crate::reference_facts::{ProjectFact, ReferenceFacts};

/// Returns the path of the project file of `name`.
fn path_of(name: &str) -> PathBuf {
    Path::new("water").join(format!("{name}.csproj"))
}

/// Returns facts about the projects `names`, of which those that `referenced` has are referenced.
fn facts(names: &[&str], referenced: &[&str]) -> ReferenceFacts {
    let projects = names.iter().map(|name| OtherProject { name: (*name).to_owned(), path: path_of(name) }).collect();
    let known = names.iter().map(|name| ProjectFact { is_referenced: referenced.contains(name), ..ProjectFact::default() }).collect();
    ReferenceFacts { version: 1, projects, known, problem: None }
}

/// Returns the names of the rows that are shown, with a star behind those that are checked.
fn shown(rows: &ReferenceRows) -> Vec<String> {
    let keys = (0..rows.row_count()).filter_map(|position| rows.key_at(position));
    keys.filter_map(|key| rows.project(key).map(|project| format!("{}{}", project.name, if rows.is_checked(key) { "*" } else { "" }))).collect()
}

/// Covers REFS-004 to REFS-006: a check that was turned over twice is no change.
#[test]
fn changed_when_checks_are_turned_over_should_have_what_differs_from_the_project() {
    // Arrange
    let mut rows = ReferenceRows::new(&facts(&["Bank", "Core", "Maps"], &["Core"]));

    // Act
    for key in [0, 1, 2, 2] {
        rows.toggle(key);
    }

    // Assert
    assert_eq!(shown(&rows), ["Bank*", "Core", "Maps"]);
    assert_eq!((rows.changed(true), rows.changed(false)), (vec![path_of("Bank")], vec![path_of("Core")]));
}

/// Covers the edge cases: choices belong to their projects, also when others come and go, and one whose project is gone is dropped.
#[test]
fn follow_when_the_projects_changed_should_keep_the_choices_of_those_that_are_left() {
    // Arrange
    let mut rows = ReferenceRows::new(&facts(&["Bank", "Core", "Maps"], &[]));
    for key in [0, 2] {
        rows.toggle(key);
    }

    // Act
    rows.follow(&facts(&["Arch", "Core", "Maps", "Tools"], &[]), "");

    // Assert
    assert_eq!(shown(&rows), ["Arch", "Core", "Maps*", "Tools"]);
    assert_eq!(rows.changed(true), [path_of("Maps")]);
}

/// Covers REFS-005: a search leaves rows out, whose keys and checks stay as they are.
#[test]
fn search_when_a_text_is_given_should_keep_the_keys_of_the_rows() {
    // Arrange
    let mut rows = ReferenceRows::new(&facts(&["Bank", "Core", "Maps"], &["Maps"]));

    // Act
    rows.search(" MAP ");

    // Assert
    assert_eq!((shown(&rows), rows.key_at(0), rows.position(2), rows.position(0)), (vec!["Maps*".to_owned()], Some(2), Some(0), None));
    assert_eq!(rows.find(&path_of("Bank")), Some(0));
    rows.search("");
    assert_eq!(rows.row_count(), 3);
}

/// Covers REFS-009 and REFS-021: what a blocked row says.
#[test]
fn blocked_when_a_row_cannot_be_turned_over_should_say_why() {
    // Arrange
    let elsewhere = BlockedReason::NamedElsewhere("It is named in another file.".to_owned());
    let circle = BlockedReason::Circle(vec![path_of("Maps"), path_of("Core")]);
    let known = [Some(elsewhere), Some(circle), None].map(|blocked| ProjectFact { blocked, ..ProjectFact::default() });
    let rows = ReferenceRows::new(&ReferenceFacts { known: known.to_vec().into(), ..facts(&["Bank", "Maps", "Tools"], &[]) });

    // Act
    let texts = [0, 1, 2, 3].map(|key| rows.blocked(key).map(|blocked| blocked.text(|_| true)));

    // Assert
    let circle_text = "Maps cannot be added, because it references Core itself.".to_owned();
    assert_eq!(texts, [Some("It is named in another file.".to_owned()), Some(circle_text), None, None]);
}
