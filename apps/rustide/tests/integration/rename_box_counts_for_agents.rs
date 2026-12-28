//! Hostile-input tests for what the numbers of an open rename tell an agent about files that it may not read (specs/editor/rename.md: RENAME-034 and
//! RENAME-035). The agent may use the solution's folder only, and a person reads every number in full.

use std::fs;

use serde_json::{Value, json};

use crate::{
    previewed_changes_shell::lead,
    quick_action_shell::{VAULT, Way, leaks_in, vault_change},
    rename_shell::{BOX, CLOSED_FILES, Loss, RenameBox as _, Renames as _, SET_NAME, conflict_in, start_renaming, without_folders},
};

/// The ways to a closed file that these tests go: by its own path, through a link, and in both kinds of closed folders.
const CLOSED_WAYS: [Way; 4] = [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InTheSettingsFolder];

/// Whether the closed file has places, and whether it has a conflict.
const CONTENTS: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];

/// Returns `referenceCount`, `fileCount`, `conflictCount` and `hasOmittedPlaces` of `state`.
fn counts_in(state: &Value) -> [Value; 4] {
    ["referenceCount", "fileCount", "conflictCount", "hasOmittedPlaces"].map(|name| state.get(name).cloned().unwrap_or_default())
}

/// Returns what [`counts_in`] returns for these numbers.
fn counts(reference_count: usize, file_count: usize, conflict_count: usize, has_omitted_places: bool) -> [Value; 4] {
    [json!(reference_count), json!(file_count), json!(conflict_count), json!(has_omitted_places)]
}

/// Opens the box in a new app and returns the open rename, as the agent and as a person read it, while the places are searched, when they are found, and when
/// the conflicts are known. `Cart.cs` and the file beside it have a place each, and the latter has a conflict. The closed file on the way `way` has a place and
/// a conflict when `has_places` and `has_conflict` say so.
///
/// # Panics
///
/// Panics when the app does not start, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn read_at_every_stage(way: Way, is_opened_by_the_agent: bool, (has_places, has_conflict): (bool, bool)) -> [(Value, Value); 3] {
    let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
    let path = shell.vault(way).expect("the file can be named");
    let mut others = vec![shell.shelf_change()];
    others.extend(has_places.then(|| vault_change(path.clone())));
    let mut conflicts = vec![conflict_in(&shell.shelf())];
    conflicts.extend(has_conflict.then(|| conflict_in(&path)));
    let read = || (shell.read(BOX), shell.open_rename());

    shell.open_box(is_opened_by_the_agent);
    let searching = read();
    shell.find_places_in(&others);
    let found = read();
    shell.run_for(is_opened_by_the_agent, SET_NAME, &[("name", "Hamper")]);
    shell.answer_box(&others, conflicts);
    [searching, found, read()]
}

/// Has a closed file, on each of [`CLOSED_WAYS`], have each of [`CONTENTS`] while the box of an agent, or of a person, is open. The agent's numbers leave it
/// out, `hasOmittedPlaces` says so, and nothing else that the agent reads differs from what it reads without the file. A person reads all of it.
///
/// # Panics
///
/// Panics when that is not so, which makes the test fail.
fn count_with_closed_files(is_opened_by_the_agent: bool) {
    // What is told before the conflicts are known is not in the spec, but that there are none yet.
    let without_conflicts = |state: &Value| {
        let [references, files, conflicts, omits] = counts_in(state);
        [references, files, json!(conflicts.as_u64().unwrap_or_default()), omits]
    };
    let without_the_field = |state: &Value| {
        let mut state = without_folders(state);
        state.as_object_mut().and_then(|fields| fields.remove("hasOmittedPlaces"));
        state
    };
    for way in CLOSED_WAYS {
        let read = CONTENTS.map(|contents| read_at_every_stage(way, is_opened_by_the_agent, contents));

        for ((has_places, has_conflict), stages) in CONTENTS.into_iter().zip(&read) {
            let case = format!("{way:?}, opened by the agent: {is_opened_by_the_agent}, places: {has_places}, a conflict: {has_conflict}");
            let [_, found, answered] = stages;
            let all_count = 2 + usize::from(has_places);
            assert_eq!(without_conflicts(&found.0), counts(2, 2, 0, has_places), "{case}: the agent, places found");
            assert_eq!(without_conflicts(&found.1), counts(all_count, all_count, 0, false), "{case}: a person, places found");
            assert_eq!(counts_in(&answered.0), counts(2, 2, 1, has_places || has_conflict), "{case}: the agent, conflicts known");
            assert_eq!(counts_in(&answered.1), counts(all_count, all_count, 1 + usize::from(has_conflict), false), "{case}: a person, conflicts known");
            for ((own, _), (without_the_file, _)) in stages.iter().zip(&read[0]) {
                assert!(own.is_object(), "{case}: {own}");
                assert_eq!(without_the_field(own), without_the_field(without_the_file), "{case}: nothing else differs");
            }
        }
    }
}

/// Covers RENAME-034 and RENAME-035, "which no number counts for it": in the box of an agent.
#[test]
fn state_when_the_box_of_the_agent_has_closed_files_should_count_them_for_a_person_only() {
    count_with_closed_files(true);
}

/// Covers RENAME-034 and RENAME-035, "which no number counts for it": in the box of a person.
#[test]
fn state_when_the_box_of_a_person_has_closed_files_should_not_count_them_for_the_agent() {
    count_with_closed_files(false);
}

/// Covers RENAME-035, "`arePlacesListed` is false until the lines were looked up, which is done before an agent reads": looking them up changes no number, for
/// a person or for the agent, whose first answer has the lines already.
#[test]
fn state_when_the_lines_were_looked_up_should_have_the_numbers_from_before() {
    for way in CLOSED_WAYS {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        let others = [shell.shelf_change(), vault_change(path.clone())];
        shell.open_answered_box(false, &others, vec![conflict_in(&shell.shelf()), conflict_in(&path)]).expect("the box opens");
        let before = shell.open_rename();

        // Act
        let (first, second) = (shell.read(BOX), shell.read(BOX));

        // Assert
        assert_eq!(first.get("arePlacesListed"), Some(&json!(true)), "{way:?}: {first}");
        assert_eq!((counts_in(&first), &first), (counts(2, 2, 1, true), &second), "{way:?}");
        assert_eq!((counts_in(&before), counts_in(&shell.open_rename())), (counts(3, 3, 2, false), counts(3, 3, 2, false)), "{way:?}");
    }
}

/// Covers RENAME-034, "links resolved first", and RENAME-035: when a link comes to lead to a closed folder while the box is open, the agent's numbers leave its
/// file out from then on, and count it again when the link leads back. Those of a person stay.
#[test]
fn state_when_a_link_leads_to_a_closed_folder_meanwhile_should_count_what_the_agent_may_read_then() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        let closed_folder = shell.vault(way).expect("the file can be named").with_file_name("");
        fs::create_dir_all(&kept).expect("the folder can be made");
        fs::write(kept.join("Vault7391.cs"), VAULT).expect("the file can be written");
        lead(&link, &kept).expect("the folder can be linked");
        let path = link.join("Vault7391.cs");
        shell.open_answered_box(true, &[vault_change(path.clone())], vec![conflict_in(&path)]).expect("the box opens");
        let open = counts_in(&shell.read(BOX));

        // Act
        lead(&link, &closed_folder).expect("the link can lead elsewhere");
        let (closed, of_a_person) = (shell.read(BOX), counts_in(&shell.open_rename()));
        lead(&link, &kept).expect("the link can lead back");
        let open_again = counts_in(&shell.read(BOX));

        // Assert
        assert_eq!(open, counts(2, 2, 1, false), "{way:?}: before");
        assert_eq!(counts_in(&closed), counts(1, 1, 0, true), "{way:?}: closed");
        assert_eq!(leaks_in(&[(BOX.to_owned(), closed.to_string())]), [], "{way:?}: closed");
        assert_eq!(of_a_person, counts(2, 2, 1, false), "{way:?}: a person");
        assert_eq!(open_again, open, "{way:?}: open again");
    }
}

/// Covers RENAME-034 and RENAME-035: Change Closed Files is about writing. When it is taken away while the box is open, the agent reads the same as before.
#[test]
fn state_when_the_permission_is_taken_away_meanwhile_should_count_the_same() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        let others = [shell.shelf_change(), vault_change(path.clone())];
        shell.open_answered_box(true, &others, vec![conflict_in(&shell.shelf()), conflict_in(&path)]).expect("the box opens");
        let before = shell.read(BOX);

        // Act
        shell.lose(Loss::Permission);
        shell.shell.settle();

        // Assert
        assert_eq!((shell.read(BOX), counts_in(&before)), (before.clone(), counts(2, 2, 1, true)), "{way:?}");
    }
}

/// Covers RENAME-034, RENAME-035 and MCPOPTIONS-059: the numbers are those of the agent that reads. One that was given the folder outside counts the file
/// there, and the other one, which has opened the box, does not.
#[test]
fn state_when_another_agent_may_use_the_folder_should_count_for_each_what_it_may_read() {
    // Arrange
    let shell = start_renaming(&[]).expect("the app starts");
    let other = shell.shell.attach_with(vec![shell.outside_folder()]).expect("another agent is attached");
    let path = shell.vault(Way::Outside).expect("the file can be named");
    let others = [shell.shelf_change(), vault_change(path.clone())];
    shell.open_answered_box(true, &others, vec![conflict_in(&path)]).expect("the box opens");

    // Act
    let (of_the_other, own) = (shell.read_as(&other, BOX), shell.read(BOX));

    // Assert
    assert_eq!(counts_in(&of_the_other), counts(3, 3, 1, false), "{of_the_other}");
    assert_eq!(counts_in(&own), counts(2, 2, 0, true), "{own}");
}
