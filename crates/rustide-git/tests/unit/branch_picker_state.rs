//! Unit tests for [`BranchPickerState`], [`BranchTab`] and [`BranchPickerPlace`].

use crate::branch_picker_state::{BranchPickerPlace, BranchPickerState, BranchTab};

#[test]
fn open_when_another_tab_and_filter_were_there_should_show_locals_without_a_filter() {
    // Arrange
    let mut state = BranchPickerState { is_open: false, place: BranchPickerPlace::StatusBar, tab: BranchTab::Remotes, filter: "old".to_owned() };

    // Act
    state.open(BranchPickerPlace::BranchBox);

    // Assert
    assert_eq!(state, BranchPickerState { is_open: true, place: BranchPickerPlace::BranchBox, tab: BranchTab::Locals, filter: String::new() });
}

#[test]
fn tabs_and_places_when_named_should_be_parsed_with_the_words_of_the_commands() {
    // Arrange
    let tabs = [("locals", Some(BranchTab::Locals)), ("remotes", Some(BranchTab::Remotes)), ("tags", None), ("", None)];
    let places = [("branch-box", Some(BranchPickerPlace::BranchBox)), ("status-bar", Some(BranchPickerPlace::StatusBar)), ("corner", None)];

    // Act
    let parsed_tabs: Vec<Option<BranchTab>> = tabs.iter().map(|(name, _)| BranchTab::parse(name)).collect();
    let parsed_places: Vec<Option<BranchPickerPlace>> = places.iter().map(|(name, _)| BranchPickerPlace::parse(name)).collect();

    // Assert
    assert_eq!(parsed_tabs, tabs.iter().map(|(_, expected)| *expected).collect::<Vec<_>>());
    assert_eq!(parsed_places, places.iter().map(|(_, expected)| *expected).collect::<Vec<_>>());
    assert_eq!((BranchTab::Locals.name(), BranchTab::Remotes.name()), ("locals", "remotes"));
    assert_eq!(BranchTab::Locals.other(), BranchTab::Remotes);
    assert_eq!(BranchTab::Remotes.other(), BranchTab::Locals);
    assert_eq!((BranchPickerPlace::BranchBox.name(), BranchPickerPlace::StatusBar.name()), ("branch-box", "status-bar"));
}

#[test]
fn close_should_keep_the_tab_and_filter_for_the_next_open() {
    // Arrange
    let mut state = BranchPickerState::default();
    state.open(BranchPickerPlace::StatusBar);
    state.tab = BranchTab::Remotes;
    state.filter = "topic".to_owned();

    // Act
    state.close();

    // Assert
    assert!(!state.is_open);
    assert_eq!((state.tab, state.filter.as_str()), (BranchTab::Remotes, "topic"));
}
