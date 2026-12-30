//! Unit tests for [`ListCell`].

use std::{iter, ops::Range};

use gpui::{FontWeight, HighlightStyle};
use rustide_syntax::Classification;
use rustide_theme::Theme;

use crate::{ListCell, RowExpansion, single_line::CUT_OFF_MARK, to_color};

/// Covers FINDFILES-033: what cannot be filled is left out, such as a match behind the place where a long text is cut off, or a part of a character.
#[test]
fn with_matches_when_a_match_is_not_in_the_text_should_leave_it_out() {
    // Act
    let cell = ListCell::text("déjà vu").with_matches([0..1, 2..3, 3..3, 7..9, 8..20]);

    // Assert
    assert_eq!(cell.matches(), [0..1, 7..9]);
}

/// Covers FINDFILES-036: a part of the text has what of the matches is in it, at its own offsets.
#[test]
fn part_when_matches_reach_out_of_it_should_have_only_what_is_inside() {
    // Arrange
    let cell = ListCell::long_text("int Total = Total;").with_matches([0..3, 4..9, 12..17]);

    // Act
    let part = cell.part(6..14);

    // Assert
    assert_eq!((part.shown_text().as_ref(), part.matches()), ("tal = To", &[0..3, 6..8][..]));
}

/// Covers GODEF-018: the parts stand one after the other, and each one with a classification keeps where it is in the text, in bytes.
#[test]
fn classified_text_when_parts_have_classifications_should_join_the_texts_and_keep_where_each_one_is() {
    // Arrange
    let parts = [("class", Some(Classification::KEYWORD)), (" ", None), ("Shélf𝄞", Some(Classification::TYPE_CLASS)), ("", Some(Classification::KEYWORD))];

    // Act
    let cell = ListCell::classified_text(parts);

    // Assert
    assert_eq!(cell.shown_text().as_ref(), "class Shélf𝄞");
    assert_eq!(cell.classifications(), [(0..5, Classification::KEYWORD), (6..16, Classification::TYPE_CLASS)]);
    assert_eq!(cell.matches(), Vec::<Range<usize>>::new());
}

/// Covers GODEF-018: a text without parts, and parts without a text, make an empty cell.
#[test]
fn classified_text_when_there_is_nothing_to_show_should_be_empty() {
    // Act
    let without_parts = ListCell::classified_text(Vec::new());
    let with_empty_parts = ListCell::classified_text([("", Some(Classification::KEYWORD)), ("", None)]);

    // Assert
    for (case, cell) in [("no parts", without_parts), ("empty parts", with_empty_parts)] {
        assert_eq!((cell.shown_text().as_ref(), cell.classifications()), ("", &[][..]), "case: {case}");
    }
}

/// Covers GODEF-018 and ERRORLIST-004: a line break is one space, also when it is split over two parts, and the parts behind it move with the text.
#[test]
fn classified_text_when_parts_hold_line_breaks_should_show_one_line_and_move_the_parts_behind_them() {
    // Arrange
    let parts = [("a\r", Some(Classification::KEYWORD)), ("\nb\u{2028}", Some(Classification::TYPE_CLASS)), ("c", Some(Classification::KEYWORD))];

    // Act
    let cell = ListCell::classified_text(parts);

    // Assert
    assert_eq!(cell.shown_text().as_ref(), "a b c");
    assert_eq!(cell.classifications(), [(0..2, Classification::KEYWORD), (2..4, Classification::TYPE_CLASS), (4..5, Classification::KEYWORD)]);
}

/// Covers GODEF-018: what is far too long is cut off as every text of a list is, the parts before the cut keep their colors, and the mark has none.
#[test]
fn classified_text_when_the_text_is_far_too_long_should_cut_it_off_and_color_only_what_is_left() {
    // Arrange
    let (first, second, third) = ("é".repeat(600), "x".repeat(600), "y".repeat(10));
    let parts =
        [(first.as_str(), Some(Classification::KEYWORD)), (second.as_str(), Some(Classification::TYPE_CLASS)), (third.as_str(), Some(Classification::KEYWORD))];

    // Act
    let cell = ListCell::classified_text(parts);

    // Assert
    assert_eq!(cell.shown_text().as_ref(), format!("{first}{}{CUT_OFF_MARK}", "x".repeat(400)));
    assert_eq!(cell.classifications(), [(0..1200, Classification::KEYWORD), (1200..1600, Classification::TYPE_CLASS)]);
}

/// Covers GODEF-018 and THEMEDARK-338: a classified part has the color of its classification in the editor, and one that the theme does not name has none.
#[test]
fn highlights_when_parts_are_classified_should_give_each_the_color_of_its_classification() {
    // Arrange
    let theme = Theme::dark();
    let unnamed = Classification::WELL_KNOWN.iter().copied().find(|classification| theme.classification_styles.style_for(classification.name()).is_none());
    let cell = ListCell::classified_text([("class", Some(Classification::KEYWORD)), (" ", None), ("Shelf", Some(Classification::TYPE_CLASS)), ("?", unnamed)]);
    let color_of = |classification: Classification| {
        theme
            .classification_styles
            .style_for(classification.name())
            .map(|style| HighlightStyle { color: Some(to_color(style.color)), ..HighlightStyle::default() })
    };

    // Act
    let highlights = cell.highlights(&theme);

    // Assert
    let expected: Vec<_> = [(0..5, color_of(Classification::KEYWORD)), (6..11, color_of(Classification::TYPE_CLASS))]
        .into_iter()
        .filter_map(|(range, style)| Some((range, style?)))
        .collect();
    assert_eq!(expected.len(), 2, "the dark theme colors keywords and class names");
    assert_eq!(highlights, expected);
    assert_ne!(color_of(Classification::KEYWORD), color_of(Classification::TYPE_CLASS));
}

/// Covers GODEF-018 and FINDFILES-033: where a match lies over a colored part, the text has the color and the fill, and no piece is there twice.
#[test]
fn highlights_when_a_match_lies_over_a_classified_part_should_give_both_without_overlap() {
    // Arrange
    let theme = Theme::dark();
    let cell = ListCell::classified_text([("class", Some(Classification::KEYWORD)), (" Shelf", None)]).with_matches(iter::once(3..8));
    let keyword = theme.classification_styles.style_for(Classification::KEYWORD.name()).map(|style| to_color(style.color));
    let fill = Some(to_color(theme.colors.search_match_fill));

    // Act
    let highlights = cell.highlights(&theme);

    // Assert
    let pieces: Vec<_> = highlights.iter().map(|(range, style)| (range.clone(), style.color, style.background_color)).collect();
    assert_eq!(pieces, [(0..3, keyword, None), (3..5, keyword, fill), (5..8, None, fill)]);
}

/// Covers FINDFILES-036 and GODEF-018: a part of the text has what of the colored parts is in it, at its own offsets.
#[test]
fn part_when_classified_parts_reach_out_of_it_should_have_only_what_is_inside() {
    // Arrange
    let cell = ListCell::classified_text([("class", Some(Classification::KEYWORD)), (" ", None), ("Shelf", Some(Classification::TYPE_CLASS)), (";", None)]);

    // Act
    let part = cell.part(3..8);

    // Assert
    assert_eq!(part.shown_text().as_ref(), "ss Sh");
    assert_eq!(part.classifications(), [(0..2, Classification::KEYWORD), (3..5, Classification::TYPE_CLASS)]);
}

/// Covers DIAGTOOLS-071: the beginning of a text is bold, also where a match lies over its end, and a part of the text has what of it is in the part.
#[test]
fn with_bold_beginning_when_called_should_make_only_the_beginning_bold() {
    // Arrange
    let theme = Theme::dark();
    let fill = Some(to_color(theme.colors.search_match_fill));
    let pieces =
        |cell: &ListCell| cell.highlights(&theme).into_iter().map(|(range, style)| (range, style.font_weight, style.background_color)).collect::<Vec<_>>();

    // Act
    let cell = ListCell::text("Step: Orders.cs").with_bold_beginning(4).with_matches(iter::once(2..8));

    // Assert
    assert_eq!(pieces(&cell), [(0..2, Some(FontWeight::BOLD), None), (2..4, Some(FontWeight::BOLD), fill), (4..8, None, fill)]);
    assert_eq!(pieces(&cell.part(3..6)), [(0..1, Some(FontWeight::BOLD), fill), (1..3, None, fill)]);
}

/// Covers REFHINT-054: a part in the middle of a text is bold, and one that does not fit the text makes nothing bold.
#[test]
fn with_bold_part_when_called_should_make_only_that_part_bold() {
    // Arrange
    let theme = Theme::dark();
    let bold = |cell: &ListCell| cell.highlights(&theme).into_iter().map(|(range, style)| (range, style.font_weight)).collect::<Vec<_>>();

    // Act
    let cell = ListCell::text("src/Cart.cs (2)").with_bold_part(4..11);

    // Assert
    assert_eq!(bold(&cell), [(4..11, Some(FontWeight::BOLD))]);
    assert_eq!(bold(&cell.part(6..15)), [(0..5, Some(FontWeight::BOLD))]);
    for part in [4..99, 20..30, 4..4] {
        assert_eq!(bold(&ListCell::text("src/Cart.cs (2)").with_bold_part(part.clone())), [], "{part:?}");
    }
}

/// Covers MEMPROF-050: the namespace behind the name of a type is dimmer, except in a selected row, and what a filter has found keeps its fill there.
#[test]
fn with_faded_ending_when_a_match_lies_over_its_start_should_fade_only_the_ending() {
    // Arrange
    let theme = Theme::dark();
    let fill = Some(to_color(theme.colors.search_match_fill));
    let faded = Some(to_color(theme.colors.list_faded_text));
    let pieces = |cell: &ListCell, is_selected| {
        let highlights = cell.highlights_in_row(is_selected, &theme);
        highlights.into_iter().map(|(range, style)| (range, style.color, style.background_color)).collect::<Vec<_>>()
    };

    // Act
    let cell = ListCell::text("Order Shop").with_faded_ending(5).with_matches(iter::once(3..8));

    // Assert
    assert_eq!(pieces(&cell, false), [(3..5, None, fill), (5..8, faded, fill), (8..10, faded, None)]);
    assert_eq!(pieces(&cell, true), [(3..8, None, fill)]);
    assert_eq!(pieces(&cell.part(4..7), false), [(0..1, None, fill), (1..3, faded, fill)]);
    for start in [10, 99] {
        assert_eq!(pieces(&ListCell::text("Order Shop").with_faded_ending(start), false), [], "from {start}");
    }
    assert_eq!(pieces(&ListCell::text("é").with_faded_ending(1), false), []);
}

/// Covers DIAGTOOLS-071: a beginning that ends behind the text or within a character makes nothing bold, and nothing fails.
#[test]
fn with_bold_beginning_when_the_length_does_not_fit_should_make_nothing_bold() {
    for (text, length) in [("Step", 5), ("Ã©", 1), ("Step", 0)] {
        assert_eq!(ListCell::text(text).with_bold_beginning(length).highlights(&Theme::dark()), [], "{text} {length}");
    }
}

/// Covers REFS-009: a cell keeps why its row is as it is, and a plain cell has nothing to say.
#[test]
fn explained_when_called_should_keep_the_explanation() {
    // Act
    let cell = ListCell::text("Sample.Shop").explained("Another project needs it.");

    // Assert
    assert_eq!(cell.explanation().map(AsRef::as_ref), Some("Another project needs it."));
    assert_eq!(ListCell::text("Sample.Shop").explanation(), None);
}

/// Covers GODEF-017: a cell says whether it stands for a group and whether it stands under one; a plain cell does neither.
#[test]
fn with_expansion_when_called_should_keep_the_expansion_and_leave_other_cells_without_one() {
    // Arrange
    let plain = ListCell::text("class Shelf");

    // Act
    let (group, place) = (ListCell::text("Alpha (2)").with_expansion(RowExpansion::Collapsed), ListCell::text("class Shelf").under_group());

    // Assert
    assert_eq!((plain.expansion(), plain.is_under_group()), (RowExpansion::None, false));
    assert_eq!((group.expansion(), group.is_under_group()), (RowExpansion::Collapsed, false));
    assert_eq!((place.expansion(), place.is_under_group()), (RowExpansion::None, true));
}

/// Covers MEMPROF-070: a row has the mark with the color of its part of the chart, and other cells have none.
#[test]
fn with_chart_mark_when_a_place_is_given_should_keep_it() {
    // Act
    let cell = ListCell::text("Order").with_chart_mark(3);

    // Assert
    assert_eq!((cell.chart_mark(), ListCell::text("Order").chart_mark()), (Some(3), None));
}
