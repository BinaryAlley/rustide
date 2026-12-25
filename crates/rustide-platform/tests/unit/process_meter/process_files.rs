//! Unit tests for [`ProcessStat`] and the other readers of the files in `/proc` and `/sys`.

use std::time::Duration;

use crate::process_meter::process_files::{ProcessStat, parse_available_memory, parse_boot_time, parse_private_bytes, parse_processor_list, parse_stat};

/// A file `/proc/<number>/stat`, with a program name that tries to look like the fields behind it.
const STAT: &str = "4242 (a) S 1 (b) R 1 4242 4242 0 -1 4194304 1500 0 3 0 250 40 0 0 20 0 12 0 987654 274877906944 9000 18446744073709551615 1 1 0 0 0 0";

#[test]
fn parse_stat_when_the_name_has_parentheses_should_read_the_fields_behind_it() {
    // Act
    let stat = parse_stat(STAT.as_bytes());

    // Assert
    assert_eq!(stat, Some(ProcessStat { has_ended: false, parent: 1, processor_ticks: 290, start_ticks: 987_654 }));
}

#[test]
fn parse_stat_when_the_process_waits_only_to_be_asked_how_it_ended_should_say_that_it_has() {
    // Arrange
    let zombie = STAT.replace(") R 1", ") Z 1");

    // Act
    let stat = parse_stat(zombie.as_bytes());

    // Assert
    assert_eq!(stat.map(|found| found.has_ended), Some(true));
}

#[test]
fn parse_stat_when_the_file_makes_no_sense_should_return_none() {
    // Arrange
    let cases: [(&str, &[u8]); 5] = [
        ("empty", b""),
        ("no name", b"4242 S 1 2 3"),
        ("cut off", b"4242 (a) S 1 4242 4242 0 -1"),
        ("not UTF-8", b"4242 (a) S \xFF\xFE"),
        ("words in the place of numbers", b"1 (a) S a b c d e f g h i j k l m n o p q r s t u v"),
    ];

    for (case, bytes) in cases {
        // Act
        let stat = parse_stat(bytes);

        // Assert
        assert_eq!(stat, None, "case: {case}");
    }
}

/// Covers DIAGTOOLS-112.
#[test]
fn parse_private_bytes_when_memory_is_swapped_out_should_count_it() {
    // Arrange
    let status = b"Name:\tshop\nVmRSS:\t  9000 kB\nRssAnon:\t    5000 kB\nRssFile:\t    4000 kB\nVmSwap:\t      24 kB\n";

    // Act
    let bytes = parse_private_bytes(status);

    // Assert
    assert_eq!(bytes, Some(5_024 * 1_024));
}

#[test]
fn parse_private_bytes_when_there_is_no_usable_number_should_return_none() {
    // Arrange
    let cases: [(&str, &[u8]); 3] =
        [("empty", b""), ("no number", b"RssAnon:\tmany kB\n"), ("a number past what fits", b"RssAnon:\t18446744073709551615 kB\n")];

    for (case, status) in cases {
        // Act
        let bytes = parse_private_bytes(status);

        // Assert
        assert_eq!(bytes, None, "case: {case}");
    }
}

#[test]
fn parse_processor_list_when_called_should_count_the_processors() {
    // Arrange
    let cases = [("0\n", Some(1)), ("0-15\n", Some(16)), ("0-3,8,10-11\n", Some(7)), ("", None), ("3-1", None), ("0-4294967295", None), ("x", None)];

    for (list, expected) in cases {
        // Act
        let count = parse_processor_list(list);

        // Assert
        assert_eq!(count, expected, "list: {list:?}");
    }
}

#[test]
fn parse_boot_time_when_called_should_read_the_line_with_that_name() {
    // Arrange
    let cases: [(&str, &[u8], Option<Duration>); 5] = [
        ("whole file", b"cpu  1 2 3\nctxt 9\nbtime 1700000000\nprocesses 5\n", Some(Duration::from_secs(1_700_000_000))),
        ("no such line", b"cpu  1 2 3\n", None),
        ("another name", b"xbtime 17\nbtimes 18\n", None),
        ("no number", b"btime soon\n", None),
        ("not UTF-8", b"btime \xFF\n", None),
    ];

    for (case, contents, expected) in cases {
        // Act
        let time = parse_boot_time(contents);

        // Assert
        assert_eq!(time, expected, "case: {case}");
    }
}

#[test]
fn parse_available_memory_when_called_should_read_the_line_with_that_name() {
    // Arrange
    let cases: [(&str, &[u8], Option<u64>); 5] = [
        ("whole file", b"MemTotal:  900 kB\nMemFree:  100 kB\nMemAvailable:   400 kB\n", Some(400 * 1_024)),
        ("no such line", b"MemTotal:  900 kB\nMemFree:  100 kB\n", None),
        ("no number", b"MemAvailable: much kB\n", None),
        ("too large", b"MemAvailable: 18446744073709551615 kB\n", None),
        ("empty", b"", None),
    ];

    for (case, contents, expected) in cases {
        // Act
        let bytes = parse_available_memory(contents);

        // Assert
        assert_eq!(bytes, expected, "case: {case}");
    }
}
