//! Unit tests for [`SearchRun`].

use std::{path::PathBuf, sync::Arc};

use gpui::Task;

use crate::{
    search_run::{SearchRun, SharedSearch},
    searched_file::{SearchedFile, UnreadFile},
};

/// Covers FINDFILES-021: what was found so far stays after Stop, also when it waited for a file before it that takes long.
#[test]
fn stop_and_take_when_a_file_still_waits_for_one_before_it_should_return_it_too() {
    // Arrange: the second file never ends.
    let (changes, news) = async_channel::bounded(1);
    let shared = Arc::<SharedSearch>::default();
    let run = SearchRun::new(Arc::clone(&shared), news, Task::ready(Ok(())));
    for (position, name) in [(0, "a"), (2, "c")] {
        shared.add(position, SearchedFile::Unread(UnreadFile { path: PathBuf::from(name), reason: "It is gone.".to_owned() }), &changes);
    }

    // Act
    let last = run.stop_and_take();

    // Assert
    let names: Vec<_> = last.unread_files.iter().map(|file| file.path.display().to_string()).collect();
    assert_eq!(names, ["a", "c"]);
    assert_eq!(last.counts.unread_files, 2);
    assert!(run.is_stopped());
}
