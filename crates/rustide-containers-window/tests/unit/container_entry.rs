//! Unit tests for reading the client's listing of containers (CONTAINERS-020, CONTAINERS-112, CONTAINERS-114).

use serde_json::json;

use crate::{
    container_entry::ContainerEntry,
    error::EngineError,
    fixtures::{container_id, container_line},
    listing::{ROW_LIMIT, read_listing},
};

/// Returns the listing that the client's `output` gives.
fn listed(output: &str) -> Result<Vec<ContainerEntry>, EngineError> {
    read_listing(output.as_bytes(), ContainerEntry::from_json).map(|listing| listing.entries)
}

/// Covers CONTAINERS-020 and CONTAINERS-021.
#[test]
fn from_json_when_the_line_is_as_the_client_prints_it_should_read_the_identifier_the_name_the_image_the_state_and_the_compose_project() {
    // Arrange
    let id = container_id('a');
    let output = container_line(&id, "web-shop", "sample/web-shop:1.0", "running", "maintainer=sample,com.docker.compose.project=shop,tier=web");

    // Act
    let entries = listed(&output);

    // Assert
    let expected = ContainerEntry {
        id: id.clone(),
        passable_id: Some(id),
        name: "web-shop".to_owned(),
        image: "sample/web-shop:1.0".to_owned(),
        state: "running".to_owned(),
        compose_project: Some("shop".to_owned()),
    };
    assert_eq!(entries, Ok(vec![expected]));
}

/// Covers CONTAINERS-112: a field of the wrong type counts as absent, and labels come as a text or as an object.
#[test]
fn from_json_when_fields_are_missing_or_of_another_type_should_read_what_is_there() {
    // Arrange
    let id = container_id('b');
    let cases = [
        ("only an identifier", json!({ "ID": id }), ("", "", "", None)),
        ("the identifier under its other spelling", json!({ "Id": id, "Names": ["first", "second"], "State": "exited" }), ("first", "", "exited", None)),
        ("fields of the wrong type", json!({ "ID": id, "Names": 7, "Image": null, "State": ["running"], "Labels": 9 }), ("", "", "", None)),
        ("labels as an object", json!({ "ID": id, "Labels": { "com.docker.compose.project": "shop", "x": 1 } }), ("", "", "", Some("shop"))),
        ("an empty project", json!({ "ID": id, "Labels": "com.docker.compose.project=,tier=web" }), ("", "", "", None)),
        ("a name with the slash of a description", json!({ "ID": id, "Names": "/web-shop,/other/web" }), ("web-shop", "", "", None)),
    ];

    for (case, line, (name, image, state, project)) in cases {
        // Act
        let entry = line.as_object().and_then(ContainerEntry::from_json);

        // Assert
        let read = entry.as_ref().map(|read| (read.name.as_str(), read.image.as_str(), read.state.as_str(), read.compose_project.as_deref()));
        assert_eq!(read, Some((name, image, state, project)), "case: {case}");
    }
}

/// Covers CONTAINERS-112: a line that lacks an identifier is left out.
#[test]
fn from_json_when_the_line_has_no_identifier_should_return_nothing() {
    for line in [json!({}), json!({ "Names": "web-shop" }), json!({ "ID": "" }), json!({ "ID": 12 }), json!({ "ID": "\u{1b}[0m" })] {
        // Act
        let entry = line.as_object().and_then(ContainerEntry::from_json);

        // Assert
        assert_eq!(entry, None, "line: {line}");
    }
}

/// Covers CONTAINERS-105, CONTAINERS-113 and CONTAINERS-119: every text is cleaned, and an identifier that had to be cleaned, or that is no identifier, is
/// shown but never handed to the client.
#[test]
fn from_json_when_the_texts_are_hostile_should_clean_them_and_not_let_a_strange_identifier_pass() {
    // Arrange
    let cases = [
        ("an escape sequence inside", format!("0123456789ab\u{1b}[31m{}", "c".repeat(20)), format!("0123456789ab{}", "c".repeat(20))),
        ("an option of the client", "--volumes".to_owned(), "--volumes".to_owned()),
        ("too short", "0123".to_owned(), "0123".to_owned()),
    ];

    for (case, printed, shown) in cases {
        let line = json!({ "ID": printed, "Names": "web\u{202e}-shop\n", "Image": "sample\t/web", "State": "run\u{7}ning", "Labels": "com.docker.compose.project=sh\u{1b}[1mop" });

        // Act
        let entry = line.as_object().and_then(ContainerEntry::from_json);

        // Assert
        let expected = ContainerEntry {
            id: shown,
            passable_id: None,
            name: "web-shop".to_owned(),
            image: "sample /web".to_owned(),
            state: "running".to_owned(),
            compose_project: Some("shop".to_owned()),
        };
        assert_eq!(entry, Some(expected), "case: {case}");
    }
}

/// Covers CONTAINERS-023 and CONTAINERS-052: what each state of the engine means for the glyph and for Start and Stop.
#[test]
fn state_when_asked_should_say_which_glyph_it_has_and_whether_the_container_can_be_started_or_stopped() {
    // Arrange
    let cases = [
        ("running", "container-running", false, true, false),
        ("restarting", "container-running", false, true, false),
        ("removing", "container-running", false, false, false),
        ("paused", "container-paused", false, true, false),
        ("created", "container-stopped", true, false, true),
        ("exited", "container-stopped", true, false, true),
        ("dead", "container-stopped", false, false, true),
        ("a-state-of-tomorrow", "container-stopped", false, false, false),
        ("", "container-stopped", false, false, false),
    ];

    for (state, icon, can_start, can_stop, is_stopped) in cases {
        let entry = ContainerEntry { state: state.to_owned(), ..ContainerEntry::default() };

        // Act
        let answers = (entry.icon(), entry.can_start(), entry.can_stop(), entry.is_stopped());

        // Assert
        assert_eq!(answers, (icon, can_start, can_stop, is_stopped), "state: {state:?}");
    }
}

/// Covers CONTAINERS-022 and the edge case of a container without a name.
#[test]
fn shown_name_when_the_container_has_no_name_should_be_the_first_twelve_characters_of_its_identifier() {
    // Arrange
    let named = ContainerEntry { id: container_id('c'), name: "web-shop".to_owned(), ..ContainerEntry::default() };
    let nameless = ContainerEntry { id: container_id('c'), ..ContainerEntry::default() };
    let short = ContainerEntry { id: "c1".to_owned(), ..ContainerEntry::default() };

    // Act
    let shown = [named.shown_name(), nameless.shown_name(), short.shown_name()];

    // Assert
    assert_eq!(shown, ["web-shop", "cccccccccccc", "c1"]);
}

/// Covers CONTAINERS-114: the boundary of the number of rows.
#[test]
fn read_listing_when_there_are_more_rows_than_a_list_shows_should_keep_the_first_ones_and_say_that_there_were_more() {
    for (count, has_more) in [(ROW_LIMIT - 1, false), (ROW_LIMIT, false), (ROW_LIMIT + 1, true)] {
        // Arrange
        let lines: Vec<String> = (0..count).map(|number| format!("{{\"ID\":\"{number:012x}\"}}\n")).collect();
        let output = lines.concat();

        // Act
        let listing = read_listing(output.as_bytes(), ContainerEntry::from_json).expect("the lines can be used");

        // Assert
        assert_eq!((listing.entries.len(), listing.has_more), (count.min(ROW_LIMIT), has_more), "count: {count}");
        assert_eq!(listing.entries.first().map(|entry| entry.id.as_str()), Some("000000000000"));
    }
}

/// Covers CONTAINERS-112.
#[test]
fn read_listing_when_some_lines_cannot_be_used_should_show_the_rest_and_fail_only_when_none_can() {
    // Arrange
    let good = container_line(&container_id('d'), "web-shop", "sample/web-shop:1.0", "exited", "");
    let cases = [
        ("a broken line among good ones", format!("garbage\n{good}{{\"Names\":\"nameless\"}}\n"), Ok(1)),
        ("nothing", String::new(), Ok(0)),
        ("only lines without an identifier", "{\"Names\":\"a\"}\n{\"Names\":\"b\"}\n".to_owned(), Err(EngineError::NotUnderstood)),
        ("a table for people", "CONTAINER ID   IMAGE\n".to_owned(), Err(EngineError::NotUnderstood)),
    ];

    for (case, output, expected) in cases {
        // Act
        let count = listed(&output).map(|entries| entries.len());

        // Assert
        assert_eq!(count, expected, "case: {case}");
    }
}
