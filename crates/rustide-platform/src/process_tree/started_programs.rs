//! The [`StartedMark`] and [`ProgramOwner`] types and the function [`has_started`].

use std::sync::Arc;

use parking_lot::Mutex;

use crate::process_tree::ProgramGroup;

/// The groups of all trees that there are, and those of dropped ones in which programs still run.
static STARTED: Mutex<Vec<StartedGroup>> = Mutex::new(Vec::new());

/// Whose programs those are that the program of a tree starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProgramOwner {
    /// They belong to Rustide, as the program itself does.
    Rustide,
    /// They are the user's, such as a program that is debugged.
    User,
}

/// The programs of a tree, for as long as anybody can ask whether one belongs to it.
#[derive(Debug, Clone)]
struct StartedGroup {
    /// The number of the first program.
    id: u32,
    /// What the operating system keeps together.
    group: Arc<ProgramGroup>,
    /// Whose programs the others are.
    owner: ProgramOwner,
    /// Whether there still is a tree, which keeps the number of its program from being given to another one.
    has_tree: bool,
}

/// Lists the programs of a tree among those that Rustide has started, until this is dropped and none of them runs any more.
#[derive(Debug)]
pub(super) struct StartedMark {
    /// The number of the first program.
    id: u32,
    /// What the operating system keeps together.
    group: Arc<ProgramGroup>,
}

impl StartedMark {
    /// Lists `group`, whose first program has the number `id`. The programs that this one starts belong to `owner`.
    pub(super) fn new(id: u32, group: Arc<ProgramGroup>, owner: ProgramOwner) -> Self {
        let mut started = STARTED.lock();
        started.retain(StartedGroup::is_needed);
        started.push(StartedGroup { id, group: Arc::clone(&group), owner, has_tree: true });
        Self { id, group }
    }

    /// Returns the number of the first program.
    pub(super) const fn id(&self) -> u32 {
        self.id
    }
}

impl Drop for StartedMark {
    fn drop(&mut self) {
        let mut started = STARTED.lock();
        if let Some(own) = started.iter_mut().find(|known| Arc::ptr_eq(&known.group, &self.group)) {
            own.has_tree = false;
        }
        started.retain(StartedGroup::is_needed);
    }
}

impl StartedGroup {
    /// Returns whether there is a tree, or a program of Rustide that has outlived it.
    fn is_needed(&self) -> bool {
        self.has_tree || (self.owner == ProgramOwner::Rustide && self.group.has_programs())
    }

    /// Returns whether a process belongs to Rustide through this tree. `line` is its number, followed by those of the programs that have started it.
    fn has(&self, line: &[u32]) -> bool {
        match self.owner {
            ProgramOwner::Rustide => line.iter().any(|id| (self.has_tree && self.id == *id) || self.group.includes(*id)),
            // What such a program starts is the user's, so that it stands in the line of another one means nothing.
            ProgramOwner::User => self.has_tree && line.first() == Some(&self.id),
        }
    }
}

/// Returns whether Rustide has started the process `process_id`, itself or through a program that belongs to it. This asks the operating system.
pub(super) fn has_started(process_id: u32) -> bool {
    let mut started = STARTED.lock().clone();
    // The number of a program that has ended can be that of another one by now.
    started.retain(StartedGroup::is_needed);
    let line: Vec<u32> = ProgramGroup::line_of(process_id).collect();
    started.iter().any(|group| group.has(&line))
}
