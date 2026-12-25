//! Hostile-input tests for [`rustide_workspace::SolutionFile`], [`rustide_workspace::LanguageHostClient`], [`rustide_workspace::NavigationHistory`],
//! [`rustide_workspace::SearchQuery`], [`rustide_workspace::SettingsFile`] and [`rustide_workspace::DebugSession`]: solution files, host output, places,
//! search texts, settings files and debugger events that no well-behaved tool, editor or user produces.

use std::{
    collections::BTreeMap,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_debug_adapter::{DebugAdapterEvent, DebuggedThreadId, LaunchRequest, OutputCategory, PauseReason, fixtures::FakeDebugAdapter};
use rustide_host_protocol::{ClassifyOutcome, ClassifyRequest, ClassifyResponse, MessageFromHost, MessageToHost, PROTOCOL_VERSION, Utf16Offset};
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_workspace::{
    DebugSession, DebugSessionEnd, DebugSessionEvent, DebugSessionState, EntryPlace, ErrorList, ErrorListEntry, LanguageHostEvent, NavigationHistory,
    NavigationPlace, OutputEntry, OutputLimits, OutputText, SearchQuery, SearchedTree, SettingsFile, SettingsFileError, Severity, SolutionFile, SourcePosition,
    WorkspaceError,
    fixtures::{FakeLanguageHost, SampleSolutionLoad},
};
use serde_json::{Map, Value, json};

#[test]
fn parse_when_slnx_is_hostile_should_return_an_error_or_a_defined_result_without_panicking() {
    // Arrange
    let deep_folder = format!("<Solution><Folder Name=\"{}\"><Project Path=\"a.csproj\" /></Folder></Solution>", "/f".repeat(1_000));
    let long_name = format!("<Solution><Project Path=\"{}.csproj\" /></Solution>", "a".repeat(1_048_576));
    let deep_elements = format!("<Solution>{}{}</Solution>", "<x>".repeat(1_000), "</x>".repeat(1_000));
    let cases = [
        ("empty", String::new()),
        ("truncated element", "<Solution><Project Path=\"a".to_owned()),
        ("truncated document", "<Solution><Folder Name=\"/a/\">".to_owned()),
        ("NUL character", "<Solution>\0</Solution>".to_owned()),
        ("path escaping the folder", "<Solution><Project Path=\"../../../outside.csproj\" /></Solution>".to_owned()),
        ("duplicate attributes", "<Solution><Project Path=\"a.csproj\" Path=\"b.csproj\" /></Solution>".to_owned()),
        ("unknown elements", "<Solution><Unknown><Deeper /></Unknown></Solution>".to_owned()),
        ("1,000 folder levels", deep_folder),
        ("1,000 element levels", deep_elements),
        ("1 MB project name", long_name),
        ("mixed line endings", "<Solution>\r\n<Project Path=\"a.csproj\" />\r</Solution>\n".to_owned()),
    ];

    for (case, text) in cases {
        // Act
        let result = SolutionFile::parse(Path::new("/solutions/Hostile.slnx"), &text);

        // Assert
        if let Ok(solution) = result {
            assert!(solution.project_paths().len() <= 2, "case: {case}");
        }
    }
}

#[test]
fn parse_when_sln_is_hostile_should_return_an_error_or_a_defined_result_without_panicking() {
    // Arrange
    let mut many_levels = String::new();
    let mut nesting = String::new();
    for level in 0..1_000 {
        write!(many_levels, "Project(\"{{2150E333-8FDC-42A3-9474-1A3956D46DE8}}\") = \"f{level}\", \"f{level}\", \"{{{level}}}\"\nEndProject\n")
            .expect("writing to a string cannot fail");
        if level > 0 {
            writeln!(nesting, "\t\t{{{level}}} = {{{}}}", level - 1).expect("writing to a string cannot fail");
        }
    }
    let deep = format!("{many_levels}Global\n\tGlobalSection(NestedProjects) = preSolution\n{nesting}\tEndGlobalSection\nEndGlobal\n");
    let cases = [
        ("empty", String::new()),
        ("only a header", "Microsoft Visual Studio Solution File, Format Version 12.00\n".to_owned()),
        ("unterminated project", "Project(\"{X}\") = \"a\", \"a.csproj\", \"{1}\"\n".to_owned()),
        ("NUL characters", "Project(\"{X}\") = \"a\0\", \"a\0.csproj\", \"{1}\"\nEndProject\n".to_owned()),
        ("nesting outside any section", "{1} = {2}\n".to_owned()),
        ("1,000 nested solution folders", deep),
        ("CR only line endings", "Project(\"{X}\") = \"a\", \"a.csproj\", \"{1}\"\rEndProject\r".to_owned()),
    ];

    for (case, text) in cases {
        // Act
        let result = SolutionFile::parse(Path::new("/solutions/Hostile.sln"), &text);

        // Assert
        if let Ok(solution) = result {
            assert!(solution.project_paths().len() <= 1, "case: {case}");
        }
    }
}

#[test]
fn read_when_bytes_are_not_utf8_should_read_them_lossily() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Hostile.slnx");
    fs::write(&path, b"<Solution><Project Path=\"\xFF\xFE.csproj\" /></Solution>").expect("the file can be written");

    // Act
    let result = SolutionFile::read(&path);

    // Assert
    let solution = result.expect("invalid UTF-8 is replaced, not rejected");
    assert_eq!(solution.project_paths().len(), 1);
}

#[test]
fn request_when_host_output_breaks_the_protocol_should_fail_with_host_failed_and_send_stopped() {
    // Arrange
    let ready = format!("{{\"type\":\"hostReadyNotification\",\"body\":{{\"protocolVersion\":{PROTOCOL_VERSION}}}}}\n");
    let cases: [(&str, Vec<u8>); 6] = [
        (
            "a response before the ready notification",
            b"{\"type\":\"classifyResponse\",\"body\":{\"requestId\":1,\"outcome\":{\"kind\":\"cancelled\"}}}\n".to_vec(),
        ),
        ("a line that is not JSON", format!("{ready}not json\n").into_bytes()),
        (
            "a message with an unknown field",
            format!("{ready}{{\"type\":\"classifyResponse\",\"body\":{{\"requestId\":1,\"outcome\":{{\"kind\":\"cancelled\"}},\"extra\":1}}}}\n").into_bytes(),
        ),
        ("a message of an unknown type", format!("{ready}{{\"type\":\"guessedNotification\",\"body\":{{}}}}\n").into_bytes()),
        ("bytes that are not UTF-8", [ready.as_bytes(), &[0xFF, 0xFE, 0x00, b'\n']].concat()),
        ("a NUL character", format!("{ready}\0\n").into_bytes()),
    ];

    for (case, output) in cases {
        let fake_host = FakeLanguageHost::default();
        let client = fake_host.client();
        let events = client.events();
        let pending = client.request(|request_id| {
            MessageToHost::ClassifyRequest(ClassifyRequest {
                request_id,
                path: "C:/a.cs".to_owned(),
                version: 1,
                start: Utf16Offset::new(0),
                end: Utf16Offset::new(0),
                colorize_regular_expressions: true,
                colorize_json: true,
            })
        });
        let mut host = fake_host.next_start().expect("the first message starts a host");
        host.send_bytes(&output).expect("the client reads the host's output");

        // Act
        let result = fake_host.wait_for(pending);

        // Assert
        assert!(matches!(result, Some(Err(WorkspaceError::HostFailed { .. }))), "case: {case}, unexpected result: {result:?}");
        assert!(matches!(fake_host.next_stop(&events), Some(LanguageHostEvent::Stopped { .. })), "case: {case}");
        drop(host);
    }
}

#[test]
fn request_when_host_exits_in_the_middle_of_a_message_should_fail_with_host_failed_and_send_stopped() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let pending = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(0),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client sends the request");
    host.send_bytes(b"{\"type\":\"classifyRes").expect("the client reads the host's output");
    host.exit();

    // Act
    let result = fake_host.wait_for(pending);

    // Assert
    assert!(matches!(result, Some(Err(WorkspaceError::HostFailed { .. }))), "unexpected result: {result:?}");
    assert!(matches!(fake_host.next_stop(&events), Some(LanguageHostEvent::Stopped { .. })));
}

#[test]
fn request_when_a_cancelled_request_is_answered_late_should_still_match_later_responses() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let cancelled = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(1),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let cancelled_request_id = cancelled.request_id();
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client sends the request");
    drop(cancelled);
    host.receive().expect("the client cancels the request");
    let later = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 2,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(1),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    host.receive().expect("the client sends the later request");
    let later_response = ClassifyResponse { request_id: later.request_id(), outcome: ClassifyOutcome::Failed { message: "later".to_owned() } };
    host.send(&MessageFromHost::ClassifyResponse(ClassifyResponse { request_id: cancelled_request_id, outcome: ClassifyOutcome::Cancelled }))
        .expect("the client reads the host's messages");
    host.send(&MessageFromHost::ClassifyResponse(later_response.clone())).expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(later);

    // Assert
    assert_eq!(result, Some(Ok(MessageFromHost::ClassifyResponse(later_response))));
}

#[test]
fn request_when_response_carries_a_one_megabyte_message_should_resolve_with_it() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let pending = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(1),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client sends the request");
    let response = ClassifyResponse { request_id: pending.request_id(), outcome: ClassifyOutcome::Failed { message: "é".repeat(524_288) } };
    host.send(&MessageFromHost::ClassifyResponse(response.clone())).expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(pending);

    // Assert
    assert_eq!(result, Some(Ok(MessageFromHost::ClassifyResponse(response))));
}

/// Covers NAVHIST-012: a place whose column no longer fits its line, because the line changed after the place was
/// recorded or an editor reported a column inside a character, still gets a row.
#[test]
fn row_text_when_the_column_does_not_fit_the_line_should_return_a_row_without_panicking() {
    // Arrange
    let cases = [
        ("past the end of the line", 40, "    int x;", Some("Notes.cs: Line: 4")),
        ("at the maximum", usize::MAX, "    int x;", Some("Notes.cs: Line: 4")),
        ("inside a two-byte character", 1, "\u{e9}t\u{e9}", None),
        ("inside a four-byte character", 2, "\u{1d11e}x", None),
        ("in a line with NUL characters", 1, "a\0b", None),
    ];

    for (case, column, line_text, expected) in cases {
        let place =
            NavigationPlace::Document { path: PathBuf::from("C:/code/Notes.cs"), position: TextPosition::new(LineIndex::new(3), ByteOffset::new(column)) };

        // Act
        let text = place.row_text("Notes.cs", line_text);

        // Assert
        assert!(text.starts_with("Notes.cs: "), "case: {case}: {text:?}");
        if let Some(expected) = expected {
            assert_eq!(text, expected, "case: {case}");
        }
    }
}

/// Covers NAVHIST-023: edits whose positions no well-behaved editor reports leave the history usable.
#[test]
fn map_through_edit_when_the_positions_are_hostile_should_keep_every_place_without_panicking() {
    // Arrange
    let at = |line: usize, column: usize| TextPosition::new(LineIndex::new(line), ByteOffset::new(column));
    let cases = [
        ("an inverted range", at(9, 0)..at(2, 0), at(2, 0)),
        ("positions at the maximum", at(usize::MAX, usize::MAX)..at(usize::MAX, usize::MAX), at(usize::MAX, usize::MAX)),
        ("deleting from the start to the maximum", at(0, 0)..at(usize::MAX, usize::MAX), at(0, 0)),
        ("inserting the maximum number of lines", at(0, 0)..at(0, 0), at(usize::MAX, 0)),
    ];

    for (case, replaced, new_end) in cases {
        let mut history = NavigationHistory::new();
        history.record_jump(None, NavigationPlace::Document { path: PathBuf::from("C:/code/Notes.cs"), position: at(5, 3) });
        history.record_jump(None, NavigationPlace::Document { path: PathBuf::from("C:/code/Other.cs"), position: at(5, 3) });

        // Act
        history.map_through_edit(Path::new("C:/code/Notes.cs"), replaced, new_end);

        // Assert
        assert_eq!(history.places().len(), 2, "case: {case}");
        assert_eq!(history.current_index(), Some(1), "case: {case}");
        assert_eq!(history.places().get(1), Some(&NavigationPlace::Document { path: PathBuf::from("C:/code/Other.cs"), position: at(5, 3) }), "case: {case}");
    }
}

#[test]
fn snapshot_when_entries_and_edits_have_hostile_places_should_keep_every_entry_without_panicking() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let position = |line: u32, offset: u32| SourcePosition { line: line.saturating_add(1), column: Some(offset.saturating_add(1)) };
    let nowhere = SourcePosition { line: 0, column: Some(0) };
    let last_line = SourcePosition { line: u32::MAX, column: None };
    let edits = [
        (position(0, 0)..position(0, 0), position(u32::MAX, u32::MAX)),
        (position(u32::MAX, u32::MAX)..position(u32::MAX, u32::MAX), position(0, 0)),
        (position(0, 0)..position(u32::MAX, u32::MAX), position(0, 0)),
        (position(9, 9)..position(1, 1), position(5, 5)),
        (nowhere..nowhere, last_line),
        (last_line..last_line, nowhere),
        (nowhere..last_line, nowhere),
    ];
    let lines = [0, 1, u32::MAX];
    let mut list = ErrorList::new();
    for line in lines {
        for column in [None, Some(0), Some(1), Some(u32::MAX)] {
            let place =
                EntryPlace { path: path.to_path_buf(), start: Some(SourcePosition { line, column }), end: Some(SourcePosition { line: 0, column: Some(0) }) };
            let entry = ErrorListEntry {
                severity: Severity::Error,
                code: Some("\u{202e}\0".to_owned()),
                description: format!("{line} {column:?} {}", "x".repeat(1_000)),
                project: None,
                place: Some(place),
                tool: Some(String::new()),
                help_address: Some("javascript:alert(1)".to_owned()),
            };
            list.add("Build", entry);
        }
    }

    for (replaced, new_end) in edits {
        // Act
        list.map_through_edit(path, replaced, new_end);

        // Assert
        assert_eq!(list.snapshot().entries().len(), lines.len() * 4);
    }
}

/// Covers OUTPUT-045: a sequence that never ends, or that is cut at any place, takes no text with it but its own.
#[test]
fn append_when_terminal_sequences_are_broken_should_keep_the_lines_around_them() {
    // Arrange
    let sequences = ["\u{1b}", "\u{1b}[", "\u{1b}[31", "\u{1b}[31;", "\u{1b}]", "\u{1b}]0;title", "\u{1b}]8;;https://example.com\u{1b}", "\u{9b}31"];
    let many = "\u{1b}[".repeat(500_000);

    for sequence in sequences.into_iter().chain([many.as_str()]) {
        let output = OutputText::new(OutputLimits::default());

        // Act
        output.append(["before", sequence, "after"].map(|text| OutputEntry { text: text.to_owned(), project_number: None, message: None }));

        // Assert
        let snapshot = output.snapshot();
        let lines: Vec<_> = [0, 2].into_iter().filter_map(|index| snapshot.line(index)).map(|line| line.text.to_owned()).collect();
        assert_eq!((snapshot.line_count(), lines), (3, vec!["before".to_owned(), "after".to_owned()]));
    }
}

/// Covers SESEARCH-035, SESEARCH-038 and the edge case of very long text: whatever is typed or pasted is searched as it is.
#[test]
fn find_in_when_text_is_hostile_should_give_a_defined_result_without_panicking() {
    // Arrange
    const MEGABYTE: usize = 1_048_576;
    let long_name = "a".repeat(MEGABYTE);
    let names = ["Customer.cs", "\u{130}\u{130}i.txt", "e\u{301}.txt", "\"\"\".txt", "", long_name.as_str()];
    let cases = [
        ("1 MB", "a".repeat(MEGABYTE), vec![long_name.as_str()]),
        ("1 MB that no name has", "b".repeat(MEGABYTE), vec![]),
        ("1 MB of capital letters", "AB".repeat(MEGABYTE / 2), vec![]),
        ("50,000 words", "a b ".repeat(50_000), vec![]),
        ("a word many times", "customer ".repeat(1_000), vec!["Customer.cs"]),
        ("one quote", "\"".to_owned(), vec!["\"\"\".txt"]),
        ("three quotes", "\"\"\"".to_owned(), vec!["\"\"\".txt"]),
        ("a NUL", "cust\0omer".to_owned(), vec![]),
        ("only control characters", "\0\u{1}\u{7f}".to_owned(), vec![]),
        ("a byte-order mark", "\u{feff}customer".to_owned(), vec![]),
        ("line breaks between words", "customer\r\n.cs".to_owned(), vec!["Customer.cs"]),
        ("a line break inside a path", "models\ncustomer".to_owned(), vec![]),
        ("an accent on its own", "\u{301}".to_owned(), vec!["e\u{301}.txt"]),
    ];

    for (case, text, expected) in cases {
        let query = SearchQuery::parse(&text).expect("the text is not only white space");

        // Act
        let found: Vec<(&str, _)> = names.into_iter().filter_map(|name| query.find_in(name).map(|ranges| (name, ranges))).collect();

        // Assert
        let found_names: Vec<&str> = found.iter().map(|(name, _)| *name).collect();
        assert!(found_names == expected, "case: {case}: {} names match", found_names.len());
        let are_whole_characters = found.iter().all(|(name, ranges)| ranges.iter().all(|range| name.get(range.start.get()..range.end.get()).is_some()));
        assert!(are_whole_characters, "case: {case}");
    }
}

/// Covers SESEARCH-038: what an empty pair of quotes finds is not specified; it neither panics nor highlights parts of characters.
#[test]
fn find_in_when_text_is_made_of_quotes_only_should_highlight_whole_characters() {
    // Arrange
    let texts = ["\"\"", "\"\" \"\"", "\" \"", "\"\t\" customer"];

    for text in texts {
        let query = SearchQuery::parse(text).expect("quotes are not white space");

        // Act
        let found = query.find_in("\u{e9}Customer \"\".cs");

        // Assert
        let ranges = found.unwrap_or_default();
        assert!(ranges.iter().all(|range| "\u{e9}Customer \"\".cs".get(range.start.get()..range.end.get()).is_some()), "{text}: {ranges:?}");
    }
}

#[test]
fn advance_when_a_match_is_1000_folders_deep_should_show_every_folder_above_it() {
    // Arrange
    let file = format!("{}Customer.cs", "deep/".repeat(1_000));
    let tree = SampleSolutionLoad::new().tree_with_files("Sample.Library", &[file.as_str()]);
    let query = SearchQuery::parse("customer.cs").expect("the text is not only white space");
    let node_count = tree.node_count();
    let mut searched = SearchedTree::new(Arc::new(tree), query);

    // Act
    searched.advance(node_count);

    // Assert
    let mut depth = 0;
    let mut node_id = searched.tree().root();
    while let [child] = searched.children(node_id) {
        node_id = *child;
        depth += 1;
    }
    assert_eq!((depth, searched.match_count()), (1_002, 1), "the project, the folders and the file");
    assert_eq!(searched.first_match(), Some(node_id));
}

#[test]
fn read_when_the_settings_file_is_not_an_object_should_keep_it_aside_byte_for_byte() {
    // Arrange
    let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("{\"explorer.is-on\": true}".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let cases: [(&str, Vec<u8>); 12] = [
        ("an array", b"[true]".to_vec()),
        ("a number", b"1".to_vec()),
        ("null", b"null".to_vec()),
        ("NUL characters", vec![0; 4_096]),
        ("invalid UTF-8 in a name", b"{\"explorer.\xFF\": true}".to_vec()),
        ("invalid UTF-8 in a value", b"{\"explorer.name\": \"\xC3\x28\"}".to_vec()),
        ("cut off inside a character", b"{\"explorer.name\": \"\xE2\x82".to_vec()),
        ("UTF-16", utf16),
        ("cut off after a name", b"{\"explorer.is-on\"".to_vec()),
        ("cut off after a value", b"{\"explorer.is-on\": true".to_vec()),
        ("two objects", b"{\"explorer.is-on\": true}{\"explorer.is-on\": false}".to_vec()),
        ("100,000 levels that never end", b"{\"a\":".repeat(100_000)),
    ];

    for (case, bytes) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = SettingsFile::new(folder.path());
        fs::write(file.path(), &bytes).expect("the file can be written");

        // Act
        let read = file.read();

        // Assert
        assert!(matches!(read, Err(SettingsFileError::Broken { .. })), "case: {case}: {:?}", read.map(|values| values.len()));
        assert!(fs::read(folder.path().join("settings.broken.json")).is_ok_and(|kept| kept == bytes), "case: {case}: it is kept as it was");
        assert!(!file.path().exists(), "case: {case}");
    }
}

/// Whether these are understood or kept aside is open, but a setting in them is either read or still in the file that was kept.
#[test]
fn read_when_the_settings_file_is_odd_should_read_it_or_keep_it_aside_and_lose_nothing() {
    // Arrange
    let deep = format!("{{\"unknown.deep\": {}{}, \"explorer.is-on\": true}}", "[".repeat(1_000), "]".repeat(1_000));
    let cases = [
        ("a byte order mark", "\u{feff}{\"explorer.is-on\": true}".to_owned()),
        ("a name twice", "{\"explorer.is-on\": true, \"explorer.is-on\": true}".to_owned()),
        ("1,000 levels", deep),
        ("a comma at the end", "{\"explorer.is-on\": true,}".to_owned()),
        ("a comment", "{\"explorer.is-on\": true} // mine".to_owned()),
        ("CR line endings", "{\r\"explorer.is-on\": true\r}\r".to_owned()),
    ];

    for (case, text) in cases {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = SettingsFile::new(folder.path());
        fs::write(file.path(), &text).expect("the file can be written");

        // Act
        let read = file.read();

        // Assert
        let kept = fs::read_to_string(folder.path().join("settings.broken.json")).ok();
        match read {
            Ok(values) => assert_eq!((values.get("explorer.is-on"), kept), (Some(&json!(true)), None), "case: {case}"),
            Err(SettingsFileError::Broken { .. }) => assert_eq!(kept, Some(text), "case: {case}"),
            Err(error) => panic!("case: {case}: {error}"),
        }
    }
}

#[test]
fn write_when_the_settings_file_is_huge_should_change_one_name_and_keep_every_other() {
    // Arrange
    const NAME_COUNT: usize = 100_000;
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    let mut before: Map<String, Value> = (0..NAME_COUNT).map(|index| (format!("unknown.number-{index}"), json!(index))).collect();
    before.insert("unknown.text".to_owned(), json!("\u{1f600}\"\\\0".repeat(150_000)));
    before.insert("n".repeat(1_048_576), json!(null));
    fs::write(file.path(), Value::Object(before.clone()).to_string()).expect("the file can be written");
    let changes: Map<String, Value> = [("explorer.is-on".to_owned(), json!(true))].into_iter().collect();

    // Act
    let written = file.write(&changes);

    // Assert
    before.extend(changes);
    assert_eq!(written, Ok(()));
    assert!(file.read() == Ok(before), "every other name is as it was");
}

#[test]
fn write_when_the_settings_file_is_empty_should_start_with_the_changes() {
    for text in ["", " \r\n\t"] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = SettingsFile::new(folder.path());
        fs::write(file.path(), text).expect("the file can be written");
        let changes: Map<String, Value> = [("explorer.is-on".to_owned(), json!(true))].into_iter().collect();

        // Act
        let written = file.write(&changes);

        // Assert
        assert_eq!(written, Ok(()), "{text:?}");
        assert_eq!(file.read(), Ok(changes), "{text:?}");
    }
}

/// Covers DEBUGRUN-026 and AGENTS.md rule 30: a debugger that reports what cannot be, in an order that cannot be, leaves the session in a state that the
/// debugger did report, asks the debugger for nothing but the frames after each pause, and never panics; one megabyte without an end of line is kept
/// until the session ends.
#[test]
fn handle_event_when_the_debugger_reports_what_cannot_be_should_stay_in_a_reported_state_without_panicking() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let launch = LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    let (mut session, first_step) = DebugSession::start(fake_adapter.client(), launch);
    let thread_id = DebuggedThreadId::new(i64::MIN);
    let long_line = "x".repeat(1_048_576);
    let hostile = [
        DebugAdapterEvent::Resumed { thread_id: None },
        DebugAdapterEvent::ThreadExited { thread_id },
        DebugAdapterEvent::Exited { exit_code: i64::MIN },
        DebugAdapterEvent::Output { category: OutputCategory::StandardOutput, text: long_line.clone() },
        DebugAdapterEvent::Output { category: OutputCategory::Debugger, text: String::new() },
        DebugAdapterEvent::ModuleLoaded { id: String::new(), name: String::new(), path: "\u{0}".to_owned(), symbol_status: None },
        DebugAdapterEvent::Paused {
            reason: PauseReason::Exception,
            thread_id: Some(thread_id),
            text: Some("\u{202e}".to_owned()),
            are_all_threads_paused: false,
        },
        DebugAdapterEvent::Paused { reason: PauseReason::Entry, thread_id: None, text: None, are_all_threads_paused: false },
        DebugAdapterEvent::ProcessStarted { name: String::new(), process_id: None },
        DebugAdapterEvent::Initialized,
        DebugAdapterEvent::Initialized,
    ];

    // Act
    let mut asked = first_step.pending.len();
    let mut events = Vec::new();
    for event in hostile {
        let step = session.handle_event(event);
        asked = asked.saturating_add(step.pending.len());
        events.extend(step.events);
    }
    let while_hostile = session.state().clone();
    let pause_count = session.pause_count();
    events.extend(session.handle_event(DebugAdapterEvent::Terminated).events);

    // Assert
    assert_eq!(asked, 4, "the opening of the conversation was asked, the frames after each of the two pauses, and the exception of the first");
    assert_eq!(while_hostile, DebugSessionState::Paused { reason: PauseReason::Entry, thread_id: None, text: None });
    assert_eq!(pause_count, 2);
    assert_eq!(session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(i64::MIN) }));
    assert!(events.contains(&DebugSessionEvent::Output { category: OutputCategory::StandardOutput, text: long_line }), "the long line is handed on at the end");
}
