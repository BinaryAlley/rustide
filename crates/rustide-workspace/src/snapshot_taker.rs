//! The [`SnapshotTaker`] type.

use std::{sync::Arc, time::Duration};

use async_channel::Sender;
use rustide_heap_snapshot::{DominatorTreeBuffer, HeapSnapshotError};
use rustide_process_diagnostics::{HeapSnapshotEvent, SessionClock, ToldHeap};

use crate::{
    KeptHeap, MemorySessionNews, MemorySnapshotError, MemorySnapshotStage, ProfiledProgram,
    arrived_links::ArrivedLinks,
    arrived_objects::{ArrivedObjects, CountedObjects, UnlinkedObjects},
    kept_heap::{KeptLinks, KeptObjects, KeptTree},
    memory_profiler::ProfilerCore,
    memory_session_news::{NewsKind, SnapshotEnd, SnapshotNews},
    memory_tools::ProcessMemory,
    memory_watch::MemoryWatch,
    object_follower::FollowedSnapshot,
    snapshot_budget::WorkSlot,
    snapshot_description::SnapshotDescription,
    snapshot_folder::SnapshotFolder,
    snapshot_work::SnapshotWork,
};

/// Works on one snapshot of a program on a background thread, from the request to the runtime until everything is known, and tells the session each result.
#[derive(Debug)]
pub(crate) struct SnapshotTaker {
    /// What all sessions share.
    pub(crate) core: Arc<ProfilerCore>,
    /// Where the progress is told, and whether anybody still wants the snapshot.
    pub(crate) work: Arc<SnapshotWork>,
    /// Where the results go.
    pub(crate) news: Sender<MemorySessionNews>,
    /// The right to work on a snapshot.
    pub(crate) slot: WorkSlot,
    /// What a person sees of the snapshot, as far as it is known before, if it can be kept (MEMPROF-100).
    pub(crate) description: Option<SnapshotDescription>,
}

/// What a runtime has told, with the folder in which its file is. The file goes before the folder.
#[derive(Debug)]
pub(crate) struct ToldFile {
    /// The file.
    pub(crate) heap: ToldHeap,
    /// The folder, if nothing else in it is needed any more.
    #[expect(dead_code, reason = "it is only held, and deleted when it is dropped")]
    pub(crate) folder: Option<SnapshotFolder>,
}

impl SnapshotTaker {
    /// Takes a snapshot of `program`, whose session has `clock`, and works out everything about it. Its objects are followed from then on by `followed`.
    pub(crate) fn take(self, program: &ProfiledProgram, clock: &SessionClock, followed: Option<FollowedSnapshot>) {
        let end = self.try_take(program, clock, followed);
        self.end(end);
    }

    /// Works out the retained sizes of a snapshot that has all the rest, whether enough memory is free or not (MEMPROF-125).
    pub(crate) fn work_out_retained_sizes(self, objects: &Arc<KeptObjects>, links: &Arc<KeptLinks>) {
        let tree = KeptTree::work_out(objects, links, self.work.analysis());
        let end = tree.map(|tree| SnapshotEnd::Complete(Arc::new(tree))).map_err(MemorySnapshotError::from);
        let end = end.and_then(|end| self.store((objects, links), end, self.description.clone()));
        self.end(end);
    }

    /// Takes the snapshot, and returns how that has ended.
    fn try_take(&self, program: &ProfiledProgram, clock: &SessionClock, followed: Option<FollowedSnapshot>) -> Result<SnapshotEnd, MemorySnapshotError> {
        let process_bytes = match self.core.tools.memory_of(program) {
            ProcessMemory::Known(bytes) => Some(bytes),
            ProcessMemory::Unknown => None,
            ProcessMemory::Ended => return Err(MemorySnapshotError::ProgramEnded),
        };
        let told = self.ask_runtime(program, clock)?;
        let mut watch = MemoryWatch::new(&self.core.tools);
        let counted = self.count_objects(&told.heap, &mut watch)?;
        if let Some(followed) = followed {
            followed.settle(told.heap.collection_number(), counted.objects.stretches.clone());
        }
        let standstill = told.heap.standstill();
        let (objects, unlinked) = counted.into_parts();
        let objects = Arc::new(objects);
        self.tell(SnapshotNews::Opened { process_bytes, standstill: Some(standstill), objects: Arc::clone(&objects) });
        let links = Arc::new(self.link_objects(told, &objects, unlinked, &mut watch)?);
        self.tell(SnapshotNews::Linked(Arc::clone(&links)));
        self.finish((&objects, &links), &watch, process_bytes, Some(standstill))
    }

    /// Works out the rest about a snapshot whose objects are linked, and keeps it. The process had `process_bytes`, and the program stood still as long as
    /// `standstill`, if that is known.
    ///
    /// # Errors
    ///
    /// Returns a [`MemorySnapshotError`] when what has arrived contradicts itself, or somebody has canceled.
    pub(crate) fn finish(
        &self,
        (objects, links): (&Arc<KeptObjects>, &Arc<KeptLinks>),
        watch: &MemoryWatch<'_>,
        process_bytes: Option<u64>,
        standstill: Option<Duration>,
    ) -> Result<SnapshotEnd, MemorySnapshotError> {
        let end = self.find_holders(objects, links, watch)?;
        let standstill = standstill.and_then(|standstill| u64::try_from(standstill.as_millis()).ok());
        let description = self.description.clone().map(|known| SnapshotDescription { process_bytes, standstill, ..known });
        self.store((objects, links), end, description)
    }

    /// Writes a snapshot that has ended as `end` to a file that stays, with `description`, when everything about it is known (MEMPROF-100). One that cannot be
    /// written stays in memory, and closing its document asks. The session is told why (MEMPROF-153).
    fn store(
        &self,
        (objects, links): (&Arc<KeptObjects>, &Arc<KeptLinks>),
        end: SnapshotEnd,
        description: Option<SnapshotDescription>,
    ) -> Result<SnapshotEnd, MemorySnapshotError> {
        let (SnapshotEnd::Complete(tree), Some(description)) = (&end, description) else { return Ok(end) };
        if self.core.storage.folder().is_none() {
            return Ok(end);
        }
        self.work.begin_stage(MemorySnapshotStage::WritingFile);
        let heap = KeptHeap { objects: Arc::clone(objects), links: Some(Arc::clone(links)), tree: Some(Arc::clone(tree)) };
        match self.core.storage.keep(&heap, &description, &*self.core.tools.free_space, self.work.analysis()) {
            Ok(Some((heap, file))) => Ok(SnapshotEnd::Stored { heap, file }),
            Ok(None) => Ok(end),
            Err(_) if self.work.analysis().is_canceled() => Err(HeapSnapshotError::Canceled.into()),
            Err(error) => {
                tracing::warn!(%error, "a heap snapshot is not kept in a file");
                Ok(SnapshotEnd::Unkept { tree: Arc::clone(tree), error })
            }
        }
    }

    /// Creates a new folder among the temporary files.
    ///
    /// # Errors
    ///
    /// Returns [`MemorySnapshotError::NoFolder`] when that is not possible.
    pub(crate) fn create_folder(&self) -> Result<SnapshotFolder, MemorySnapshotError> {
        SnapshotFolder::create_in(self.core.clean_temporary_folder()).map_err(|error| MemorySnapshotError::NoFolder { reason: error.to_string() })
    }

    /// Has the runtime of `program` tell its objects into a new file.
    fn ask_runtime(&self, program: &ProfiledProgram, clock: &SessionClock) -> Result<ToldFile, MemorySnapshotError> {
        let folder = self.create_folder()?;
        let (capture, mut events) = (self.core.tools.start_capture)(program.process_id, clock, folder.heap_file());
        self.work.hold(capture);
        let mut outcome = None;
        while let Some(event) = events.next_blocking() {
            match event {
                HeapSnapshotEvent::Progressed(progress) => self.work.tell(progress),
                HeapSnapshotEvent::Finished(heap) => outcome = Some(Ok(heap)),
                HeapSnapshotEvent::Failed(error) => outcome = Some(Err(error)),
            }
        }
        // The folder can only be deleted when nobody writes there any more.
        events.wait_until_gone();
        self.work.release();
        match outcome {
            // Between the first look at the program and the request the process could have ended and its number gone to another one.
            Some(Ok(_)) if self.core.tools.is_replaced(program) => Err(MemorySnapshotError::ProgramEnded),
            Some(Ok(heap)) => Ok(ToldFile { heap, folder: Some(folder) }),
            Some(Err(_)) if self.core.tools.memory_of(program) == ProcessMemory::Ended => Err(MemorySnapshotError::ProgramEnded),
            Some(Err(error)) => Err(error.into()),
            None => Err(HeapSnapshotError::Canceled.into()),
        }
    }

    /// Reads the objects and counts those of each type.
    ///
    /// # Errors
    ///
    /// Returns a [`MemorySnapshotError`] when they cannot be read, are too many or need too much memory, or somebody has canceled.
    pub(crate) fn count_objects(&self, told: &ToldHeap, watch: &mut MemoryWatch<'_>) -> Result<CountedObjects, MemorySnapshotError> {
        let (objects, references) = (told.object_count(), told.reference_count());
        self.work.begin_reading(MemorySnapshotStage::ReadingObjects, objects);
        let reservation = self.core.budget.reserve(objects, references)?;
        // What linking the objects needs is asked for too, so that a snapshot that cannot be finished is not begun.
        let for_links = objects.saturating_mul(ArrivedObjects::BYTES_KEPT_FOR_EACH_OBJECT).saturating_add(memory_for_links(told));
        watch.check(objects.saturating_mul(ArrivedObjects::BYTES_FOR_EACH_OBJECT).max(for_links))?;
        let arrived = ArrivedObjects::read(told, watch, &self.work)?;
        self.work.begin_stage(MemorySnapshotStage::CountingTypes);
        Ok(arrived.count(reservation, self.work.analysis())?)
    }

    /// Links `objects` by their references with what is known of them as `unlinked`. After that nobody needs the file of `told`, which is deleted.
    ///
    /// # Errors
    ///
    /// Returns a [`MemorySnapshotError`] when the references cannot be read or need too much memory, or somebody has canceled.
    pub(crate) fn link_objects(
        &self,
        told: ToldFile,
        objects: &KeptObjects,
        unlinked: UnlinkedObjects,
        watch: &mut MemoryWatch<'_>,
    ) -> Result<KeptLinks, MemorySnapshotError> {
        self.work.begin_reading(MemorySnapshotStage::LinkingObjects, told.heap.reference_count());
        let UnlinkedObjects { numbering, reference_counts, type_numbers } = unlinked;
        watch.check(memory_for_links(&told.heap))?;
        let arrived = ArrivedLinks::read(&told.heap, objects, &numbering, &type_numbers, watch, &self.work)?;
        drop(told);
        self.work.end_reading();
        Ok(arrived.link(numbering, reference_counts, self.work.analysis())?)
    }

    /// Works out what holds the objects, if enough memory is free for that.
    fn find_holders(&self, objects: &KeptObjects, links: &KeptLinks, watch: &MemoryWatch<'_>) -> Result<SnapshotEnd, MemorySnapshotError> {
        self.work.begin_stage(MemorySnapshotStage::FindingHolders);
        match watch.check(DominatorTreeBuffer::required_memory(objects.objects.types().len())) {
            Ok(()) => {}
            Err(MemorySnapshotError::NotEnoughMemory { missing }) => return Ok(SnapshotEnd::WithoutRetainedSizes(missing)),
            Err(error) => return Err(error),
        }
        end_with(KeptTree::work_out(objects, links, self.work.analysis()))
    }

    /// Ends the work and then tells the session about `end`, so that it can take the next snapshot when it knows.
    pub(crate) fn end(self, end: Result<SnapshotEnd, MemorySnapshotError>) {
        let Self { core, work, news, slot, .. } = self;
        let number = work.number();
        drop((slot, work, core));
        let end = end.unwrap_or_else(|error| {
            tracing::info!(%error, "there is no heap snapshot");
            SnapshotEnd::Failed(error)
        });
        send(&news, NewsKind::Snapshot(number, SnapshotNews::Ended(end)));
    }

    /// Tells the session `news`.
    pub(crate) fn tell(&self, news: SnapshotNews) {
        send(&self.news, NewsKind::Snapshot(self.work.number(), news));
    }
}

/// Returns how a snapshot ends of which everything but `tree` is known. The memory that was free before can be gone when it is needed, and then the snapshot
/// stays without the retained sizes too (MEMPROF-125).
///
/// # Errors
///
/// Returns what else has kept the tree from being worked out.
fn end_with(tree: Result<KeptTree, HeapSnapshotError>) -> Result<SnapshotEnd, MemorySnapshotError> {
    match tree {
        Ok(tree) => Ok(SnapshotEnd::Complete(Arc::new(tree))),
        Err(HeapSnapshotError::OutOfMemory { bytes }) => Ok(SnapshotEnd::WithoutRetainedSizes(bytes)),
        Err(error) => Err(error.into()),
    }
}

/// Returns how many bytes are needed to link the objects of `told`.
const fn memory_for_links(told: &ToldHeap) -> u64 {
    let for_objects = told.object_count().saturating_mul(ArrivedLinks::BYTES_FOR_EACH_OBJECT);
    told.reference_count().saturating_mul(ArrivedLinks::BYTES_FOR_EACH_REFERENCE).saturating_add(for_objects)
}

/// Sends `kind` to a session, if it is still there.
pub(crate) fn send(news: &Sender<MemorySessionNews>, kind: NewsKind) {
    if news.send_blocking(MemorySessionNews(kind)).is_err() {
        tracing::debug!("the memory session is gone");
    }
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_taker.rs"]
mod tests;
