//! Unit tests for [`TabColor`].

use std::{collections::HashSet, path::Path};

use rustide_theme::Theme;

use crate::tab_color::TabColor;

#[test]
fn name_and_value_when_called_should_differ_for_every_color() {
    // Arrange
    let colors = Theme::dark().colors;

    // Act
    let names: HashSet<&str> = TabColor::ALL.iter().map(|color| color.name()).collect();
    let values: HashSet<String> = TabColor::ALL.iter().map(|color| format!("{:?}", color.value(&colors))).collect();

    // Assert
    assert_eq!(names.len(), TabColor::ALL.len(), "DOCWELL-041: {names:?}");
    assert_eq!(values.len(), TabColor::ALL.len(), "THEMEDARK-290: {values:?}");
}

#[test]
fn of_project_when_there_are_more_projects_than_colors_should_start_again() {
    // Act
    let colors: Vec<TabColor> = (0..TabColor::ALL.len() * 2).map(TabColor::of_project).collect();

    // Assert
    let (first, second) = colors.split_at(TabColor::ALL.len());
    assert_eq!(first, TabColor::ALL, "DOCWELL-013");
    assert_eq!(second, TabColor::ALL, "DOCWELL-013: after the last color they start again");
}

#[test]
fn of_file_when_the_name_is_unusual_should_go_by_what_follows_the_last_dot() {
    // Arrange
    let cases = [
        ("folder.cs/readme", TabColor::Gray),
        ("Customer.", TabColor::Gray),
        ("..", TabColor::Gray),
        ("", TabColor::Gray),
        (".CS", TabColor::Teal),
        ("Customer..cs", TabColor::Teal),
        ("Customer.cs.txt", TabColor::Gray),
    ];

    for (path, expected) in cases {
        // Act
        let color = TabColor::of_file(Path::new(path));

        // Assert
        assert_eq!(color, expected, "DOCWELL-039: {path}");
    }
}

#[test]
fn of_file_when_the_extension_is_unknown_should_never_give_it_another_color() {
    // Arrange: these are part of what users see, so a change of the calculation is a defect.
    let cases = [("main.rs", "RS"), ("main.go", "go"), ("main.py", "Py")];

    for (path, extension) in cases {
        // Act
        let color = TabColor::of_file(Path::new(path));

        // Assert
        assert_eq!(color, TabColor::of_file(Path::new(&format!("other.{extension}"))), "DOCWELL-039: {path}");
        assert!(TabColor::ALL.contains(&color), "DOCWELL-039: {path}");
    }
    assert_eq!(TabColor::of_file(Path::new("main.a")), TabColor::of_project(0xE40C_292C % TabColor::ALL.len()), "the published FNV-1a hash of \"a\"");
}
