//! The [`ProgramList`] type.

use std::{collections::BTreeMap, sync::Arc};

use gpui::Task;
use rustide_workspace::{ProfiledProgram, ProgramListingEvent};
use serde_json::{Value, json};

/// What the document says below the list of programs about those that are not in it (MEMPROF-012).
pub(crate) const NOT_LISTED: &str =
    "Programs of other users, of .NET Framework and with their diagnostics switched off are not listed, because Rustide cannot attach to them.";

/// The running .NET programs, as they were listed last (MEMPROF-011).
#[derive(Debug)]
pub(crate) struct ProgramList {
    /// The programs by the numbers of their processes.
    programs: Arc<BTreeMap<u32, ProfiledProgram>>,
    /// Whether the programs are being listed. Names can arrive after this.
    is_listing: bool,
    /// Why they could not be listed.
    problem: Option<String>,
    /// The task that takes what the listing finds out. Dropping it ends the listing.
    listing: Task<()>,
}

impl ProgramList {
    /// Creates the list without programs. Those that `listing` finds are given to [`Self::take`].
    pub(crate) fn new(listing: Task<()>) -> Self {
        Self { programs: Arc::default(), is_listing: true, problem: None, listing }
    }

    /// Lists the programs once more by `listing`. Those of before stay until the new ones are there.
    pub(crate) fn list_again(&mut self, listing: Task<()>) {
        self.listing = listing;
        self.is_listing = true;
        self.problem = None;
    }

    /// Takes note of what the listing has found out.
    pub(crate) fn take(&mut self, event: ProgramListingEvent) {
        match event {
            ProgramListingEvent::Listed(programs) => {
                self.is_listing = false;
                self.programs = Arc::new(programs.into_iter().map(|program| (program.process_id, program)).collect());
            }
            ProgramListingEvent::Named { process_id, name } => {
                if let Some(program) = Arc::make_mut(&mut self.programs).get_mut(&process_id) {
                    program.name = name;
                }
            }
            ProgramListingEvent::Failed { reason } => {
                self.is_listing = false;
                self.programs = Arc::default();
                self.problem = Some(format!("The running programs cannot be listed: {reason}"));
            }
        }
    }

    /// Returns the programs by the numbers of their processes.
    pub(crate) const fn programs(&self) -> &Arc<BTreeMap<u32, ProfiledProgram>> {
        &self.programs
    }

    /// Returns why they could not be listed.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Returns what a person sees of the list beside its rows.
    pub(crate) fn state(&self) -> Value {
        json!({ "isListing": self.is_listing, "problem": self.problem, "note": NOT_LISTED })
    }
}
