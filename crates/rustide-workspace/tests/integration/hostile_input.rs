//! Hostile-input tests for [`rustide_workspace::SolutionFile`], [`rustide_workspace::AddedProject`], [`rustide_workspace::LanguageHostClient`],
//! [`rustide_workspace::NavigationHistory`], [`rustide_workspace::SearchQuery`], [`rustide_workspace::SettingsFile`], [`rustide_workspace::DebugSession`],
//! [`rustide_workspace::SolutionStateFolder`], [`rustide_workspace::RecoveryStore`], [`rustide_workspace::MemorySession`] and
//! [`rustide_workspace::ProjectReferences`]: solution files, project files, host output, places, search texts, settings files, debugger events, things
//! remembered about a solution, copies of unsaved work and heaps that no well-behaved tool,
//! editor or user produces.

use std::{
    collections::BTreeMap,
    fmt::Write,
    fs,
    path::{Path, PathBuf, absolute},
    slice,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, SystemTime},
};

use rustide_debug_adapter::{DebugAdapterEvent, DebuggedThreadId, LaunchRequest, OutputCategory, PauseReason, fixtures::FakeDebugAdapter};
use rustide_host_protocol::{ClassifyOutcome, ClassifyRequest, ClassifyResponse, MessageFromHost, MessageToHost, PROTOCOL_VERSION, Utf16Offset};
use rustide_process_diagnostics::{
    HeapPart, ObjectAddress, RuntimeModuleId, RuntimeTypeId, SessionClock, ToldGeneration, ToldObject, ToldStaticField, ToldType,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_testkit::link_folder;
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_workspace::{
    AddedProject, CopyCondition, DebugSession, DebugSessionEnd, DebugSessionEvent, DebugSessionState, EntryPlace, ErrorList, ErrorListEntry, KeptHeap,
    LanguageHostEvent, MemorySnapshotState, NavigationHistory, NavigationPlace, OutputEntry, OutputLimits, OutputText, ProjectConfigurations,
    ProjectReferences, RecoveryStore, RememberedDocument, RememberedDocuments, SearchQuery, SearchedTree, SettingsFile, SettingsFileError, Severity,
    SolutionFile, SolutionStateError, SolutionStateFolder, SourcePosition, StateFileName, WorkspaceError,
    fixtures::{CopiedDocumentFixture, FakeLanguageHost, FakeMemoryProfiler, SampleSolutionLoad, SolutionOnDisk},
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

/// Covers FILEOP-090: whatever a solution file holds, a project is added so that it is read again and nothing is lost, or the file is refused.
#[test]
fn add_to_when_the_solution_file_is_hostile_should_refuse_it_or_keep_everything() {
    // Arrange
    let cases = [
        ("Hostile.sln", "empty", String::new()),
        ("Hostile.sln", "only an end", "EndProject\nEndGlobal\n".to_owned()),
        ("Hostile.sln", "carriage returns only", "Project(\"{X}\") = \"a\", \"a.csproj\", \"{1}\"\rEndProject\r".to_owned()),
        ("Hostile.sln", "NUL characters", "\0Global\0\nGlobal\nEndGlobal\0\nEndGlobal\n".to_owned()),
        ("Hostile.sln", "two global parts", "Global\nEndGlobal\nGlobal\nEndGlobal\n".to_owned()),
        ("Hostile.sln", "the parts the wrong way round", "EndGlobal\nGlobal\n".to_owned()),
        ("Hostile.sln", "a section without a global part", "GlobalSection(NestedProjects) = preSolution\nEndGlobalSection\n".to_owned()),
        ("Hostile.sln", "many pairs", {
            let pairs: String = (0..2_000).fold(String::new(), |all, index| all + &format!("\t\tC{index}|P = C{index}|P\n"));
            format!("Global\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\n{pairs}\tEndGlobalSection\nEndGlobal\n")
        }),
        ("Hostile.slnx", "empty", String::new()),
        ("Hostile.slnx", "no end", "<Solution><Folder Name=\"/a/\">".to_owned()),
        ("Hostile.slnx", "wrong end", "<Solution></Folder>".to_owned()),
        ("Hostile.slnx", "an end in a comment", "<Solution><!-- </Solution> -->Ã©</Solution>".to_owned()),
        ("Hostile.slnx", "a solution in a solution", "<Solution><Solution></Solution></Solution>".to_owned()),
        ("Hostile.slnx", "a mark in the middle", "\u{FEFF}<Solution>\u{FEFF}</Solution>\u{FEFF}".to_owned()),
        ("Hostile.slnx", "deep elements", format!("<Solution>{}{}</Solution>", "<x>".repeat(1_000), "</x>".repeat(1_000))),
    ];
    let folder = absolute("/solutions").expect("the path can be made absolute");
    let project = AddedProject { path: folder.join("New").join("New.csproj"), solution_folder: Vec::new(), configurations: ProjectConfigurations::default() };

    for (file, case, text) in cases {
        // Act
        let result = project.add_to(&folder.join(file), &text);

        // Assert
        if let Ok(edited) = result {
            let solution = SolutionFile::parse(&folder.join(file), &edited).expect("the file is still one");
            assert!(solution.project_paths().contains(&project.path), "{file}, {case}: {edited:?}");
            let mut rest = edited.chars();
            assert!(text.chars().all(|character| rest.any(|kept| kept == character)), "{file}, {case}: something is lost: {edited:?}");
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
                explanation: None,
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

/// Where the key is in the folder of [`SolutionOnDisk`] that stands for this computer.
const STATE_KEY: &str = "Computer/Rustide/solution-folder.key";

/// A file that Rustide has remembered, for [`SolutionOnDisk`].
const STATE_FILE: &str = "Shop/.rt/Shop.slnx/builds/a.json";

/// Returns the name by which [`STATE_FILE`] is read and written.
fn state_file() -> StateFileName {
    SolutionOnDisk::state_name("builds/a.json")
}

/// Returns a solution for which Rustide has remembered `content` in [`STATE_FILE`].
fn solution_with_state(content: &[u8]) -> SolutionOnDisk {
    let files = SolutionOnDisk::new();
    files.remember("builds/a.json", content);
    files
}

/// Covers SOLSTATE-005, "damaged, cut off": no part of a file is believed, and neither is one in which a single bit differs, in the mark or after it.
#[test]
fn read_when_a_remembered_file_is_damaged_should_find_nothing() {
    // Arrange
    let content = b"{\"kind\":\"build\",\"format\":1}\n";
    let files = solution_with_state(content);
    let intact = fs::read(files.path(STATE_FILE)).expect("the file was written");
    let mut cases: Vec<(String, Vec<u8>)> = (0..intact.len()).map(|length| (format!("cut after {length} bytes"), intact[..length].to_vec())).collect();
    for index in 0..intact.len() {
        let mut changed = intact.clone();
        changed[index] ^= 1;
        cases.push((format!("another byte at {index}"), changed));
    }
    let (mark, rest) = intact.split_at(intact.len() - content.len());
    let text = String::from_utf8_lossy(&intact).into_owned();
    cases.extend([
        ("a line more".to_owned(), [&intact[..], b"\n"].concat()),
        ("a NUL more".to_owned(), [&intact[..], b"\0"].concat()),
        ("a byte order mark".to_owned(), ["\u{feff}".as_bytes(), &intact].concat()),
        ("an empty line first".to_owned(), [b"\n", &intact[..]].concat()),
        ("the line endings of another system".to_owned(), text.replace('\n', "\r\n").into_bytes()),
        ("UTF-16".to_owned(), text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
        ("twice".to_owned(), intact.repeat(2)),
        ("the mark twice".to_owned(), [mark, mark, rest].concat()),
        ("zeros of the same length".to_owned(), vec![0; intact.len()]),
        ("a first line without an end".to_owned(), vec![b'0'; 16 * 1_048_576]),
        ("32 MB of line endings".to_owned(), vec![b'\n'; 32 * 1_048_576]),
    ]);

    for (case, bytes) in cases {
        files.write(STATE_FILE, &bytes);

        // Act
        let read = files.state_folder().read(&state_file());

        // Assert
        assert!(read.is_none(), "case: {case}");
    }
    files.write(STATE_FILE, &intact);
    assert_eq!(files.state_folder().read(&state_file()).as_deref(), Some(&content[..]), "the undamaged file is believed");
}

/// Covers SOLSTATE-005, "a solution from somebody else": whatever comes with it counts as not there, also when the sender's own key comes along, and Rustide
/// remembers as usual from then on.
#[test]
fn read_when_the_solution_comes_from_another_computer_should_believe_nothing_and_begin_anew() {
    for has_key_of_its_own in [false, true] {
        // Arrange
        let sender = solution_with_state(b"forged");
        let files = SolutionOnDisk::new();
        if has_key_of_its_own {
            files.state_folder().write(&StateFileName::try_new("documents.json").expect("the name stays"), b"{}").expect("the folder is writable");
        }
        let (forged, foreign_key) = (fs::read(sender.path(STATE_FILE)).expect("it was written"), fs::read(sender.path(STATE_KEY)).expect("it was made"));
        files.write(STATE_FILE, &forged);
        for place in ["Shop/.rt", "Shop/.rt/Shop.slnx", "Shop/.rt/Shop.slnx/builds", "Shop"] {
            files.write(&format!("{place}/solution-folder.key"), &foreign_key);
        }

        // Act
        let read = files.state_folder().read(&state_file());

        // Assert
        assert_eq!(read, None, "this computer had a key: {has_key_of_its_own}");
        assert_eq!(files.state_folder().write(&state_file(), b"own"), Ok(()));
        assert_eq!(files.state_folder().read(&state_file()).as_deref(), Some(&b"own"[..]));
        files.write(STATE_FILE, &forged);
        assert_eq!(files.state_folder().read(&state_file()), None, "this computer had a key: {has_key_of_its_own}");
    }
}

/// Covers SOLSTATE-005 for marks that anybody can make: the plain checksum, and those for a key that is empty or all zeros.
#[test]
fn read_when_a_mark_can_be_made_without_the_key_should_find_nothing() {
    // Arrange
    let marks = [
        ("SHA-256 of nothing", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("HMAC-SHA-256 of the line that says what it is for, without a key", "eb5ad2bb3d1d2031407042e3715c2a4d7a840a656badb1657c1630be4ab3690d"),
        ("HMAC-SHA-256 of nothing without a key", "b613679a0814d9ec772f95d778c35fc5ff1697c493715653c6c712144292c5ad"),
        ("SHA-256 of the line that says what it is for", "79ce453c560574896aad48c9a421e960ce7c25fa4661e8ff295c55ed6c2308da"),
        ("zeros", "0000000000000000000000000000000000000000000000000000000000000000"),
        ("nothing", ""),
    ];

    for (case, mark) in marks {
        for (files, has_key) in [(solution_with_state(b"{}"), true), (SolutionOnDisk::new(), false)] {
            files.write(STATE_FILE, format!("{mark}\n"));

            // Act
            let read = files.state_folder().read(&state_file());

            // Assert
            assert_eq!(read, None, "case: {case}, there is a key: {has_key}");
        }
    }
}

/// Covers SOLSTATE-005 for the keyed checksums that stand in the folder instead of values that somebody else may choose, such as that of a variable: nobody can
/// turn one into the mark of a file whose content is that value.
#[test]
fn read_when_the_mark_is_the_keyed_checksum_of_the_content_should_find_nothing() {
    // Arrange
    let files = solution_with_state(b"{}");
    let value = "{\"kind\":\"build\",\"format\":1}";
    let checksum = files.state_folder().keyed_checksum(value.as_bytes()).expect("there is a key");
    files.write(STATE_FILE, format!("{checksum}\n{value}"));

    // Act
    let read = files.state_folder().read(&state_file());

    // Assert
    assert_eq!(read, None);
}

/// Covers ADR 0007, point 5, "Without a usable key": one that a power cut or somebody else damaged is replaced, and nothing is believed that was marked with
/// what is left of it. The marks are right for what is left: HMAC-SHA-256 fills short keys up with zeros, so it gives the same for keys that differ only in
/// those.
#[test]
fn read_when_the_key_is_damaged_should_believe_nothing_and_make_a_new_one() {
    // Arrange
    let key_of = |length: usize| [vec![0x0B; 20], vec![0; length - 20]].concat();
    let for_this = "0869394553cc173a970607af6239ebac01a6d7a33751eb162593881d7ba8bdb6\nHi There";
    let for_zeros = "eb5ad2bb3d1d2031407042e3715c2a4d7a840a656badb1657c1630be4ab3690d\n";
    let cases = [
        ("empty", Vec::new(), for_zeros),
        ("one zero", vec![0], for_zeros),
        ("as many zeros as it should have bytes", vec![0; 32], for_zeros),
        ("cut off", key_of(20), for_this),
        ("a byte short", key_of(31), for_this),
        ("a byte too long", key_of(33), for_this),
        ("32 MB of zeros", vec![0; 32 * 1_048_576], for_zeros),
    ];

    for (case, key, marked) in cases {
        let files = SolutionOnDisk::new();
        files.write(STATE_KEY, &key);
        files.write(STATE_FILE, marked);

        // Act
        let read = files.state_folder().read(&state_file());

        // Assert
        assert_eq!(read, None, "case: {case}");
        assert_eq!(files.state_folder().write(&state_file(), b"new"), Ok(()), "case: {case}");
        assert_eq!(files.state_folder().read(&state_file()).as_deref(), Some(&b"new"[..]), "case: {case}");
        let new_key = fs::read(files.path(STATE_KEY)).expect("there is a key");
        assert_eq!(new_key.len(), 32, "case: {case}");
        assert!(new_key != key, "case: {case}");
    }
}

/// Covers ADR 0007, points 5 and 8: without any way to a key nothing is remembered, and what is in the way is not removed.
#[test]
fn write_when_the_key_cannot_be_read_should_fail_and_remember_nothing() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write(&format!("{STATE_KEY}/notes.txt"), "mine");
    files.write(STATE_FILE, "eb5ad2bb3d1d2031407042e3715c2a4d7a840a656badb1657c1630be4ab3690d\n");

    // Act
    let written = files.state_folder().write(&StateFileName::try_new("documents.json").expect("the name stays"), b"{}");

    // Assert
    assert!(matches!(written, Err(SolutionStateError::Unwritable { .. })), "{written:?}");
    assert_eq!(files.state_folder().read(&state_file()), None);
    assert_eq!(files.state_folder().keyed_checksum(b"abc"), None);
    assert!(!files.path("Shop/.rt/Shop.slnx/documents.json").exists(), "a file without a mark that fits is left");
    assert_eq!(fs::read_to_string(files.path(&format!("{STATE_KEY}/notes.txt"))).ok().as_deref(), Some("mine"));
}

/// Does everything that a feature can do with [`STATE_FILE`] and returns what that gave.
fn use_state_file(state: &SolutionStateFolder) -> (Option<Vec<u8>>, Vec<StateFileName>, Result<(), SolutionStateError>, String) {
    let [folder, void] = ["builds", "builds/a.void.json"].map(SolutionOnDisk::state_name);
    let (read, listed) = (state.read(&state_file()), state.files_in(&folder));
    let written = state.write(&state_file(), b"written through the link");
    let renamed = state.rename(&state_file(), &void);
    let removed = [state.remove(&state_file()), state.remove(&void)];
    (read, listed, written, format!("{renamed:?} {removed:?}"))
}

/// Covers SOLSTATE-009: a solution from somebody else brings a link to a folder of the user. Nothing there is read, listed, written, renamed or deleted, not
/// even what this computer has marked. On Windows the links are junctions, which every user can make.
#[test]
fn write_when_a_folder_is_a_link_should_remember_nothing_and_leave_what_is_behind_it() {
    for linked in [".rt", ".rt/Shop.slnx", ".rt/Shop.slnx/builds"] {
        // Arrange
        let files = solution_with_state(b"{}");
        fs::rename(files.path("Shop/.rt"), files.path("Elsewhere")).expect("the folder can be moved");
        let behind = linked.replacen(".rt", "Elsewhere", 1);
        let link = format!("Shop/{linked}");
        let parent = files.path(&link).parent().expect("the link is in a folder").to_path_buf();
        fs::create_dir_all(parent).expect("the folder can be created");
        files.link_folder(&link, &behind);
        let before = files.everything_below("Elsewhere");
        let is_there = files.path(STATE_FILE).is_file();

        // Act
        let (read, listed, written, others) = use_state_file(&files.state_folder());

        // Assert
        assert!(is_there, "the link leads to the file: {linked}");
        assert_eq!((read, listed), (None, Vec::new()), "linked: {linked}");
        assert!(matches!(written, Err(SolutionStateError::Unwritable { .. })), "linked: {linked}, {written:?}");
        assert_eq!(files.everything_below("Elsewhere"), before, "linked: {linked}, {others}");
        assert!(files.path(&link).is_dir(), "the link itself stays: {linked}");
    }
}

/// Covers SOLSTATE-009 for links that lead nowhere yet: nothing is created where they point.
#[test]
fn write_when_a_folder_is_a_link_to_nothing_should_not_create_what_it_leads_to() {
    for linked in [".rt", ".rt/Shop.slnx", ".rt/Shop.slnx/builds"] {
        // Arrange
        let files = SolutionOnDisk::new();
        let link = files.path(&format!("Shop/{linked}"));
        fs::create_dir_all(link.parent().expect("the link is in a folder")).expect("the folder can be created");
        link_folder(&files.path("Elsewhere"), &link).expect("the link can be made");

        // Act
        let (read, listed, written, others) = use_state_file(&files.state_folder());

        // Assert
        assert_eq!((read, listed), (None, Vec::new()), "linked: {linked}");
        assert!(matches!(written, Err(SolutionStateError::Unwritable { .. })), "linked: {linked}, {written:?}, {others}");
        assert!(!files.path("Elsewhere").exists(), "linked: {linked}");
    }
}

/// Covers SOLSTATE-009 for links to files. Windows lets only some accounts make them; where it does not, nobody could bring one in an archive either.
#[test]
fn write_when_a_file_is_a_link_should_leave_what_is_behind_it() {
    for target in ["Elsewhere/marked.json", "Elsewhere/missing.json"] {
        // Arrange
        let files = solution_with_state(b"{}");
        files.write("Elsewhere/marked.json", fs::read(files.path(STATE_FILE)).expect("it was written"));
        fs::remove_file(files.path(STATE_FILE)).expect("the file can be deleted");
        if !files.link_file(STATE_FILE, target) {
            continue;
        }
        let before = files.everything_below("Elsewhere");

        // Act
        let (read, _, written, others) = use_state_file(&files.state_folder());

        // Assert
        assert_eq!(read, None, "target: {target}");
        assert!(matches!(written, Err(SolutionStateError::Unwritable { .. })), "target: {target}, {written:?}");
        assert_eq!(files.everything_below("Elsewhere"), before, "target: {target}, {others}");
    }
}

/// Covers SOLSTATE-009 for the one file that Rustide writes besides those of the features: a `.gitignore` that is a link to a file that does not exist yet,
/// such as one that a shell would run.
#[test]
fn write_when_the_gitignore_is_a_link_to_nothing_should_not_create_what_it_leads_to() {
    // Arrange
    let files = SolutionOnDisk::new();
    fs::create_dir_all(files.path("Shop/.rt")).expect("the folder can be created");
    fs::create_dir_all(files.path("Elsewhere")).expect("the folder can be created");
    if !files.link_file("Shop/.rt/.gitignore", "Elsewhere/.profile") {
        return;
    }

    // Act
    let (_, _, written, others) = use_state_file(&files.state_folder());

    // Assert
    assert!(files.everything_below("Elsewhere").is_empty(), "{written:?}, {others}");
}

/// A second name of a file is no link that anybody could see, so it must not matter: the file is replaced and not written into (SOLSTATE-008).
#[test]
fn write_when_the_file_is_another_name_of_a_users_file_should_leave_that_file_as_it_is() {
    // Arrange
    let files = solution_with_state(b"{}");
    let notes = files.write("Elsewhere/notes.txt", "mine");
    fs::remove_file(files.path(STATE_FILE)).expect("the file can be deleted");
    fs::hard_link(&notes, files.path(STATE_FILE)).expect("the file can have a second name");

    // Act
    let written = files.state_folder().write(&state_file(), b"new");

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(files.state_folder().read(&state_file()).as_deref(), Some(&b"new"[..]));
    assert_eq!(files.state_folder().remove(&state_file()), Ok(()));
    assert_eq!(fs::read_to_string(notes).ok().as_deref(), Some("mine"));
}

/// Returns whether the lock of `state` was given, and why not, or `None` when somebody waits for ever.
fn take_lock(state: SolutionStateFolder) -> Option<Result<(), SolutionStateError>> {
    let (sender, ended) = mpsc::channel();
    thread::spawn(move || sender.send(state.lock().map(drop)));
    ended.recv_timeout(Duration::from_secs(60)).ok()
}

/// Covers SOLSTATE-009 and ADR 0007, point 14: the lock makes a folder and a file too, so a link must not lead them elsewhere.
#[test]
fn lock_when_a_folder_is_a_link_should_fail_and_create_nothing_behind_it() {
    for (linked, is_there) in [(".rt", true), (".rt", false), (".rt/Shop.slnx", true), (".rt/Shop.slnx", false)] {
        // Arrange
        let files = SolutionOnDisk::new();
        let link = files.path(&format!("Shop/{linked}"));
        fs::create_dir_all(link.parent().expect("the link is in a folder")).expect("the folder can be created");
        if is_there {
            files.write("Elsewhere/notes.txt", "mine");
        }
        link_folder(&files.path("Elsewhere"), &link).expect("the link can be made");
        let before = files.everything_below("Elsewhere");

        // Act
        let taken = take_lock(files.state_folder());

        // Assert
        assert!(matches!(taken, Some(Err(SolutionStateError::Unwritable { .. }))), "linked: {linked}, {taken:?}");
        assert_eq!((files.everything_below("Elsewhere"), files.path("Elsewhere").exists()), (before, is_there), "linked: {linked}");
    }
}

/// Covers SOLSTATE-009 for the file of the lock. Windows lets only some accounts make such links.
#[test]
fn lock_when_its_file_is_a_link_should_fail_and_leave_what_is_behind_it() {
    for target in ["Elsewhere/notes.txt", "Elsewhere/empty.txt", "Elsewhere/missing.txt"] {
        // Arrange
        let files = solution_with_state(b"{}");
        files.write("Elsewhere/notes.txt", "mine");
        files.write("Elsewhere/empty.txt", "");
        if !files.link_file("Shop/.rt/Shop.slnx/folder.lock", target) {
            continue;
        }
        let before = files.everything_below("Elsewhere");

        // Act
        let taken = take_lock(files.state_folder());

        // Assert
        assert!(matches!(taken, Some(Err(SolutionStateError::Unwritable { .. }))), "target: {target}, {taken:?}");
        assert_eq!(files.everything_below("Elsewhere"), before, "target: {target}");
    }
}

/// Covers ADR 0007, point 14, for what stands in the way of the folder or the file: there is no lock, and nothing is lost.
#[test]
fn lock_when_something_is_in_its_way_should_fail_and_leave_it() {
    for in_the_way in ["Shop/.rt", "Shop/.rt/Shop.slnx", "Shop/.rt/Shop.slnx/folder.lock/notes.txt"] {
        // Arrange
        let files = SolutionOnDisk::new();
        files.write(in_the_way, "mine");

        // Act
        let taken = take_lock(files.state_folder());

        // Assert
        assert!(matches!(taken, Some(Err(SolutionStateError::Unwritable { .. }))), "in the way: {in_the_way}, {taken:?}");
        assert_eq!(fs::read_to_string(files.path(in_the_way)).ok().as_deref(), Some("mine"), "in the way: {in_the_way}");
    }
}

/// A file that has the name of the lock's and was not made by it, from an archive for example, must not make a build wait for ever, nor be another name of a
/// file of the user that is changed.
#[test]
fn lock_when_its_file_is_another_name_of_a_users_file_should_end_and_leave_that_file_as_it_is() {
    // Arrange
    let files = solution_with_state(b"{}");
    let notes = files.write("Elsewhere/notes.txt", "mine");
    fs::hard_link(&notes, files.path("Shop/.rt/Shop.slnx/folder.lock")).expect("the file can have a second name");

    // Act
    let taken = take_lock(files.state_folder());

    // Assert
    assert!(matches!(taken, Some(Ok(()) | Err(SolutionStateError::Unwritable { .. }))), "unexpected result: {taken:?}");
    assert_eq!(fs::read_to_string(notes).ok().as_deref(), Some("mine"));
}

/// Covers ADR 0007, point 14, for a place where nothing can be made, and one that is gone.
#[test]
fn lock_when_the_folder_cannot_be_made_should_fail() {
    // Arrange
    let files = SolutionOnDisk::new();
    let is_refused = files.refuse_new_entries("Shop", true);
    let gone = SolutionStateFolder::new(&files.path("Gone/Shop.slnx"), &files.key_folder());

    // Act
    let taken = [take_lock(files.state_folder()), take_lock(gone)];

    // Assert
    files.refuse_new_entries("Shop", false);
    let [read_only, missing] = taken;
    assert!(!is_refused || matches!(read_only, Some(Err(SolutionStateError::Unwritable { .. }))), "unexpected result: {read_only:?}");
    assert!(matches!(missing, Some(Err(SolutionStateError::Unwritable { .. }))), "unexpected result: {missing:?}");
    assert!(!files.path("Gone").exists(), "the solution's folder was created again");
}

/// Covers SOLSTATE-005 for something in an archive that is no file at all: reading a pipe that nobody writes to would never end, and neither would the build
/// that waits for it.
#[cfg(unix)]
#[test]
fn read_when_the_file_is_a_pipe_should_find_nothing_and_not_wait() {
    use std::process::Command;

    for pipe in [STATE_FILE, STATE_KEY] {
        // Arrange
        let files = solution_with_state(b"{}");
        fs::remove_file(files.path(pipe)).expect("the file can be deleted");
        let status = Command::new("mkfifo").arg(files.path(pipe)).status().expect("mkfifo can be started");

        // Act
        let read = files.state_folder().read(&state_file());

        // Assert
        assert!(status.success(), "mkfifo ended with {status}");
        assert_eq!(read, None, "pipe: {pipe}");
    }
}

/// Covers ADR 0007, "so that no name leads out of the folder", for names that are not refused outright but that a system reads in its own way: whatever becomes
/// of them, nothing appears or changes outside the solution's own folder.
#[test]
fn write_when_a_name_is_odd_should_stay_in_the_folder() {
    // Arrange
    let deep = format!("{}a.json", "d/".repeat(200));
    let long = format!("{}.json", "n".repeat(300));
    let names = [
        ".. ",
        "...",
        ".. /a.json",
        ".../a.json",
        " /a.json",
        " ",
        "a.",
        "a ",
        "a\0b",
        "\0",
        "a\nb",
        "~",
        "~/a.json",
        "%TEMP%/a.json",
        "$HOME/a.json",
        "a*b",
        "a?b",
        "\u{202e}nosj.a",
        "\u{ff0e}\u{ff0e}/a.json",
        "\u{2215}a.json",
        &deep,
        &long,
    ];

    for name in names {
        let files = SolutionOnDisk::new();
        files.write("Shop/Shop.slnx", "<Solution />");
        files.write("notes.txt", "mine");
        let Ok(odd) = StateFileName::try_new(name) else { continue };
        let state = files.state_folder();

        // Act
        let written = state.write(&odd, b"{}");

        // Assert
        let read = state.read(&odd);
        assert!(written.is_err() || read.as_deref() == Some(&b"{}"[..]), "name: {name:?}, {written:?}, {read:?}");
        let outside: Vec<String> = files.everything_below(".").into_keys().filter(|path| !path.starts_with("./Shop/.rt/Shop.slnx/")).collect();
        let allowed = ["./Computer", "./Computer/Rustide", "./Computer/Rustide/solution-folder.key", "./Shop", "./Shop/.rt", "./Shop/.rt/.gitignore"];
        let unexpected: Vec<&String> = outside
            .iter()
            .filter(|path| !allowed.contains(&path.as_str()) && !["./Shop/.rt/Shop.slnx", "./Shop/Shop.slnx", "./notes.txt"].contains(&path.as_str()))
            .collect();
        assert_eq!(unexpected, Vec::<&String>::new(), "name: {name:?}, {written:?}");
        assert_eq!(fs::read_to_string(files.path("notes.txt")).ok().as_deref(), Some("mine"), "name: {name:?}");
    }
}

/// Returns the content of a file of remembered documents that holds `documents`, as JSON.
fn remembered_documents(documents: &Value) -> Vec<u8> {
    json!({ "kind": "open-documents", "format": 1, "documents": documents }).to_string().into_bytes()
}

/// Covers SOLSTATE-005 and SOLSTATE-032: what is no list of documents of this format counts as not there, also with the right mark.
#[test]
fn read_when_remembered_documents_are_no_list_of_this_format_should_find_nothing() {
    // Arrange
    let cases = [
        ("empty", Vec::new()),
        ("no JSON", b"documents".to_vec()),
        ("not UTF-8", vec![0xFF, 0xFE, 0x7B]),
        ("a list", b"[]".to_vec()),
        ("another kind", json!({ "kind": "build", "format": 1, "documents": [] }).to_string().into_bytes()),
        ("a newer format", json!({ "kind": "open-documents", "format": 2, "documents": [] }).to_string().into_bytes()),
        ("no format", json!({ "kind": "open-documents", "documents": [] }).to_string().into_bytes()),
        ("documents that are no list", remembered_documents(&json!({ "path": "a.txt" }))),
        ("very deep", "[".repeat(1_000_000).into_bytes()),
        ("more than the limit", [remembered_documents(&json!([])), vec![b' '; 16 * 1_048_576]].concat()),
    ];

    for (case, content) in cases {
        let files = SolutionOnDisk::new();
        files.remember("documents.json", &content);

        // Act
        let read = RememberedDocuments::read(&files.state_folder());

        // Assert
        assert_eq!(read, None, "case: {case}");
    }
}

/// Covers SOLSTATE-032: a path that leads out of the solution's folder while it says that it is inside, or that names no file, is left out, and so is one that
/// was there already.
#[test]
fn read_when_a_remembered_path_makes_no_sense_should_leave_that_document_out() {
    // Arrange
    let files = SolutionOnDisk::new();
    let mut paths = vec![json!("a.txt"), json!(""), json!("."), json!(".."), json!("../b.txt"), json!("App/../../b.txt"), json!("App//b.txt")];
    paths.extend([json!("./b.txt"), json!("a\u{0}.txt"), json!(7), json!(null), json!(["b.txt"]), json!("a.txt"), json!("App/b.txt")]);
    if cfg!(windows) {
        paths.extend([json!(r"..\b.txt"), json!(r"App\b.txt"), json!("C:b.txt"), json!(r"\b.txt"), json!("A.TXT"), json!("/b.txt")]);
    }
    let mut documents: Vec<Value> = paths.iter().map(|path| json!({ "path": path, "isPinned": false, "recency": 0 })).collect();
    documents.extend([json!({}), json!(null), json!("a.txt")]);
    files.remember("documents.json", &remembered_documents(&json!(documents)));

    // Act
    let read = RememberedDocuments::read(&files.state_folder());

    // Assert
    let found = read.map(|remembered| remembered.documents.into_iter().map(|document| document.path).collect::<Vec<_>>());
    assert_eq!(found, Some(vec![files.path("Shop/a.txt"), files.path("Shop/App/b.txt")]));
}

/// Covers SOLSTATE-032: a document whose place makes no sense comes back at its start, and one without the other fields as an ordinary one that was used last
/// of all.
#[test]
fn read_when_a_remembered_place_makes_no_sense_should_keep_the_document_without_it() {
    // Arrange
    let line = json!([1, 2, 3, 4]);
    let places = [
        json!(null),
        json!({}),
        json!([]),
        json!({ "selections": [], "main": 0, "firstLine": 0, "firstColumn": 0 }),
        json!({ "selections": [line], "main": 1, "firstLine": 0, "firstColumn": 0 }),
        json!({ "selections": [line], "main": 0, "firstLine": -1, "firstColumn": 0 }),
        json!({ "selections": [line], "main": 0, "firstLine": 0, "firstColumn": 1.5 }),
        json!({ "selections": [[1, 2, 3]], "main": 0, "firstLine": 0, "firstColumn": 0 }),
        json!({ "selections": [[1, 2, 3, "4"]], "main": 0, "firstLine": 0, "firstColumn": 0 }),
        json!({ "selections": vec![line; 101], "main": 0, "firstLine": 0, "firstColumn": 0 }),
    ];

    for place in places {
        let files = SolutionOnDisk::new();
        files.remember("documents.json", &remembered_documents(&json!([{ "path": "a.txt", "place": place }])));

        // Act
        let read = RememberedDocuments::read(&files.state_folder());

        // Assert
        let expected = RememberedDocument { path: files.path("Shop/a.txt"), is_pinned: false, recency: usize::MAX, place: None, floating: None };
        assert_eq!(read, Some(RememberedDocuments { documents: vec![expected] }), "place: {place}");
    }
}

/// Makes something else of the bytes of a copy.
type Damage<'case> = dyn Fn(&[u8]) -> Vec<u8> + 'case;

/// Covers RECOVER-030 and RECOVER-031: whatever lies in the place of a copy, it is not offered as good, it stays as it is, and the copy beside it is offered.
#[test]
fn find_left_when_a_copy_is_hostile_should_offer_only_the_good_one_and_change_nothing() {
    let text = "typed and never saved";
    let zeros_from = |bytes: &[u8], start: usize| {
        let mut changed = bytes.to_vec();
        changed[start..].fill(0);
        changed
    };
    let cases: [(&str, &Damage<'_>, bool); 9] = [
        ("empty", &|_| Vec::new(), false),
        ("only zeros", &|bytes| zeros_from(bytes, 0), false),
        ("zeros after the first sector", &|bytes| zeros_from(bytes, bytes.len().min(512) - 1), false),
        ("one byte short", &|bytes| bytes[..bytes.len() - 1].to_vec(), false),
        ("cut off in its first part", &|bytes| bytes[..20].to_vec(), false),
        ("one byte long", &|bytes| [bytes, b"x"].concat(), false),
        ("a text file", &|_| b"hello".to_vec(), false),
        ("one megabyte of something else", &|_| vec![0xA5; 1 << 20], false),
        ("of a newer Rustide", &|bytes| [&bytes[..16], &2_u32.to_le_bytes(), &bytes[20..]].concat(), true),
    ];
    for (case, damage, is_newer) in cases {
        // Arrange
        let settings = tempfile::tempdir().expect("a temporary folder can be created");
        let mut crashed = RecoveryStore::new(settings.path());
        let document = CopiedDocumentFixture::default().create();
        for _ in 0..2 {
            let id = crashed.open_copy();
            crashed.write(id, &document, text, SystemTime::UNIX_EPOCH).expect("the copy can be written");
        }
        let folder = fs::read_dir(crashed.folder()).expect("the folder can be read").flatten().next().expect("there is a folder").path();
        drop(crashed);
        let hostile = folder.join("0000000000000000.copy");
        let bytes = damage(&fs::read(&hostile).expect("the copy can be read"));
        fs::write(&hostile, &bytes).expect("the copy can be written");

        // Act
        let left = RecoveryStore::new(settings.path()).find_left().expect("the folder can be read");

        // Assert
        let good: Vec<_> = left.copies().iter().filter(|copy| copy.condition() == &CopyCondition::Whole).map(|copy| left.text(copy.id())).collect();
        assert_eq!(good, [Ok(text.to_owned())], "{case}");
        let bad = left.copies().iter().find(|copy| copy.condition() != &CopyCondition::Whole).expect("the other copy is listed");
        assert_eq!(bad.condition() == &CopyCondition::Newer, is_newer, "{case}: {:?}", bad.condition());
        assert!(left.text(bad.id()).is_err(), "{case}");
        assert_eq!(fs::read(&hostile).expect("the copy is there"), bytes, "{case}");
    }
}

/// Covers MEMPROF-124: whatever a program tells of its heap ends in a snapshot or a reason, and leaves no file.
#[test]
fn take_snapshot_when_the_heap_is_hostile_should_complete_or_fail_with_a_reason() {
    // Arrange
    let address = ObjectAddress::new;
    let object = |place, size, type_id, reference_count| ToldObject { address: address(place), size, type_id: RuntimeTypeId::new(type_id), reference_count };
    let (type_id, module_id) = (RuntimeTypeId::new(u64::MAX), RuntimeModuleId::new(0));
    let strange_type = ToldType { id: type_id, module_id, name: "\u{202e}\u{7}\r\n".repeat(1_000), is_array: true, is_delegate: true, has_finalizer: true };
    let field = ToldStaticField { object: address(0x3000), type_id, name: "\u{7}".repeat(4_000), is_of_thread: true };
    let whole_memory = |start| FakeHeapStep::Generation(ToldGeneration { part: HeapPart::Unknown(9), start: address(start), length: u64::MAX });
    let chain: Vec<ToldObject> = (0..20_000).map(|place| object(0x10_0000 + place * 8, 8, place, 1)).collect();
    let to_next: Vec<ObjectAddress> = (1..=20_000).map(|place| address(0x10_0000 + place * 8)).collect();
    let cases: [(&str, bool, Vec<FakeHeapStep>); 7] = [
        ("sizes beyond any memory", false, vec![FakeHeapStep::Objects(2, vec![object(1, u64::MAX, 1, 0), object(2, u64::MAX, 1, 0)])]),
        ("objects at the ends of the memory", true, vec![FakeHeapStep::Objects(2, vec![object(u64::MAX, 1, 1, 0), object(0, 1, 1, 0)])]),
        (
            "an object that refers to itself",
            true,
            vec![FakeHeapStep::Objects(2, vec![object(0x9000, 8, 1, 2)]), FakeHeapStep::References(2, vec![address(0x9000), address(0x9000)])],
        ),
        (
            "references to nowhere",
            true,
            vec![FakeHeapStep::Objects(2, vec![object(0x9000, 8, 1, 2)]), FakeHeapStep::References(2, vec![address(1), address(u64::MAX)])],
        ),
        ("strange names", true, vec![FakeHeapStep::Types(vec![strange_type]), FakeHeapStep::StaticFields(vec![field])]),
        ("a heap that is larger than the memory", true, vec![whole_memory(0), whole_memory(u64::MAX)]),
        ("a long chain of objects of 20,000 types", true, vec![FakeHeapStep::Objects(2, chain), FakeHeapStep::References(2, to_next)]),
    ];

    for (case, is_complete, steps) in cases {
        let computer = FakeMemoryProfiler::new();
        let steps = FakeHeapStep::small_heap_with(&steps, FakeHeapStep::is_collection_end);
        let program = computer.add_program(1, "Hostile", FakeHeapRuntime::telling(&steps));
        let profiler = computer.start();
        let mut session = profiler.begin_session(program, &SessionClock::start());

        // Act
        let id = session.take_snapshot().expect("a snapshot can be taken");
        FakeMemoryProfiler::settle(&profiler, &mut session);

        // Assert
        let snapshot = session.snapshot(id).expect("the snapshot is in the list");
        assert_eq!(matches!(snapshot.state(), MemorySnapshotState::Complete), is_complete, "case: {case}: {:?}", snapshot.state());
        assert!(is_complete || matches!(snapshot.state(), MemorySnapshotState::Failed(_)), "case: {case}");
        let names = snapshot.heap().into_iter().flat_map(KeptHeap::types).filter_map(|kind| kind.name.as_deref());
        assert!(names.into_iter().all(|name| !name.contains(char::is_control)), "case: {case}");
        assert_eq!(fs::read_dir(computer.temporary_folder()).map(Iterator::count).ok(), Some(0), "case: {case}");
    }
}

/// Covers REFS-007 and REFS-012: a project file that no tool writes is refused with a sentence, or changed so that it still names what was added.
#[test]
fn with_change_when_the_project_file_is_hostile_should_refuse_or_name_the_project_without_panicking() {
    // Arrange
    let entry = "<ProjectReference Include=\"../b/b.csproj\" />";
    let cases = [
        ("empty", String::new()),
        ("no element", "no project".to_owned()),
        ("truncated element", "<Project><ItemGroup><ProjectReference Include=\"..".to_owned()),
        ("truncated document", format!("<Project><ItemGroup>{entry}")),
        ("NUL character", "<Project>\0</Project>".to_owned()),
        ("another root", "<Solution />".to_owned()),
        ("empty root", "<Project/>".to_owned()),
        ("letters of several bytes", "<Project><!-- \u{1F980}\u{e9} --><ItemGroup Label=\"\u{e9}\"></ItemGroup></Project>".to_owned()),
        ("mark at the beginning", "\u{feff}<Project></Project>".to_owned()),
        ("no path", "<Project><ItemGroup><ProjectReference Include=\"\" /><ProjectReference /></ItemGroup></Project>".to_owned()),
        ("only semicolons", format!("<Project><ItemGroup><ProjectReference Include=\"{}\" /></ItemGroup></Project>", ";".repeat(10_000))),
        ("escaping path", format!("<Project><ItemGroup><ProjectReference Include=\"{}x.csproj\" /></ItemGroup></Project>", "../".repeat(1_000))),
        ("entity", "<Project><ItemGroup><ProjectReference Include=\"&#x2E;&#x2E;/b/b.csproj&unknown;\" /></ItemGroup></Project>".to_owned()),
        ("many entries", format!("<Project><ItemGroup>{}</ItemGroup></Project>", entry.repeat(5_000))),
        ("deep elements", format!("<Project>{}{}</Project>", "<x>".repeat(1_000), "</x>".repeat(1_000))),
        ("long text", format!("<Project><!--{}--></Project>", "a".repeat(1_048_576))),
    ];
    let folder = if cfg!(windows) { PathBuf::from("C:\\water") } else { PathBuf::from("/water") };
    let (target, added, removed) = (folder.join("a").join("a.csproj"), folder.join("c").join("c.csproj"), folder.join("b").join("b.csproj"));

    for (case, text) in cases {
        // Act
        let changed = ProjectReferences::parse(&target, &text).and_then(|references| {
            let can_take_out = references.names(&removed) && references.check_can_remove(&removed).is_ok();
            references.with_change(slice::from_ref(&added), if can_take_out { slice::from_ref(&removed) } else { &[] })
        });

        // Assert
        match changed {
            Ok(written) => {
                let again = ProjectReferences::parse(&target, &written).expect("what was written can be read");
                assert!(again.names(&added), "case: {case}");
            }
            Err(error) => assert!(error.to_string().ends_with('.'), "case: {case}: {error}"),
        }
    }
}
