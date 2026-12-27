//! Unit tests for [`crate::TextToChange`] and [`PreparedChange`], and for the steps that [`EditorModel::put_change`] makes of it. A change of few places and
//! one of very many go different ways, which nobody may notice.

use proptest::prelude::*;
use rustide_language::DocumentDiagnostics;
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, LineEnding, LineIndex, ReversibleEdits, TextBuffer, TextEdit, edits_with_lines_of};

use crate::{BraceStructureProvider, EditorError, EditorModel, EditorSettings, PreparedChange, Selection, StructureProvider};

/// What every block of the text is.
const BLOCK: &str = "if {\n    cart();\n}\n";

/// Where "cart" begins in it.
const CART: usize = 9;

/// How many blocks a text for a change of few places has, and one for a change of very many.
const BLOCK_COUNTS: [usize; 2] = [3, 2_000];

/// Something that happens to a document: what it is called, and how it is done.
type DocumentChange = (&'static str, fn(&mut EditorModel));

/// Undoes or redoes a number of steps.
type GoThroughSteps = fn(&mut EditorModel, usize) -> Result<bool, EditorError>;

/// What somebody sees of a document.
#[derive(Debug, PartialEq)]
struct Seen {
    /// The text.
    text: String,
    /// The anchor and the head of the selection.
    selected: (usize, usize),
    /// The headers of the regions, each with whether it is collapsed.
    regions: Vec<(usize, bool)>,
    /// The names of the colors of each line, with where they begin.
    colors: Vec<Vec<(usize, &'static str)>>,
    /// The columns of the widest line.
    widest_columns: usize,
    /// The number of rows.
    row_count: usize,
}

/// Returns a document of `block_count` blocks with its regions and colors, whose blocks `collapsed` are collapsed and where "cart" is selected in block 1.
fn document(block_count: usize, collapsed: &[usize]) -> EditorModel {
    let mut editor = EditorModel::new(&BLOCK.repeat(block_count), LineEnding::LineFeed, EditorSettings::default());
    let snapshot = editor.snapshot();
    editor.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
    let colored = |from_start: usize, length: usize, name| {
        let spans = (0..block_count).map(move |block| block * BLOCK.len() + from_start);
        let spans = spans.map(move |start| ClassifiedSpan { range: at(start)..at(start + length), classification: Classification::new(name) });
        ClassificationUpdate { range: at(0)..at(block_count * BLOCK.len()), spans: spans.collect() }
    };
    editor.apply_classification_update(colored(0, 2, "keyword"), snapshot.version());
    editor.apply_semantic_update(colored(CART, 4, "method"), snapshot.version());
    for block in collapsed {
        editor.toggle_outlining_at_line(LineIndex::new(3 * block));
    }
    editor.set_selection(Selection::new(at(BLOCK.len() + CART), at(BLOCK.len() + CART + 4)));
    editor
}

/// Returns the offset of the byte `bytes`.
const fn at(bytes: usize) -> ByteOffset {
    ByteOffset::new(bytes)
}

/// Returns the edits that replace "cart" in the blocks of `editor` from the first or, when not `has_first`, from the second on.
fn replacing_all(editor: &EditorModel, text: &str, has_first: bool) -> Vec<TextEdit> {
    let starts = (usize::from(!has_first)..editor.snapshot().length().get() / BLOCK.len()).map(|block| block * BLOCK.len() + CART);
    starts.map(|start| TextEdit::new(at(start)..at(start + 4), text)).collect()
}

/// Returns the edits that replace every "cart" in `editor`, wherever the blocks begin.
fn replacing_text(editor: &EditorModel) -> Vec<TextEdit> {
    editor.snapshot().to_text().match_indices("cart").map(|(start, _)| TextEdit::new(at(start)..at(start + 4), "bag")).collect()
}

/// Works out the regions of `editor`, as happens a moment after an edit.
fn find_regions(editor: &mut EditorModel) {
    let snapshot = editor.snapshot();
    editor.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
}

/// Tells `editor` in the way for small updates or in that for large ones that its text was classified as it is now, without a change of its colors.
fn color(editor: &mut EditorModel, is_large: bool) {
    let update = ClassificationUpdate { range: at(0)..at(0), spans: Vec::new() };
    if is_large {
        let updated = editor.classification_to_update().update(&update, editor.version());
        assert!(editor.put_classification(updated).is_some());
    } else {
        editor.apply_classification_update(update, editor.version());
    }
}

/// Returns `edits` prepared for `editor`.
fn prepared(editor: &EditorModel, edits: Vec<TextEdit>) -> PreparedChange {
    editor.text_to_change().change(edits).expect("the edits are valid")
}

/// Returns what somebody sees of `editor`.
fn seen(editor: &EditorModel) -> Seen {
    let (snapshot, selection) = (editor.snapshot(), editor.selection());
    let outlining = editor.outlining();
    let lines = (0..snapshot.line_count()).map(LineIndex::new);
    Seen {
        text: snapshot.to_text(),
        selected: (selection.anchor.get(), selection.head.get()),
        regions: outlining.regions().iter().map(|region| (region.header.get(), outlining.is_collapsed(&region))).collect(),
        colors: lines
            .map(|line| editor.colored_spans_on_line(line).iter().map(|span| (span.range.start.get(), span.classification.name())).collect())
            .collect(),
        widest_columns: editor.widest_columns(),
        row_count: outlining.display_map().row_count(),
    }
}

/// Returns `seen` with every region expanded whose block has the number `block`, and as many rows as that gives.
fn expanded(mut seen: Seen, blocks: impl Fn(usize) -> bool) -> Seen {
    for (block, (_, is_collapsed)) in seen.regions.iter_mut().enumerate().filter(|(block, (_, is_collapsed))| *is_collapsed && blocks(*block)) {
        *is_collapsed = false;
        seen.row_count += 2;
        assert!(block < 3);
    }
    seen
}

#[test]
fn put_change_when_places_are_replaced_should_look_the_same_for_few_and_many() {
    for block_count in BLOCK_COUNTS {
        // Arrange
        let mut editor = document(block_count, &[2]);
        let before = seen(&editor);
        let change = prepared(&editor, replacing_all(&editor, "a_longer_cart", true));

        // Act
        let step = editor.put_change(change, "Replace All");

        // Assert
        let after = seen(&editor);
        assert!(step.is_ok_and(|made| made.is_some()) && editor.is_modified());
        assert!(after.text == before.text.replace("cart", "a_longer_cart"), "{block_count} blocks");
        assert_eq!(after.selected, (BLOCK.len() + 9 + CART, BLOCK.len() + 9 + CART + 13));
        assert!(after.regions.iter().enumerate().all(|(block, region)| *region == (block * (BLOCK.len() + 9), block == 2)), "{block_count} blocks");
        assert_eq!((after.regions.len(), after.row_count), (block_count, before.row_count));
        assert!(
            after
                .colors
                .iter()
                .enumerate()
                .all(|(line, colors)| colors.as_slice() == if line % 3 == 0 && line < 3 * block_count { &[(0, "keyword")][..] } else { &[] })
        );
        assert_eq!(after.widest_columns, before.widest_columns + 9);
    }
}

#[test]
fn undo_when_places_were_replaced_should_bring_back_what_was_seen_and_redo_make_it_again() {
    for block_count in BLOCK_COUNTS {
        // Arrange
        let mut editor = document(block_count, &[0, 2]);
        let before = seen(&editor);
        let change = prepared(&editor, replacing_all(&editor, "bag", false));
        editor.put_change(change, "Replace All").expect("the document is the same");
        let after = seen(&editor);

        // Act
        let undone = editor.undo();
        let seen_after_undo = seen(&editor);
        let redone = editor.redo();

        // Assert
        assert_eq!((undone, redone, editor.is_modified()), (Ok(true), Ok(true), true));
        // The region that the step reached into is expanded, so that the change can be seen, and the other one stays collapsed.
        let mut expected = expanded(before, |block| block == 2);
        if block_count < 1_000 {
            // A name that was replaced as a whole can be plain until the next answer. All other colors are as they were.
            for line in (1..block_count).map(|block| 3 * block + 1) {
                expected.colors[line].clone_from(&seen_after_undo.colors[line]);
            }
        }
        assert!(seen_after_undo == expected, "{block_count} blocks");
        assert!(seen(&editor) == expanded(after, |block| block == 2), "{block_count} blocks");
    }
}

/// Covers SYNTAX-004: "cart" becomes "cot" and is still one name.
#[test]
fn put_change_when_a_part_of_names_is_replaced_should_keep_their_colors_then_and_after_undo_and_redo() {
    for block_count in BLOCK_COUNTS {
        // Arrange
        let mut editor = document(block_count, &[]);
        let before = seen(&editor);
        let parts = (0..block_count).map(|block| block * BLOCK.len() + CART + 1);
        let change = prepared(&editor, parts.map(|start| TextEdit::new(at(start)..at(start + 2), "o")).collect());

        // Act
        let step = editor.put_change(change, "Replace All");
        let replaced = seen(&editor);
        let undone = editor.undo();
        let seen_after_undo = seen(&editor);
        let redone = editor.redo();

        // Assert
        assert!(step.is_ok_and(|made| made.is_some()));
        assert_eq!((undone, redone), (Ok(true), Ok(true)));
        assert!(replaced.text == before.text.replace("cart", "cot"), "{block_count} blocks");
        assert!(replaced.colors == before.colors, "replaced: {block_count} blocks");
        assert!(seen_after_undo.colors == before.colors, "undone: {block_count} blocks");
        assert!(seen(&editor).colors == before.colors, "redone: {block_count} blocks");
    }
}

#[test]
fn undo_steps_when_a_large_change_is_among_small_ones_should_go_through_all() {
    // Arrange
    let mut editor = document(2_000, &[]);
    let mut texts = vec![seen(&editor).text];
    editor.set_selection(Selection::caret(at(0)));
    for step in 0..5 {
        if step == 2 {
            let change =
                prepared(&editor, editor.snapshot().to_text().match_indices("cart").map(|(start, _)| TextEdit::new(at(start)..at(start + 4), "")).collect());
            editor.put_change(change, "Replace All").expect("the document is the same");
        } else {
            editor.insert_newline().expect("the edit applies");
        }
        texts.push(seen(&editor).text);
    }

    for (count, left) in [(2, 3), (3, 0)] {
        // Act
        let undone = editor.undo_steps(count);

        // Assert
        assert_eq!(undone, Ok(true));
        assert!(seen(&editor).text == texts[left], "{left} steps are left");
    }
    assert!(!editor.is_modified());
    for (count, left) in [(1, 1), (4, 5)] {
        // Act
        let redone = editor.redo_steps(count);

        // Assert
        assert_eq!(redone, Ok(true));
        assert!(seen(&editor).text == texts[left], "{left} steps are made");
    }
    assert_eq!(editor.undo_steps(0), Ok(false));
}

#[test]
fn put_change_when_the_document_changed_meanwhile_should_refuse() {
    let changes: [DocumentChange; 3] = [
        ("an edit", |editor| editor.insert_text("x").expect("the edit applies")),
        ("an edit that was undone", |editor| {
            editor.insert_text("x").expect("the edit applies");
            assert_eq!(editor.undo(), Ok(true));
        }),
        ("a collapsed region", |editor| assert!(editor.toggle_outlining_at_line(LineIndex::new(0)))),
    ];
    for (case, change_document) in changes {
        // Arrange
        let mut editor = document(3, &[]);
        let change = prepared(&editor, replacing_all(&editor, "bag", true));
        let was_taken = editor.takes(&change);
        change_document(&mut editor);
        let before = (seen(&editor), editor.undo_step_count());

        // Act
        let outcome = editor.put_change(change.clone(), "Replace All");

        // Assert
        assert_eq!((was_taken, editor.takes(&change), outcome), (true, false, Err(EditorError::ChangeOutdated)), "{case}");
        assert_eq!((seen(&editor), editor.undo_step_count()), before, "{case}");
    }
}

#[test]
fn put_change_when_the_caret_has_moved_meanwhile_should_keep_it_where_it_is_now() {
    // Arrange
    let mut editor = document(3, &[]);
    let change = prepared(&editor, replacing_all(&editor, "", true));
    editor.set_selection(Selection::caret(at(2 * BLOCK.len())));

    // Act
    let step = editor.put_change(change, "Replace All");

    // Assert
    assert!(step.is_ok_and(|made| made.is_some()));
    assert_eq!(editor.selection(), Selection::caret(at(2 * (BLOCK.len() - 4))));
}

#[test]
fn change_when_the_edits_do_not_fit_or_change_nothing_should_make_no_step() {
    // Arrange
    let mut editor = document(3, &[]);
    let end = editor.snapshot().length().get();
    let outside = editor.text_to_change().change(vec![TextEdit::new(at(0)..at(end + 1), "")]);
    let same = [Vec::new(), replacing_all(&editor, "cart", true)].map(|edits| prepared(&editor, edits));

    // Act
    let steps = same.map(|change| editor.put_change(change, "Replace All"));

    // Assert
    assert!(matches!(outside, Err(EditorError::EditRejected { .. })), "{outside:?}");
    assert_eq!((steps, editor.undo_step_count(), editor.is_modified()), ([Ok(None), Ok(None)], 0, false));
}

#[test]
fn take_back_change_when_it_has_very_many_places_should_leave_it_to_redo() {
    // Arrange
    let mut editor = document(2_000, &[2]);
    let after = editor.snapshot().to_text();
    let before = after.replace("cart", "bag");
    let edits = before.match_indices("bag").map(|(start, _)| TextEdit::new(at(start)..at(start + 3), "cart")).collect();
    let change = ReversibleEdits::new(&before, edits).expect("the edits are valid");

    // Act
    let step = editor.take_back_change(&change, "Replace All");
    let taken_back = editor.snapshot().to_text();
    let redone = editor.redo();

    // Assert
    assert!(step.is_ok_and(|taken| taken.is_some()) && taken_back == before);
    assert_eq!((redone, editor.is_modified()), (Ok(true), false));
    assert_eq!(editor.snapshot().to_text(), after);
}

#[test]
fn take_discarded_steps_when_a_large_change_cannot_be_redone_should_hand_it_out_once() {
    for (block_count, is_large) in BLOCK_COUNTS.into_iter().zip([false, true]) {
        // Arrange
        let mut editor = document(block_count, &[]);
        let change = prepared(&editor, replacing_all(&editor, "bag", true));
        editor.put_change(change, "Replace All").expect("the document is the same");
        assert_eq!(editor.undo(), Ok(true));
        let while_it_can_be_redone = editor.take_discarded_steps().is_some();

        // Act
        editor.insert_text("x").expect("the edit applies");

        // Assert
        let discarded = [editor.take_discarded_steps().is_some(), editor.take_discarded_steps().is_some()];
        assert_eq!((while_it_can_be_redone, discarded), (false, [is_large, false]), "{block_count} blocks");
        assert!(!editor.can_redo());
    }
}

/// A long text is measured in the background, which can end while the other side of the step is there.
#[test]
fn line_measuring_when_a_large_change_is_undone_before_or_after_it_ends_should_end_on_both_sides() {
    for ends_before_undo in [true, false] {
        // Arrange
        let mut editor = document(10_000, &[]);
        let measuring = editor.line_measuring().expect("the text is long");
        let change = prepared(&editor, replacing_all(&editor, "a_longer_cart", true));
        editor.put_change(change, "Replace All").expect("the document is the same");
        if ends_before_undo {
            editor.finish_line_measuring(measuring.measure());
        }

        // Act
        let widest = [EditorModel::undo, EditorModel::redo].map(|go| {
            assert_eq!(go(&mut editor), Ok(true));
            if let Some(missing) = editor.line_measuring() {
                editor.finish_line_measuring(missing.measure());
            }
            editor.widest_columns()
        });

        // Assert
        assert_eq!((widest, editor.line_measuring().is_none()), ([11, 20], true), "{ends_before_undo}");
    }
}

/// Covers UNDOREDO-037: the regions of a text are worked out a moment after an edit, so the side of a step can be left before they are there.
#[test]
fn undo_when_a_region_was_found_only_after_the_change_should_leave_it_collapsed() {
    for block_count in BLOCK_COUNTS {
        // Arrange
        let mut editor = document(block_count, &[]);
        editor.set_selection(Selection::caret(at(0)));
        editor.insert_text("for {\n    one();\n}\n").expect("the edit applies");
        let change = prepared(&editor, replacing_text(&editor));
        editor.put_change(change, "Replace All").expect("the document is the same");
        find_regions(&mut editor);
        assert!(editor.toggle_outlining_at_line(LineIndex::new(0)));

        // Act
        let undone = editor.undo();
        find_regions(&mut editor);

        // Assert
        let regions = seen(&editor).regions;
        assert_eq!((undone, regions.len()), (Ok(true), block_count + 1));
        assert!(regions.iter().enumerate().all(|(region, (_, is_collapsed))| *is_collapsed == (region == 0)), "{block_count} blocks");
    }
}

/// Covers SYNTAX-004: an update of the colors is only about what changed since the last one, so a document that takes over colors that lack more than that
/// has to ask for all of them, until it got them.
#[test]
fn change_to_classify_when_colors_were_not_up_to_date_should_be_the_whole_text() {
    for is_colored in [true, false] {
        // Arrange
        let mut editor = document(2_000, &[]);
        let opened = editor.version();
        let after_opening = editor.change_to_classify(opened);
        editor.insert_text("x").expect("the edit applies");
        if is_colored {
            color(&mut editor, false);
        }
        let edited = editor.version();
        let change = prepared(&editor, replacing_text(&editor));

        // Act
        editor.put_change(change, "Replace All").expect("the document is the same");
        let replaced = editor.change_to_classify(edited);
        color(&mut editor, false);
        let colored = editor.version();
        assert_eq!(editor.undo(), Ok(true));
        let undone = editor.change_to_classify(colored);

        // Assert
        assert_eq!(after_opening, None);
        assert_eq!([replaced.is_some(), undone.is_some()], [is_colored; 2], "colored before: {is_colored}");
        let outdated = colored;
        editor.apply_classification_update(ClassificationUpdate { range: at(0)..at(0), spans: Vec::new() }, outdated);
        assert_eq!(editor.change_to_classify(outdated).is_some(), is_colored, "an update for an older text is not enough");
        color(&mut editor, false);
        let updated = editor.version();
        editor.insert_text("x").expect("the edit applies");
        assert!(editor.change_to_classify(updated).is_some(), "one for the whole text is");
    }
}

/// Covers UNDOREDO-035 and SYNTAX-004: the colors of a side that was left while they were missing are asked for again.
#[test]
fn change_to_classify_when_several_steps_are_taken_at_once_should_be_the_whole_text_only_after_going_back() {
    // Arrange
    let mut editor = document(2_000, &[]);
    editor.set_selection(Selection::caret(at(0)));
    editor.insert_text("// first\n").expect("the edit applies");
    color(&mut editor, true);
    let change = prepared(&editor, replacing_text(&editor));
    editor.put_change(change, "Replace All").expect("the document is the same");
    color(&mut editor, true);

    // Act
    let mut is_about_a_part = Vec::new();
    let goings: [(GoThroughSteps, usize); 3] = [(EditorModel::undo_steps, 2), (EditorModel::redo_steps, 2), (EditorModel::undo_steps, 1)];
    for (go, count) in goings {
        let classified = editor.version();
        assert_eq!(go(&mut editor, count), Ok(true));
        is_about_a_part.push(editor.change_to_classify(classified).is_some());
        color(&mut editor, true);
    }

    // Assert
    assert_eq!(is_about_a_part, [true, true, false]);
}

#[test]
fn snapshot_when_the_document_is_edited_should_stay_the_text_that_was_taken() {
    // Arrange
    let mut editor = document(3, &[]);
    let taken = editor.text_to_change();

    // Act
    editor.insert_text("x").expect("the edit applies");

    // Assert
    assert_eq!(taken.snapshot().to_text(), BLOCK.repeat(3));
}

/// Covers COMPARE-110: a change that waits is outdated by what is found out about the text, though it still fits.
#[test]
fn is_newest_when_something_was_found_out_should_be_false_while_the_change_still_fits() {
    let cases: [DocumentChange; 5] = [
        ("colors", |editor| color(editor, false)),
        ("many colors", |editor| color(editor, true)),
        ("colors by meaning", |editor| editor.apply_semantic_update(ClassificationUpdate { range: at(0)..at(2), spans: Vec::new() }, editor.version())),
        ("unnecessary code", |editor| editor.set_unnecessary_code(Vec::new(), editor.version())),
        ("diagnostics", |editor| editor.set_diagnostics(DocumentDiagnostics::default(), editor.version())),
    ];
    for (case, find_out) in cases {
        // Arrange
        let mut editor = document(3, &[]);
        let change = prepared(&editor, replacing_all(&editor, "bag", true));
        let before = editor.is_newest(&change);

        // Act
        find_out(&mut editor);

        // Assert
        assert_eq!((before, editor.takes(&change), editor.is_newest(&change)), (true, true, false), "case: {case}");
    }
}

/// Covers COMPARE-110.
#[test]
fn is_newest_when_the_text_or_the_regions_changed_should_be_false() {
    let cases: [DocumentChange; 2] = [
        ("an edit", |editor| assert_eq!(editor.insert_text("x"), Ok(()))),
        ("a collapsed region", |editor| assert!(editor.toggle_outlining_at_line(LineIndex::new(0)))),
    ];
    for (case, happen) in cases {
        // Arrange
        let mut editor = document(3, &[]);
        let change = prepared(&editor, replacing_all(&editor, "bag", true));

        // Act
        happen(&mut editor);

        // Assert
        assert!(!editor.is_newest(&change), "case: {case}");
    }
}

/// Covers COMPARE-110: a second view that takes a change over which was worked out before looks like one that follows the edits.
#[test]
fn follow_change_when_it_fits_should_look_like_following_the_edits() {
    for block_count in BLOCK_COUNTS {
        // Arrange
        let (mut editor, mut other) = (document(block_count, &[2]), document(block_count, &[2]));
        let edits = replacing_all(&editor, "a_longer_cart", true);
        let change = prepared(&editor, edits.clone()).without_way_back();

        // Act
        let followed = editor.follow_change(change).map(drop);

        // Assert
        assert_eq!((followed, other.follow_edits(edits)), (Ok(()), Ok(())));
        assert!(seen(&editor) == seen(&other), "{block_count} blocks");
        assert_eq!((editor.undo(), other.undo()), (Ok(false), Ok(false)), "it is no step");
    }
}

/// Covers COMPARE-110.
#[test]
fn follow_change_when_the_text_was_edited_should_change_nothing() {
    // Arrange
    let mut editor = document(3, &[]);
    let change = prepared(&editor, replacing_all(&editor, "bag", true));
    editor.insert_text("x").expect("the edit applies");
    let before = seen(&editor);

    // Act
    let followed = editor.follow_change(change).map(drop);

    // Assert
    assert_eq!(followed, Err(EditorError::ChangeOutdated));
    assert_eq!(seen(&editor), before);
}

/// Returns `line_count` lines, whose line breaks are carriage returns with line feeds where `breaks`, taken again and again, says so. The line `changed` has
/// the text `word`.
fn lines_with_breaks(line_count: usize, breaks: &[bool], changed: usize, word: &str) -> String {
    let lines = (0..line_count).zip(breaks.iter().cycle());
    lines.flat_map(|(line, is_long)| [if line == changed { word } else { "    cart();" }, if *is_long { "\r\n" } else { "\n" }]).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Covers COMPARE-086 and COMPARE-110: whatever line breaks both texts have, in few lines or in very many, the prepared step makes the one text into the
    /// other to the byte, Undo and Redo go between them to the byte, and the caret stays in its line.
    #[test]
    fn put_change_when_line_breaks_differ_should_go_between_both_texts_to_the_byte(
        line_count in prop_oneof![1_usize..40, 1_500_usize..2_500],
        breaks in prop::collection::vec(any::<bool>(), 1..12),
        left_breaks in prop::collection::vec(any::<bool>(), 1..12),
        changed_thousandths in 0_usize..1000,
        caret_thousandths in 0_usize..1000,
    ) {
        // Arrange
        let (changed, caret_line) = (line_count * changed_thousandths / 1000, line_count * caret_thousandths / 1000);
        let right = lines_with_breaks(line_count, &breaks, changed, "new");
        let left = lines_with_breaks(line_count, &left_breaks, changed, "older");
        let mut editor = EditorModel::new(&right, LineEnding::LineFeed, EditorSettings::default());
        let snapshot = editor.snapshot();
        let caret = snapshot.line_start(LineIndex::new(caret_line)).expect("the line is there");
        editor.set_selection(Selection::new(caret, caret));
        let lines = LineIndex::new(changed)..LineIndex::new(changed + 1);
        let edits = edits_with_lines_of(&snapshot, lines.clone(), &TextBuffer::new(&left).snapshot(), lines);
        let change = prepared(&editor, edits);

        // Act
        let made = editor.put_change(change, "Undo Change").map(|step| step.is_some());
        let after = (editor.snapshot().to_text(), editor.caret_line().get());
        let undone = editor.undo();
        let after_undo = (editor.snapshot().to_text(), editor.caret_line().get());
        let redone = editor.redo();

        // Assert
        prop_assert_eq!((made, undone, redone), (Ok(true), Ok(true), Ok(true)));
        prop_assert!(after.0 == left && after_undo.0 == right && editor.snapshot().to_text() == left, "the bytes are not the same");
        prop_assert_eq!((after.1, after_undo.1, editor.caret_line().get()), (caret_line, caret_line, caret_line));
    }
}
