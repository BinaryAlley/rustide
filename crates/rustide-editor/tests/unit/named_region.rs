//! Unit tests for [`NamedRegion`].

use rustide_text::{TextSnapshot, TextVersion};

use crate::{BraceStructureProvider, DEEPEST_REGION_PLACE, NamedRegion, RegionIndex, StructureProvider, may_have_named_regions, region_directive_name};

/// Returns each `#region` block of `text` as the 0-based line it begins on and its names with their numbers, the outermost first.
fn places_in(text: &str) -> Vec<(usize, Vec<(String, u32)>)> {
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let regions = RegionIndex::new(BraceStructureProvider.regions(&snapshot), &snapshot);
    NamedRegion::all_in(&regions, &snapshot)
        .into_iter()
        .map(|region| {
            let names = region.place.names().iter().map(|name| (name.name().to_owned(), name.number())).collect();
            (snapshot.line_of(region.header).get(), names)
        })
        .collect()
}

/// Returns `names` as [`places_in`] gives them.
fn names(names: &[(&str, u32)]) -> Vec<(String, u32)> {
    names.iter().map(|(name, number)| ((*name).to_owned(), *number)).collect()
}

/// Covers EDITOR-152: equal names are counted in each block for itself, and what is around a block belongs to its place.
#[test]
fn all_in_when_names_are_equal_should_count_them_within_the_block_around_them() {
    // Arrange
    let text = "#region A\n#region B\n#endregion\n#region B\n#endregion\n#endregion\n#region A\n#region B\n#endregion\n#endregion\n";

    // Act
    let places = places_in(text);

    // Assert
    let expected = vec![
        (0, names(&[("A", 1)])),
        (1, names(&[("A", 1), ("B", 1)])),
        (3, names(&[("A", 1), ("B", 2)])),
        (6, names(&[("A", 2)])),
        (7, names(&[("A", 2), ("B", 1)])),
    ];
    assert_eq!(places, expected);
}

/// Covers EDITOR-152: lines, white space around the name and other kinds of regions do not matter.
#[test]
fn all_in_when_other_text_is_added_should_find_the_same_places() {
    // Arrange
    let before = "#region  Fields \nint a;\n#endregion\n";
    let after = "// new\nclass A\n{\n#if DEBUG\n    #region Fields\n    int a;\n    int b;\n    #endregion\n#endif\n}\n";

    // Act
    let places = [places_in(before), places_in(after)];

    // Assert
    assert_eq!(places, [vec![(0, names(&[("Fields", 1)]))], vec![(4, names(&[("Fields", 1)]))]]);
}

/// Covers EDITOR-150: a block without its end, or without its start, is none.
#[test]
fn all_in_when_a_directive_has_no_match_should_find_no_block() {
    // Arrange
    let texts = ["#region A\nint a;\n", "int a;\n#endregion\n", "#if A\n#endif\n", ""];

    // Act
    let found = texts.map(places_in);

    // Assert
    assert_eq!(found, [const { Vec::new() }; 4]);
}

/// Covers EDITOR-152: a block that is too deep inside of others is left out, and the ones around it are not.
#[test]
fn all_in_when_blocks_are_very_deep_should_leave_out_the_innermost() {
    // Arrange
    let depth = DEEPEST_REGION_PLACE + 3;
    let text = "#region A\n".repeat(depth) + &"#endregion\n".repeat(depth);

    // Act
    let places = places_in(&text);

    // Assert
    assert_eq!(places.len(), DEEPEST_REGION_PLACE);
}

/// Covers EDITOR-152: each of very many blocks in a file has a place of its own.
#[test]
fn all_in_when_there_are_ten_thousand_blocks_should_tell_them_apart() {
    // Arrange
    let text = "#region A\nint a;\n#endregion\n".repeat(10_000);

    // Act
    let places = places_in(&text);

    // Assert
    assert_eq!((places.len(), places.last()), (10_000, Some(&(29_997, names(&[("A", 10_000)])))));
}

/// Covers EDITOR-089 and EDITOR-152: a name is read whole, whatever ends its line, where the text is stored in several pieces, and with letters of any
/// language.
#[test]
fn all_in_when_lines_end_differently_should_read_whole_names() {
    for (name, line_break) in [("Fields", "\n"), ("Fields", "\r\n"), ("Größen und Maße", "\r\n"), ("Größen", "\n")] {
        // Arrange
        let text = format!("#region {name}{line_break}int a;{line_break}#endregion{line_break}").repeat(2_000);

        // Act
        let places = places_in(&text);

        // Assert
        let are_whole = places.iter().zip(1..).all(|((_, found), number)| *found == names(&[(name, number)]));
        assert_eq!((places.len(), are_whole), (2_000, true), "{name:?} {line_break:?}");
    }
}

/// Covers EDITOR-152: a block that is asked about alone has the place that it has among all, and where none begins there is none.
#[test]
fn at_when_a_block_is_asked_about_should_return_what_all_in_has() {
    // Arrange
    let nested = "#region A\n#region B\n#region A\n#endregion\n#endregion\n#if X\n#region B\n#endregion\n#endif\n#endregion\n";
    let braces = "class C\n{\n#region B\nint a;\n#endregion\n}\n";
    let deep = "#region A\n".repeat(DEEPEST_REGION_PLACE + 2) + &"#endregion\n".repeat(DEEPEST_REGION_PLACE + 2);
    let text = [nested, braces, nested, &deep, "#region  A \n#endregion\n"].concat();
    let snapshot = TextSnapshot::new(&text, TextVersion::default());
    let regions = RegionIndex::new(BraceStructureProvider.regions(&snapshot), &snapshot);
    let all = NamedRegion::all_in(&regions, &snapshot);

    // Act
    let each: Vec<NamedRegion> = regions.iter().filter_map(|region| NamedRegion::at(region.header, &regions, &snapshot)).collect();

    // Assert
    assert_eq!(each, all);
    assert!(regions.len() > all.len(), "there are other regions and blocks that are too deep");
}

/// Covers EDITOR-089: the name is what stands behind the directive.
#[test]
fn region_directive_name_when_a_line_begins_a_block_should_return_its_name() {
    // Arrange
    let lines = ["  #region  Two words ", "#region", "#endregion", "int a; #region A"];

    // Act
    let found = lines.map(region_directive_name);

    // Assert
    assert_eq!(found, [Some("Two words"), Some(""), None, None]);
}

/// Covers EDITOR-150: the directive is found wherever the text is cut into the pieces it is stored in.
#[test]
fn may_have_named_regions_when_the_directive_is_anywhere_should_find_it() {
    for before in (0..3_000).step_by(7) {
        // Arrange
        let text = "x".repeat(before) + "\n#region A\n" + &"y".repeat(3_000);
        let without = text.replace("#region", "# region");

        // Act
        let found = [text, without].map(|text| may_have_named_regions(&TextSnapshot::new(&text, TextVersion::default())));

        // Assert
        assert_eq!(found, [true, false], "{before} characters before it");
    }
}
