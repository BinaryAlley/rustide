//! Unit tests for [`StartupPage`].

use std::path::{Path, PathBuf};

use rustide_workspace::{LaunchAction, LaunchProfile, LaunchProfileChange, LaunchProfileKey, LaunchProject};

use crate::{
    startup_candidate::StartupCandidate,
    startup_page::{PageChoice, PageFiles, PageStart, RowDirection, StartupPage},
};

/// Returns the path of the project `name`.
fn path_of(name: &str) -> PathBuf {
    Path::new("solution").join(name).join(format!("{name}.csproj"))
}

/// Returns the projects `names` of a solution.
fn projects(names: &[&str]) -> Vec<StartupCandidate> {
    names.iter().map(|name| StartupCandidate { path: path_of(name), name: (*name).to_owned(), label: (*name).to_owned(), can_be_started: true }).collect()
}

/// Returns a profile called `name` that starts `started` with the debugger.
fn profile(name: &str, is_shared: bool, started: &[&str]) -> LaunchProfile {
    let projects = started.iter().map(|project| LaunchProject { path: path_of(project), action: LaunchAction::Start }).collect();
    LaunchProfile { key: key(name, is_shared), is_duplicate: false, projects }
}

/// Returns the key of a profile.
fn key(name: &str, is_shared: bool) -> LaunchProfileKey {
    LaunchProfileKey { name: name.to_owned(), is_shared }
}

/// Returns files with `profiles`.
fn files(profiles: Vec<LaunchProfile>) -> PageFiles {
    PageFiles { is_read: true, profiles, is_shared_broken: false, is_own_broken: false }
}

/// Returns a page with several startup projects, the solution having the projects A, B, C and D.
fn page(profiles: Vec<LaunchProfile>) -> StartupPage {
    let start = PageStart { choice: PageChoice::Multiple, project: Some(path_of("A")), profile: None };
    StartupPage::new(start, files(profiles), &projects(&["A", "B", "C", "D"]))
}

/// Returns the names in the table with whether each is started.
fn table(page: &StartupPage) -> Vec<(String, bool)> {
    page.rows().iter().filter_map(|row| page.project_of(*row).map(|project| (project.name.clone(), row.action.is_some()))).collect()
}

/// Returns the names in the list.
fn names(page: &StartupPage) -> Vec<&str> {
    page.profiles().iter().map(|profile| profile.key.name.as_str()).collect()
}

/// Covers REFS-068: what the profile starts comes first, in its order, then the rest of the solution; what the solution does not have is not shown.
#[test]
fn rows_when_the_profile_starts_projects_should_begin_with_them_in_their_order() {
    // Act
    let shown = page(vec![profile("P", false, &["C", "Gone", "B"])]);

    // Assert
    assert_eq!(table(&shown), [("C", true), ("B", true), ("A", false), ("D", false)].map(|(name, is_started)| (name.to_owned(), is_started)));
    assert!(!shown.has_changes());
}

/// Covers REFS-068: a row stays where it is when its action changes, and the order of the rows is the order of starting.
#[test]
fn set_action_when_a_row_above_others_is_started_should_note_the_order_of_the_rows() {
    // Arrange
    let mut shown = page(vec![profile("P", false, &["C"])]);
    shown.select_row(&path_of("B")).expect("the project is there");
    shown.move_row(RowDirection::Up).expect("there is a row above");
    shown.move_row(RowDirection::Up).expect("there is a row above");

    // Act
    let set = shown.set_action(None, Some(LaunchAction::StartWithoutDebugging));

    // Assert
    assert_eq!(set, Ok(()));
    assert_eq!(table(&shown).iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["B", "C", "A", "D"]);
    let set_action = LaunchProfileChange::SetAction { profile: key("P", false), project: path_of("B"), action: Some(LaunchAction::StartWithoutDebugging) };
    assert_eq!(shown.changes(), [set_action, LaunchProfileChange::Order { profile: key("P", false), projects: vec![path_of("B"), path_of("C")] }]);
}

/// Covers REFS-068: the arrows end at the ends of the table, and rows that start nothing move without a change of the file.
#[test]
fn move_row_when_nothing_is_started_should_only_move_the_row() {
    // Arrange
    let mut shown = page(vec![profile("P", false, &[])]);
    shown.select_row(&path_of("A")).expect("the project is there");

    // Act
    let results = [shown.move_row(RowDirection::Up), shown.move_row(RowDirection::Down)];

    // Assert
    assert!(matches!(results, [Err(_), Ok(())]), "unexpected results: {results:?}");
    assert_eq!((shown.selected_row(), shown.has_changes()), (Some(1), false));
}

/// Covers REFS-041 and REFS-043: without a profile, several startup projects make a first one, and the next one is numbered.
#[test]
fn choose_when_there_is_no_profile_should_make_the_first_one() {
    // Arrange
    let start = PageStart { choice: PageChoice::Single, project: Some(path_of("A")), profile: None };
    let mut shown = StartupPage::new(start, files(Vec::new()), &projects(&["A"]));
    let refused = shown.add_new();

    // Act
    let chosen = shown.choose(PageChoice::Multiple);

    // Assert
    assert!(refused.is_err(), "what belongs to a choice that is off is disabled");
    assert_eq!((chosen, names(&shown)), (Ok(()), vec!["New Profile"]));
    assert_eq!((shown.add_new(), names(&shown)), (Ok(()), vec!["New Profile", "New Profile (1)"]));
}

/// Covers REFS-061 and REFS-069: a broken file takes no first profile, and its profiles cannot be changed, while those of the other file can.
#[test]
fn changes_when_a_file_is_broken_should_be_refused_for_that_file() {
    // Arrange
    let broken = PageFiles { is_own_broken: true, ..files(vec![profile("Team", true, &[]), profile("Mine", false, &[])]) };
    let start = PageStart { choice: PageChoice::Multiple, project: None, profile: Some(key("Mine", false)) };
    let mut shown = StartupPage::new(start, broken, &projects(&["A"]));

    // Act
    let refused = [
        shown.add_new(),
        shown.copy_selected(),
        shown.delete_selected(),
        shown.rename_selected("Other"),
        shown.share_selected(true),
        shown.set_action(Some(&path_of("A")), Some(LaunchAction::Start)),
    ];
    let selected = shown.select_profile("Team", None);

    // Assert
    assert!(refused.iter().all(Result::is_err), "{refused:?}");
    assert_eq!((selected, shown.has_changes() && !shown.changes().is_empty()), (Ok(()), false));
    assert!(shown.share_selected(false).is_err(), "nothing is added to the broken file");
    assert_eq!(shown.rename_selected("Crew"), Ok(()));
}

/// Covers REFS-063 and REFS-069: the typed name is judged while it is typed, and only one that can be used is taken.
#[test]
fn renaming_when_a_name_is_typed_should_say_whether_it_can_be_used() {
    // Arrange
    let mut shown = page(vec![profile("Team", true, &[]), profile("Mine", false, &[])]);
    shown.begin_renaming().expect("the first profile is selected");
    let cases = [("its own", "Team", true), ("free", "Crew", true), ("taken", "mine", false), ("empty", "", false), ("a space around it", " x", false)];

    for (case, text, can_be_used) in cases {
        // Act
        shown.type_name(text).expect("the box is open");

        // Assert
        assert_eq!(shown.renaming_problem().is_none(), can_be_used, "case: {case}");
        assert_eq!(shown.problem().is_none(), can_be_used, "case: {case}");
    }
    assert!(shown.take_typed_name().is_err() && shown.renaming().is_some(), "the box stays open");
    shown.type_name("Crew").expect("the box is open");
    assert_eq!((shown.take_typed_name(), shown.renaming().map(str::to_owned), names(&shown)), (Ok(()), None, vec!["Crew", "Mine"]));
}

/// Covers REFS-069: a duplicate cannot be selected, and counts once the one before it is gone.
#[test]
fn delete_selected_when_a_duplicate_follows_should_let_it_count() {
    // Arrange
    let duplicate = LaunchProfile { is_duplicate: true, ..profile("P", false, &["B"]) };
    let mut shown = page(vec![profile("P", false, &["A"]), duplicate]);
    let can_change: Vec<bool> = shown.profiles().iter().map(|listed| shown.can_change(listed)).collect();

    // Act
    let deleted = shown.delete_selected();

    // Assert
    assert_eq!((deleted, can_change), (Ok(()), vec![true, false]));
    assert_eq!(shown.selected_profile().map(|left| (left.is_duplicate, left.key.clone())), Some((false, key("P", false))));
    assert_eq!(table(&shown).first(), Some(&("B".to_owned(), true)));
}

/// Covers REFS-070: only deleting a profile that is in a file counts as deleting, and without a profile the page cannot be written.
#[test]
fn delete_selected_when_the_profile_is_new_should_not_count_as_deleting() {
    // Arrange
    let mut shown = page(vec![profile("P", false, &[])]);
    shown.add_new().expect("a profile can be added");

    // Act
    let results = [shown.delete_selected().map(|()| shown.deletes_saved()), shown.delete_selected().map(|()| shown.deletes_saved())];

    // Assert
    assert_eq!(results, [Ok(false), Ok(true)]);
    assert!(shown.problem().is_some(), "nothing is left to start");
}

/// Covers REFS-066: the page takes in what others write until something was changed in it.
#[test]
fn take_files_when_something_was_changed_should_keep_the_draft() {
    for (case, has_change) in [("nothing changed", false), ("something changed", true)] {
        // Arrange
        let mut shown = page(vec![profile("P", false, &[])]);
        if has_change {
            shown.set_action(Some(&path_of("A")), Some(LaunchAction::Start)).expect("the project is there");
        }

        // Act
        let start = PageStart { choice: PageChoice::Multiple, project: Some(path_of("A")), profile: Some(key("P", false)) };
        shown.take_files(start, files(vec![profile("Theirs", true, &[]), profile("P", false, &["B"])]));

        // Assert
        let expected = if has_change { vec!["P"] } else { vec!["Theirs", "P"] };
        assert_eq!(names(&shown), expected, "case: {case}");
        assert_eq!(shown.selected_profile().map(|selected| selected.key.name.as_str()), Some("P"), "case: {case}");
    }
}

/// Covers REFS-066: a page that opened before the files were read shows the chosen profile once they are, and keeps the project chosen meanwhile.
#[test]
fn take_files_when_they_are_read_for_the_first_time_should_show_what_is_started() {
    for (case, chosen_meanwhile, expected) in [("untouched", None, PageChoice::Multiple), ("project chosen", Some("B"), PageChoice::Single)] {
        // Arrange
        let start = PageStart { choice: PageChoice::Single, project: Some(path_of("A")), profile: Some(key("P", false)) };
        let mut shown = StartupPage::new(start.clone(), PageFiles::default(), &projects(&["A", "B"]));
        if let Some(name) = chosen_meanwhile {
            shown.choose_single(&path_of(name)).expect("the project is there");
        }

        // Act
        shown.take_files(PageStart { choice: PageChoice::Multiple, ..start }, files(vec![profile("Q", false, &[]), profile("P", false, &[])]));

        // Assert
        assert_eq!((shown.choice(), names(&shown)), (expected, vec!["Q", "P"]), "case: {case}");
        assert_eq!(shown.selected_place(), Some(1), "case: {case}");
        assert_eq!(shown.single_project().map(|project| project.name.as_str()), Some(chosen_meanwhile.unwrap_or("A")), "case: {case}");
    }
}

/// Covers REFS-066: projects come and go, and the rows of the others keep their places and actions.
#[test]
fn take_projects_when_the_solution_changes_should_keep_the_rows_of_the_others() {
    // Arrange
    let mut shown = page(vec![profile("P", false, &["D", "B", "New"])]);

    // Act
    shown.take_projects(&projects(&["New", "D", "A", "C"]));

    // Assert
    assert_eq!(table(&shown), [("D", true), ("A", false), ("C", false), ("New", true)].map(|(name, is_started)| (name.to_owned(), is_started)));
}

/// Covers REFS-042: a copy has what the original has, and sharing moves the profile to the end of the other file.
#[test]
fn share_selected_when_a_copy_is_shared_should_put_it_behind_the_shared_ones() {
    // Arrange
    let mut shown = page(vec![profile("Team", true, &[]), profile("Mine", false, &["C"])]);
    shown.select_profile("Mine", None).expect("the profile is there");
    shown.copy_selected().expect("it can be copied");

    // Act
    let shared = shown.share_selected(true);

    // Assert
    assert_eq!((shared, names(&shown)), (Ok(()), vec!["Team", "Mine (1)", "Mine"]));
    assert_eq!(table(&shown).first(), Some(&("C".to_owned(), true)));
    assert_eq!(shown.start().profile, Some(key("Mine (1)", true)));
}
