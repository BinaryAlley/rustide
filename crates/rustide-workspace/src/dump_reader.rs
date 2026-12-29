//! The [`DumpReader`] type.

use std::{
    fs,
    io::{BufRead, Read as _},
    path::Path,
    sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel},
    thread,
    time::{Duration, Instant},
};

use rustide_host_protocol::{DumpFigures, DumpLimit, DumpRefusal, MessageFromHost, MessageToHost, ReadDumpOutcome, ReadDumpRequest, RequestId};
use rustide_process_diagnostics::HeapSnapshotCapture;

use crate::{
    HostConnection, HostMessageError, MemorySnapshotError, SnapshotDumpError,
    host_messages::{read_host_message, read_host_ready, write_host_message},
    shown_program_name,
    snapshot_folder::SnapshotFolder,
    snapshot_work::SnapshotWork,
};

/// The number of the one request that each host gets.
const REQUEST: RequestId = RequestId::new(1);
/// How many messages wait to be taken, before the host has to wait itself.
const NEWS_LIMIT: usize = 16;
/// The most bytes that a host may say in all. It says a few numbers four times in a second, so this is more than a day of them.
const OUTPUT_LIMIT: u64 = 64 * 1024 * 1024;
/// How long the host is waited for before it is looked whether somebody has canceled.
const LOOK_INTERVAL: Duration = Duration::from_millis(100);
/// The most characters of a version or a system that the host names.
const MAXIMUM_NAME_LENGTH: usize = 100;

/// Has a host read a dump into the files of a folder, in a process of its own (MEMPROF-113). Neither the dump nor the host is trusted: the host can end, hang,
/// say too much or something that is wrong, and is ended by force in any case (MEMPROF-124).
#[derive(Debug, Clone, Copy)]
pub(crate) struct DumpReader<'work> {
    /// Takes the progress, and knows whether somebody has canceled.
    pub(crate) work: &'work SnapshotWork,
    /// How long the host may say nothing.
    pub(crate) silence_limit: Duration,
}

/// Something that a host says.
#[derive(Debug)]
enum HostNews {
    /// It can be asked.
    Ready,
    /// A message.
    Message(Box<MessageFromHost>),
    /// It has ended or cannot be understood. Nothing follows.
    Broken(HostMessageError),
}

impl DumpReader<'_> {
    /// Has the host behind `connection` read the dump at `dump` into the files of `folder`, and returns what it has found. When this returns, the host has
    /// ended.
    ///
    /// # Errors
    ///
    /// Returns a [`SnapshotDumpError`] when there is no good answer, and [`MemorySnapshotError::Unusable`] when somebody has canceled.
    pub(crate) fn read(self, connection: HostConnection, dump: &Path, folder: &SnapshotFolder) -> Result<DumpFigures, MemorySnapshotError> {
        let HostConnection { reader, mut writer, process } = connection;
        let outcome = request_for(dump, folder).and_then(|request| {
            let news = listen(reader)?;
            self.converse(&news, &request, |message| write_host_message(&mut *writer, message))
        });
        drop(writer);
        // It has answered, or nobody wants its answer any more, so it is not waited for. Its files can only be deleted when it is gone.
        if let Some(process) = process {
            if let Err(error) = process.end_by_force() {
                tracing::warn!(%error, "a host that reads a dump could not be ended and may run on");
            } else if let Err(error) = process.wait() {
                tracing::warn!(%error, "it is not known whether a host that reads a dump has ended");
            }
        }
        let figures = outcome?;
        check_figures(&figures, folder)?;
        Ok(figures)
    }

    /// Sends `request` with `send` when the host is ready, and waits for its answer among its `news`.
    fn converse(
        self,
        news: &Receiver<HostNews>,
        request: &ReadDumpRequest,
        mut send: impl FnMut(&MessageToHost) -> Result<(), HostMessageError>,
    ) -> Result<DumpFigures, MemorySnapshotError> {
        let mut last_word = Instant::now();
        let mut is_asked = false;
        loop {
            self.work.check()?;
            let told = match news.recv_timeout(LOOK_INTERVAL) {
                Ok(told) => told,
                Err(RecvTimeoutError::Disconnected) => return Err(SnapshotDumpError::ReaderEnded.into()),
                Err(RecvTimeoutError::Timeout) if last_word.elapsed() < self.silence_limit => continue,
                Err(RecvTimeoutError::Timeout) => return Err(SnapshotDumpError::ReaderSilent { seconds: self.silence_limit.as_secs() }.into()),
            };
            last_word = Instant::now();
            match told {
                HostNews::Ready if !is_asked => {
                    is_asked = true;
                    send(&MessageToHost::ReadDumpRequest(request.clone())).map_err(|error| not_started(&error))?;
                }
                HostNews::Broken(HostMessageError::Exited) => return Err(SnapshotDumpError::ReaderEnded.into()),
                HostNews::Broken(error) if !is_asked => return Err(not_started(&error).into()),
                // The reason could quote what the host said, which can be from the dump.
                HostNews::Broken(_) | HostNews::Ready => return Err(SnapshotDumpError::Contradiction.into()),
                HostNews::Message(message) => {
                    if let Some(outcome) = self.take(*message)? {
                        return figures_of(outcome);
                    }
                }
            }
        }
    }

    /// Takes in `message`, and returns how the reading has ended when it says that.
    fn take(self, message: MessageFromHost) -> Result<Option<ReadDumpOutcome>, SnapshotDumpError> {
        if let MessageFromHost::DumpReadProgressNotification(progress) = &message
            && progress.request_id == REQUEST
        {
            self.work.tell_read_objects(progress.object_count);
            return Ok(None);
        }
        if let MessageFromHost::ReadDumpResponse(response) = message
            && response.request_id == REQUEST
        {
            return Ok(Some(response.outcome));
        }
        Err(SnapshotDumpError::Contradiction)
    }
}

/// Returns the request to read the dump at `dump` into the files of `folder`.
fn request_for(dump: &Path, folder: &SnapshotFolder) -> Result<ReadDumpRequest, MemorySnapshotError> {
    // The protocol has text, and another name would be of another file.
    let text = |path: &Path| path.to_str().map(str::to_owned).ok_or(SnapshotDumpError::NotWritable);
    Ok(ReadDumpRequest {
        request_id: REQUEST,
        dump_path: text(dump).map_err(|_| SnapshotDumpError::Unreadable)?,
        heap_path: text(&folder.heap_file())?,
        contents_path: text(&folder.contents_file())?,
        layouts_path: text(&folder.layouts_file())?,
        minimum_free_bytes: HeapSnapshotCapture::MINIMUM_FREE_SPACE,
    })
}

/// Starts a thread that reads what a host says, and returns where that arrives. The thread ends when the host has, or when nobody listens any more.
fn listen(reader: Box<dyn BufRead + Send>) -> Result<Receiver<HostNews>, SnapshotDumpError> {
    let (sender, news) = sync_channel(NEWS_LIMIT);
    let spawned = thread::Builder::new().name("dump reader".to_owned()).spawn(move || {
        // Behind the limit the host seems to have ended, however long its last line is.
        let mut limited = reader.take(OUTPUT_LIMIT);
        forward(&mut limited, &sender);
    });
    spawned.map(|_| news).map_err(|error| SnapshotDumpError::ReaderNotStarted { reason: error.to_string() })
}

/// Sends what `reader` says to `news`, until it says nothing more or nobody listens.
fn forward(reader: &mut dyn BufRead, news: &SyncSender<HostNews>) {
    let mut next = read_host_ready(reader).map(|()| HostNews::Ready);
    loop {
        let told = next.unwrap_or_else(HostNews::Broken);
        let is_last = matches!(told, HostNews::Broken(_));
        if news.send(told).is_err() || is_last {
            return;
        }
        next = read_host_message(reader).map(|message| HostNews::Message(Box::new(message)));
    }
}

/// Returns the error for a host that was never ready to be asked.
fn not_started(error: &HostMessageError) -> SnapshotDumpError {
    SnapshotDumpError::ReaderNotStarted { reason: shown_program_name(&error.to_string()) }
}

/// Returns what was found when `outcome` is a good one.
///
/// # Errors
///
/// Returns the [`SnapshotDumpError`] for the refusal otherwise.
fn figures_of(outcome: ReadDumpOutcome) -> Result<DumpFigures, MemorySnapshotError> {
    match outcome {
        ReadDumpOutcome::Read(figures) => Ok(figures),
        ReadDumpOutcome::Refused { reason } => Err(error_for(reason).into()),
        // Nobody has asked for that.
        ReadDumpOutcome::Cancelled {} => Err(SnapshotDumpError::ReaderEnded.into()),
    }
}

/// Returns the error for a host that refuses for the reason `refusal`.
fn error_for(refusal: DumpRefusal) -> SnapshotDumpError {
    let shown = |text: &str| shown_program_name(text).chars().take(MAXIMUM_NAME_LENGTH).collect();
    match refusal {
        DumpRefusal::Unreadable {} => SnapshotDumpError::Unreadable,
        DumpRefusal::NoRuntime {} => SnapshotDumpError::NoRuntime,
        DumpRefusal::NoHeap {} => SnapshotDumpError::NoHeap,
        DumpRefusal::MissingRuntimePart { runtime_version } => SnapshotDumpError::MissingRuntimePart { runtime_version: shown(&runtime_version) },
        DumpRefusal::OtherComputer { system } => SnapshotDumpError::OtherComputer { system: shown(&system) },
        DumpRefusal::TooLarge { limit } => SnapshotDumpError::TooLarge { what: name_of(limit) },
        DumpRefusal::TooLittleSpace {} => SnapshotDumpError::TooLittleSpace,
        DumpRefusal::NotWritable {} => SnapshotDumpError::NotWritable,
    }
}

/// Returns what there is too much of, as it is shown.
const fn name_of(limit: DumpLimit) -> &'static str {
    match limit {
        DumpLimit::Objects => "objects",
        DumpLimit::References => "references",
        DumpLimit::Types => "types",
        DumpLimit::Fields => "fields",
        DumpLimit::Contents => "bytes of objects",
    }
}

/// Checks that the files of `folder` are as long as `figures` say.
fn check_figures(figures: &DumpFigures, folder: &SnapshotFolder) -> Result<(), SnapshotDumpError> {
    let files = [(folder.heap_file(), figures.heap_length), (folder.contents_file(), figures.contents_length), (folder.layouts_file(), figures.layouts_length)];
    let are_there = files.iter().all(|(path, length)| fs::symlink_metadata(path).is_ok_and(|file| file.is_file() && file.len() == *length));
    if are_there && figures.missing_byte_count <= figures.contents_length { Ok(()) } else { Err(SnapshotDumpError::Contradiction) }
}

#[cfg(test)]
#[path = "../tests/unit/dump_reader.rs"]
mod tests;
