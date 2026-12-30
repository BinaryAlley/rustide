//! Integration tests for unstaging lines of a file whose place a folder has taken (COMPARE-081, COMPARE-086).

use std::fs;

use rustide_git::{GitOperation, IndexPart, RepositoryPath, fixtures::TestRepository};
use rustide_text::{EncodingDetection, LineIndex, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

use crate::git_operations::run;

/// The file that was deleted.
const FILE: &str = "Cart.cs";

/// Covers COMPARE-086: nothing but the chosen lines differs from before. The file was replaced by a folder with the same name, and both were staged. Taking the
/// deletion of the file back takes the files in the folder out of the index without a word, because Git lets the entry of the file replace them.
#[test]
fn unstage_part_when_a_folder_has_the_place_of_the_file_should_keep_what_is_staged_in_it() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file(FILE, "a\nb\n").expect("git works");
    fs::remove_file(repository.path(FILE)).expect("the file is there");
    repository.write("Cart.cs/Lines.cs", "staged\n").expect("the file can be written");
    repository.git(["add", "--all"]).expect("git works");
    repository.write("Cart.cs/Lines.cs", "changed since\n").expect("the file can be written");
    let listed = || repository.git(["ls-files", "--stage", "--", "Cart.cs/Lines.cs"]).unwrap_or_default();
    let before = listed();
    let path = RepositoryPath::from_bytes(FILE.as_bytes().to_vec());
    let lines = LineIndex::new(0)..LineIndex::new(3);
    let part = IndexPart {
        path: path.clone(),
        committed_path: path,
        seen: TextSnapshot::new("", TextVersion::default()),
        source: TextSnapshot::new("a\nb\n", TextVersion::default()),
        replaced: LineIndex::new(0)..LineIndex::new(1),
        around: lines.clone(),
        taken: lines,
        white_space: WhiteSpaceAtEnds::Counted,
        detection: EncodingDetection::default(),
        further: Vec::new(),
    };

    // Act
    let outcome = run(&repository, GitOperation::UnstagePart { part: part.into() });

    // Assert
    assert!(!before.is_empty(), "the file in the folder is staged");
    assert_eq!(listed(), before, "{outcome:?}");
}
