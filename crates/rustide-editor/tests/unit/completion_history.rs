//! Unit tests for [`CompletionHistory`].

use rustide_language::{
    CompletionItemId, CompletionItemKind,
    fixtures::{CompletionItemFixture, CompletionItemOverrides},
};
use rustide_testkit::Override;

use crate::{
    CompletionHistory, CompletionMode, CompletionOpening, CompletionSelection, CompletionSession,
    fixtures::{CompletionListFixture, CompletionListOverrides},
};

/// Covers COMPLETION-034.
#[test]
fn new_when_called_should_remember_no_commit() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plot", "plots"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items.into()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });

    // Act
    let history = CompletionHistory::new();

    // Assert
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(0)));
}

/// Covers COMPLETION-034.
#[test]
fn record_commit_when_called_should_make_the_item_softly_selected_when_a_list_opens_with_no_filter_text() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let [plant, plot, plots] = ["Plant", "plot", "plots"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(vec![plant, plot.clone(), plots]),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut history = CompletionHistory::new();

    // Act
    history.record_commit(&plot);

    // Assert
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(1)));
}

/// Covers COMPLETION-034.
#[test]
fn record_commit_when_a_later_item_is_committed_should_make_it_the_most_recent() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let [plant, plot, plots] = ["Plant", "plot", "plots"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(vec![plant, plot.clone(), plots.clone()]),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut history = CompletionHistory::new();
    history.record_commit(&plot);

    // Act
    history.record_commit(&plots);

    // Assert
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(2)));
}

/// Covers COMPLETION-034.
#[test]
fn record_commit_when_an_earlier_item_is_committed_again_should_make_it_the_most_recent() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let [plant, plot, plots] = ["Plant", "plot", "plots"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(vec![plant, plot.clone(), plots.clone()]),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut history = CompletionHistory::new();
    history.record_commit(&plot);
    history.record_commit(&plots);

    // Act
    history.record_commit(&plot);

    // Assert
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(1)));
}

/// Covers COMPLETION-034.
#[test]
fn record_commit_when_a_later_list_offers_the_item_under_another_id_should_still_recognise_it() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let committed = item_fixture.create_with(CompletionItemOverrides {
        id: Override::Fixed(CompletionItemId::new(1)),
        display_text: Override::Fixed("plot".to_owned()),
        display_suffix: Override::Fixed(String::new()),
        kind: Override::Fixed(CompletionItemKind::LocalOrParameter),
        is_from_unimported_namespace: Override::Fixed(false),
        is_preselected: Override::Fixed(false),
        ..CompletionItemOverrides::default()
    });
    let offered_again = item_fixture.create_with(CompletionItemOverrides {
        id: Override::Fixed(CompletionItemId::new(500)),
        display_text: Override::Fixed("plot".to_owned()),
        display_suffix: Override::Fixed(String::new()),
        kind: Override::Fixed(CompletionItemKind::LocalOrParameter),
        is_from_unimported_namespace: Override::Fixed(false),
        is_preselected: Override::Fixed(false),
        ..CompletionItemOverrides::default()
    });
    let [action, zebra] = ["Action", "Zebra"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(vec![zebra, offered_again, action]),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut history = CompletionHistory::new();

    // Act
    history.record_commit(&committed);

    // Assert
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(1)));
}

/// Covers COMPLETION-034.
#[test]
fn record_commit_when_the_most_recent_item_is_not_in_a_later_list_should_prefer_the_most_recent_one_that_is() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let [plant, plot, plots, elsewhere] = ["Plant", "plot", "plots", "Elsewhere"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(vec![plant, plot.clone(), plots]),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut history = CompletionHistory::new();
    history.record_commit(&plot);

    // Act
    history.record_commit(&elsewhere);

    // Assert
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(1)));
}
