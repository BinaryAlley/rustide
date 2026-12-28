//! Unit tests for [`EntriesByFile`].

use std::path::Path;

use crate::{ErrorListEntryId, entries_by_file::EntriesByFile};

/// Returns the numbers of the entries of `path`, in order.
fn ids_of(entries: &EntriesByFile, path: &str) -> Vec<u64> {
    let mut ids: Vec<u64> = entries.ids(Path::new(path)).map(ErrorListEntryId::get).collect();
    ids.sort_unstable();
    ids
}

#[test]
fn remove_when_entries_are_left_should_keep_those_of_the_file_and_forget_an_empty_one() {
    // Arrange
    let mut entries = EntriesByFile::default();
    for (path, id) in [("/shop/Use.cs", 1), ("/shop/Use.cs", 2), ("/shop/Other.cs", 3)] {
        entries.add(Path::new(path), ErrorListEntryId::new(id));
    }

    for (id, left) in [(1, vec![2]), (2, vec![]), (2, vec![])] {
        // Act
        entries.remove(Path::new("/shop/Use.cs"), ErrorListEntryId::new(id));

        // Assert
        assert_eq!((ids_of(&entries, "/shop/Use.cs"), ids_of(&entries, "/shop/Other.cs")), (left, vec![3]), "after {id}");
    }
    assert_eq!(entries.spellings.len(), 1, "a file without entries is still known");
}

/// Covers DIAG-052: where capitals do not count, every spelling of a path finds the entries of all of them.
#[cfg(windows)]
#[test]
fn ids_when_paths_differ_in_their_capitals_should_return_the_entries_of_every_spelling() {
    // Arrange
    let mut entries = EntriesByFile::default();
    entries.add(Path::new("/shop/Use.cs"), ErrorListEntryId::new(1));
    entries.add(Path::new("/Shop/USE.cs"), ErrorListEntryId::new(2));

    // Act
    let found = ids_of(&entries, "/SHOP/use.CS");

    // Assert
    assert_eq!(found, [1, 2]);
    entries.remove(Path::new("/shop/Use.cs"), ErrorListEntryId::new(1));
    assert_eq!(ids_of(&entries, "/shop/Use.cs"), [2]);
}
