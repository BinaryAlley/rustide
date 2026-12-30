//! Unit tests for [`SurfaceMarks`]: what it knows of marks over others, and which text colors and margin icons its kinds ask for. What it draws is
//! tested where a text is shown.

use std::{cell::Cell, ops::Range, sync::Arc};

use rustide_commands::CommandId;
use rustide_editor::{EditorModel, EditorSettings, Selection, TextMarks};
use rustide_text::{ByteOffset, LineEnding, LineIndex};
use rustide_theme::Theme;

use crate::{ColoredMarks, LineBar, LineTooltip, MarkNote, MarkTrack, MarkWords, ShownLine, SurfaceMarks, TextMarkKind};

/// The kind of the marks in these tests.
static KIND: TextMarkKind =
    TextMarkKind { id: "test.mark", order: 5, fill: |colors| colors.find_match, border: None, scroll_bar: None, text: None, margin_icon: None, line_bar: None };

/// A kind whose marks color their text and have an icon in the margin.
static STATEMENT: TextMarkKind = TextMarkKind {
    id: "test.statement",
    order: 6,
    fill: |colors| colors.next_statement_fill,
    border: None,
    scroll_bar: None,
    text: Some(|colors| colors.next_statement_text),
    margin_icon: Some("show-next-statement"),
    line_bar: None,
};

/// A kind whose marks show in the scroll bar.
static IN_SCROLL_BAR: TextMarkKind = TextMarkKind {
    id: "test.in-scroll-bar",
    order: 7,
    fill: |colors| colors.find_match,
    border: None,
    scroll_bar: Some(|colors| colors.find_match),
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// Returns `range` as offsets.
const fn offsets(range: Range<usize>) -> Range<ByteOffset> {
    ByteOffset::new(range.start)..ByteOffset::new(range.end)
}

#[test]
fn has_mark_over_when_asked_should_know_only_the_same_range_of_a_higher_kind() {
    // Arrange
    let model = EditorModel::new("cart cart\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    let placed = TextMarks::new(Arc::from([offsets(0..4), offsets(5..9)]), model.version()).expect("the ranges are in order");
    marks.set(&KIND, Some(placed));
    let cases = [
        ("the same range", 5..9, 4, true),
        ("a part of one", 5..8, 4, false),
        ("more than one", 0..9, 4, false),
        ("a kind of the same height", 5..9, 5, false),
    ];

    for (case, range, order, expected) in cases {
        // Act
        let is_over = marks.has_mark_over(&model, &offsets(range), order);

        // Assert
        assert_eq!(is_over, expected, "case: {case}");
    }
}

/// Returns a mark at `place` of the text of `model` as it is now.
///
/// # Panics
///
/// Panics when `place` is no mark, which makes the test fail.
fn mark_at(model: &EditorModel, place: Range<usize>) -> TextMarks {
    TextMarks::new(Arc::from([offsets(place)]), model.version()).expect("one range is in order")
}

/// Covers DEBUGRUN-040: the text over a mark has the color of the mark's kind where the kind has one, and keeps its own otherwise.
#[test]
fn text_colors_when_kinds_have_marks_should_tell_the_columns_of_those_that_color_their_text() {
    // Arrange
    let model = EditorModel::new("one two\n    three;\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    marks.set(&KIND, Some(mark_at(&model, 0..3)));
    marks.set(&STATEMENT, Some(mark_at(&model, 12..18)));
    let colors = Theme::dark().colors;
    let lines = (0..2).filter_map(|line| Some((line, ShownLine::new(&model, LineIndex::new(line), 0..200)?)));

    // Act
    let colored = marks.text_colors(&model, lines, &colors);

    // Assert
    assert_eq!(colored, [(1, 4..10, colors.next_statement_text)]);
}

/// Covers DEBUGRUN-040: the icon of a kind stands beside the line in which a mark of it begins, and beside no line in which the mark only goes on.
#[test]
fn margin_icons_when_a_mark_spans_lines_should_tell_the_line_in_which_it_begins() {
    // Arrange
    let model = EditorModel::new("one\ntwo(\n  three);\nfour\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    marks.set(&KIND, Some(mark_at(&model, 0..3)));
    marks.set(&STATEMENT, Some(mark_at(&model, 4..18)));

    // Act
    let icons = marks.margin_icons(&model, (0..4).map(|line| (line, LineIndex::new(line))));

    // Assert
    assert_eq!(icons, [(1, "show-next-statement")]);
}

/// Covers COMPARE-055: a run of lines has an icon once however many of its marks begin in it, and none for a mark that only goes on or stands outside.
#[test]
fn margin_icons_of_runs_when_marks_begin_in_a_run_should_tell_the_icon_once() {
    // Arrange
    let model = EditorModel::new("one\ntwo\nthree\nfour\nfive\n", LineEnding::LineFeed, EditorSettings::default());
    let two = TextMarks::new(Arc::from([offsets(0..2), offsets(4..10)]), model.version()).expect("the ranges are in order");
    let mut marks = SurfaceMarks::default();
    marks.set(&STATEMENT, Some(two));
    let run = |lines: Range<usize>| LineIndex::new(lines.start)..LineIndex::new(lines.end);

    // Act
    let icons = marks.margin_icons_of_runs(&model, [("both", run(0..3)), ("goes on", run(2..4)), ("outside", run(3..5)), ("past the end", run(9..20))]);

    // Assert
    assert_eq!(icons, [("both", "show-next-statement")]);
}

/// A kind with a bar beside its lines, in the margin and in the scroll bar.
static BAR: TextMarkKind = TextMarkKind {
    id: "test.bar",
    order: 20,
    fill: |colors| colors.find_match,
    border: None,
    scroll_bar: None,
    text: None,
    margin_icon: None,
    line_bar: Some(LineBar { margin: Some(|colors| colors.coverage_covered), scroll_bar: Some(|colors| colors.coverage_covered) }),
};

/// Another one, which is drawn over it.
static UPPER_BAR: TextMarkKind =
    TextMarkKind { id: "test.upper-bar", order: 21, line_bar: Some(LineBar { margin: Some(|colors| colors.coverage_uncovered), scroll_bar: None }), ..BAR };

/// Covers COVERAGE-020: a line has one bar, of the kind drawn last, and a run of lines that one row stands for has one too. The tooltip comes along.
#[test]
fn line_bars_when_kinds_have_one_should_tell_the_uppermost_of_each_line() {
    // Arrange
    let model = EditorModel::new("one\ntwo\nthree\nfour\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    marks.set(&BAR, Some(TextMarks::new(Arc::from([offsets(0..3), offsets(4..7)]), model.version()).expect("the ranges are in order")));
    marks.set(&UPPER_BAR, Some(mark_at(&model, 4..7)));
    marks.set(&IN_SCROLL_BAR, Some(mark_at(&model, 8..13)));
    let tooltip = LineTooltip::new(|line, _| Some(format!("line {}", line.get()).into()));
    marks.set_words(&UPPER_BAR, Some(MarkWords { bar_tooltip: Some(tooltip.clone()), ..MarkWords::default() }));
    let colors = Theme::dark().colors;
    let run = |lines: Range<usize>| LineIndex::new(lines.start)..LineIndex::new(lines.end);

    // Act
    let bars = marks.line_bars(&model, [("first", run(0..1)), ("second", run(1..2)), ("third", run(2..3)), ("all", run(0..4))], &colors);

    // Assert
    let (covered, uncovered) = (colors.coverage_covered, colors.coverage_uncovered);
    assert_eq!(bars, [("first", covered, None), ("second", uncovered, Some(tooltip.clone())), ("all", uncovered, Some(tooltip.clone()))]);
    assert_eq!(tooltip.text(LineIndex::new(1), model.version()), Some("line 1".into()));
}

/// Covers COVERAGE-020: marks of kinds with a bar are not drawn behind the text, and do not stand in the way of marks that are.
#[test]
fn behind_text_when_a_kind_has_a_bar_should_leave_it_out() {
    // Arrange
    let model = EditorModel::new("one\ntwo\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    marks.set(&BAR, Some(mark_at(&model, 0..3)));
    let lines = [(0, ShownLine::new(&model, LineIndex::new(0), 0..200).expect("the line is there"))];

    // Act
    let drawn = marks.behind_text(&model, lines, &Theme::dark().colors);

    // Assert
    assert!(drawn.is_empty(), "{drawn:?}");
    assert!(!marks.has_mark_over(&model, &offsets(0..3), 0));
}

/// Covers COVERAGE-021: the marks of lines with a bar are apart from the others in the scroll bar and have a height of their own.
#[test]
fn line_bars_in_scroll_bar_when_the_bar_is_followed_should_be_apart_from_the_other_marks() {
    // Arrange
    let model = EditorModel::new(&"one\n".repeat(100), LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    marks.set(&BAR, Some(mark_at(&model, 200..203)));
    marks.set(&IN_SCROLL_BAR, Some(mark_at(&model, 200..203)));
    let track = MarkTrack { top: 0.0, height: 400.0, mark_height: 4.0, line_mark_height: 2.0, hint_height: 0.0 };
    let colors = Theme::dark().colors;

    // Act
    marks.follow_scroll_bar(&model, track);
    let (bars, others) = (marks.line_bars_in_scroll_bar(&colors), marks.in_scroll_bar(&colors));

    // Assert
    let heights = |colored: &[ColoredMarks<Range<f32>>]| colored.iter().flat_map(|kind| &kind.places).map(|place| place.end - place.start).collect::<Vec<_>>();
    assert_eq!((heights(&bars), heights(&others)), (vec![2.0], vec![4.0]));
    assert_eq!(bars.first().map(|kind| kind.color), Some(colors.coverage_covered));
}

/// Returns the words `after_line` for behind a line and `tooltip` for the icon.
fn words(after_line: &'static str, tooltip: &'static str) -> MarkWords {
    MarkWords { after_line: Some(after_line.into()), icon_tooltip: Some(tooltip.into()), bar_tooltip: None }
}

/// Covers DEBUGRUN-042: the words of a kind stand behind the line in which its mark ends, and behind none of the lines before, also when the mark ends right
/// where the text does.
#[test]
fn words_after_lines_when_a_mark_spans_lines_should_tell_the_line_in_which_it_ends() {
    for (case, text, place, expected) in
        [("inside", "one\ntwo(\n  three);\nfour\n", 4..18, 2_usize), ("one line", "one\ntwo\n", 0..3, 0), ("the end of the text", "one\ntwo", 4..7, 1)]
    {
        // Arrange
        let model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        let mut marks = SurfaceMarks::default();
        marks.set(&STATEMENT, Some(mark_at(&model, place)));
        marks.set_words(&STATEMENT, Some(words("told", "tooltip")));

        // Act
        let told = marks.words_after_lines(&model, (0..4).map(|line| (line, LineIndex::new(line))));

        // Assert
        assert_eq!(told, [(expected, "told".into())], "case: {case}");
    }
}

/// Covers DEBUGRUN-060 and the contract of the notes: the note of a kind stands behind the line in which its mark ends, moves there with an edit, and its
/// place can be asked for wherever it is. It goes with the marks and does not come back with later ones, and a kind without marks takes none.
#[test]
fn notes_after_lines_when_a_kind_has_one_should_tell_its_line_until_the_marks_go() {
    // Arrange
    let mut model = EditorModel::new("one\ntwo(\n  three);\nfour\n", LineEnding::LineFeed, EditorSettings::default());
    let note = MarkNote { icon: "error", tooltip: "here".into(), command: CommandId::new("test.note"), popup: None };
    let mut marks = SurfaceMarks::default();
    marks.set_note(&STATEMENT, Some(note.clone()));
    marks.set(&STATEMENT, Some(mark_at(&model, 4..18)));
    let told = |shown: &SurfaceMarks, text: &EditorModel| {
        let lines: Vec<usize> = shown.notes_after_lines(text, (0..5).map(|line| (line, LineIndex::new(line)))).into_iter().map(|(line, _)| line).collect();
        (lines, shown.placed_note(text).map(|(_, end)| end.get()))
    };
    let without_marks = told(&marks, &model);

    // Act
    marks.set_note(&STATEMENT, Some(note));
    let given = told(&marks, &model);
    model.set_selection(Selection::new(ByteOffset::new(0), ByteOffset::new(0)));
    model.insert_text("new\n").expect("the text can be edited");
    let moved = told(&marks, &model);
    marks.set(&STATEMENT, None);
    marks.set(&STATEMENT, Some(mark_at(&model, 0..3)));
    let with_later_marks = told(&marks, &model);

    // Assert
    assert_eq!((without_marks, given), ((vec![], None), (vec![2], Some(18))));
    assert_eq!((moved, with_later_marks), ((vec![3], Some(22)), (vec![], None)));
}

/// Covers DEBUGRUN-042 and the contract of the words: they are there only while their kind has marks, go with them, and do not come back with later marks. A
/// kind without words costs nothing, so the lines are not even looked at.
#[test]
fn words_after_lines_when_the_marks_or_the_words_are_taken_away_should_be_empty() {
    // Arrange
    let model = EditorModel::new("one two\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    let looked_at = Cell::new(0_usize);
    let read = |shown: &SurfaceMarks| {
        let lines = (0..1).inspect(|_| looked_at.set(looked_at.get() + 1)).map(|line| (line, LineIndex::new(line)));
        (shown.words_after_lines(&model, lines).len(), shown.icon_tooltip("show-next-statement").is_some())
    };

    // Act
    marks.set_words(&STATEMENT, Some(words("told", "tooltip")));
    let without_marks = read(&marks);
    marks.set(&STATEMENT, Some(mark_at(&model, 0..3)));
    let with_later_marks = read(&marks);
    let looked_at_without_words = looked_at.get();
    marks.set_words(&STATEMENT, Some(words("told", "tooltip")));
    let with_both = read(&marks);
    marks.set(&STATEMENT, Some(mark_at(&model, 4..7)));
    let with_newer_marks = read(&marks);
    marks.set_words(&STATEMENT, None);
    let with_marks_alone = read(&marks);

    // Assert
    assert_eq!((without_marks, with_later_marks, looked_at_without_words), ((0, false), (0, false), 0));
    assert_eq!((with_both, with_newer_marks, with_marks_alone), ((1, true), (1, true), (0, false)));
}

/// Covers DEBUGRUN-047: the tooltip belongs to the icon of its kind, and other icons have none.
#[test]
fn icon_tooltip_when_a_kind_has_one_should_be_that_of_its_icon_only() {
    // Arrange
    let model = EditorModel::new("one two\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    marks.set(&STATEMENT, Some(mark_at(&model, 0..3)));
    marks.set_words(&STATEMENT, Some(words("told", "tooltip")));

    // Act
    let tooltips = ["show-next-statement", "breakpoint"].map(|icon| marks.icon_tooltip(icon));

    // Assert
    assert_eq!(tooltips, [Some("tooltip".into()), None]);
}

/// Covers the contract of [`TextMarkKind`]: kinds that leave the text its colors and have no icon cost nothing, so the lines are not even looked at.
#[test]
fn text_colors_and_margin_icons_when_no_kind_has_them_should_not_look_at_the_lines() {
    // Arrange
    let model = EditorModel::new("one two\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    marks.set(&KIND, Some(mark_at(&model, 0..3)));
    let looked_at = Cell::new(0_usize);
    let counted = |line: usize| {
        looked_at.set(looked_at.get() + 1);
        line
    };

    // Act
    let colored = marks.text_colors(
        &model,
        (0..1).filter_map(|line| Some((counted(line), ShownLine::new(&model, LineIndex::new(line), 0..200)?))),
        &Theme::dark().colors,
    );
    let icons = marks.margin_icons(&model, (0..1).map(|line| (counted(line), LineIndex::new(line))));

    // Assert
    assert!(colored.is_empty() && icons.is_empty());
    assert_eq!(looked_at.get(), 0);
}

/// Returns the tops of the marks in the scroll bar that `marks` is about now.
fn tops_in_scroll_bar(marks: &SurfaceMarks) -> Vec<f32> {
    marks.in_scroll_bar(&Theme::dark().colors).into_iter().flat_map(|colored| colored.places).map(|place| place.start).collect()
}

/// Covers SPLIT-015: the scroll bars of two views of a text take turns, and each keeps the places that were worked out for its own height.
#[test]
fn exchange_scroll_bars_when_two_views_take_turns_should_keep_the_places_of_each() {
    // Arrange
    let model = EditorModel::new("one\ntwo\nthree\nfour\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    marks.set(&IN_SCROLL_BAR, Some(mark_at(&model, 14..18)));
    let track_of = |height: f32| MarkTrack { top: 0.0, height, mark_height: 4.0, line_mark_height: 2.0, hint_height: 0.0 };
    marks.follow_scroll_bar(&model, track_of(400.0));
    let high = tops_in_scroll_bar(&marks);
    marks.exchange_scroll_bars();
    marks.follow_scroll_bar(&model, track_of(100.0));
    let low = tops_in_scroll_bar(&marks);

    // Act
    marks.exchange_scroll_bars();
    let high_again = tops_in_scroll_bar(&marks);
    marks.exchange_scroll_bars();
    let low_again = tops_in_scroll_bar(&marks);

    // Assert
    assert!(high.len() == 1 && low.len() == 1 && high > low, "the same mark is further down in the higher bar: {high:?}, {low:?}");
    assert_eq!((high_again, low_again), (high, low));
}

/// Covers SPLIT-015: marks that change while one view is drawn are not shown at their old places in the other one.
#[test]
fn exchange_scroll_bars_when_the_marks_changed_meanwhile_should_forget_the_places_of_both() {
    // Arrange
    let model = EditorModel::new("one\ntwo\nthree\nfour\n", LineEnding::LineFeed, EditorSettings::default());
    let mut marks = SurfaceMarks::default();
    marks.set(&IN_SCROLL_BAR, Some(mark_at(&model, 14..18)));
    let track = MarkTrack { top: 0.0, height: 400.0, mark_height: 4.0, line_mark_height: 2.0, hint_height: 0.0 };
    marks.follow_scroll_bar(&model, track);
    marks.exchange_scroll_bars();
    marks.set(&IN_SCROLL_BAR, Some(mark_at(&model, 0..3)));

    // Act
    marks.exchange_scroll_bars();
    let before_following = tops_in_scroll_bar(&marks);
    marks.follow_scroll_bar(&model, track);

    // Assert
    assert_eq!((before_following, tops_in_scroll_bar(&marks)), (Vec::new(), vec![0.0]));
}
