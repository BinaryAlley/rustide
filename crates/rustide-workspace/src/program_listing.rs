//! The [`ProgramListing`] and [`ProgramListingEvent`] types.

use std::{process, sync::Arc, thread};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;

use crate::{ProfiledProgram, memory_profiler::ProfilerCore, memory_tools::MemoryTools, shown_program_name};

/// How many runtimes are asked for the names of their programs at the same time. Each has a second to answer.
const ASKING_THREAD_COUNT: usize = 4;
/// The names that a program has when it was started with that of .NET.
const GENERAL_NAMES: [&str; 2] = ["dotnet", "dotnet.exe"];

/// The running .NET programs of the user, being listed in the background (MEMPROF-011). The channel closes when there is nothing more to come. Dropping this
/// ends the listing.
#[derive(Debug)]
pub struct ProgramListing {
    /// Where the events arrive.
    events: Receiver<ProgramListingEvent>,
}

/// What a [`ProgramListing`] has found out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramListingEvent {
    /// These programs run, in the order of their names and then of their numbers. It comes once, before everything else.
    Listed(Vec<ProfiledProgram>),
    /// A program that was started with `dotnet` has a name of its own.
    Named {
        /// The number of its process.
        process_id: u32,
        /// The name of its file, in one line. The program chose it.
        name: String,
    },
    /// The programs cannot be listed.
    Failed {
        /// What the operating system reported.
        reason: String,
    },
}

impl ProgramListing {
    /// Starts to list the programs of which the tools of `core` tell, apart from this one and those for whose numbers `is_left_out` holds. That is asked on the
    /// thread that lists them.
    pub(crate) fn start(core: Arc<ProfilerCore>, is_left_out: impl Fn(u32) -> bool + Send + 'static) -> Self {
        let (sender, events) = async_channel::unbounded();
        let thread_sender = sender.clone();
        let spawned = thread::Builder::new().name("program listing".to_owned()).spawn(move || list(&core, is_left_out, &thread_sender));
        if let Err(error) = spawned {
            send(&sender, ProgramListingEvent::Failed { reason: error.to_string() });
        }
        Self { events }
    }

    /// Returns the receiver of the events.
    pub const fn events(&self) -> &Receiver<ProgramListingEvent> {
        &self.events
    }
}

impl Drop for ProgramListing {
    fn drop(&mut self) {
        self.events.close();
    }
}

/// Lists the programs and then asks for the names of those that have only a general one.
fn list(core: &ProfilerCore, is_left_out: impl Fn(u32) -> bool, events: &Sender<ProgramListingEvent>) {
    let tools = &core.tools;
    let running = match (tools.running_programs)() {
        Ok(running) => running,
        Err(error) => {
            send(events, ProgramListingEvent::Failed { reason: error.to_string() });
            return;
        }
    };
    let is_own = |process_id: u32| process_id == process::id() || is_left_out(process_id);
    let mut programs: Vec<_> = running
        .into_iter()
        .filter(|program| !is_own(program.process_id))
        .map(|program| ProfiledProgram { process_id: program.process_id, name: shown_program_name(&program.name), start: Some(program.start) })
        .collect();
    programs.sort_by_cached_key(|program| (program.name.to_lowercase(), program.process_id));
    let has_general_name = |program: &&ProfiledProgram| GENERAL_NAMES.iter().any(|name| program.name.eq_ignore_ascii_case(name));
    let unnamed: Vec<u32> = programs.iter().filter(has_general_name).map(|program| program.process_id).collect();
    send(events, ProgramListingEvent::Listed(programs));
    let thread_count = unnamed.len().min(ASKING_THREAD_COUNT);
    let waiting = Mutex::new(unnamed.into_iter());
    thread::scope(|scope| {
        for _ in 1..thread_count {
            // Without another thread the first one asks them all.
            if let Err(error) = thread::Builder::new().name("program names".to_owned()).spawn_scoped(scope, || ask_for_names(tools, &waiting, events)) {
                tracing::debug!(%error, "fewer threads ask for the names of programs");
            }
        }
        ask_for_names(tools, &waiting, events);
    });
}

/// Asks the runtimes of the processes that are `waiting` for the names of their programs, one after the other, as long as anybody wants to know.
fn ask_for_names(tools: &MemoryTools, waiting: &Mutex<impl Iterator<Item = u32>>, events: &Sender<ProgramListingEvent>) {
    while !events.is_closed() {
        let next = waiting.lock().next();
        let Some(process_id) = next else { return };
        let file = (tools.entry_assembly)(process_id).unwrap_or_default();
        // The path is one of the system on which the program runs, which can be in a container.
        let name = shown_program_name(file.rsplit(['/', '\\']).next().unwrap_or_default());
        if !name.is_empty() {
            send(events, ProgramListingEvent::Named { process_id, name });
        }
    }
}

/// Sends `event` to whoever lists the programs, if anybody still does.
fn send(events: &Sender<ProgramListingEvent>, event: ProgramListingEvent) {
    if events.send_blocking(event).is_err() {
        tracing::debug!("nobody waits for the list of programs any more");
    }
}

#[cfg(test)]
#[path = "../tests/unit/program_listing.rs"]
mod tests;
