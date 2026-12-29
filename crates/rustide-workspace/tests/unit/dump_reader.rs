//! Unit tests for [`DumpReader`], with a host that the test plays.

use std::{fs, path::Path, thread, time::Duration};

use rustide_heap_snapshot::HeapSnapshotError;
use rustide_host_protocol::{
    DumpFigures, DumpLimit, DumpReadProgressNotification, DumpRefusal, MessageFromHost, MessageToHost, ReadDumpOutcome, ReadDumpRequest, ReadDumpResponse,
    RequestId,
};
use tempfile::TempDir;

use super::DumpReader;
use crate::{
    MemorySnapshotError, MemorySnapshotStage, SnapshotDumpError,
    fixtures::{FakeHostProcess, FakeLanguageHost},
    snapshot_folder::SnapshotFolder,
    snapshot_work::SnapshotWork,
};

/// The figures of the files that [`write_files`] writes.
fn figures() -> DumpFigures {
    DumpFigures { address_length: 8, object_count: 2, reference_count: 1, heap_length: 4, contents_length: 8, layouts_length: 7, missing_byte_count: 1 }
}

/// Writes files with the lengths of [`figures`] where `request` wants them.
fn write_files(request: &ReadDumpRequest) {
    for (path, content) in [(&request.heap_path, "heap"), (&request.contents_path, "contents"), (&request.layouts_path, "layouts")] {
        fs::write(path, content).expect("the folder is there");
    }
}

/// Returns the answer to the request `id` that says `outcome`.
fn response(id: u64, outcome: ReadDumpOutcome) -> MessageFromHost {
    MessageFromHost::ReadDumpResponse(ReadDumpResponse { request_id: RequestId::new(id), outcome })
}

/// Has a host read a dump that does what `play` does with the request, once it has said that it is ready. The host may be silent for `silence_limit`.
#[expect(clippy::unwrap_in_result, reason = "What fails here is no part of what the tests look at, and a test cannot go on without it.")]
fn read(
    work: &SnapshotWork,
    silence_limit: Duration,
    play: impl FnOnce(&mut FakeHostProcess, &ReadDumpRequest) + Send + 'static,
) -> Result<DumpFigures, MemorySnapshotError> {
    let parent = TempDir::new().expect("a folder can be created");
    let folder = SnapshotFolder::create_in(parent.path()).expect("a folder can be created");
    let fake = FakeLanguageHost::default();
    let connection = fake.connector()().expect("the host starts");
    let mut host = fake.next_start().expect("the host has started");
    let playing = thread::spawn(move || {
        host.send_ready().expect("somebody listens");
        if let Some(MessageToHost::ReadDumpRequest(request)) = host.receive() {
            play(&mut host, &request);
        }
        // It stays until it is let go, as a real one does.
        host.wait_until_closed();
    });
    let result = DumpReader { work, silence_limit }.read(connection, Path::new("shop.dmp"), &folder);
    playing.join().expect("the host does not fail");
    result
}

/// Returns work that nobody has canceled.
fn work() -> SnapshotWork {
    SnapshotWork::beginning_with(1, MemorySnapshotStage::ReadingDump)
}

/// How long a host may be silent that is not.
const LONG: Duration = Duration::from_secs(60);

/// Covers MEMPROF-104 and MEMPROF-113: the host is asked once for the dump, its progress is shown, and its files are taken when they are as it says.
#[test]
fn read_when_the_host_answers_should_return_what_it_has_found() {
    // Arrange
    let work = work();

    // Act
    let result = read(&work, LONG, |host, request| {
        assert_eq!(request.dump_path, "shop.dmp");
        assert!(request.minimum_free_bytes > 0);
        write_files(request);
        for object_count in [1, 2] {
            let progress = DumpReadProgressNotification { request_id: request.request_id, object_count };
            host.send(&MessageFromHost::DumpReadProgressNotification(progress)).expect("somebody listens");
        }
        host.send(&response(request.request_id.get(), ReadDumpOutcome::Read(figures()))).expect("somebody listens");
    });

    // Assert
    assert_eq!(result, Ok(figures()));
    assert_eq!(work.progress().object_count, 2);
}

/// Covers MEMPROF-114: each reason of the host has its error, and what it names is cut and has no signs that disguise it.
#[test]
fn read_when_the_host_refuses_should_say_why() {
    // Arrange
    let long = "9".repeat(5_000);
    let cases = [
        (DumpRefusal::Unreadable {}, SnapshotDumpError::Unreadable),
        (DumpRefusal::NoRuntime {}, SnapshotDumpError::NoRuntime),
        (DumpRefusal::NoHeap {}, SnapshotDumpError::NoHeap),
        (DumpRefusal::MissingRuntimePart { runtime_version: long }, SnapshotDumpError::MissingRuntimePart { runtime_version: "9".repeat(100) }),
        (DumpRefusal::OtherComputer { system: "li\nnux".to_owned() }, SnapshotDumpError::OtherComputer { system: "li\u{FFFD}nux".to_owned() }),
        (DumpRefusal::TooLarge { limit: DumpLimit::Fields }, SnapshotDumpError::TooLarge { what: "fields" }),
        (DumpRefusal::TooLittleSpace {}, SnapshotDumpError::TooLittleSpace),
        (DumpRefusal::NotWritable {}, SnapshotDumpError::NotWritable),
    ];

    for (reason, expected) in cases {
        // Act
        let result = read(&work(), LONG, move |host, _| host.send(&response(1, ReadDumpOutcome::Refused { reason })).expect("somebody listens"));

        // Assert
        assert_eq!(result, Err(expected.into()));
    }
}

/// Covers MEMPROF-124: figures that are not those of the files are not believed.
#[test]
fn read_when_the_figures_are_wrong_should_fail() {
    // Arrange
    let wrong = [
        DumpFigures { heap_length: 5, ..figures() },
        DumpFigures { contents_length: u64::MAX, ..figures() },
        DumpFigures { layouts_length: 0, ..figures() },
        DumpFigures { missing_byte_count: 9, ..figures() },
    ];

    for told in wrong {
        // Act
        let result = read(&work(), LONG, move |host, request| {
            write_files(request);
            host.send(&response(1, ReadDumpOutcome::Read(told))).expect("somebody listens");
        });

        // Assert
        assert_eq!(result, Err(SnapshotDumpError::Contradiction.into()), "{told:?}");
    }
}

/// Covers MEMPROF-124: an answer without the files, one to another request, nonsense, and an end by itself.
#[test]
fn read_when_the_host_misbehaves_should_fail() {
    // Arrange
    type Play = fn(&mut FakeHostProcess);
    let cases: [(&str, Play, SnapshotDumpError); 5] = [
        ("no files", |host| host.send(&response(1, ReadDumpOutcome::Read(figures()))).expect("somebody listens"), SnapshotDumpError::Contradiction),
        ("another request", |host| host.send(&response(2, ReadDumpOutcome::Read(figures()))).expect("somebody listens"), SnapshotDumpError::Contradiction),
        ("ready again", |host| host.send_ready().expect("somebody listens"), SnapshotDumpError::Contradiction),
        ("nonsense", |host| host.send_bytes(b"a secret\n").expect("somebody listens"), SnapshotDumpError::Contradiction),
        ("canceled by itself", |host| host.send(&response(1, ReadDumpOutcome::Cancelled {})).expect("somebody listens"), SnapshotDumpError::ReaderEnded),
    ];

    for (case, play, expected) in cases {
        // Act
        let result = read(&work(), LONG, move |host, _| play(host));

        // Assert
        assert_eq!(result, Err(expected.into()), "{case}");
    }
}

/// Covers MEMPROF-124: a host that ends or hangs ends the waiting.
#[test]
fn read_when_nothing_comes_any_more_should_fail() {
    // Arrange
    let parent = TempDir::new().expect("a folder can be created");
    let folder = SnapshotFolder::create_in(parent.path()).expect("a folder can be created");
    let fake = FakeLanguageHost::default();
    let connection = fake.connector()().expect("the host starts");
    fake.next_start().expect("the host has started").exit();
    let work = work();

    // Act
    let ended = DumpReader { work: &work, silence_limit: LONG }.read(connection, Path::new("shop.dmp"), &folder);
    let silent = read(&work, Duration::ZERO, |_, _| {});

    // Assert
    assert_eq!(ended, Err(SnapshotDumpError::ReaderEnded.into()));
    assert_eq!(silent, Err(SnapshotDumpError::ReaderSilent { seconds: 0 }.into()));
}

/// Covers MEMPROF-106: a cancellation ends the host.
#[test]
fn read_when_canceled_should_let_go_of_the_host() {
    // Arrange
    let work = work();
    work.cancel();

    // Act
    let result = read(&work, LONG, |_, _| {});

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled.into()));
}
