//! The [`ErrorListSource`] type.

use std::path::Path;

use rustide_workspace::{EarlierEntries, ErrorListEntry, SharedErrorList};

/// What one feature adds entries to the Error List with, under its own name, such as "Build" (ERRORLIST-050). A feature gets it from
/// [`ErrorListService::source`](crate::ErrorListService::source).
///
/// Every method may take as long as there are entries, so it is called on a thread that can wait, never on the user interface thread. What a source does is
/// shown at [`Self::publish`], or somewhat earlier when a document is edited meanwhile.
#[derive(Debug)]
pub struct ErrorListSource {
    /// The name of the source.
    name: &'static str,
    /// The list.
    list: SharedErrorList,
}

impl ErrorListSource {
    /// Creates the source `name` of `list`.
    pub(crate) const fn new(name: &'static str, list: SharedErrorList) -> Self {
        Self { name, list }
    }

    /// Begins a run with the number `number`, such as a build, before the first file is read. The entries of this source that belong to no project go; those of
    /// a project stay until [`Self::finish_project`] (ERRORLIST-031).
    pub fn begin_run(&self, number: u64) {
        self.list.begin_run(self.name, number);
    }

    /// Begins a run as [`Self::begin_run`] does, but of one that is no build, such as a restore of packages. The state `error-list.entries` goes on naming the
    /// last build.
    pub fn begin_run_without_number(&self) {
        self.list.begin_run_without_number(self.name);
    }

    /// Adds `entry`, unless this source added the same one already (ERRORLIST-034). Its place is the one in the file as it was when the run began, or
    /// as it is now when this source never began one.
    pub fn add(&self, entry: ErrorListEntry) {
        self.list.add(self.name, entry);
    }

    /// Ends the run for the project whose file is `project`: the entries that this source added for it in earlier runs go, or only the errors among them, as
    /// `earlier` says (ERRORLIST-031). It is not called for a project that was skipped.
    pub fn finish_project(&self, project: &Path, earlier: EarlierEntries) {
        self.list.finish_project(self.name, project, earlier);
    }

    /// Ends the run as a whole, also one that was cancelled or finished no project. Until a run ends, or reports an entry or the end of a project, the empty
    /// list says what it said before it (ERRORLIST-005). Like everything else this is shown at [`Self::publish`].
    pub fn finish_run(&self) {
        self.list.finish_run(self.name);
    }

    /// Makes everything done so far readable at once, by people and agents (BUILDBASE-052). It goes over all entries, so a running source calls it at most four
    /// times a second (ERRORLIST-032), and once more at its end.
    pub fn publish(&self) {
        self.list.publish();
    }
}
