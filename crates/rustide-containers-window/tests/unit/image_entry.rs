//! Unit tests for reading the client's listing of images (CONTAINERS-030 to CONTAINERS-033, CONTAINERS-112).

use serde_json::json;

use crate::{
    fixtures::{image_id, image_line},
    image_entry::ImageEntry,
    listing::read_listing,
};

/// Returns the entry that the client's line for the image `id` named `repository` with `tag` gives.
fn entry(id: &str, repository: &str, tag: &str) -> ImageEntry {
    let listing = read_listing(image_line(id, repository, tag).as_bytes(), ImageEntry::from_json).expect("the line can be used");
    listing.entries.into_iter().next().expect("one entry")
}

/// Covers CONTAINERS-031, CONTAINERS-032 and CONTAINERS-068.
#[test]
fn from_json_when_the_image_has_a_name_should_tell_its_registry_from_the_rest_of_the_name() {
    // Arrange
    let id = image_id('1');
    let cases = [
        ("no host", "sample/web-shop", "1.0", "docker.io", "sample/web-shop:1.0", "sample/web-shop:1.0"),
        ("one part only", "web-shop", "latest", "docker.io", "web-shop:latest", "web-shop:latest"),
        (
            "a host with a dot",
            "registry.example.test/sample/web-shop",
            "1.0",
            "registry.example.test",
            "sample/web-shop:1.0",
            "registry.example.test/sample/web-shop:1.0",
        ),
        ("a host with a port", "builds:5000/web-shop", "2", "builds:5000", "web-shop:2", "builds:5000/web-shop:2"),
        ("the host of this computer", "localhost/web-shop", "dev", "localhost", "web-shop:dev", "localhost/web-shop:dev"),
        ("a first part that only looks like a word", "sample/web.shop", "1.0", "docker.io", "sample/web.shop:1.0", "sample/web.shop:1.0"),
    ];

    for (case, repository, tag, registry, shown, reference) in cases {
        // Act
        let image = entry(&id, repository, tag);

        // Assert
        assert_eq!((image.registry(), image.shown_name().as_str(), image.reference.as_deref()), (Some(registry), shown, Some(reference)), "case: {case}");
        assert_eq!(image.passable_name.as_deref(), Some(reference), "case: {case}");
        assert_eq!(image.full_tag(), reference, "case: {case}");
    }
}

/// Covers CONTAINERS-033 and CONTAINERS-068: an image without a name is shown by, and removed by, its identifier.
#[test]
fn from_json_when_the_image_has_no_name_should_show_the_first_twelve_characters_of_its_identifier() {
    // Arrange
    let id = image_id('2');
    let cases = [("no name and no tag", "<none>", "<none>"), ("a name without a tag", "sample/web-shop", "<none>"), ("neither field", "", "")];

    for (case, repository, tag) in cases {
        // Act
        let image = entry(&id, repository, tag);

        // Assert
        assert_eq!((image.registry(), image.shown_name().as_str(), image.reference.as_deref()), (None, "222222222222", None), "case: {case}");
        assert_eq!((image.passable_name.as_deref(), image.full_tag()), (Some(id.as_str()), id.as_str()), "case: {case}");
    }
}

/// Covers CONTAINERS-105, CONTAINERS-112, CONTAINERS-113 and CONTAINERS-119.
#[test]
fn from_json_when_the_texts_are_hostile_should_clean_them_and_not_let_a_strange_name_pass() {
    // Arrange
    let id = image_id('3');
    let cases = [
        ("an escape sequence in the name", json!({ "ID": id, "Repository": "sample/\u{1b}[31mweb", "Tag": "1.0" }), Some("sample/web:1.0"), None),
        ("an option of the client as the name", json!({ "ID": id, "Repository": "--force", "Tag": "1.0" }), Some("--force:1.0"), None),
        ("a space in the tag", json!({ "ID": id, "Repository": "sample/web", "Tag": "1.0 --force" }), Some("sample/web:1.0 --force"), None),
        ("fields of the wrong type", json!({ "ID": id, "Repository": 7, "Tag": ["1.0"] }), None, Some(id.as_str())),
        ("a strange identifier without a name", json!({ "ID": "sha256:\u{202e}abc", "Repository": "<none>", "Tag": "<none>" }), None, None),
    ];

    for (case, line, reference, passable) in cases {
        // Act
        let image = line.as_object().and_then(ImageEntry::from_json).expect("an entry");

        // Assert
        assert_eq!((image.reference.as_deref(), image.passable_name.as_deref()), (reference, passable), "case: {case}");
    }
}

/// Covers CONTAINERS-112.
#[test]
fn from_json_when_the_line_has_no_identifier_should_return_nothing() {
    for line in [json!({}), json!({ "Repository": "sample/web-shop", "Tag": "1.0" }), json!({ "ID": "" }), json!({ "ID": false })] {
        // Act
        let image = line.as_object().and_then(ImageEntry::from_json);

        // Assert
        assert_eq!(image, None, "line: {line}");
    }
}
