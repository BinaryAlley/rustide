//! Unit tests for [`StickyBlocks`].

use rustide_editor::{BraceStructureProvider, EditorModel, EditorSettings, StructureProvider, to_float};
use rustide_text::{LineEnding, LineIndex};

use crate::{
    sticky_lines::{StickyBlocks, StickyLimit},
    sticky_settings::StickyLinePreference,
};

/// Room for more lines than any of the texts has blocks.
const MANY: StickyLimit = StickyLimit { count: 10, preferred: StickyLinePreference::Inner };

/// Four blocks inside one another on lines 1 to 4, which close on lines 15, 14, 13 and 10.
const NESTED: &str = "a {\nb {\nc {\nd {\n1;\n2;\n3;\n4;\n5;\n}\n6;\n7;\n}\n}\n}\n8;\n9;\n";

/// Returns a model of `text` with its regions found.
fn model(text: &str) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let snapshot = model.snapshot();
    model.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
    model
}

/// Returns the lines that stay in `model` scrolled `top` down, each counted from 1 and with its place.
fn lines(model: &EditorModel, top: f32, limit: StickyLimit) -> Vec<(usize, f32)> {
    let blocks = StickyBlocks::around(model, 0.0, top..top, limit);
    blocks.lines_at(top).into_iter().map(|line| (line.line.get() + 1, line.top)).collect()
}

/// Returns only the numbers of [`lines`].
fn numbers(model: &EditorModel, top: f32, limit: StickyLimit) -> Vec<usize> {
    lines(model, top, limit).into_iter().map(|(number, _)| number).collect()
}

/// Covers STICKY-001: none stays at the very top, and a line begins to stay exactly where it stands when it gets under those above it.
#[test]
fn lines_at_when_scrolled_into_nested_blocks_should_take_each_line_where_it_stands() {
    // Arrange
    let nested = model(NESTED);

    // Act
    let at_top = lines(&nested, 0.0, MANY);
    let a_little = lines(&nested, 0.25, MANY);
    let further = lines(&nested, 7.0, MANY);

    // Assert
    assert_eq!(at_top, []);
    assert_eq!(a_little, [(1, 0.0), (2, 1.0), (3, 2.0), (4, 3.0)]);
    assert_eq!(further, [(1, 0.0), (2, 1.0), (3, 2.0)], "the block of line 4 ends within the lines above");
}

/// Covers STICKY-003: the end of a block pushes its line out little by little, under the lines above it.
#[test]
fn lines_at_when_the_end_of_a_block_comes_up_should_push_its_line_out() {
    // Arrange
    let (single, nested) = (model("a {\n1;\n2;\n3;\n4;\n5;\n6;\n}\n7;\n8;\n9;\n"), model(NESTED));

    // Act
    let places: Vec<Option<f32>> = [6.5, 7.0, 7.25, 7.75, 8.0].into_iter().map(|top| lines(&single, top, MANY).last().map(|(_, place)| *place)).collect();
    let last_of_nested = lines(&nested, 10.5, MANY);

    // Assert
    assert_eq!(places, [Some(0.0), Some(0.0), Some(-0.25), Some(-0.75), None], "the closing brace is on line 8");
    assert_eq!(last_of_nested, [(1, 0.0), (2, 1.0), (3, 1.5)]);
}

/// Covers STICKY-003: when a block closes on the line where the next begins, that line takes the place of the first one's.
#[test]
fn lines_at_when_a_line_closes_a_block_and_opens_the_next_should_exchange_them_without_a_jump() {
    // Arrange
    let branches = model("if {\n1;\n2;\n3;\n} else {\n4;\n5;\n6;\n}\n7;\n8;\n");

    // Act
    let shown: Vec<Vec<(usize, f32)>> = [2.0, 3.0, 3.5, 4.0, 4.5].into_iter().map(|top| lines(&branches, top, MANY)).collect();

    // Assert
    assert_eq!(shown, [vec![(1, 0.0)], vec![(1, 0.0)], vec![(1, -0.5)], vec![], vec![(5, 0.0)]]);
}

/// Covers STICKY-005: of too many, the outermost or the innermost stay, in the order of the text.
#[test]
fn lines_at_when_there_are_more_than_the_limit_should_keep_the_preferred_ones() {
    // Arrange
    let nested = model(NESTED);
    let limit = |count: usize, preferred: StickyLinePreference| StickyLimit { count, preferred };

    // Act
    let outer = numbers(&nested, 4.0, limit(2, StickyLinePreference::Outer));
    let inner = numbers(&nested, 4.0, limit(2, StickyLinePreference::Inner));
    let exactly = [StickyLinePreference::Outer, StickyLinePreference::Inner].map(|preferred| numbers(&nested, 4.0, limit(4, preferred)));
    let none = numbers(&nested, 4.0, limit(0, StickyLinePreference::Inner));

    // Assert
    assert_eq!(outer, [1, 2]);
    assert_eq!(inner, [3, 4]);
    assert_eq!(exactly, [vec![1, 2, 3, 4], vec![1, 2, 3, 4]], "nothing is left out of as many as may stay");
    assert_eq!(none, [0; 0]);
}

/// Covers STICKY-005 and STICKY-001: with too many, the innermost line takes the last place where it stands.
#[test]
fn lines_at_when_a_further_line_reaches_the_last_place_should_exchange_it_for_the_outermost() {
    // Arrange
    let nested = model(NESTED);
    let two = StickyLimit { count: 2, preferred: StickyLinePreference::Inner };

    // Act
    let before = lines(&nested, 1.75, two);
    let after = lines(&nested, 2.0, two);

    // Assert
    assert_eq!(before, [(2, 0.0), (3, 1.0)]);
    assert_eq!(after, [(3, 0.0), (4, 1.0)], "line 4 stood in the second row");
}

/// Covers STICKY-002: what is no block with a name of its own does not stay.
#[test]
fn lines_at_when_regions_are_no_named_blocks_should_leave_them_out() {
    let cases = [
        ("a list over lines", "Call(1,\n2,\n3,\n4,\n5);\n6;\n", 1.5),
        ("a named region", "#region Name\n1;\n2;\n3;\n#endregion\n4;\n", 1.5),
        ("a condition of the preprocessor", "#if DEBUG\n1;\n2;\n3;\n#endif\n4;\n", 1.5),
        ("a brace alone", "1;\n{\n2;\n3;\n4;\n}\n5;\n", 2.5),
        ("a block in one line", "1;\nint A { get; set; }\n2;\n3;\n", 1.5),
        ("a namespace for the file", "namespace A;\n1;\n2;\n3;\n", 1.5),
    ];
    for (case, text, top) in cases {
        // Act
        let shown = lines(&model(text), top, MANY);

        // Assert
        assert_eq!(shown, [], "{case}");
    }
}

/// Covers STICKY-002: the line with the name stays, not the last one of the parameters.
#[test]
fn lines_at_when_the_parameters_take_more_lines_should_keep_the_line_with_the_name() {
    // Arrange
    let method = model("class A\n{\n    void B(\n        int first,\n        int second)\n    {\n        1;\n        2;\n        3;\n        4;\n    }\n}\n");

    // Act
    let shown = numbers(&method, 5.0, MANY);

    // Assert
    assert_eq!(shown, [1, 3]);
}

/// Covers STICKY-002: a line in which several blocks begin stays once, for as long as the longest of them.
#[test]
fn lines_at_when_two_blocks_begin_in_a_line_should_keep_it_once_for_the_longer() {
    // Arrange
    let together = model("a { b {\n1;\n2;\n}\n3;\n4;\n5;\n}\n6;\n");

    // Act
    let (inside_both, inside_longer) = (numbers(&together, 1.0, MANY), numbers(&together, 4.0, MANY));

    // Assert
    assert_eq!((inside_both, inside_longer), (vec![1], vec![1]));
}

/// Covers STICKY-002: a collapsed block does not stay, and the rows it hides do not count.
#[test]
fn lines_at_when_a_block_is_collapsed_should_leave_it_out() {
    // Arrange
    let mut nested = model(NESTED);
    nested.toggle_outlining_at_line(LineIndex::new(3));

    // Act
    let shown = lines(&nested, 1.5, MANY);

    // Assert
    assert_eq!(shown, [(1, 0.0), (2, 1.0), (3, 2.0)], "line 4 stands for the block that it hides");
}

/// Covers STICKY-020: wherever a row is and whatever the view shows, it is not covered after scrolling there, and a row that is in view does not move.
#[test]
fn top_showing_when_a_row_may_be_covered_should_find_a_place_where_it_is_not() {
    // Arrange
    let nested = model(NESTED);
    for count in 1..5_usize {
        let limit = StickyLimit { count, preferred: StickyLinePreference::Inner };
        let blocks = StickyBlocks::around(&nested, 0.0, 0.0..17.0, limit);
        for (row, quarter) in (0..17_usize).flat_map(|row| (0..60_usize).map(move |quarter| (row, quarter))) {
            let (text, top) = (to_float(row), to_float(quarter) / 4.0);

            // Act
            let shown = blocks.top_showing(text, 0.0, top);

            // Assert
            assert!(shown <= top && shown >= 0.0, "it never scrolls down: row {row} from {top} to {shown}");
            assert!(text - shown >= blocks.height_at(shown), "row {row} is covered at {shown}, from {top}, with {count} lines");
            assert!(text - top < blocks.height_at(top) || (shown - top).abs() < f32::EPSILON, "row {row} was in view at {top}, but it went to {shown}");
        }
    }
}

/// Covers STICKY-020: a hint above the row comes into view with it when the view has to scroll.
#[test]
fn top_showing_when_the_row_has_a_hint_should_leave_room_for_it() {
    // Arrange
    let nested = model(NESTED);
    let blocks = StickyBlocks::around(&nested, 0.0, 0.0..17.0, MANY);

    // Act
    let (without, with) = (blocks.top_showing(6.0, 0.0, 5.0), blocks.top_showing(6.0, 0.5, 5.0));

    // Assert
    assert!(with < without, "{with} is further up than {without}");
    assert!(6.0 - 0.5 - with >= blocks.height_at(with));
}
