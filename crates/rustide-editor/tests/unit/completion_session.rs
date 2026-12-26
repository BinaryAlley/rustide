//! Unit tests for [`CompletionSession`].

use proptest::{collection, prelude::*};
use rustide_language::{
    CompletionItem, CompletionItemKind,
    fixtures::{CompletionItemFixture, CompletionItemOverrides},
};
use rustide_testkit::Override;

use crate::{
    COMPLETION_PAGE_ROWS, CompletionHistory, CompletionKey, CompletionMode, CompletionOpening, CompletionSelection, CompletionSession, KeyDecision,
    fixtures::{CompletionListFixture, CompletionListOverrides},
};

/// Returns the display texts of the items `session` shows, in order.
fn shown_names(session: &CompletionSession) -> Vec<&str> {
    session.shown_items().iter().filter_map(|shown| session.item(shown)).map(|item| item.display_text.as_str()).collect()
}

/// Returns the display text of the item `session` has selected, fully or softly.
fn selected_name(session: &CompletionSession) -> Option<&str> {
    session.selected_item().map(|item| item.display_text.as_str())
}

/// Returns the position among the items `session` shows of the first one named `name`.
fn shown_position(session: &CompletionSession, name: &str) -> Option<usize> {
    shown_names(session).iter().position(|shown| *shown == name)
}

/// Returns whether the shown item at `position` is in the rows the list of `session` shows, the partly shown last one
/// included.
fn is_in_view(session: &CompletionSession, position: usize) -> bool {
    session.first_visible_row() <= position && position < session.first_visible_row() + COMPLETION_PAGE_ROWS
}

/// Returns the shown position a selection points to, fully or softly.
const fn selection_position(selection: CompletionSelection) -> usize {
    match selection {
        CompletionSelection::Full(position) | CompletionSelection::Soft(position) => position,
    }
}

/// Covers COMPLETION-030.
#[test]
fn open_when_filter_text_is_empty_should_show_every_item_alphabetically_ignoring_case_with_hash_names_first() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["zebra", "Action", "#region", "AccessViolationException", "Plot", "#if", "greeting"].map(|name| {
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["#if", "#region", "AccessViolationException", "Action", "greeting", "Plot", "zebra"]);
}

/// Covers COMPLETION-030.
#[test]
fn open_when_two_names_differ_only_in_case_should_show_the_lowercase_one_first() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plot", "plot"].map(|name| {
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["plot", "Plot"]);
}

/// Covers IMMEDIATE-035: whatever the mode is, the list only outlines what it selects by itself, also a preselected item, until the user chooses.
#[test]
fn outlining_only_when_the_word_changes_should_select_fully_only_what_the_user_chose() {
    for mode in [CompletionMode::Completion, CompletionMode::Suggestion] {
        for is_preselected in [false, true] {
            // Arrange
            let mut item_fixture = CompletionItemFixture::default();
            let items = ["plot", "plank"].map(|name| {
                item_fixture.create_with(CompletionItemOverrides {
                    display_text: Override::Fixed(name.to_owned()),
                    is_from_unimported_namespace: Override::Fixed(false),
                    is_preselected: Override::Fixed(is_preselected && name == "plot"),
                    ..CompletionItemOverrides::default()
                })
            });
            let mut list_fixture = CompletionListFixture::default();
            let list = list_fixture.create_with(CompletionListOverrides {
                items: Override::Fixed(items.into()),
                is_suggestion_mode_required: Override::Fixed(false),
                ..CompletionListOverrides::default()
            });
            let history = CompletionHistory::new();

            // Act
            let mut session = CompletionSession::open(list, "p", CompletionOpening::Typed, mode, &history).outlining_only();
            let mut selections = vec![session.selection()];
            session.select_next();
            let chosen = session.selection();
            for filter_text in ["pl", "plo", ""] {
                session.set_filter_text(filter_text, &history);
                selections.push(session.selection());
            }

            // Assert
            assert!(selections.iter().all(|selection| matches!(selection, Some(CompletionSelection::Soft(_)))), "{mode:?}: {selections:?}");
            assert!(matches!(chosen, Some(CompletionSelection::Full(_))), "{mode:?}: {chosen:?}");
        }
    }
}

/// Covers COMPLETION-031.
#[test]
fn open_when_filter_text_is_given_should_order_the_matches_by_how_well_they_match() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Complot", "PlaneOtter", "Queue", "PlotArea", "plots", "Plot", "plot"].map(|name| {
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
    let session = CompletionSession::open(list, "plot", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["plot", "Plot", "plots", "PlotArea", "PlaneOtter", "Complot"]);
}

/// Covers COMPLETION-031.
#[test]
fn open_when_several_items_match_equally_well_should_order_them_alphabetically() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["ObsoletedOSPlatformAttribute", "plots", "Plot", "IUnaryPlusOperators", "PlatformID", "plot", "Plant"].map(|name| {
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
    let session = CompletionSession::open(list, "Pl", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["Plant", "PlatformID", "Plot", "plot", "plots", "IUnaryPlusOperators", "ObsoletedOSPlatformAttribute"]);
}

/// Covers COMPLETION-031 and COMPLETION-023.
#[test]
fn open_when_an_imported_and_an_unimported_item_match_equally_well_should_show_the_imported_one_first() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let plane = item_fixture.create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Plane".to_owned()),
        secondary_text: Override::Fixed("System.Numerics".to_owned()),
        is_from_unimported_namespace: Override::Fixed(true),
        is_preselected: Override::Fixed(false),
        ..CompletionItemOverrides::default()
    });
    let plot = item_fixture.create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Plot".to_owned()),
        is_from_unimported_namespace: Override::Fixed(false),
        is_preselected: Override::Fixed(false),
        ..CompletionItemOverrides::default()
    });
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(vec![plane, plot]),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });

    // Act
    let session = CompletionSession::open(list, "Pl", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["Plot", "Plane"]);
}

/// Covers COMPLETION-032.
#[test]
fn open_when_filter_text_is_one_character_should_show_the_matches_first_then_every_other_item_alphabetically() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Zebra", "IQueryable", "Aqua", "Queue", "Action", "quota"].map(|name| {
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
    let session = CompletionSession::open(list, "q", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["quota", "Queue", "IQueryable", "Action", "Aqua", "Zebra"]);
}

/// Covers COMPLETION-032 and COMPLETION-040.
#[test]
fn open_when_filter_text_has_two_characters_should_show_only_the_matching_items() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Zebra", "Queue", "Action", "quota", "Aqua"].map(|name| {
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
    let session = CompletionSession::open(list, "qu", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["quota", "Queue"]);
}

/// Covers COMPLETION-033.
#[test]
fn open_when_filter_text_is_given_should_fully_select_the_first_item_in_sorted_order() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["plot", "Plot", "Plant"].map(|name| {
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
    let session = CompletionSession::open(list, "Pl", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(0)));
    assert_eq!(selected_name(&session), Some("Plant"));
}

/// Covers COMPLETION-033.
#[test]
fn open_when_an_equally_good_match_was_committed_before_should_fully_select_it() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let [plot_lowercase, plot, plant] = ["plot", "Plot", "Plant"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let mut history = CompletionHistory::new();
    history.record_commit(&plot);
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(vec![plot_lowercase, plot, plant]),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });

    // Act
    let session = CompletionSession::open(list, "Pl", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Assert
    assert!(matches!(session.selection(), Some(CompletionSelection::Full(_))), "unexpected selection: {:?}", session.selection());
    assert_eq!(selected_name(&session), Some("Plot"));
}

/// Covers COMPLETION-033.
#[test]
fn open_when_a_worse_match_was_committed_before_should_fully_select_the_best_match() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let [plot_lowercase, plot, plant] = ["plot", "Plot", "Plant"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let mut history = CompletionHistory::new();
    history.record_commit(&plot_lowercase);
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(vec![plot_lowercase, plot, plant]),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });

    // Act
    let session = CompletionSession::open(list, "Pl", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(0)));
    assert_eq!(selected_name(&session), Some("Plant"));
}

/// Covers COMPLETION-033 and COMPLETION-003.
#[test]
fn open_when_an_item_is_preselected_should_fully_select_it() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Zebra", false), ("Plot", true), ("Action", false)].map(|(name, is_preselected)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(is_preselected),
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(session.selection(), shown_position(&session, "Plot").map(CompletionSelection::Full));
    assert_eq!(selected_name(&session), Some("Plot"));
}

/// Covers COMPLETION-034.
#[test]
fn open_when_filter_text_is_empty_and_nothing_was_committed_should_softly_select_the_first_item() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["ToString", "Equals", "GetType"].map(|name| {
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(0)));
    assert_eq!(selected_name(&session), Some("Equals"));
}

/// Covers COMPLETION-034.
#[test]
fn open_when_filter_text_is_empty_should_softly_select_the_most_recently_committed_item_and_scroll_it_into_view() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..30)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut history = CompletionHistory::new();
    history.record_commit(&items[20]);
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });

    // Act
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(20)));
    assert_eq!(selected_name(&session), Some("Item20"));
    assert!(is_in_view(&session, 20), "row 20 is not in view from row {}", session.first_visible_row());
}

/// Covers COMPLETION-010 and COMPLETION-034.
#[test]
fn open_when_complete_word_has_an_empty_word_should_softly_select_the_most_recently_committed_item() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let [action, greeting, plot] = ["Action", "greeting", "plot"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let mut history = CompletionHistory::new();
    history.record_commit(&greeting);
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(vec![action, greeting, plot]),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });

    // Act
    let session = CompletionSession::open(list, "", CompletionOpening::CompleteWord, CompletionMode::Completion, &history);

    // Assert
    assert_eq!(shown_names(&session), ["Action", "greeting", "plot"]);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(1)));
}

/// Covers COMPLETION-010.
#[test]
fn sole_match_when_exactly_one_item_matches_should_return_it() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["plot", "greeting", "Plot"].map(|name| {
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
    let session = CompletionSession::open(list, "greetin", CompletionOpening::CompleteWord, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let sole_match = session.sole_match();

    // Assert
    assert_eq!(sole_match.map(|item| item.display_text.as_str()), Some("greeting"));
}

/// Covers COMPLETION-010.
#[test]
fn sole_match_when_several_items_match_should_return_none() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["plot", "plots", "Plot", "greeting"].map(|name| {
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
    let session = CompletionSession::open(list, "plo", CompletionOpening::CompleteWord, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let sole_match = session.sole_match();

    // Assert
    assert_eq!(sole_match, None);
}

/// Covers COMPLETION-010.
#[test]
fn sole_match_when_no_item_matches_should_return_none() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["plot", "greeting"].map(|name| {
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
    let session = CompletionSession::open(list, "zzz", CompletionOpening::CompleteWord, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let sole_match = session.sole_match();

    // Assert
    assert_eq!(sole_match, None);
}

/// Covers COMPLETION-010.
#[test]
fn open_when_complete_word_matches_several_items_should_show_them_filtered_as_if_typed() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plot", "greeting", "plots", "plot"].map(|name| {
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
    let session = CompletionSession::open(list, "plo", CompletionOpening::CompleteWord, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["plot", "plots", "Plot"]);
}

/// Covers COMPLETION-011.
#[test]
fn open_when_opened_by_list_members_should_show_the_matches_first_then_every_other_item_alphabetically() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Zebra", "plots", "Action", "greeting", "plot"].map(|name| {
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
    let session = CompletionSession::open(list, "plo", CompletionOpening::ListMembers, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["plot", "plots", "Action", "greeting", "Zebra"]);
}

/// Covers COMPLETION-011.
#[test]
fn open_when_opened_by_list_members_with_one_match_should_fully_select_it() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Action", "Plot", "greeting"].map(|name| {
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
    let session = CompletionSession::open(list, "greetin", CompletionOpening::ListMembers, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["greeting", "Action", "Plot"]);
    assert_eq!(session.selection(), Some(CompletionSelection::Full(0)));
}

/// Covers COMPLETION-023.
#[test]
fn open_when_filter_text_has_fewer_than_two_letters_should_leave_out_items_from_unimported_namespaces() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Plane", true), ("Plot", false), ("Action", false)].map(|(name, is_from_unimported_namespace)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(is_from_unimported_namespace),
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
    let cases = [("no letter", "", vec!["Action", "Plot"]), ("one letter", "p", vec!["Plot", "Action"])];

    for (case, filter_text, expected) in cases {
        // Act
        let session = CompletionSession::open(list.clone(), filter_text, CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

        // Assert
        assert_eq!(shown_names(&session), expected, "case: {case}");
    }
}

/// Covers COMPLETION-023.
#[test]
fn open_when_filter_text_has_two_letters_should_include_matching_items_from_unimported_namespaces() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Plane", true), ("Plot", false), ("Queue", true)].map(|(name, is_from_unimported_namespace)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(is_from_unimported_namespace),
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
    let session = CompletionSession::open(list, "Pl", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["Plot", "Plane"]);
}

/// Covers COMPLETION-023 and COMPLETION-040.
#[test]
fn set_filter_text_when_a_second_letter_is_typed_should_add_the_matching_items_from_unimported_namespaces() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Plane", true), ("Plot", false)].map(|(name, is_from_unimported_namespace)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(is_from_unimported_namespace),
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "P", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.set_filter_text("Pl", &history);

    // Assert
    assert_eq!(shown_names(&session), ["Plot", "Plane"]);
    assert_eq!(session.filter_text(), "Pl");
}

/// Covers COMPLETION-023 and COMPLETION-162.
#[test]
fn toggle_expander_when_enabled_should_remove_the_items_from_unimported_namespaces() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Plane", true), ("Plot", false)].map(|(name, is_from_unimported_namespace)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(is_from_unimported_namespace),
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "Pl", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.toggle_expander(&history);

    // Assert
    assert_eq!(shown_names(&session), ["Plot"]);
    assert!(!session.is_expander_enabled());
    assert!(!session.is_expander_filled());
}

/// Covers COMPLETION-023 and COMPLETION-162.
#[test]
fn toggle_expander_when_disabled_should_restore_the_items_from_unimported_namespaces() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Plane", true), ("Plot", false)].map(|(name, is_from_unimported_namespace)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(is_from_unimported_namespace),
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "Pl", CompletionOpening::Typed, CompletionMode::Completion, &history);
    session.toggle_expander(&history);

    // Act
    session.toggle_expander(&history);

    // Assert
    assert_eq!(shown_names(&session), ["Plot", "Plane"]);
    assert!(session.is_expander_enabled());
    assert!(session.is_expander_filled());
}

/// Covers COMPLETION-162.
#[test]
fn is_expander_enabled_when_the_list_opens_should_be_true() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides { is_suggestion_mode_required: Override::Fixed(false), ..CompletionListOverrides::default() });
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let is_enabled = session.is_expander_enabled();

    // Assert
    assert!(is_enabled);
}

/// Covers COMPLETION-162.
#[test]
fn is_expander_filled_when_items_from_unimported_namespaces_are_shown_should_be_true() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Plane", true), ("Plot", false)].map(|(name, is_from_unimported_namespace)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(is_from_unimported_namespace),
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
    let session = CompletionSession::open(list, "Pl", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let is_filled = session.is_expander_filled();

    // Assert
    assert!(is_filled);
}

/// Covers COMPLETION-162.
#[test]
fn is_expander_filled_when_the_filter_text_has_one_letter_should_be_false_while_enabled() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Plane", true), ("Plot", false)].map(|(name, is_from_unimported_namespace)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(is_from_unimported_namespace),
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
    let session = CompletionSession::open(list, "P", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let is_filled = session.is_expander_filled();

    // Assert
    assert!(!is_filled);
    assert!(session.is_expander_enabled());
}

/// Returns a session opened by typing `filter_text`, with an item for each name of `names`, which says whether it is from a namespace that is not imported.
fn session_with(names: &[(&str, bool)], filter_text: &str) -> CompletionSession {
    let mut item_fixture = CompletionItemFixture::default();
    let items = names.iter().map(|(name, is_from_unimported_namespace)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed((*name).to_owned()),
            is_from_unimported_namespace: Override::Fixed(*is_from_unimported_namespace),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let list = CompletionListFixture::default().create_with(CompletionListOverrides {
        items: Override::Fixed(items.collect()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    CompletionSession::open(list, filter_text, CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new())
}

/// Items of imported and other namespaces, of which some begin with P: `Partitioner` matches `P` better than `plot`, which is imported.
const MIXED_NAMES: [(&str, bool); 5] = [("Partitioner", true), ("plot", false), ("Action", false), ("Queue", true), ("Plant", false)];

/// Covers COMPLETION-023 and COMPLETION-032.
#[test]
fn set_filter_text_when_the_second_letter_is_deleted_should_keep_the_items_from_unimported_namespaces_behind_the_matches() {
    // Arrange
    let history = CompletionHistory::new();
    let mut session = session_with(&MIXED_NAMES, "P");
    let with_one_letter: Vec<String> = shown_names(&session).into_iter().map(str::to_owned).collect();
    session.set_filter_text("Pa", &history);

    // Act
    session.set_filter_text("P", &history);

    // Assert
    assert_eq!(with_one_letter, ["Plant", "plot", "Action"]);
    assert_eq!(shown_names(&session), ["Plant", "plot", "Partitioner", "Action"]);
    assert!(session.is_expander_filled());
}

/// Covers COMPLETION-023: they stay for an empty word too, all in alphabetical order.
#[test]
fn set_filter_text_when_the_whole_word_is_deleted_should_keep_the_items_from_unimported_namespaces() {
    // Arrange
    let mut session = session_with(&MIXED_NAMES, "Pa");

    // Act
    session.set_filter_text("", &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["Action", "Partitioner", "Plant", "plot", "Queue"]);
}

/// Covers COMPLETION-023 and COMPLETION-162.
#[test]
fn toggle_expander_when_one_letter_is_typed_should_add_the_matching_items_then_remove_them_for_good() {
    // Arrange
    let history = CompletionHistory::new();
    let mut session = session_with(&MIXED_NAMES, "P");

    // Act
    session.toggle_expander(&history);
    let is_filled_after_one = session.is_expander_filled() && session.is_expander_enabled();
    let after_one: Vec<String> = shown_names(&session).into_iter().map(str::to_owned).collect();
    session.toggle_expander(&history);
    let after_two: Vec<String> = shown_names(&session).into_iter().map(str::to_owned).collect();
    session.set_filter_text("Pa", &history);

    // Assert
    assert!(is_filled_after_one);
    assert_eq!(after_one, ["Plant", "plot", "Partitioner", "Action"]);
    assert_eq!(after_two, ["Plant", "plot", "Action"]);
    assert!(!shown_names(&session).contains(&"Partitioner"), "a second letter does not turn the expander on again");
    assert!(!session.is_expander_enabled());
}

/// Covers COMPLETION-162: a list that opens without the items of other namespaces gets them only from the expander.
#[test]
fn turn_expander_off_when_run_should_leave_the_items_out_until_the_expander_is_toggled() {
    // Arrange
    let history = CompletionHistory::new();
    let mut session = session_with(&MIXED_NAMES, "P");

    // Act
    session.turn_expander_off(&history);
    session.set_filter_text("Pa", &history);
    let names_while_off: Vec<String> = shown_names(&session).into_iter().map(str::to_owned).collect();
    let is_enabled = session.is_expander_enabled();
    session.toggle_expander(&history);

    // Assert
    assert!(!is_enabled);
    assert!(!names_while_off.contains(&"Partitioner".to_owned()), "{names_while_off:?}");
    assert_eq!(shown_names(&session), ["Partitioner"]);
}

/// Covers COMPLETION-032: of these items only those that match are shown for one letter.
#[test]
fn toggle_expander_when_no_name_begins_with_the_letter_should_not_show_items_from_unimported_namespaces() {
    // Arrange
    let mut session = session_with(&MIXED_NAMES, "x");

    // Act
    session.toggle_expander(&CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["Action", "Plant", "plot"]);
    assert!(!session.is_expander_filled());
}

/// Covers COMPLETION-160: the place of the enum members, observed after an assignment to a variable of an enum.
#[test]
fn kind_buttons_when_enum_members_are_offered_among_other_kinds_should_put_their_button_behind_the_enums() {
    // Arrange
    let kinds =
        [CompletionItemKind::Snippet, CompletionItemKind::EnumMember, CompletionItemKind::Delegate, CompletionItemKind::Enum, CompletionItemKind::Interface];
    let mut item_fixture = CompletionItemFixture::default();
    let items = kinds.map(|kind| item_fixture.create_with(CompletionItemOverrides { kind: Override::Fixed(kind), ..CompletionItemOverrides::default() }));
    let list =
        CompletionListFixture::default().create_with(CompletionListOverrides { items: Override::Fixed(items.into()), ..CompletionListOverrides::default() });
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let buttons: Vec<CompletionItemKind> = session.kind_buttons().into_iter().map(|button| button.kind).collect();

    // Assert
    assert_eq!(
        buttons,
        [CompletionItemKind::Interface, CompletionItemKind::Enum, CompletionItemKind::EnumMember, CompletionItemKind::Delegate, CompletionItemKind::Snippet]
    );
}

/// Covers COMPLETION-030: the sort texts are those the language service gives the members of the enum that the place expects.
#[test]
fn open_when_enum_members_have_the_enum_and_a_number_as_sort_text_should_show_them_in_the_order_of_their_declaration() {
    // Arrange
    let names = [
        ("Season.Winter", "Season_0003"),
        ("Sebastian", "Sebastian"),
        ("Season.Autumn", "Season_0002"),
        ("Season.Spring", "Season_0000"),
        ("Season", "Season"),
        ("Season.Summer", "Season_0001"),
        ("sealed", "sealed"),
    ];
    let mut item_fixture = CompletionItemFixture::default();
    let items = names.map(|(name, sort_text)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            sort_text: Override::Fixed(sort_text.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let list =
        CompletionListFixture::default().create_with(CompletionListOverrides { items: Override::Fixed(items.into()), ..CompletionListOverrides::default() });

    // Act
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["sealed", "Season", "Season.Spring", "Season.Summer", "Season.Autumn", "Season.Winter", "Sebastian"]);
}

/// Covers COMPLETION-040.
#[test]
fn open_when_filter_text_matches_by_prefix_word_starts_or_inside_a_word_should_show_the_item() {
    // Arrange
    let cases = [
        ("prefix in another case", "pl", "Plot"),
        ("word starts in the same case", "SB", "SafeBuffer"),
        ("word starts in another case", "sb", "SafeBuffer"),
        ("several letters of each word start", "StrBu", "StringBuilder"),
        ("word starts skipping a word", "ion", "IReadOnlyCollection"),
        ("three letters inside a word", "pli", "ApplicationException"),
        ("four letters inside the second word", "xcep", "ApplicationException"),
    ];
    let mut item_fixture = CompletionItemFixture::default();
    let mut list_fixture = CompletionListFixture::default();

    for (case, filter_text, name) in cases {
        let item = item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        });
        let list = list_fixture.create_with(CompletionListOverrides {
            items: Override::Fixed(vec![item]),
            is_suggestion_mode_required: Override::Fixed(false),
            ..CompletionListOverrides::default()
        });

        // Act
        let session = CompletionSession::open(list, filter_text, CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

        // Assert
        assert_eq!(shown_names(&session), [name], "case: {case}");
    }
}

/// Covers COMPLETION-040.
#[test]
fn open_when_filter_text_does_not_match_an_item_should_leave_it_out() {
    // Arrange
    let cases = [
        ("two letters inside a word", "pl", "ApplicationException"),
        ("word starts out of order", "BS", "SafeBuffer"),
        ("letters the name does not have", "zq", "Plot"),
    ];
    let mut item_fixture = CompletionItemFixture::default();
    let mut list_fixture = CompletionListFixture::default();

    for (case, filter_text, name) in cases {
        let items = [filter_text, name].map(|item_name| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(item_name.to_owned()),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        });
        let list = list_fixture.create_with(CompletionListOverrides {
            items: Override::Fixed(items.into()),
            is_suggestion_mode_required: Override::Fixed(false),
            ..CompletionListOverrides::default()
        });

        // Act
        let session = CompletionSession::open(list, filter_text, CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

        // Assert
        assert_eq!(shown_names(&session), [filter_text], "case: {case}");
    }
}

/// Covers COMPLETION-040.
#[test]
fn set_filter_text_when_a_letter_is_typed_should_filter_again_by_the_whole_word() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plots", "Action", "plot"].map(|name| {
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.set_filter_text("plo", &history);

    // Assert
    assert_eq!(shown_names(&session), ["plot", "plots"]);
}

/// Covers COMPLETION-041.
#[test]
fn open_when_filter_text_matches_should_report_the_matched_letters_as_byte_ranges_of_the_name() {
    // Arrange
    let cases = [
        ("prefix in another case", "pl", "Plot", vec![(0, 2)]),
        ("word starts", "SB", "SafeBuffer", vec![(0, 1), (4, 5)]),
        ("word starts in another case", "sb", "SafeBuffer", vec![(0, 1), (4, 5)]),
        ("several letters of each word start", "StrBu", "StringBuilder", vec![(0, 3), (6, 8)]),
        ("word starts skipping a word", "ion", "IReadOnlyCollection", vec![(0, 1), (5, 7)]),
        ("inside a word", "pli", "ApplicationException", vec![(2, 5)]),
        ("inside the second word", "xcep", "ApplicationException", vec![(12, 16)]),
        ("a two-byte first letter", "Üb", "Übersicht", vec![(0, 3)]),
    ];
    let mut item_fixture = CompletionItemFixture::default();
    let mut list_fixture = CompletionListFixture::default();

    for (case, filter_text, name, expected) in cases {
        let item = item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        });
        let list = list_fixture.create_with(CompletionListOverrides {
            items: Override::Fixed(vec![item]),
            is_suggestion_mode_required: Override::Fixed(false),
            ..CompletionListOverrides::default()
        });

        // Act
        let session = CompletionSession::open(list, filter_text, CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

        // Assert
        assert_eq!(
            session.shown_items().first().map(|shown| shown.matched_ranges.iter().map(|range| (range.start, range.end)).collect::<Vec<_>>()),
            Some(expected),
            "case: {case}"
        );
    }
}

/// Covers COMPLETION-041.
#[test]
fn open_when_filter_text_is_empty_should_report_no_matched_letters() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plot", "Action"].map(|name| {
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(session.shown_items().len(), 2);
    assert!(session.shown_items().iter().all(|shown| shown.matched_ranges.is_empty()), "unexpected shown items: {:?}", session.shown_items());
}

/// Covers COMPLETION-043.
#[test]
fn set_filter_text_when_a_typed_letter_leaves_no_match_should_keep_the_previous_matches_with_nothing_bold() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plots", "Action", "plot"].map(|name| {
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.set_filter_text("plx", &history);

    // Assert
    assert_eq!(shown_names(&session), ["plot", "plots", "Plant"]);
    assert!(session.shown_items().iter().all(|shown| shown.matched_ranges.is_empty()), "unexpected shown items: {:?}", session.shown_items());
}

/// Covers COMPLETION-043.
#[test]
fn set_filter_text_when_a_typed_letter_leaves_no_match_should_softly_select_the_first_item() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plots", "plot"].map(|name| {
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Completion, &history);
    session.select_next();

    // Act
    session.set_filter_text("plx", &history);

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(0)));
}

/// Covers COMPLETION-043.
#[test]
fn open_when_a_single_character_matches_nothing_should_show_every_item_and_softly_select_the_first() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["plot", "Action"].map(|name| {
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
    let session = CompletionSession::open(list, "x", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(shown_names(&session), ["Action", "plot"]);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(0)));
    assert!(session.shown_items().iter().all(|shown| shown.matched_ranges.is_empty()), "unexpected shown items: {:?}", session.shown_items());
}

/// Covers COMPLETION-044.
#[test]
fn set_filter_text_when_a_letter_is_deleted_should_filter_again_by_the_shorter_word() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plots", "Action", "plot"].map(|name| {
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "plo", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.set_filter_text("pl", &history);

    // Assert
    assert_eq!(shown_names(&session), ["plot", "plots", "Plant"]);
}

/// Covers COMPLETION-044.
#[test]
fn set_filter_text_when_the_word_becomes_empty_should_show_every_item_with_the_previous_selection_soft_and_in_view() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..20)
        .map(|number| format!("Item{number:02}"))
        .chain(["plot".to_owned()])
        .map(|name| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(name),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "p", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.set_filter_text("", &history);

    // Assert
    assert_eq!(session.shown_items().len(), 21);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(20)));
    assert_eq!(selected_name(&session), Some("plot"));
    assert!(is_in_view(&session, 20), "row 20 is not in view from row {}", session.first_visible_row());
}

/// Covers COMPLETION-083.
#[test]
fn selected_item_when_an_item_is_selected_should_return_the_item_the_selection_points_to() {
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
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    session.select_shown(1);

    // Act
    let selected_item = session.selected_item();

    // Assert
    let expected = session.shown_items().get(1).and_then(|shown| session.item(shown));
    assert!(expected.is_some(), "the second item is not shown: {:?}", session.shown_items());
    assert_eq!(selected_item, expected);
}

/// Covers COMPLETION-060.
#[test]
fn select_next_when_the_selection_is_soft_should_fully_select_the_same_item() {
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
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    session.select_next();

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(0)));
}

/// Covers COMPLETION-060 (Up on a soft selection is inferred in the spec).
#[test]
fn select_previous_when_the_selection_is_soft_should_fully_select_the_same_item() {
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
    let mut history = CompletionHistory::new();
    history.record_commit(&plot);
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(vec![plant, plot, plots]),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.select_previous();

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(1)));
}

/// Covers COMPLETION-060.
#[test]
fn select_next_when_the_selection_is_full_should_fully_select_the_next_item() {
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
    let mut session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    session.select_next();

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(1)));
}

/// Covers COMPLETION-060.
#[test]
fn select_previous_when_the_selection_is_full_should_fully_select_the_previous_item() {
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
    let mut session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    session.select_shown(2);

    // Act
    session.select_previous();

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(1)));
}

/// Covers COMPLETION-060.
#[test]
fn select_next_when_pressed_six_times_from_a_soft_first_item_should_reach_the_sixth_item() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..10)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    for _ in 0..5 {
        session.select_next();
    }

    // Act
    session.select_next();

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(5)));
    assert_eq!(selected_name(&session), Some("Item05"));
}

/// Covers COMPLETION-060.
#[test]
fn select_next_when_the_next_item_is_below_the_view_should_scroll_it_into_view() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..30)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    for _ in 0..15 {
        session.select_next();
    }

    // Act
    session.select_next();

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(15)));
    assert!(is_in_view(&session, 15), "row 15 is not in view from row {}", session.first_visible_row());
}

/// Covers COMPLETION-060.
#[test]
fn select_previous_when_the_previous_item_is_above_the_view_should_scroll_it_into_view() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..30)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    session.select_shown(10);
    session.scroll_by(15);

    // Act
    session.select_previous();

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(9)));
    assert!(is_in_view(&session, 9), "row 9 is not in view from row {}", session.first_visible_row());
}

/// Covers COMPLETION-061.
#[test]
fn select_next_page_when_called_should_move_the_selection_by_a_page_and_make_it_the_last_visible_row() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..30)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    session.select_shown(0);

    // Act
    session.select_next_page();

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(COMPLETION_PAGE_ROWS)));
    assert_eq!(session.first_visible_row() + COMPLETION_PAGE_ROWS - 1, COMPLETION_PAGE_ROWS);
}

/// Covers COMPLETION-061.
#[test]
fn select_previous_page_when_called_should_move_the_selection_up_by_a_page_and_make_it_the_first_visible_row() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..30)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    session.select_shown(20);

    // Act
    session.select_previous_page();

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(20 - COMPLETION_PAGE_ROWS)));
    assert_eq!(session.first_visible_row(), 20 - COMPLETION_PAGE_ROWS);
}

/// Covers COMPLETION-061.
#[test]
fn select_next_page_when_less_than_a_page_is_left_should_keep_a_later_shown_item_selected() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..30)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    session.select_shown(25);

    // Act
    session.select_next_page();

    // Assert
    let position = session.selection().map(selection_position);
    assert!(position.is_some_and(|position| (25..30).contains(&position)), "unexpected selection: {:?}", session.selection());
}

/// Covers COMPLETION-061.
#[test]
fn select_previous_page_when_less_than_a_page_is_above_should_keep_an_earlier_shown_item_selected() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..30)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    session.select_shown(3);

    // Act
    session.select_previous_page();

    // Assert
    let position = session.selection().map(selection_position);
    assert!(position.is_some_and(|position| position <= 3), "unexpected selection: {:?}", session.selection());
    assert!(position.is_some_and(|position| is_in_view(&session, position)), "the selection is not in view from row {}", session.first_visible_row());
}

/// Covers COMPLETION-063.
#[test]
fn select_shown_when_index_is_shown_should_fully_select_that_item() {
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
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    session.select_shown(2);

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Full(2)));
    assert_eq!(selected_name(&session), Some("plots"));
}

/// Covers COMPLETION-063.
#[test]
fn select_shown_when_index_is_past_the_shown_items_should_keep_the_selection() {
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    let cases = [("just past the end", 3), ("the largest index", usize::MAX)];

    for (case, index) in cases {
        let mut clicked = session.clone();

        // Act
        clicked.select_shown(index);

        // Assert
        assert_eq!(clicked.selection(), Some(CompletionSelection::Soft(0)), "case: {case}");
    }
}

/// Covers COMPLETION-064.
#[test]
fn scroll_by_when_called_should_move_the_view_without_changing_the_selection() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..30)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    session.select_shown(0);
    let first_visible_row = session.first_visible_row();

    // Act
    session.scroll_by(12);

    // Assert
    assert_eq!(session.first_visible_row(), first_visible_row + 12);
    assert_eq!(session.selection(), Some(CompletionSelection::Full(0)));
}

/// Covers COMPLETION-064.
#[test]
fn scroll_by_when_scrolling_up_past_the_top_should_stop_at_the_first_row() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..30)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    session.scroll_by(5);

    // Act
    session.scroll_by(isize::MIN);

    // Assert
    assert_eq!(session.first_visible_row(), 0);
}

/// Covers COMPLETION-064.
#[test]
fn scroll_by_when_scrolling_down_past_the_end_should_keep_a_shown_row_first() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..30)
        .map(|number| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed(format!("Item{number:02}")),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    session.scroll_by(isize::MAX);

    // Assert
    assert!(session.first_visible_row() < session.shown_items().len(), "first visible row {} of {}", session.first_visible_row(), session.shown_items().len());
    assert!(session.first_visible_row() > 0);
}

/// Covers COMPLETION-080.
#[test]
fn mode_when_the_list_requires_suggestion_mode_should_be_suggestion_whatever_the_mode_asked_for() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides { is_suggestion_mode_required: Override::Fixed(true), ..CompletionListOverrides::default() });
    let session = CompletionSession::open(list, "p", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let mode = session.mode();

    // Assert
    assert_eq!(mode, CompletionMode::Suggestion);
}

/// Covers COMPLETION-080.
#[test]
fn mode_when_the_list_does_not_require_suggestion_mode_should_be_the_mode_asked_for() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides { is_suggestion_mode_required: Override::Fixed(false), ..CompletionListOverrides::default() });
    let cases = [("completion", CompletionMode::Completion), ("suggestion", CompletionMode::Suggestion)];

    for (case, mode) in cases {
        let session = CompletionSession::open(list.clone(), "p", CompletionOpening::Typed, mode, &CompletionHistory::new());

        // Act
        let actual = session.mode();

        // Assert
        assert_eq!(actual, mode, "case: {case}");
    }
}

/// Covers COMPLETION-081.
#[test]
fn open_when_in_suggestion_mode_should_softly_select_the_best_match() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["plots", "Plant", "plot"].map(|name| {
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
    let session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Suggestion, &CompletionHistory::new());

    // Assert
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(0)));
    assert_eq!(selected_name(&session), Some("plot"));
}

/// Covers COMPLETION-081.
#[test]
fn typed_text_row_when_in_suggestion_mode_should_be_the_word_as_typed() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides { is_suggestion_mode_required: Override::Fixed(false), ..CompletionListOverrides::default() });
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Suggestion, &history);
    session.set_filter_text("plo", &history);

    // Act
    let typed_text_row = session.typed_text_row();

    // Assert
    assert_eq!(typed_text_row, Some("plo"));
}

/// Covers COMPLETION-081 and COMPLETION-009.
#[test]
fn typed_text_row_when_the_list_requires_suggestion_mode_should_be_the_word_as_typed() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides { is_suggestion_mode_required: Override::Fixed(true), ..CompletionListOverrides::default() });
    let session = CompletionSession::open(list, "p", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let typed_text_row = session.typed_text_row();

    // Assert
    assert_eq!(typed_text_row, Some("p"));
}

/// Covers COMPLETION-081.
#[test]
fn typed_text_row_when_in_completion_mode_should_be_none() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides { is_suggestion_mode_required: Override::Fixed(false), ..CompletionListOverrides::default() });
    let session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let typed_text_row = session.typed_text_row();

    // Assert
    assert_eq!(typed_text_row, None);
}

/// Covers COMPLETION-066 and COMPLETION-067.
#[test]
fn decide_when_an_item_is_fully_selected_in_completion_mode_should_commit_on_tab_enter_space_and_punctuation() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plot"].map(|name| {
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
    let session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());
    let keys = [' ', '.', '(', '[', ';', ',', '+', '='].map(CompletionKey::Character).into_iter().chain([CompletionKey::Tab, CompletionKey::Enter]);

    for key in keys {
        // Act
        let decision = session.decide(key);

        // Assert
        assert_eq!(decision, KeyDecision::Commit, "key: {key:?}");
    }
}

/// Covers COMPLETION-066 and COMPLETION-082.
#[test]
fn decide_when_an_identifier_character_is_typed_should_filter_in_every_mode_and_selection() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plot"].map(|name| {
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
    let history = CompletionHistory::new();
    let sessions = [
        ("completion mode, full selection", CompletionSession::open(list.clone(), "pl", CompletionOpening::Typed, CompletionMode::Completion, &history)),
        ("completion mode, soft selection", CompletionSession::open(list.clone(), "", CompletionOpening::Typed, CompletionMode::Completion, &history)),
        ("suggestion mode", CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Suggestion, &history)),
    ];

    for (case, session) in &sessions {
        for character in ['a', 'Z', '_', '5', 'é'] {
            // Act
            let decision = session.decide(CompletionKey::Character(character));

            // Assert
            assert_eq!(decision, KeyDecision::Filter, "case: {case}, character: {character:?}");
        }
    }
}

/// Covers COMPLETION-066.
#[test]
fn decide_when_the_selection_is_soft_in_completion_mode_should_commit_on_tab() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Equals", "ToString"].map(|name| {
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let decision = session.decide(CompletionKey::Tab);

    // Assert
    assert_eq!(decision, KeyDecision::Commit);
}

/// Covers COMPLETION-067.
#[test]
fn decide_when_the_selection_is_soft_in_completion_mode_should_close_on_enter() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Equals", "ToString"].map(|name| {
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let decision = session.decide(CompletionKey::Enter);

    // Assert
    assert_eq!(decision, KeyDecision::Close);
    assert!(matches!(session.selection(), Some(CompletionSelection::Soft(_))), "unexpected selection: {:?}", session.selection());
}

/// Covers COMPLETION-066.
#[test]
fn decide_when_the_selection_is_soft_in_completion_mode_should_not_commit_on_space_or_punctuation() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Equals", "ToString"].map(|name| {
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    for character in [' ', '.', '(', '[', ';', ',', '+', '='] {
        // Act
        let decision = session.decide(CompletionKey::Character(character));

        // Assert
        assert_ne!(decision, KeyDecision::Commit, "character: {character:?}");
        assert!(matches!(session.selection(), Some(CompletionSelection::Soft(_))), "unexpected selection: {:?}", session.selection());
    }
}

/// Covers COMPLETION-082.
#[test]
fn decide_when_in_suggestion_mode_should_commit_on_tab() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plot"].map(|name| {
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
    let session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Suggestion, &CompletionHistory::new());

    // Act
    let decision = session.decide(CompletionKey::Tab);

    // Assert
    assert_eq!(decision, KeyDecision::Commit);
}

/// Covers COMPLETION-082.
#[test]
fn decide_when_in_suggestion_mode_should_close_on_enter() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plot"].map(|name| {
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
    let session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Suggestion, &CompletionHistory::new());

    // Act
    let decision = session.decide(CompletionKey::Enter);

    // Assert
    assert_eq!(decision, KeyDecision::Close);
}

/// Covers COMPLETION-082.
#[test]
fn decide_when_in_suggestion_mode_should_not_commit_on_space_or_punctuation() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plot"].map(|name| {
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
    let session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Suggestion, &CompletionHistory::new());

    for character in [' ', '.', '(', '[', ';', ',', '+', '='] {
        // Act
        let decision = session.decide(CompletionKey::Character(character));

        // Assert
        assert_ne!(decision, KeyDecision::Commit, "character: {character:?}");
        assert!(matches!(session.selection(), Some(CompletionSelection::Soft(_))), "unexpected selection: {:?}", session.selection());
    }
}

/// Covers COMPLETION-082 and COMPLETION-060.
#[test]
fn decide_when_in_suggestion_mode_after_down_should_commit_on_enter() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plot"].map(|name| {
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
    let mut session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Suggestion, &CompletionHistory::new());
    session.select_next();

    // Act
    let decision = session.decide(CompletionKey::Enter);

    // Assert
    assert_eq!(decision, KeyDecision::Commit);
    assert_eq!(session.selection(), Some(CompletionSelection::Full(0)));
}

/// Covers COMPLETION-082 and COMPLETION-009.
#[test]
fn decide_when_the_list_requires_suggestion_mode_should_not_commit_on_space() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["plot1"].map(|name| {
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
        is_suggestion_mode_required: Override::Fixed(true),
        ..CompletionListOverrides::default()
    });
    let session = CompletionSession::open(list, "p", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let decision = session.decide(CompletionKey::Character(' '));

    // Assert
    assert_ne!(decision, KeyDecision::Commit);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(0)));
}

/// Covers COMPLETION-160.
#[test]
fn kind_buttons_when_called_should_give_one_button_per_kind_present_in_the_bar_order() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [
        ("Water", CompletionItemKind::Method),
        ("greeting", CompletionItemKind::LocalOrParameter),
        ("count", CompletionItemKind::Field),
        ("static", CompletionItemKind::Keyword),
        ("Plot", CompletionItemKind::Class),
        ("Plant", CompletionItemKind::Method),
        ("System", CompletionItemKind::Namespace),
    ]
    .map(|(name, kind)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(kind),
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let kind_buttons = session.kind_buttons();

    // Assert
    let kinds: Vec<CompletionItemKind> = kind_buttons.iter().map(|button| button.kind).collect();
    assert_eq!(
        kinds,
        [
            CompletionItemKind::Namespace,
            CompletionItemKind::Class,
            CompletionItemKind::Field,
            CompletionItemKind::Method,
            CompletionItemKind::LocalOrParameter,
            CompletionItemKind::Keyword
        ]
    );
}

/// Covers COMPLETION-160.
#[test]
fn kind_buttons_when_items_have_no_filterable_kind_should_give_them_no_button() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("TValue", CompletionItemKind::Other), ("Water", CompletionItemKind::Method)].map(|(name, kind)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(kind),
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let kind_buttons = session.kind_buttons();

    // Assert
    let kinds: Vec<CompletionItemKind> = kind_buttons.iter().map(|button| button.kind).collect();
    assert_eq!(kinds, [CompletionItemKind::Method]);
}

/// Covers COMPLETION-160 and COMPLETION-104 (one filter button for an enum's members).
#[test]
fn kind_buttons_when_the_list_has_only_enum_members_should_give_one_enum_member_button() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Spring", "Summer", "Autumn", "Winter"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(CompletionItemKind::EnumMember),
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let kind_buttons = session.kind_buttons();

    // Assert
    let kinds: Vec<CompletionItemKind> = kind_buttons.iter().map(|button| button.kind).collect();
    assert_eq!(kinds, [CompletionItemKind::EnumMember]);
}

/// Covers COMPLETION-161.
#[test]
fn kind_buttons_when_the_list_opens_with_no_filter_text_should_have_every_filter_off_and_nothing_dimmed() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Water", CompletionItemKind::Method), ("count", CompletionItemKind::Field)].map(|(name, kind)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(kind),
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
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let kind_buttons = session.kind_buttons();

    // Assert
    assert_eq!(kind_buttons.len(), 2);
    assert!(kind_buttons.iter().all(|button| !button.is_on && !button.is_dimmed), "unexpected buttons: {kind_buttons:?}");
}

/// Covers COMPLETION-161.
#[test]
fn kind_buttons_when_no_item_of_a_kind_matches_the_filter_text_should_dim_its_button() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Water", CompletionItemKind::Method), ("plot", CompletionItemKind::Field)].map(|(name, kind)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(kind),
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
    let session = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    let kind_buttons = session.kind_buttons();

    // Assert
    let dimmed: Vec<(CompletionItemKind, bool)> = kind_buttons.iter().map(|button| (button.kind, button.is_dimmed)).collect();
    assert_eq!(dimmed, [(CompletionItemKind::Field, false), (CompletionItemKind::Method, true)]);
}

/// Covers COMPLETION-161.
#[test]
fn toggle_kind_filter_when_a_kind_is_turned_on_should_show_only_items_of_that_kind() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [
        ("Water", CompletionItemKind::Method),
        ("plot", CompletionItemKind::Field),
        ("Wash", CompletionItemKind::Method),
        ("Name", CompletionItemKind::Property),
    ]
    .map(|(name, kind)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(kind),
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.toggle_kind_filter(CompletionItemKind::Method, &history);

    // Assert
    assert_eq!(shown_names(&session), ["Wash", "Water"]);
}

/// Covers COMPLETION-161.
#[test]
fn toggle_kind_filter_when_two_kinds_are_on_should_show_the_items_of_both() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [
        ("Water", CompletionItemKind::Method),
        ("plot", CompletionItemKind::Field),
        ("Wash", CompletionItemKind::Method),
        ("Name", CompletionItemKind::Property),
    ]
    .map(|(name, kind)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(kind),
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);
    session.toggle_kind_filter(CompletionItemKind::Method, &history);

    // Act
    session.toggle_kind_filter(CompletionItemKind::Field, &history);

    // Assert
    assert_eq!(shown_names(&session), ["plot", "Wash", "Water"]);
}

/// Covers COMPLETION-161.
#[test]
fn toggle_kind_filter_when_filter_text_is_set_should_keep_filtering_by_it() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Water", CompletionItemKind::Method), ("Plant", CompletionItemKind::Method), ("Wall", CompletionItemKind::Field)].map(|(name, kind)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(kind),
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "Wa", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.toggle_kind_filter(CompletionItemKind::Method, &history);

    // Assert
    assert_eq!(shown_names(&session), ["Water"]);
    assert_eq!(session.filter_text(), "Wa");
}

/// Covers COMPLETION-161.
#[test]
fn toggle_kind_filter_when_the_last_filter_is_turned_off_should_show_every_kind_again() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [
        ("Water", CompletionItemKind::Method),
        ("plot", CompletionItemKind::Field),
        ("Wash", CompletionItemKind::Method),
        ("Name", CompletionItemKind::Property),
    ]
    .map(|(name, kind)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(kind),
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);
    session.toggle_kind_filter(CompletionItemKind::Method, &history);

    // Act
    session.toggle_kind_filter(CompletionItemKind::Method, &history);

    // Assert
    assert_eq!(shown_names(&session), ["Name", "plot", "Wash", "Water"]);
    assert!(session.kind_buttons().iter().all(|button| !button.is_on && !button.is_dimmed), "unexpected buttons: {:?}", session.kind_buttons());
}

/// Covers COMPLETION-161.
#[test]
fn toggle_kind_filter_when_a_kind_is_turned_on_should_mark_its_button_on_and_dim_the_others() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Water", CompletionItemKind::Method), ("plot", CompletionItemKind::Field), ("Name", CompletionItemKind::Property)].map(|(name, kind)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(kind),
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.toggle_kind_filter(CompletionItemKind::Method, &history);

    // Assert
    let states: Vec<(CompletionItemKind, bool, bool)> = session.kind_buttons().iter().map(|button| (button.kind, button.is_on, button.is_dimmed)).collect();
    assert_eq!(states, [(CompletionItemKind::Field, false, true), (CompletionItemKind::Property, false, true), (CompletionItemKind::Method, true, false)]);
}

/// Covers COMPLETION-161.
#[test]
fn toggle_kind_filter_when_the_kind_has_no_button_should_change_nothing() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = [("Water", CompletionItemKind::Method), ("plot", CompletionItemKind::Field)].map(|(name, kind)| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            kind: Override::Fixed(kind),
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
    let history = CompletionHistory::new();
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &history);

    // Act
    session.toggle_kind_filter(CompletionItemKind::Snippet, &history);

    // Assert
    assert_eq!(shown_names(&session), ["plot", "Water"]);
    assert!(session.kind_buttons().iter().all(|button| !button.is_on && !button.is_dimmed), "unexpected buttons: {:?}", session.kind_buttons());
}

/// Covers COMPLETION-030 and COMPLETION-034.
#[test]
fn open_when_the_list_is_huge_should_show_every_item() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items: Vec<CompletionItem> = (0..100_000)
        .map(|_| {
            item_fixture.create_with(CompletionItemOverrides {
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });

    // Act
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(session.shown_items().len(), 100_000);
    assert_eq!(session.selection(), Some(CompletionSelection::Soft(0)));
}

/// Covers COMPLETION-034 on a list with no items.
#[test]
fn open_when_the_list_is_empty_should_show_nothing_and_select_nothing() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(Vec::new()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });

    // Act
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    assert_eq!(session.shown_items(), []);
    assert_eq!(session.selection(), None);
    assert_eq!(session.selected_item(), None);
    assert_eq!(session.sole_match(), None);
    assert_eq!(session.kind_buttons(), []);
}

/// Covers COMPLETION-060 on a list with no items.
#[test]
fn select_next_when_the_list_is_empty_should_keep_nothing_selected() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(Vec::new()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    session.select_next();

    // Assert
    assert_eq!(session.selection(), None);
    assert_eq!(session.first_visible_row(), 0);
}

/// Covers COMPLETION-060 on a list with no items.
#[test]
fn select_previous_when_the_list_is_empty_should_keep_nothing_selected() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(Vec::new()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    session.select_previous();

    // Assert
    assert_eq!(session.selection(), None);
    assert_eq!(session.first_visible_row(), 0);
}

/// Covers COMPLETION-061 on a list with no items.
#[test]
fn select_next_page_when_the_list_is_empty_should_keep_nothing_selected() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(Vec::new()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    session.select_next_page();

    // Assert
    assert_eq!(session.selection(), None);
    assert_eq!(session.first_visible_row(), 0);
}

/// Covers COMPLETION-061 on a list with no items.
#[test]
fn select_previous_page_when_the_list_is_empty_should_keep_nothing_selected() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(Vec::new()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    session.select_previous_page();

    // Assert
    assert_eq!(session.selection(), None);
    assert_eq!(session.first_visible_row(), 0);
}

/// Covers COMPLETION-063 on a list with no items.
#[test]
fn select_shown_when_the_list_is_empty_should_keep_nothing_selected() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(Vec::new()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    session.select_shown(0);

    // Assert
    assert_eq!(session.selection(), None);
    assert_eq!(session.first_visible_row(), 0);
}

/// Covers COMPLETION-064 on a list with no items.
#[test]
fn scroll_by_when_the_list_is_empty_should_keep_nothing_selected() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(Vec::new()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let mut session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Act
    session.scroll_by(3);

    // Assert
    assert_eq!(session.selection(), None);
    assert_eq!(session.first_visible_row(), 0);
}

/// Covers COMPLETION-066 and COMPLETION-067 on a list with no items.
#[test]
fn decide_when_nothing_is_shown_should_not_commit_on_tab_or_enter() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(Vec::new()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let session = CompletionSession::open(list, "", CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    for key in [CompletionKey::Tab, CompletionKey::Enter] {
        // Act
        let decision = session.decide(key);

        // Assert
        assert_ne!(decision, KeyDecision::Commit, "key: {key:?}");
    }
}

/// Returns a strategy for a list of identifiers, the index of one of them, and a prefix of that identifier at least one
/// character long.
///
/// The index and the prefix length are derived from the generated names, never filtered, so every case is valid.
fn names_with_prefix() -> impl Strategy<Value = (Vec<String>, usize, String)> {
    collection::vec("[A-Za-z_][A-Za-z0-9_]{0,15}", 1..=20).prop_flat_map(|names| {
        let count = names.len();
        (Just(names), 0..count).prop_flat_map(|(names, index)| {
            let length = names.get(index).map_or(1, String::len);
            (Just(names), Just(index), 1..=length).prop_map(|(names, index, prefix_length)| {
                let prefix = names.get(index).and_then(|name| name.get(..prefix_length)).unwrap_or_default().to_owned();
                (names, index, prefix)
            })
        })
    })
}

proptest! {
    /// Covers COMPLETION-032 and COMPLETION-040.
    #[test]
    fn open_when_filter_text_is_a_prefix_of_an_item_name_should_show_that_item((names, index, prefix) in names_with_prefix()) {
        // Arrange
        let mut item_fixture = CompletionItemFixture::default();
        let items: Vec<CompletionItem> = names
            .iter()
            .map(|name| {
                item_fixture.create_with(CompletionItemOverrides {
                    display_text: Override::Fixed(name.clone()),
                    is_from_unimported_namespace: Override::Fixed(false),
                    is_preselected: Override::Fixed(false),
                    ..CompletionItemOverrides::default()
                })
            })
            .collect();
        let mut list_fixture = CompletionListFixture::default();
        let list = list_fixture.create_with(CompletionListOverrides { items: Override::Fixed(items), is_suggestion_mode_required: Override::Fixed(false), ..CompletionListOverrides::default() });

        // Act
        let session = CompletionSession::open(list, &prefix, CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

        // Assert
        prop_assert!(session.shown_items().iter().any(|shown| shown.item_index == index), "item {} ({:?}) not shown for {:?}", index, names.get(index), prefix);
    }

    /// Covers COMPLETION-033.
    #[test]
    fn open_when_filter_text_is_a_prefix_of_an_item_name_should_select_a_shown_item((names, _index, prefix) in names_with_prefix()) {
        // Arrange
        let mut item_fixture = CompletionItemFixture::default();
        let items: Vec<CompletionItem> = names
            .iter()
            .map(|name| {
                item_fixture.create_with(CompletionItemOverrides {
                    display_text: Override::Fixed(name.clone()),
                    is_from_unimported_namespace: Override::Fixed(false),
                    is_preselected: Override::Fixed(false),
                    ..CompletionItemOverrides::default()
                })
            })
            .collect();
        let mut list_fixture = CompletionListFixture::default();
        let list = list_fixture.create_with(CompletionListOverrides { items: Override::Fixed(items), is_suggestion_mode_required: Override::Fixed(false), ..CompletionListOverrides::default() });

        // Act
        let session = CompletionSession::open(list, &prefix, CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

        // Assert
        let position = session.selection().map(selection_position);
        prop_assert!(position.is_some_and(|position| position < session.shown_items().len()), "selection {:?} of {} shown items", session.selection(), session.shown_items().len());
    }
}
