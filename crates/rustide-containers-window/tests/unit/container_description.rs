//! Unit tests for reading the client's description of a container (CONTAINERS-040 to CONTAINERS-044).

use serde_json::json;

use crate::{
    container_description::ContainerDescription,
    error::EngineError,
    fixtures::{container_description, container_id},
    listing::ROW_LIMIT,
};

/// Returns `rows` as texts that can be compared.
fn texts(rows: &[Vec<String>]) -> Vec<Vec<&str>> {
    rows.iter().map(|row| row.iter().map(String::as_str).collect()).collect()
}

/// Covers CONTAINERS-040 to CONTAINERS-043.
#[test]
fn parse_when_the_description_is_as_the_client_prints_it_should_read_the_environment_the_labels_the_ports_and_the_volumes() {
    // Arrange
    let output = container_description(&container_id('a'));

    // Act
    let description = ContainerDescription::parse(output.as_bytes()).expect("the description can be read");

    // Assert
    assert_eq!(texts(&description.environment.rows), [vec!["SHOP_NAME", "Sample Shop"], vec!["SHOP_KEY", "sample-secret"], vec!["EMPTY", ""]]);
    assert_eq!(texts(&description.labels.rows), [vec!["com.docker.compose.project", "shop"], vec!["maintainer", "sample"]]);
    assert_eq!(texts(&description.ports.rows), [vec!["80", "8080", "0.0.0.0", "tcp"], vec!["443", "", "", "tcp"]]);
    assert_eq!(
        texts(&description.volumes.rows),
        [vec!["Volume", "shop-data", "/data", "Read write", "local"], vec!["Bind", "/home/sample/settings", "/settings", "Read only", ""],]
    );
}

/// Covers CONTAINERS-044: the text of Details is what the client printed, indented by two spaces.
#[test]
fn parse_when_the_description_is_as_the_client_prints_it_should_keep_its_text_for_details() {
    // Arrange
    let id = container_id('a');
    let output = container_description(&id);

    // Act
    let description = ContainerDescription::parse(output.as_bytes()).expect("the description can be read");

    // Assert
    let lines: Vec<&str> = description.details.rows.iter().filter_map(|row| row.first().map(String::as_str)).collect();
    assert_eq!(lines.first().copied(), Some("["));
    assert_eq!(lines.get(1).copied(), Some("  {"));
    assert!(lines.contains(&format!("    \"Id\": \"{id}\",").as_str()), "{lines:?}");
    assert!(lines.contains(&"        \"SHOP_KEY=sample-secret\","), "{lines:?}");
    assert_eq!(lines.last().copied(), Some("]"));
}

/// Covers CONTAINERS-112: fields of the wrong type count as absent, and what is absent gives empty tables.
#[test]
fn parse_when_fields_are_missing_or_of_another_type_should_read_what_is_there() {
    // Arrange
    let cases = [
        ("an empty object", json!([{}])),
        ("fields of the wrong type", json!([{ "Config": { "Env": "A=1", "Labels": ["x"] }, "NetworkSettings": { "Ports": [80] }, "Mounts": { "a": 1 } }])),
        (
            "entries of the wrong type",
            json!([{ "Config": { "Env": [1, null], "Labels": { "a": 1 } }, "NetworkSettings": { "Ports": { "80/tcp": "x" } }, "Mounts": [7] }]),
        ),
        ("the object without the list around it", json!({ "Config": null, "Mounts": null })),
    ];

    for (case, output) in cases {
        // Act
        let description = ContainerDescription::parse(output.to_string().as_bytes()).expect("the description can be read");

        // Assert
        let is_bare_port = description.ports.rows == [vec!["80".to_owned(), String::new(), String::new(), "tcp".to_owned()]];
        assert!(description.environment.rows.is_empty() && description.volumes.rows.is_empty(), "case: {case}");
        assert!(description.labels.rows.is_empty(), "case: {case}");
        assert!(description.ports.rows.is_empty() || is_bare_port, "case: {case}");
        assert!(!description.details.rows.is_empty(), "case: {case}");
    }
}

/// Covers CONTAINERS-042 and CONTAINERS-043: several mappings of one port, a port without a protocol, and the types of mounts.
#[test]
fn parse_when_ports_and_mounts_vary_should_give_a_row_for_each() {
    // Arrange
    let output = json!([{
        "NetworkSettings": { "Ports": {
            "8080/udp": [{ "HostIp": "0.0.0.0", "HostPort": "9000" }, { "HostIp": "::", "HostPort": "9000" }],
            "53": [],
            "9/tcp": [{ "HostIp": 1 }],
        } },
        "Mounts": [
            { "Type": "tmpfs", "Destination": "/run" },
            { "Type": "", "Source": "/src", "Destination": "/dst", "RW": "yes" },
            { "Type": "npipe", "Name": "", "Source": "pipe", "Destination": "pipe", "RW": true },
        ],
    }]);

    // Act
    let description = ContainerDescription::parse(output.to_string().as_bytes()).expect("the description can be read");

    // Assert
    assert_eq!(
        texts(&description.ports.rows),
        [vec!["9", "", "", "tcp"], vec!["53", "", "", ""], vec!["8080", "9000", "0.0.0.0", "udp"], vec!["8080", "9000", "::", "udp"]]
    );
    assert_eq!(
        texts(&description.volumes.rows),
        [vec!["Tmpfs", "", "/run", "", ""], vec!["", "/src", "/dst", "", ""], vec!["Npipe", "pipe", "pipe", "Read write", ""]]
    );
}

/// Covers CONTAINERS-113: every text is cleaned.
#[test]
fn parse_when_texts_are_hostile_should_clean_them() {
    // Arrange
    let output = json!([{
        "Config": { "Env": ["NA\u{1b}[31mME=va\u{202e}lue\nnext", "=odd"], "Labels": { "la\tbel": "\u{7}value" } },
        "Mounts": [{ "Type": "bind\u{1b}[0m", "Source": "/src\r\n", "Destination": "/dst", "RW": false, "Driver": "\u{9b}1mlocal" }],
    }]);

    // Act
    let description = ContainerDescription::parse(output.to_string().as_bytes()).expect("the description can be read");

    // Assert
    assert_eq!(texts(&description.environment.rows), [vec!["NAME", "valuenext"], vec!["", "odd"]]);
    assert_eq!(texts(&description.labels.rows), [vec!["la bel", "value"]]);
    assert_eq!(texts(&description.volumes.rows), [vec!["Bind", "/src", "/dst", "Read only", "local"]]);
    assert!(description.details.rows.iter().flatten().all(|line| !line.contains(['\u{1b}', '\u{202e}', '\u{7}', '\u{9b}'])));
}

/// Covers CONTAINERS-112 and CONTAINERS-016.
#[test]
fn parse_when_the_output_is_no_description_should_say_that_it_was_not_understood() {
    for output in ["", "[]", "[7]", "\"text\"", "Error: no such container", "[{\"Config\":", &format!("{}{}", "[".repeat(70), "]".repeat(70))] {
        // Act
        let description = ContainerDescription::parse(output.as_bytes());

        // Assert
        assert_eq!(description.err(), Some(EngineError::NotUnderstood), "output: {output:?}");
    }
}

/// Covers CONTAINERS-114: a table of a detail tab has at most 10,000 rows.
#[test]
fn parse_when_there_are_more_rows_than_a_table_shows_should_keep_the_first_ones_and_say_that_there_were_more() {
    // Arrange
    let variables: Vec<String> = (0..=ROW_LIMIT).map(|number| format!("V{number}=x")).collect();
    let output = json!([{ "Config": { "Env": variables } }]);

    // Act
    let description = ContainerDescription::parse(output.to_string().as_bytes()).expect("the description can be read");

    // Assert
    assert_eq!((description.environment.rows.len(), description.environment.has_more), (ROW_LIMIT, true));
    assert_eq!((description.details.rows.len(), description.details.has_more), (ROW_LIMIT, true));
    assert!(!description.labels.has_more);
}
