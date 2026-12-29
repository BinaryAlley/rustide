//! Unit tests for the rename of what is ticked in its preview.

use std::path::{Path, PathBuf};

use rustide_commands::CommandOrigin;
use rustide_language::{ChangedFile, ChangedPlace, ChangedText, RenameOverloads, RenameTarget, RenamedSymbol, Utf16Place};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use super::PreviewedRename;
use crate::{
    rename_application::{AnsweredChanges, AtConflicts, WantedRename},
    rename_type_file::TypeFileWish,
};

/// Returns a rename that changes `Cart.cs` at 0, 5 and 9, of which the first two are on one line, and `Shelf.cs` at 3.
fn previewed() -> PreviewedRename {
    let file = |name: &str, starts: &[u32]| ChangedFile {
        path: PathBuf::from(name),
        text: ChangedText::Open(TextVersion::new(0)),
        edits: starts.iter().map(|start| ChangedPlace { range: Utf16Place::new(*start)..Utf16Place::new(start + 1), text: "x".to_owned() }).collect(),
    };
    let wanted = WantedRename {
        snapshot: TextSnapshot::new("a", TextVersion::new(0)),
        target: RenameTarget::default(),
        new_name: "x".to_owned(),
        type_file: TypeFileWish::Always,
        origin: CommandOrigin::User,
        at_conflicts: AtConflicts::GoOn,
    };
    let range = ByteOffset::new(0)..ByteOffset::new(1);
    let symbol = RenamedSymbol { name: "a".to_owned(), range, overloads: RenameOverloads::None, type_file: None, files: Vec::new() };
    let files = vec![file("Cart.cs", &[0, 5, 9]), file("Shelf.cs", &[3])];
    let answer = AnsweredChanges { files, conflicts: Vec::new(), has_more_conflicts: false };
    PreviewedRename { wanted, symbol, answer, edit_counts: vec![(0, vec![2, 1]), (1, vec![1])] }
}

/// Covers RENAME-020, RENAME-021 and RENAME-038: only the edits of ticked lines are left, a file without any is not changed, and the type's file keeps its
/// name when nothing in it is ticked.
#[test]
fn into_ticked_when_some_lines_are_ticked_should_keep_only_their_edits() {
    type Files = &'static [(&'static str, &'static [u32])];
    let cases: [([&[bool]; 2], Files, TypeFileWish); 4] = [
        ([&[true, true], &[true]], &[("Cart.cs", &[0, 5, 9]), ("Shelf.cs", &[3])], TypeFileWish::Always),
        ([&[true, false], &[false]], &[("Cart.cs", &[0, 5])], TypeFileWish::Always),
        ([&[false, true], &[true]], &[("Cart.cs", &[9]), ("Shelf.cs", &[3])], TypeFileWish::Always),
        ([&[false, false], &[true]], &[("Shelf.cs", &[3])], TypeFileWish::Leave),
    ];
    for (ticked, expected, wish) in cases {
        // Arrange
        let ticks = ticked.iter().map(|places| places.to_vec()).collect();

        // Act
        let chosen = previewed().into_ticked(&ticks, Path::new("Cart.cs"));

        // Assert
        let files: Vec<_> =
            chosen.answer.files.iter().map(|file| (file.path.clone(), file.edits.iter().map(|edit| edit.range.start.get()).collect::<Vec<_>>())).collect();
        let expected: Vec<_> = expected.iter().map(|(name, starts)| (PathBuf::from(name), starts.to_vec())).collect();
        assert_eq!((files, chosen.wanted.type_file), (expected, wish), "{ticked:?}");
    }
}
