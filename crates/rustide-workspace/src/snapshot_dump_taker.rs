//! The [`DumpSource`] type, and how a [`SnapshotTaker`] takes a snapshot with contents.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use rustide_heap_snapshot::{AddressWidth, HeapSnapshotError, ObjectContents};
use rustide_host_protocol::DumpFigures;
use rustide_process_diagnostics::{HeapSnapshotCapture, SessionClock, ToldHeap};

use crate::{
    MemorySnapshotError, MemorySnapshotStage, ProfiledProgram, SnapshotDumpError,
    dump_reader::DumpReader,
    kept_heap::KeptObjects,
    memory_session_news::{SnapshotEnd, SnapshotNews},
    memory_tools::ProcessMemory,
    memory_watch::MemoryWatch,
    snapshot_file::{SnapshotFile, shared_numbers},
    snapshot_folder::SnapshotFolder,
    snapshot_taker::{SnapshotTaker, ToldFile},
    told_layouts::read_layouts,
};

/// From where the memory of a snapshot with contents comes.
#[derive(Debug, Clone)]
pub(crate) enum DumpSource {
    /// A running program, whose session has the clock. Its runtime writes a dump, which is deleted after it was read (MEMPROF-106).
    Program(ProfiledProgram, SessionClock),
    /// A dump of the user, which stays (MEMPROF-104).
    File(PathBuf),
}

/// What was read from a dump, apart from the heap that lies in a file.
#[derive(Debug, Clone, Copy)]
struct DumpNumbers {
    /// How many bytes the process had, if the operating system told it.
    process_bytes: Option<u64>,
    /// How long the program stood still for the dump, which nobody knows of one that was there already.
    standstill: Option<Duration>,
    /// How long its addresses are.
    width: AddressWidth,
    /// How many bytes of the objects the dump did not have.
    missing_bytes: u64,
}

impl SnapshotTaker {
    /// Takes a snapshot with the texts and values of the program from `source`, and works out everything about it.
    pub(crate) fn take_with_contents(self, source: &DumpSource) {
        let end = self.try_take_with_contents(source);
        self.end(end);
    }

    /// Takes the snapshot, and returns how that has ended.
    fn try_take_with_contents(&self, source: &DumpSource) -> Result<SnapshotEnd, MemorySnapshotError> {
        let folder = self.create_folder()?;
        let (heap, numbers) = self.read_dump_of(source, &folder)?;
        let mut watch = MemoryWatch::new(&self.core.tools);
        let counted = self.count_objects(&heap, &mut watch)?;
        let (objects, unlinked) = counted.into_parts();
        let links = Arc::new(self.link_objects(ToldFile { heap, folder: None }, &objects, unlinked, &mut watch)?);
        // Only now it is known which objects anything holds, and without that the numbers would be wrong (MEMPROF-105).
        let contents = self.read_contents(&objects, numbers.width, &folder, &watch)?;
        let objects = Arc::new(objects.with_contents(Some(folder), (contents, numbers.missing_bytes), &links, self.work.analysis())?);
        let DumpNumbers { process_bytes, standstill, .. } = numbers;
        self.tell(SnapshotNews::Opened { process_bytes, standstill, objects: Arc::clone(&objects) });
        self.tell(SnapshotNews::Linked(Arc::clone(&links)));
        self.finish((&objects, &links), &watch, process_bytes, standstill)
    }

    /// Has the dump of `source` read into the files of `folder`. The dump of a program is deleted after that, also when it has failed.
    fn read_dump_of(&self, source: &DumpSource, folder: &SnapshotFolder) -> Result<(ToldHeap, DumpNumbers), MemorySnapshotError> {
        let (process_bytes, standstill, read) = match source {
            DumpSource::Program(program, clock) => {
                let (process_bytes, standstill) = self.write_dump(program, clock, folder)?;
                let read = self.read_file(&folder.dump_file(), folder);
                if let Err(error) = folder.delete_dump() {
                    // It goes with the folder, or at the next start.
                    tracing::warn!(%error, "the dump of a program could not be deleted yet");
                }
                (process_bytes, Some(standstill), read)
            }
            DumpSource::File(path) => (None, None, self.read_file(path, folder)),
        };
        let figures = read?;
        let width = AddressWidth::from_bytes(figures.address_length).ok_or(SnapshotDumpError::Contradiction)?;
        let counts = (figures.object_count, figures.reference_count);
        let heap = ToldHeap::from_dump(folder.heap_file(), figures.address_length, counts, standstill.unwrap_or_default())?;
        Ok((heap, DumpNumbers { process_bytes, standstill, width, missing_bytes: figures.missing_byte_count }))
    }

    /// Has the runtime of `program` write its dump into `folder`, and returns how much memory the process had and how long it stood still.
    fn write_dump(&self, program: &ProfiledProgram, clock: &SessionClock, folder: &SnapshotFolder) -> Result<(Option<u64>, Duration), MemorySnapshotError> {
        let tools = &self.core.tools;
        let process_bytes = match tools.memory_of(program) {
            ProcessMemory::Known(bytes) => Some(bytes),
            ProcessMemory::Unknown => None,
            ProcessMemory::Ended => return Err(MemorySnapshotError::ProgramEnded),
        };
        let path = folder.dump_file();
        // The dump has the memory of the process, and what is read from it lies beside it for a while.
        let needed = process_bytes.unwrap_or_default().saturating_mul(2).saturating_add(HeapSnapshotCapture::MINIMUM_FREE_SPACE);
        match (tools.free_space)(path.parent().unwrap_or(&path)) {
            Ok(free) if free < needed => return Err(SnapshotDumpError::TooLittleSpace.into()),
            Ok(_) => {}
            Err(error) => return Err(MemorySnapshotError::NoFolder { reason: error.to_string() }),
        }
        self.work.begin_stage(MemorySnapshotStage::WritingDump);
        match (tools.write_dump)(program.process_id, clock, &path, &|| self.work.analysis().is_canceled()) {
            // Between the first look at the program and the request the process could have ended and its number gone to another one.
            Ok(Some(_)) if tools.is_replaced(program) => Err(MemorySnapshotError::ProgramEnded),
            Ok(Some(standstill)) => Ok((process_bytes, standstill)),
            Ok(None) => Err(HeapSnapshotError::Canceled.into()),
            Err(_) if tools.memory_of(program) == ProcessMemory::Ended => Err(MemorySnapshotError::ProgramEnded),
            Err(error) => Err(error.into()),
        }
    }

    /// Has a host read the dump at `dump` into the files of `folder`.
    fn read_file(&self, dump: &Path, folder: &SnapshotFolder) -> Result<DumpFigures, MemorySnapshotError> {
        self.work.begin_stage(MemorySnapshotStage::ReadingDump);
        self.work.check()?;
        let connection = (self.core.tools.spawn_dump_reader)().map_err(|error| SnapshotDumpError::ReaderNotStarted { reason: error.to_string() })?;
        DumpReader { work: &self.work, silence_limit: self.core.tools.dump_silence_limit }.read(connection, dump, folder)
    }

    /// Reads what the host has written of the contents of `objects`, in a program with addresses of `width`, from the files of `folder`. The bytes stay in
    /// their file, and the file with the layouts goes.
    fn read_contents(
        &self,
        objects: &KeptObjects,
        width: AddressWidth,
        folder: &SnapshotFolder,
        watch: &MemoryWatch<'_>,
    ) -> Result<ObjectContents, MemorySnapshotError> {
        let not_read = |_| MemorySnapshotError::from(SnapshotDumpError::Contradiction);
        let path = folder.layouts_file();
        // The text of the names is kept twice for a moment, and each field needs some room beside it.
        watch.check(fs::metadata(&path).map_err(not_read)?.len().saturating_mul(4))?;
        let layouts = read_layouts(&fs::read(&path).map_err(not_read)?, &objects.types)?;
        if let Err(error) = fs::remove_file(&path) {
            tracing::debug!(%error, "a file of a dump goes only with its folder");
        }
        let file = Arc::new(SnapshotFile::open(&folder.contents_file())?);
        let length = file.bytes().len();
        let bytes = shared_numbers::<u8>(&file, 0..length).ok_or(SnapshotDumpError::Contradiction)?;
        let contents = ObjectContents::new(&objects.objects.as_objects(), bytes, layouts, width, self.work.analysis())?;
        Ok(contents)
    }
}
