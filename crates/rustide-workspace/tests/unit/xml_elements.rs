//! Unit tests for [`XmlElements`].

use crate::{ChildPlace, TextInsertions, XmlElements, escape_attribute, list_parts, unescape_xml};

/// Returns the index of the first element called `name` of `file`.
fn index_of(file: &XmlElements<'_>, name: &str) -> usize {
    file.all().find(|(_, element)| element.name == name).map(|(index, _)| index).expect("the element is there")
}

/// Returns `text` after `change` was made to its elements.
fn changed(text: &str, change: impl FnOnce(&XmlElements<'_>, &mut TextInsertions<'_>)) -> String {
    let mut edits = TextInsertions::new(text);
    change(&XmlElements::of(text), &mut edits);
    edits.finish()
}

/// Covers BUILDCONFIG-055: elements are found where they are written, also after a mark at the beginning of the file, and comments hold none.
#[test]
fn of_when_the_text_is_valid_should_tell_where_every_element_is() {
    // Arrange
    let text = "\u{FEFF}<?xml version=\"1.0\"?>\n<Root>\n  <!-- <Hidden /> -->\n  <One Name='a &amp; b' /><Two\n    Name = \"c\">text</Two>\n</Root>\n";

    // Act
    let file = XmlElements::of(text);

    // Assert
    let names: Vec<&str> = file.all().map(|(_, element)| element.name.as_str()).collect();
    let (one, two) = (index_of(&file, "One"), index_of(&file, "Two"));
    let sources: Vec<&str> = file.children(0).map(|(_, element)| file.source(element.place())).collect();
    assert_eq!(file.check(), Ok(()));
    assert_eq!(names, ["Root", "One", "Two"]);
    assert_eq!(sources, ["<One Name='a &amp; b' />", "<Two\n    Name = \"c\">text</Two>"]);
    assert_eq!((file.attribute(one, "Name").as_deref(), file.attribute(two, "Name").as_deref()), (Some("a & b"), Some("c")));
    assert_eq!((file.attribute(two, "Other"), file.children(one).count(), file.ancestors(two).count()), (None, 0, 1));
}

/// Covers BUILDCONFIG-056: a text that is no valid XML is told as such, and its elements are read as far as they can be told.
#[test]
fn check_when_the_text_is_broken_should_say_so_and_keep_what_can_be_told() {
    let cases = [("<Root><One></Root>", 2), ("<Root><One /></Other></Root>", 2), ("<Root><One />", 2), ("<Root><One Name=\"a", 1), ("</Root><One />", 1)];
    for (text, element_count) in cases {
        // Act
        let file = XmlElements::of(text);

        // Assert
        assert!(file.check().is_err(), "case: {text}");
        assert_eq!(file.all().count(), element_count, "case: {text}");
    }
}

/// Covers BUILDCONFIG-055: a new child is written as its neighbors are, and nothing else changes.
#[test]
fn insert_child_when_elements_are_written_differently_should_fit_in() {
    let cases = [
        ("a single tag", "<Root>\n\t<One A=\"b\" />\n</Root>\n", ChildPlace::Last, "<Root>\n\t<One A=\"b\">\n\t\t<New />\n\t</One>\n</Root>\n"),
        (
            "the last child",
            "<Root>\r\n <One>\r\n   <Two />\r\n </One>\r\n</Root>",
            ChildPlace::Last,
            "<Root>\r\n <One>\r\n   <Two />\r\n   <New />\r\n </One>\r\n</Root>",
        ),
        (
            "the first child",
            "<Root>\n  <One> <!-- a -->\n    <Two />\n  </One>\n</Root>",
            ChildPlace::First,
            "<Root>\n  <One> <!-- a -->\n    <New />\n    <Two />\n  </One>\n</Root>",
        ),
        ("all in one line", "<Root><One><Two /></One></Root>", ChildPlace::First, "<Root><One><New /><Two /></One></Root>"),
        ("no end", "<Root>\n  <One>\n  <Two />\n</Root>\n", ChildPlace::Last, "<Root>\n  <One>\n  <New />\n  <Two />\n</Root>\n"),
    ];
    for (case, text, place, expected) in cases {
        // Act
        let edited = changed(text, |file, edits| file.insert_child(edits, index_of(file, "One"), place, &["<New />".to_owned()]));

        // Assert
        assert_eq!(edited, expected, "case: {case}");
    }
}

/// Covers BUILDCONFIG-055: an element beside another one gets its own line only where the other one has one.
#[test]
fn insert_beside_when_the_neighbor_has_its_own_line_should_get_one_too() {
    let cases = [
        ("<Root>\n  <One /> <!-- a -->\n</Root>\n", "<Root>\n  <Before />\n  <One /> <!-- a -->\n  <After />\n</Root>\n"),
        ("<Root><One /><Two /></Root>", "<Root><Before /><One /><After /><Two /></Root>"),
    ];
    for (text, expected) in cases {
        // Act
        let edited = changed(text, |file, edits| {
            let one = index_of(file, "One");
            file.insert_before(edits, one, &["<Before />".to_owned()]);
            file.insert_after(edits, one, "<After />");
        });

        // Assert
        assert_eq!(edited, expected);
    }
}

/// Covers BUILDCONFIG-055: an element is taken out with its line unless something else is in that.
#[test]
fn remove_when_something_else_is_in_the_line_should_keep_that() {
    let cases = [
        ("<Root>\n  <One>\n  </One>\n  <Two />\n</Root>\n", "<Root>\n  <Two />\n</Root>\n"),
        ("<Root>\n  <One /> <!-- a -->\n</Root>\n", "<Root>\n   <!-- a -->\n</Root>\n"),
        ("<Root><One /><Two /></Root>", "<Root><Two /></Root>"),
    ];
    for (text, expected) in cases {
        // Act
        let edited = changed(text, |file, edits| file.remove(edits, index_of(file, "One")));

        // Assert
        assert_eq!(edited, expected);
    }
}

/// Covers BUILDCONFIG-055: a value is written so that it stays one value between the quotes that are there, and an attribute that is missing is not made.
#[test]
fn set_attribute_when_the_value_has_quotes_should_escape_them() {
    for (text, expected) in
        [("<One Name='a' />", "<One Name='&quot;&apos;&lt;' />"), ("<One Name=\"a\" />", "<One Name=\"&quot;'&lt;\" />"), ("<One />", "<One />")]
    {
        // Act
        let edited = changed(text, |file, edits| file.set_attribute(edits, 0, "Name", "\"'<"));

        // Assert
        assert_eq!(edited, expected);
    }
    assert_eq!(escape_attribute("a\"&<"), "a&quot;&amp;&lt;");
}

/// Covers BUILDCONFIG-056: a lost element, attribute, comment or text is noticed, wherever it was, and so is an element that is somewhere else. What may change
/// does not count.
#[test]
fn is_kept_in_when_something_is_lost_should_be_false() {
    // Arrange
    let text = "<Root>\n  <One A=\"1\" />\n  <!-- note -->\n  <Two>text</Two>\n  <Free>old</Free>\n</Root>\n";
    let original = XmlElements::of(text);
    let is_kept = |edited: &str| original.is_kept_in(&XmlElements::of(edited), |file, index| file.get(index).is_some_and(|element| element.name == "Free"));

    // Act
    let kept = [
        text.to_owned(),
        text.replace("old", "new"),
        text.replace("  <Free>old</Free>\n", ""),
        text.replace("<One A=\"1\" />", "<One A=\"1\"><New /></One>"),
        text.replace('\n', "\r\n"),
    ]
    .map(|edited| is_kept(&edited));
    let lost = [
        text.replace("<!-- note -->", ""),
        text.replace("A=\"1\"", "A=\"2\""),
        text.replace(">text<", "><"),
        text.replace("  <One A=\"1\" />\n", ""),
        text.replace("<One A=\"1\" />", "<New><One A=\"1\" /></New>"),
    ]
    .map(|edited| is_kept(&edited));

    // Assert
    assert_eq!((kept, lost), ([true; 5], [false; 5]));
}

/// Covers BUILDCONFIG-055: a list is taken apart at its semicolons, but not in the name of a character, and names of characters that do not exist stay.
#[test]
fn list_parts_when_a_character_is_written_by_its_name_should_keep_it_in_one_part() {
    // Act
    let parts: Vec<String> = list_parts("a&amp;b; c;;&#x41;").into_iter().map(unescape_xml).collect();

    // Assert
    assert_eq!(parts, ["a&b", " c", "", "A"]);
    assert_eq!(unescape_xml("&unknown;"), "&unknown;");
}

/// Covers BUILDCONFIG-055: a part of a value is replaced where it is written, also behind characters that are written by their name, and the rest stays.
#[test]
fn replace_in_attribute_when_the_value_has_escaped_characters_should_replace_only_that_part() {
    let cases = [
        ("<A B='&apos;é&#39; == &apos;Old&apos;&amp;'/>", "<A B='&apos;é&#39; == &apos;N&apos;&lt;&quot;&apos;&amp;'/>"),
        ("<A B=\"'é' == 'Old'&amp;\"/>", "<A B=\"'é' == 'N'&lt;&quot;'&amp;\"/>"),
    ];
    for (text, expected) in cases {
        // Arrange
        let file = XmlElements::of(text);
        let value = file.attribute(0, "B").expect("the element has the attribute");
        let start = value.find("Old").expect("the value has the part");
        let mut edits = TextInsertions::new(text);

        // Act
        file.replace_in_attribute(&mut edits, 0, "B", &(start..start + 3), "N'<\"");

        // Assert
        assert_eq!(edits.finish(), expected);
    }
}

/// Covers BUILDCONFIG-056: only the values of the attribute that may change can differ, and only those of the elements that may.
#[test]
fn is_same_without_when_something_else_differs_should_return_false() {
    // Arrange
    let text = "<A B=\"1\" C=\"1\"><D B=\"1\" /><!-- B=\"1\" --></A>";
    let is_same = |edited: &str| XmlElements::of(text).is_same_without(&XmlElements::of(edited), "B", |element| element.name == "A");

    // Act
    let same = [text, "<A B=\"22\" C=\"1\"><D B=\"1\" /><!-- B=\"1\" --></A>"].map(is_same);
    let other = [
        "<A B=\"1\" C=\"2\"><D B=\"1\" /><!-- B=\"1\" --></A>",
        "<A B=\"1\" C=\"1\"><D B=\"2\" /><!-- B=\"1\" --></A>",
        "<A C=\"1\"><D B=\"1\" /><!-- B=\"1\" --></A>",
    ]
    .map(is_same);

    // Assert
    assert_eq!((same, other), ([true; 2], [false; 3]));
}
