//! Measurement support for `cargo xtask perf`: the work on the UI thread when the Git Changes window takes over a new state (GITBASE-021).

use std::{collections::BTreeMap, path::Path, sync::Arc, time::Instant};

use crate::{
    ChangedFile, RepositorySnapshot,
    changes_model::{ChangeTrees, TREE_SECTIONS},
    changes_rows::TreeRowSource,
    changes_view::ChangesView,
};

/// The work the UI thread does when the Git Changes window takes over a new repository state, measured on a fresh view.
#[derive(Debug, Clone, PartialEq)]
pub struct StateTakeoverWork {
    /// How many rows the section trees show in total with the default expansion.
    pub visible_rows: usize,
    /// How many milliseconds building the trees for the snapshot takes. The service does this away from the UI thread, so this is context and not UI work.
    pub tree_build_ms: f64,
    /// How many milliseconds `ChangesView::follow_trees` takes on the UI thread, which derives the visible rows from the trees.
    pub follow_trees_ms: f64,
    /// How many milliseconds building the row source for the trees takes on the UI thread, as the window's sync does.
    pub row_sources_ms: f64,
}

/// Measures the work on the UI thread that taking over `files` as a new repository state at `top_folder` does, apart from the frame drawn afterwards.
///
/// The trees are built from the snapshot first and reported separately in [`StateTakeoverWork::tree_build_ms`], because the service builds them away from the
/// UI thread (GITBASE-020). The rest runs on the caller's thread, as the Git Changes window's observer does when the service shows a new state.
pub fn measure_state_takeover(top_folder: &Path, files: Vec<ChangedFile>) -> StateTakeoverWork {
    let snapshot = RepositorySnapshot {
        top_folder: top_folder.to_path_buf(),
        data_folders: Vec::new(),
        branch: Some("main".to_owned()),
        commit: Some("0".repeat(40)),
        followed_branch: None,
        commit_counts: None,
        ongoing_operation: None,
        prepared_message: None,
        files,
        ignored_folders: Vec::new(),
        all_ignored_folders: Vec::new(),
        ignored_files: Vec::new(),
        stashes: Vec::new(),
        tags: Vec::new(),
        remotes: Vec::new(),
        push_remote: None,
        server_ahead: Vec::new(),
        conflict_hashes: BTreeMap::new(),
        conflict_markers: BTreeMap::new(),
        local_branch_names: Vec::new(),
        remote_branch_names: Vec::new(),
        last_commit: None,
    };
    let tree_started = Instant::now();
    let trees = Arc::new(ChangeTrees::new(&snapshot));
    let tree_build_ms = elapsed_milliseconds(tree_started);

    let mut view = ChangesView::default();
    let follow_started = Instant::now();
    let _followed = view.follow_trees(Some(&trees), Some(top_folder));
    let follow_trees_ms = elapsed_milliseconds(follow_started);
    let rows_started = Instant::now();
    let _row_source = TreeRowSource::new(&view);
    let row_sources_ms = elapsed_milliseconds(rows_started);

    let visible_rows = TREE_SECTIONS.into_iter().map(|section| view.shown_rows(section).len()).sum();
    StateTakeoverWork { visible_rows, tree_build_ms, follow_trees_ms, row_sources_ms }
}

/// Returns the milliseconds that passed since `started`.
fn elapsed_milliseconds(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1_000.0
}

#[cfg(test)]
#[path = "../tests/unit/perf.rs"]
mod tests;
