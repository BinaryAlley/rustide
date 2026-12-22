//! Unit tests for reading the client's description of an image and its history (CONTAINERS-041, CONTAINERS-044, CONTAINERS-045).

use crate::{
    error::EngineError,
    fixtures::{history_line, image_description, image_id},
    image_description::{ImageDescription, parse_layers},
};

/// Returns `rows` as texts that can be compared.
fn texts(rows: &[Vec<String>]) -> Vec<Vec<&str>> {
    rows.iter().map(|row| row.iter().map(String::as_str).collect()).collect()
}

/// Covers CONTAINERS-041 and CONTAINERS-044.
#[test]
fn parse_when_the_description_is_as_the_client_prints_it_should_read_the_labels_sorted_by_name_and_keep_the_text() {
    // Arrange
    let output = image_description(&image_id('1'), &["sample/web-shop:1.0"]);

    // Act
    let description = ImageDescription::parse(output.as_bytes()).expect("the description can be read");

    // Assert
    assert_eq!(texts(&description.labels.rows), [vec!["maintainer", "sample"], vec!["version", "1.0"]]);
    let lines: Vec<&str> = description.details.rows.iter().filter_map(|row| row.first().map(String::as_str)).collect();
    assert!(lines.contains(&"      \"sample/web-shop:1.0\""), "{lines:?}");
    assert_eq!((lines.first().copied(), lines.last().copied()), (Some("["), Some("]")));
}

/// Covers CONTAINERS-112.
#[test]
fn parse_when_the_output_is_no_description_or_has_no_labels_should_say_so_or_give_none() {
    // Arrange
    let cases = [
        ("[{}]", Ok(0)),
        ("[{\"Config\":{\"Labels\":null}}]", Ok(0)),
        ("[]", Err(EngineError::NotUnderstood)),
        ("no such image", Err(EngineError::NotUnderstood)),
    ];

    for (output, expected) in cases {
        // Act
        let label_count = ImageDescription::parse(output.as_bytes()).map(|description| description.labels.rows.len());

        // Assert
        assert_eq!(label_count, expected, "output: {output:?}");
    }
}

/// Covers CONTAINERS-045: the oldest step first, numbered from 0, the command on one line.
#[test]
fn parse_layers_when_the_history_is_as_the_client_prints_it_should_number_the_steps_from_the_oldest() {
    // Arrange
    let output = [
        history_line("ENTRYPOINT [\"dotnet\" \"WebShop.dll\"]", "0B"),
        history_line("COPY /app /app # buildkit", "12.5MB"),
        history_line("/bin/sh -c #(nop) ADD file:sample in /\n  second line", "87.7MB"),
    ]
    .concat();

    // Act
    let layers = parse_layers(output.as_bytes()).expect("the history can be read");

    // Assert
    assert_eq!(
        texts(&layers.rows),
        [
            vec!["0", "/bin/sh -c #(nop) ADD file:sample in /  second line", "87.7MB"],
            vec!["1", "COPY /app /app # buildkit", "12.5MB"],
            vec!["2", "ENTRYPOINT [\"dotnet\" \"WebShop.dll\"]", "0B"],
        ]
    );
}

/// Covers CONTAINERS-112 and CONTAINERS-113.
#[test]
fn parse_layers_when_lines_are_broken_or_hostile_should_read_what_is_there_and_clean_it() {
    // Arrange
    let cases = [
        ("nothing", String::new(), Ok(Vec::new())),
        ("fields of the wrong type", "{\"CreatedBy\":7,\"Size\":null}\n".to_owned(), Ok(vec![vec!["0", "", ""]])),
        ("a hostile command", history_line("RUN \u{1b}[31mecho\t\u{202e}hi", "1\u{7}B"), Ok(vec![vec!["0", "RUN echo hi", "1B"]])),
        ("a table for people", "IMAGE   CREATED   CREATED BY\n".to_owned(), Err(EngineError::NotUnderstood)),
    ];

    for (case, output, expected) in cases {
        // Act
        let layers = parse_layers(output.as_bytes());

        // Assert
        let expected_rows = expected.map(|rows: Vec<Vec<&str>>| rows.into_iter().map(|row| row.into_iter().map(str::to_owned).collect()).collect());
        assert_eq!(layers.map(|table| table.rows), expected_rows, "case: {case}");
    }
}
