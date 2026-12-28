//! Unit tests for [`CSharpReferenceSearch`], which the documents of a [`CSharpLanguageService`] begin (FINDREF-024 to FINDREF-029 in
//! specs/editor/find-all-references.md).

use std::{
    env,
    path::{Path, PathBuf},
    task::{Context, Waker},
};

use rustide_host_protocol::{
    CancelRequestNotification, CompletionEntryKind, DescriptionPart as ProtocolDescriptionPart, FindReferencesOutcome, FindReferencesRequest,
    FindReferencesResponse, MessageFromHost, MessageToHost, ReferenceDefinition as ProtocolReferenceDefinition, ReferenceKind as ProtocolReferenceKind,
    ReferencePlace as ProtocolReferencePlace, ReferencesFoundNotification, RequestId, Utf16Offset,
};
use rustide_language::{
    CompletionItemKind, DeclarationPlace, DescriptionPart, FoundReferences, LanguageDocument, LanguageService, LanguageServiceError, ReferenceDefinition,
    ReferenceKind, ReferencePlace, ReferenceSearch, ReferenceSearchStep,
};
use rustide_syntax::Classification;
use rustide_text::{ByteOffset, TextChange, TextSnapshot, TextVersion};
use rustide_workspace::fixtures::{FakeHostProcess, FakeLanguageHost};

use crate::CSharpLanguageService;

/// The text that the tests search from. `Shelf` is used in line 2, in the columns 5 to 10.
const TEXT: &str = "// é𝄞\nnew Shelf();\n";

/// A search that is under way, with the host that the test plays.
struct RunningSearch {
    /// Where the hosts come from.
    fake_host: FakeLanguageHost,
    /// The host that searches.
    host: FakeHostProcess,
    /// The service that was asked.
    service: CSharpLanguageService,
    /// The document that the search was begun in, at [`RunningSearch::path`] and with the text [`TEXT`].
    document: Box<dyn LanguageDocument>,
    /// The search.
    search: Box<dyn ReferenceSearch>,
    /// What the host was asked.
    request: FindReferencesRequest,
}

impl RunningSearch {
    /// Begins a search at the name in [`TEXT`].
    fn begin() -> Self {
        let fake_host = FakeLanguageHost::default();
        let service = CSharpLanguageService::new(fake_host.client());
        let snapshot = TextSnapshot::new(TEXT, TextVersion::new(3));
        let mut document = service.open_document(&Self::path(), &snapshot);
        let mut host = fake_host.next_start().expect("opening a document starts a host");
        host.send_ready().expect("the client reads the host's messages");
        let search = document.find_references(&snapshot, ByteOffset::new(14));
        let request = next_request(&mut host);
        Self { fake_host, host, service, document, search, request }
    }

    /// Returns the file of the document.
    fn path() -> PathBuf {
        env::temp_dir().join("Shelf.cs")
    }

    /// Makes the host tell a batch.
    fn tell(&mut self, definitions: Vec<ProtocolReferenceDefinition>, places: Vec<ProtocolReferencePlace>) {
        let batch = ReferencesFoundNotification { request_id: self.request.request_id, definitions, places };
        self.host.send(&MessageFromHost::ReferencesFoundNotification(batch)).expect("the client reads the host's messages");
    }

    /// Makes the host answer with `outcome`.
    fn end(&mut self, outcome: FindReferencesOutcome) {
        let response = FindReferencesResponse { request_id: self.request.request_id, outcome };
        self.host.send(&MessageFromHost::FindReferencesResponse(response)).expect("the client reads the host's messages");
    }

    /// Returns the next step of the search.
    fn next(&mut self) -> Result<ReferenceSearchStep, LanguageServiceError> {
        self.fake_host.wait_for(self.search.next()).expect("the search goes on or ends")
    }

    /// Returns what the search tells next, or nothing when it is over.
    fn next_found(&mut self) -> FoundReferences {
        match self.next() {
            Ok(ReferenceSearchStep::Found(found)) => found,
            Ok(ReferenceSearchStep::Finished { .. }) | Err(_) => FoundReferences::default(),
        }
    }

    /// Changes the text of the document from `before` to `after` by replacing the bytes from `start` to `old_end` by those up to `new_end`.
    fn change(&mut self, before: &str, (start, old_end): (usize, usize), new: &str) -> String {
        let after = [before.get(..start), Some(new), before.get(old_end..)].into_iter().flatten().collect::<String>();
        let change = TextChange { start: ByteOffset::new(start), old_end: ByteOffset::new(old_end), new_end: ByteOffset::new(start + new.len()) };
        self.document.update(&TextSnapshot::new(&after, TextVersion::new(4)), Some(change.into()));
        after
    }
}

/// Returns the next request to find references that comes to `host`.
fn next_request(host: &mut FakeHostProcess) -> FindReferencesRequest {
    match host.receive_until(|message| matches!(message, MessageToHost::FindReferencesRequest(_))) {
        Some(MessageToHost::FindReferencesRequest(request)) => request,
        other => panic!("the service asks the host for the references, but it sent {other:?}"),
    }
}

/// Returns the definition of `Shelf` with the number `number`, from a library.
fn definition(number: u32) -> ProtocolReferenceDefinition {
    let code = vec![ProtocolDescriptionPart { text: "class Shelf".to_owned(), classification: None }];
    ProtocolReferenceDefinition { number, code, icon: CompletionEntryKind::Class, path: None, line: None, column: None }
}

/// Returns the place of the name in [`TEXT`], in the file at `path`.
fn place_in(path: &Path) -> ProtocolReferencePlace {
    ProtocolReferencePlace {
        definition: 0,
        project: "Shop".to_owned(),
        path: path.to_string_lossy().into_owned(),
        start_line: 2,
        start_column: 5,
        end_line: 2,
        end_column: 10,
        kind: ProtocolReferenceKind::Constructor,
        code: vec![ProtocolDescriptionPart { text: "new Shelf();".to_owned(), classification: None }],
        code_start: 4,
        code_end: 9,
    }
}

/// Returns the lines and columns of `found`.
fn ends_of(found: &FoundReferences) -> Vec<[u32; 4]> {
    found.places.iter().map(|place| [place.start_line, place.start_column, place.end_line, place.end_column]).collect()
}

/// Covers FINDREF-024: the request has the position in UTF-16 code units and the version of the text.
#[test]
fn find_references_when_called_should_ask_the_host_at_the_position() {
    // Act
    let running = RunningSearch::begin();

    // Assert
    let request = &running.request;
    assert_eq!((request.path.as_str(), request.version, request.position), (&*RunningSearch::path().to_string_lossy(), 3, Utf16Offset::new(11)));
}

/// Covers FINDREF-010, FINDREF-025 and FINDREF-027: the search tells each batch as it comes, and then the end.
#[test]
fn next_when_batches_come_should_tell_each_and_then_the_end() {
    // Arrange
    let mut running = RunningSearch::begin();
    let part = |text: &str, classification: Option<&str>| ProtocolDescriptionPart { text: text.to_owned(), classification: classification.map(str::to_owned) };
    let declared = ProtocolReferenceDefinition {
        code: vec![part("class", Some("keyword")), part(" Shelf", Some("no.such.kind"))],
        path: Some("C:/Shop/Shelf.cs".to_owned()),
        line: Some(7),
        column: Some(14),
        ..definition(0)
    };
    // The name is behind characters of two and four bytes, which are one and two units of UTF-16.
    let marked = ProtocolReferencePlace {
        code: vec![part("/*é𝄞*/ ", Some("comment")), part("Shelf", None)],
        code_start: 8,
        code_end: 13,
        ..place_in(Path::new("C:/Shop/Use.cs"))
    };
    running.tell(vec![declared], vec![marked]);
    running.tell(Vec::new(), vec![ProtocolReferencePlace { kind: ProtocolReferenceKind::Name, ..place_in(Path::new("C:/Shop/Use.cs")) }]);
    running.end(FindReferencesOutcome::Completed { symbol: "Shelf".to_owned(), has_more: true });

    // Act
    let steps = [(); 4].map(|()| running.next());

    // Assert
    let known = |text: &str, classification: Option<Classification>| DescriptionPart { text: text.to_owned(), classification };
    let first = ReferencePlace {
        definition: 0,
        project: "Shop".into(),
        path: Path::new("C:/Shop/Use.cs").into(),
        start_line: 2,
        start_column: 5,
        end_line: 2,
        end_column: 10,
        kind: ReferenceKind::Constructor,
        code: vec![known("/*é𝄞*/ ", Some(Classification::COMMENT)), known("Shelf", None)],
        name_in_code: ByteOffset::new(11)..ByteOffset::new(16),
    };
    let second = ReferencePlace {
        kind: ReferenceKind::Name,
        code: vec![known("new Shelf();", None)],
        name_in_code: ByteOffset::new(4)..ByteOffset::new(9),
        ..first.clone()
    };
    let definitions = vec![ReferenceDefinition {
        number: 0,
        code: vec![known("class", Some(Classification::KEYWORD)), known(" Shelf", None)],
        kind: CompletionItemKind::Class,
        declaration: Some(DeclarationPlace { path: Path::new("C:/Shop/Shelf.cs").into(), line: 7, column: 14 }),
    }];
    let expected = [
        Ok(ReferenceSearchStep::Found(FoundReferences { definitions, places: vec![first] })),
        Ok(ReferenceSearchStep::Found(FoundReferences { definitions: Vec::new(), places: vec![second] })),
        Ok(ReferenceSearchStep::Finished { symbol: "Shelf".to_owned(), has_more: true }),
        Err(LanguageServiceError::Outdated),
    ];
    assert_eq!(steps, expected);
}

/// Covers FINDREF-010: every kind of use arrives as what it is.
#[test]
fn next_when_places_are_of_every_kind_should_tell_the_kinds() {
    // Arrange
    let mut running = RunningSearch::begin();
    let kinds = [
        (ProtocolReferenceKind::Read, ReferenceKind::Read),
        (ProtocolReferenceKind::Write, ReferenceKind::Write),
        (ProtocolReferenceKind::ReadWrite, ReferenceKind::ReadWrite),
        (ProtocolReferenceKind::Constructor, ReferenceKind::Constructor),
        (ProtocolReferenceKind::Name, ReferenceKind::Name),
        (ProtocolReferenceKind::Other, ReferenceKind::Other),
    ];
    let places = kinds.map(|(kind, _)| ProtocolReferencePlace { kind, ..place_in(Path::new("C:/Shop/Use.cs")) });
    running.tell(vec![definition(0)], places.to_vec());

    // Act
    let found = running.next_found();

    // Assert
    assert_eq!(found.places.iter().map(|place| place.kind).collect::<Vec<ReferenceKind>>(), kinds.map(|(_, kind)| kind));
}

/// Covers FINDREF-026: a batch counts as taken when whoever searches asks for more, each once, and also one that tells nothing.
#[test]
fn next_when_a_batch_was_dealt_with_should_say_that_it_was_taken() {
    // Arrange
    let mut running = RunningSearch::begin();
    running.tell(vec![definition(0)], Vec::new());
    running.next_found();
    let is_taken = |message: &MessageToHost, request_id: RequestId| matches!(message, MessageToHost::ReferencesTakenNotification(taken) if taken.request_id == request_id && taken.batch_count.get() == 1);
    // This is written behind all that was said until now, so it marks the end of what to look at.
    drop(running.document.count_references(&TextSnapshot::new(TEXT, TextVersion::new(3)), ByteOffset::new(0), 9));
    running.host.receive_until(|message| matches!(message, MessageToHost::CountReferencesRequest(_))).expect("the marking request comes");
    let count_before = running.host.received().iter().filter(|message| is_taken(message, running.request.request_id)).count();
    running.tell(Vec::new(), Vec::new());
    running.tell(Vec::new(), vec![place_in(Path::new("C:/Shop/Use.cs"))]);

    // Act
    let found = running.next_found();

    // Assert
    assert_eq!((count_before, found.places.len()), (0, 1));
    running.end(FindReferencesOutcome::Completed { symbol: "Shelf".to_owned(), has_more: false });
    running.next().expect("the search ends");
    drop(running.document);
    running.host.receive_until(|message| matches!(message, MessageToHost::DocumentClosedNotification(_))).expect("the document is closed last");
    assert_eq!(running.host.received().iter().filter(|message| is_taken(message, running.request.request_id)).count(), 3);
}

/// Covers FINDREF-028: what makes no sense is left out, and what stands before and behind it is told.
#[test]
fn next_when_a_place_makes_no_sense_should_leave_out_only_that() {
    // Arrange
    let file = Path::new("C:/Shop/Use.cs");
    let sensible = place_in(file);
    let cases = [
        ("a definition that was not told", ProtocolReferencePlace { definition: 1, ..sensible.clone() }),
        ("an end on the line before", ProtocolReferencePlace { end_line: 1, ..sensible.clone() }),
        ("an end in the column before", ProtocolReferencePlace { end_column: 4, ..sensible.clone() }),
        ("a line 0", ProtocolReferencePlace { start_line: 0, ..sensible.clone() }),
        ("lines 0", ProtocolReferencePlace { start_line: 0, end_line: 0, ..sensible.clone() }),
        ("a column 0", ProtocolReferencePlace { start_column: 0, ..sensible.clone() }),
        ("an end in column 0", ProtocolReferencePlace { end_line: 3, end_column: 0, ..sensible.clone() }),
        ("a mark that ends before it begins", ProtocolReferencePlace { code_start: 9, code_end: 4, ..sensible.clone() }),
        ("a mark that ends behind the code", ProtocolReferencePlace { code_end: 13, ..sensible.clone() }),
        ("a mark behind the code", ProtocolReferencePlace { code_start: u32::MAX, code_end: u32::MAX, ..sensible.clone() }),
        (
            "a mark that cuts a character",
            ProtocolReferencePlace {
                code: vec![ProtocolDescriptionPart { text: "𝄞 Shelf".to_owned(), classification: None }],
                code_start: 1,
                code_end: 8,
                ..sensible.clone()
            },
        ),
        ("a mark in no code", ProtocolReferencePlace { code: Vec::new(), ..sensible.clone() }),
    ];

    for (case, wrong) in cases {
        let mut running = RunningSearch::begin();
        running.tell(vec![definition(0)], vec![sensible.clone(), wrong, ProtocolReferencePlace { start_line: 9, end_line: 9, ..sensible.clone() }]);

        // Act
        let found = running.next_found();

        // Assert
        assert_eq!(ends_of(&found), [[2, 5, 2, 10], [9, 5, 9, 10]], "case: {case}");
    }
}

/// Covers FINDREF-028: of two definitions with a number the first one counts, and of a place that is not whole none does.
#[test]
fn next_when_definitions_make_no_sense_should_keep_what_does() {
    // Arrange
    let mut running = RunningSearch::begin();
    let placed = |number: u32, path: Option<&str>, line: Option<u32>, column: Option<u32>| ProtocolReferenceDefinition {
        path: path.map(str::to_owned),
        line,
        column,
        ..definition(number)
    };
    let file = Some("C:/Shop/Shelf.cs");
    let first = vec![placed(0, file, Some(1), Some(2)), placed(0, file, Some(3), Some(4)), placed(1, file, None, Some(2)), placed(2, None, Some(1), Some(2))];
    running.tell(first, Vec::new());
    running.tell(vec![placed(1, file, Some(5), Some(6)), placed(3, file, Some(0), Some(1)), placed(4, file, Some(1), Some(0))], Vec::new());

    // Act
    let told = [running.next_found(), running.next_found()];

    // Assert
    let declarations = told.map(|found| {
        let place_of = |definition: ReferenceDefinition| (definition.number, definition.declaration.map(|place| (place.line, place.column)));
        found.definitions.into_iter().map(place_of).collect::<Vec<(u32, Option<(u32, u32)>)>>()
    });
    assert_eq!(declarations, [vec![(0, Some((1, 2))), (1, None), (2, None)], vec![(3, None), (4, None)]]);
}

/// Covers FINDREF-026 to FINDREF-028: larger batches than agreed count as any other, what comes behind the limit is left out, and the end says that there is
/// more.
#[test]
fn next_when_there_are_more_places_than_the_limit_should_leave_out_the_rest() {
    for (extra_count, is_more_expected) in [(0, false), (1, true)] {
        // Arrange
        let mut running = RunningSearch::begin();
        let place = place_in(Path::new("C:/Shop/Use.cs"));
        running.tell(vec![definition(0)], vec![place.clone(); 60_000]);
        let first = running.next_found().places.len();
        running.tell(Vec::new(), vec![place.clone(); 40_000 + extra_count]);
        let second = running.next_found().places.len();
        running.tell(Vec::new(), vec![place; extra_count]);
        running.end(FindReferencesOutcome::Completed { symbol: "Shelf".to_owned(), has_more: false });

        // Act
        let end = running.next();

        // Assert
        assert_eq!((first, second), (60_000, 40_000), "{extra_count} places too many");
        assert_eq!(end, Ok(ReferenceSearchStep::Finished { symbol: "Shelf".to_owned(), has_more: is_more_expected }), "{extra_count} places too many");
    }
}

/// Covers FINDREF-029: a place is mapped through the changes since the search began, and left out when its name was changed.
#[test]
fn next_when_the_text_has_changed_since_should_map_the_places() {
    // Arrange
    let line = "// é𝄞\n".len();
    let cases = [
        ("a line above", (0, 0), "\n", Some([3, 5, 3, 10])),
        ("the line above is deleted", (0, line), "", Some([1, 5, 1, 10])),
        ("characters of several units before the name", (line, line), "/*é𝄞*/", Some([2, 12, 2, 17])),
        ("a line break before the name", (line + 3, line + 4), "\n", Some([3, 1, 3, 6])),
        ("text directly behind the name", (line + 9, line + 11), "[]", Some([2, 5, 2, 10])),
        ("a line below", (TEXT.len(), TEXT.len()), "\n", Some([2, 5, 2, 10])),
        ("a change inside the name", (line + 5, line + 6), "x", None),
        ("a character inside the name", (line + 5, line + 5), "x", None),
        ("the name is deleted", (line + 4, line + 9), "", None),
        ("the end of the name and more is replaced", (line + 8, line + 10), "x", None),
        ("everything is replaced", (0, TEXT.len()), "new Shelf();", None),
    ];

    for (case, replaced, new, expected) in cases {
        let mut running = RunningSearch::begin();
        running.change(TEXT, replaced, new);
        running.tell(vec![definition(0)], vec![place_in(&RunningSearch::path()), place_in(Path::new("C:/Shop/Use.cs"))]);

        // Act
        let found = running.next_found();

        // Assert
        let expected: Vec<[u32; 4]> = expected.into_iter().chain([[2, 5, 2, 10]]).collect();
        assert_eq!(ends_of(&found), expected, "case: {case}");
    }
}

/// Covers FINDREF-029: several changes count one after the other, up to when the batch is asked for, and also for the place of a declaration.
#[test]
fn next_when_the_text_changes_between_batches_should_map_through_all_changes() {
    // Arrange
    let mut running = RunningSearch::begin();
    let path = RunningSearch::path();
    let declared = ProtocolReferenceDefinition { path: Some(path.to_string_lossy().into_owned()), line: Some(2), column: Some(5), ..definition(0) };
    let once = running.change(TEXT, (0, 0), "\n");
    running.tell(vec![declared], vec![place_in(&path)]);
    let first = running.next_found();
    running.tell(Vec::new(), vec![place_in(&path)]);
    running.change(&once, (0, 0), "\n\n");

    // Act
    let second = running.next_found();

    // Assert
    let declaration = first.definitions.first().and_then(|told| told.declaration.as_ref()).map(|place| (place.line, place.column));
    assert_eq!((declaration, ends_of(&first), ends_of(&second)), (Some((3, 5)), vec![[3, 5, 3, 10]], vec![[5, 5, 5, 10]]));
}

/// Covers FINDREF-029 and rule 25: nobody knows where a name went by unknown edits, so its place is left out.
#[test]
fn next_when_the_edits_since_are_not_known_should_leave_out_the_places() {
    // Arrange
    let mut running = RunningSearch::begin();
    running.document.update(&TextSnapshot::new("new Shelf();\n\n", TextVersion::new(4)), None);
    running.tell(vec![definition(0)], vec![place_in(&RunningSearch::path()), place_in(Path::new("C:/Shop/Use.cs"))]);

    // Act
    let found = running.next_found();

    // Assert
    assert_eq!(found.places.iter().map(|place| &*place.path).collect::<Vec<&Path>>(), [Path::new("C:/Shop/Use.cs")]);
}

/// Covers FINDREF-029: a file that was opened and changed since the search began is mapped, and one that was closed since is taken as it is.
#[test]
fn next_when_files_were_opened_or_closed_since_should_go_by_the_open_ones() {
    // Arrange
    let mut running = RunningSearch::begin();
    let other_path = env::temp_dir().join("Use.cs");
    let mut other = running.service.open_document(&other_path, &TextSnapshot::new(TEXT, TextVersion::new(1)));
    let change = TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(1) };
    other.update(&TextSnapshot::new(&format!("\n{TEXT}"), TextVersion::new(2)), Some(change.into()));
    running.tell(vec![definition(0)], vec![place_in(&other_path)]);
    let while_open = running.next_found();
    drop(other);
    running.tell(Vec::new(), vec![place_in(&other_path)]);

    // Act
    let once_closed = running.next_found();

    // Assert
    assert_eq!((ends_of(&while_open), ends_of(&once_closed)), (vec![[3, 5, 3, 10]], vec![[2, 5, 2, 10]]));
}

/// Covers FINDREF-027 and FINDREF-028: a search that does not finish says why, behind what was found, and then nothing more.
#[test]
fn next_when_the_search_does_not_finish_should_fail_behind_what_was_found() {
    // Arrange
    let failed = LanguageServiceError::Failed { message: "no compilation for é".to_owned() };
    let cases = [
        ("cancelled", Some(FindReferencesOutcome::Cancelled), Some(LanguageServiceError::Outdated)),
        ("failed", Some(FindReferencesOutcome::Failed { message: "no compilation for é".to_owned() }), Some(failed)),
        ("the host stopped", None, None),
    ];

    for (case, outcome, expected) in cases {
        let mut running = RunningSearch::begin();
        running.tell(vec![definition(0)], vec![place_in(Path::new("C:/Shop/Use.cs"))]);
        match outcome {
            Some(outcome) => running.end(outcome),
            None => running.host.send_bytes(b"no message\n").expect("the client reads the host's messages"),
        }

        // Act
        let steps = [(); 3].map(|()| running.next());

        // Assert
        let [found, end, behind_end] = steps;
        assert!(matches!(found, Ok(ReferenceSearchStep::Found(_))), "case: {case}: {found:?}");
        match expected {
            Some(expected) => assert_eq!(end, Err(expected), "case: {case}"),
            None => assert!(matches!(end, Err(LanguageServiceError::Unavailable { .. })), "case: {case}: {end:?}"),
        }
        assert_eq!(behind_end, Err(LanguageServiceError::Outdated), "case: {case}");
    }
}

/// Covers FINDREF-005 and FINDREF-024: a search that is dropped is cancelled, and a change of the text cancels none.
#[test]
fn drop_when_the_search_runs_should_cancel_it_at_the_host() {
    // Arrange
    let mut running = RunningSearch::begin();
    running.change(TEXT, (0, 0), "\n");
    let is_waiting = running.search.next().as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending();
    let request_id = running.request.request_id;

    // Act
    drop(running.search);

    // Assert
    let cancellation = running.host.receive_until(|message| matches!(message, MessageToHost::CancelRequestNotification(_)));
    assert!(is_waiting, "a change of the text ended the search");
    assert_eq!(cancellation, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id })));
}
