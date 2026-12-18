//! Hostile-input tests for [`rustide_workspace::SolutionFile`], [`rustide_workspace::LanguageHostClient`], [`rustide_workspace::NavigationHistory`] and
//! [`rustide_workspace::SearchQuery`]: solution files, host output, places and search texts that no well-behaved tool, editor or user produces.

use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_host_protocol::{ClassifyOutcome, ClassifyRequest, ClassifyResponse, MessageFromHost, MessageToHost, PROTOCOL_VERSION, Utf16Offset};
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_workspace::{
    LanguageHostEvent, NavigationHistory, NavigationPlace, SearchQuery, SearchedTree, SolutionFile, WorkspaceError,
    fixtures::{FakeLanguageHost, SampleSolutionLoad},
};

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
