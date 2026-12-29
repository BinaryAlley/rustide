//! Go To All: the box that finds the files, types, members and lines of text of the open solution by a part of their name
//! (`specs/shell/go-to-all.md`).

mod declaration_index;
mod found_row;
mod line_search;
mod name_pattern;
mod name_search;
mod search_filter;
mod search_place;
mod search_scope;
mod small_letters;
mod solution_files;
mod typed_query;

use gpui::BackgroundExecutor;

/// The most rows that a search keeps (GOTOALL-010).
const MAXIMUM_ROW_COUNT: usize = 1_000;

/// The most threads of a search. More would only keep the disk and the other work waiting.
const MAXIMUM_WORKER_COUNT: usize = 8;

/// Returns how many threads a search takes: half of them, so that the rest of the program goes on.
fn worker_count(executor: &BackgroundExecutor) -> usize {
    executor.num_cpus().div_euclid(2).clamp(1, MAXIMUM_WORKER_COUNT)
}
