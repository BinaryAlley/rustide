//! Integration tests for how [`rustide_csharp::CSharpLanguageService`] asks the language host for the methods that use a member, and for what it makes of right
//! and wrong answers (REFHINT-033 and REFHINT-034 in specs/editor/reference-hints.md).

use std::{
    env, io,
    path::PathBuf,
    task::{Context, Waker},
};

use rustide_csharp::CSharpLanguageService;
use rustide_host_protocol::{
    CallingMethod as ProtocolCallingMethod, CancelRequestNotification, FindCallersOutcome, FindCallersRequest, FindCallersResponse, MessageFromHost,
    MessageToHost, RequestId, Utf16Offset,
};
use rustide_language::{CallingMethod, LanguageDocument, LanguageService, LanguageServiceError, PendingCallers};
use rustide_text::{ByteOffset, TextChange, TextSnapshot, TextVersion};
use rustide_workspace::fixtures::{FakeHostProcess, FakeLanguageHost};

/// A text in which the name `Shelf` begins at byte 16 and at UTF-16 unit 13.
const TEXT: &str = "// é𝄞\nclass Shelf { }";

/// Where the name begins in [`TEXT`].
const NAME: ByteOffset = ByteOffset::new(16);

/// An open document and the language host that the test plays.
struct AskedHost {
    /// Whoever starts hosts and waits for answers.
    fake_host: FakeLanguageHost,
    /// The host that was started.
    host: FakeHostProcess,
    /// The open document.
    document: Box<dyn LanguageDocument>,
    /// Its text.
    snapshot: TextSnapshot,
    /// The service the document belongs to.
    _service: CSharpLanguageService,
}

impl AskedHost {
    /// Opens [`TEXT`] in version 4 at a host that is ready.
    ///
    /// # Errors
    ///
    /// Returns why there is no such host.
    fn open() -> Result<Self, String> {
        let fake_host = FakeLanguageHost::default();
        let service = CSharpLanguageService::new(fake_host.client());
        let snapshot = TextSnapshot::new(TEXT, TextVersion::new(4));
        let document = service.open_document(&document_path(), &snapshot);
        let mut host = fake_host.next_start().ok_or("opening a document starts no host")?;
        host.send_ready().map_err(|error| error.to_string())?;
        Ok(Self { fake_host, host, document, snapshot, _service: service })
    }

    /// Asks for the methods of `projects`, and returns the answer to come with the request that the host got.
    ///
    /// # Errors
    ///
    /// Returns that there is an answer already, or that the host got no request.
    fn ask(&mut self, projects: &[PathBuf]) -> Result<(PendingCallers, FindCallersRequest), String> {
        let mut callers = self.document.find_callers(&self.snapshot, NAME, projects);
        if callers.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_ready() {
            return Err("there is an answer before the host has given one".to_owned());
        }
        let Some(MessageToHost::FindCallersRequest(request)) = self.host.receive_until(|message| matches!(message, MessageToHost::FindCallersRequest(_)))
        else {
            return Err("the service does not ask the host for the methods".to_owned());
        };
        Ok((callers, request))
    }

    /// Answers `request_id` with `outcome`.
    ///
    /// # Errors
    ///
    /// Returns why the client does not read the answer.
    fn answer(&mut self, request_id: RequestId, outcome: FindCallersOutcome) -> io::Result<()> {
        self.host.send(&MessageFromHost::FindCallersResponse(FindCallersResponse { request_id, outcome }))
    }
}

/// Returns the path of the open document.
fn document_path() -> PathBuf {
    env::temp_dir().join("Shelf.cs")
}

/// Returns the outcome with one method called `name`.
fn completed_with(name: &str) -> FindCallersOutcome {
    let caller =
        ProtocolCallingMethod { project_path: "C:/Sample/Tests.csproj".to_owned(), type_name: "Sample.ShelfTests".to_owned(), method_name: name.to_owned() };
    FindCallersOutcome::Completed { callers: vec![caller] }
}

/// Returns the method that [`completed_with`] names.
fn method_called(name: &str) -> CallingMethod {
    CallingMethod { project_path: PathBuf::from("C:/Sample/Tests.csproj"), type_name: "Sample.ShelfTests".to_owned(), method_name: name.to_owned() }
}

/// Covers REFHINT-033: the place goes out in UTF-16, with the version of the text and every project.
#[test]
fn find_callers_when_called_should_ask_the_host_with_every_field() {
    // Arrange
    let mut asked = AskedHost::open().expect("a host is ready");
    let projects = [env::temp_dir().join("Tests.csproj"), env::temp_dir().join("é𝄞.csproj")];

    // Act
    let (_callers, request) = asked.ask(&projects).expect("the host is asked");

    // Assert
    let expected = FindCallersRequest {
        request_id: request.request_id,
        path: document_path().to_string_lossy().into_owned(),
        version: 4,
        position: Utf16Offset::new(13),
        project_paths: projects.iter().map(|project| project.to_string_lossy().into_owned()).collect(),
    };
    assert_eq!(request, expected);
}

/// Covers REFHINT-033 and REFHINT-034: after an edit the new text counts.
#[test]
fn find_callers_when_called_after_an_update_should_ask_about_the_updated_version() {
    // Arrange
    let mut asked = AskedHost::open().expect("a host is ready");
    let updated = TextSnapshot::new(&format!("é{TEXT}"), TextVersion::new(5));
    asked.document.update(&updated, Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(2) }.into()));

    // Act
    let mut callers = asked.document.find_callers(&updated, ByteOffset::new(18), &[env::temp_dir().join("Tests.csproj")]);

    // Assert
    assert!(callers.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let message = asked.host.receive_until(|message| matches!(message, MessageToHost::FindCallersRequest(_)));
    assert!(
        matches!(&message, Some(MessageToHost::FindCallersRequest(request)) if request.version == 5 && request.position == Utf16Offset::new(14)),
        "received: {message:?}"
    );
}

/// Covers REFHINT-033: every ending comes back as what it means.
#[test]
fn find_callers_when_the_host_answers_should_return_what_it_says() {
    // Arrange
    let mut asked = AskedHost::open().expect("a host is ready");
    let cases = [
        ("a method", completed_with("Holds"), Ok(vec![method_called("Holds")])),
        ("a method of other characters", completed_with("é𝄞"), Ok(vec![method_called("é𝄞")])),
        ("no method", FindCallersOutcome::Completed { callers: Vec::new() }, Ok(Vec::new())),
        ("cancelled", FindCallersOutcome::Cancelled, Err(LanguageServiceError::Outdated)),
        ("failed", FindCallersOutcome::Failed { message: "no é𝄞".to_owned() }, Err(LanguageServiceError::Failed { message: "no é𝄞".to_owned() })),
    ];

    for (case, outcome, expected) in cases {
        let (callers, request) = asked.ask(&[PathBuf::from("C:/Sample/Tests.csproj")]).expect("the host is asked");
        asked.answer(request.request_id, outcome).expect("the client reads the host's messages");

        // Act
        let result = asked.fake_host.wait_for(callers);

        // Assert
        assert_eq!(result, Some(expected), "case: {case}");
    }
}

/// Covers REFHINT-033 and REFHINT-034: two requests are answered each with its own, also in the other order, and an answer that nobody asked for is ignored.
#[test]
fn find_callers_when_answers_come_in_another_order_should_return_each_its_own() {
    // Arrange
    let mut asked = AskedHost::open().expect("a host is ready");
    let projects = [PathBuf::from("C:/Sample/Tests.csproj")];
    let (first, first_request) = asked.ask(&projects).expect("the host is asked");
    let (second, second_request) = asked.ask(&projects).expect("the host is asked");
    asked.answer(RequestId::new(u64::MAX), completed_with("Nobody")).expect("the client reads the host's messages");
    asked.answer(second_request.request_id, completed_with("Second")).expect("the client reads the host's messages");
    asked.answer(first_request.request_id, completed_with("First")).expect("the client reads the host's messages");

    // Act
    let results = (asked.fake_host.wait_for(first), asked.fake_host.wait_for(second));

    // Assert
    assert_eq!(results, (Some(Ok(vec![method_called("First")])), Some(Ok(vec![method_called("Second")]))));
}

/// Covers REFHINT-034: an answer that nobody needs any more is cancelled, and its late answer changes nothing for the next.
#[test]
fn find_callers_when_the_answer_is_dropped_should_cancel_the_request_and_ignore_its_late_answer() {
    // Arrange
    let mut asked = AskedHost::open().expect("a host is ready");
    let projects = [PathBuf::from("C:/Sample/Tests.csproj")];
    let (dropped, request) = asked.ask(&projects).expect("the host is asked");

    // Act
    drop(dropped);

    // Assert
    let message = asked.host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
    let (next, next_request) = asked.ask(&projects).expect("the host is asked");
    asked.answer(request.request_id, completed_with("Late")).expect("the client reads the host's messages");
    asked.answer(next_request.request_id, completed_with("Next")).expect("the client reads the host's messages");
    assert_eq!(asked.fake_host.wait_for(next), Some(Ok(vec![method_called("Next")])));
}

/// Covers REFHINT-034 with REFHINT-015: a host that ends meanwhile, by itself or in the middle of its answer, or that writes something that is no answer, ends
/// the request.
#[test]
fn find_callers_when_the_host_ends_before_a_whole_answer_should_return_unavailable() {
    // Arrange
    let cases: [(&str, &[u8]); 4] = [
        ("before it says anything", b""),
        ("in the middle of a line", br#"{"type":"findCallersResponse","body":{"requestId":1,"outcome":{"kind":"comp"#),
        ("behind bytes that are no text", b"\xFF\xFE\xD8\n"),
        ("behind an answer without its methods", b"{\"type\":\"findCallersResponse\",\"body\":{\"requestId\":1,\"outcome\":{\"kind\":\"completed\"}}}\n"),
    ];

    for (case, bytes) in cases {
        let mut asked = AskedHost::open().expect("a host is ready");
        let (callers, _request) = asked.ask(&[PathBuf::from("C:/Sample/Tests.csproj")]).expect("the host is asked");
        asked.host.send_bytes(bytes).expect("the client reads the host's messages");
        asked.host.exit();

        // Act
        let result = asked.fake_host.wait_for(callers);

        // Assert
        assert!(matches!(result, Some(Err(LanguageServiceError::Unavailable { .. }))), "case: {case}, unexpected result: {result:?}");
    }
}
