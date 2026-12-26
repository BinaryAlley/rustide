//! Unit tests for [`SlnLines`].

use crate::{
    TextInsertions,
    sln_lines::{PROJECT_SECTION, SOLUTION_SECTION, SectionContent, SlnLines},
};

/// Returns what the section of the solution's pairs gets: the entry `line`.
fn pair_section(line: &str) -> SectionContent {
    SectionContent { header: SOLUTION_SECTION, time: "preSolution", lines: vec![line.to_owned()] }
}

/// Covers BUILDCONFIG-055: a section is found with its entries, which are neither blank lines nor comments, and one that is not there is none.
#[test]
fn section_when_the_file_has_it_should_return_its_entries() {
    // Arrange
    let text =
        "Global\r\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\r\n\r\n\t\t# note\r\n\t\tA|B = A|B\r\n\tEndGlobalSection\r\nEndGlobal\r\n";
    let file = SlnLines::of(text);

    // Act
    let section = file.section(SOLUTION_SECTION).expect("the section ends").expect("the section is there");
    let missing = file.section(PROJECT_SECTION).expect("nothing is broken");

    // Assert
    let entries: Vec<(usize, &str)> = file.entries(&section).collect();
    assert_eq!(entries, [(4, "\t\tA|B = A|B")]);
    assert_eq!((file.content_indent(&section).as_str(), file.start_of(4)), ("\t\t", text.find("\t\tA|B").expect("the entry is there")));
    assert!(missing.is_none());
}

/// Covers BUILDCONFIG-056: a section or a global part without an end is refused by name.
#[test]
fn add_sections_when_a_part_has_no_end_should_name_it() {
    for (text, part) in [("Global\n", "Global"), ("Global\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\nEndGlobal\n", SOLUTION_SECTION)] {
        // Arrange
        let mut edits = TextInsertions::new(text);

        // Act
        let result = SlnLines::of(text).add_sections(&mut edits, &[pair_section("A|B = A|B")]);

        // Assert
        let error = result.expect_err("a part without an end is not changed");
        assert_eq!(error.to_string(), format!("the section {part} has no end."));
    }
}

/// Covers BUILDCONFIG-055: new entries go behind those that are there, and a missing section or global part is made for them.
#[test]
fn add_sections_when_parts_are_missing_should_make_them() {
    let cases = [
        ("Global\nEndGlobal\n", "Global\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\n\t\tA|B = A|B\n\tEndGlobalSection\nEndGlobal\n"),
        ("# file\n", "# file\nGlobal\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\n\t\tA|B = A|B\n\tEndGlobalSection\nEndGlobal\n"),
        (
            "Global\n GlobalSection(SolutionConfigurationPlatforms) = preSolution\n   C|D = C|D\n EndGlobalSection\nEndGlobal\n",
            "Global\n GlobalSection(SolutionConfigurationPlatforms) = preSolution\n   C|D = C|D\n   A|B = A|B\n EndGlobalSection\nEndGlobal\n",
        ),
    ];
    for (text, expected) in cases {
        // Arrange
        let mut edits = TextInsertions::new(text);

        // Act
        SlnLines::of(text).add_sections(&mut edits, &[pair_section("A|B = A|B")]).expect("the file can be changed");

        // Assert
        assert_eq!(edits.finish(), expected);
    }
}
