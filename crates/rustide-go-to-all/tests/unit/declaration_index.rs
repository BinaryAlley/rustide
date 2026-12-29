//! Unit tests for [`DeclarationIndex`].

use rustide_host_protocol::{CompletionEntryKind, Declaration, DeclaringFile, ListDeclarationsOutcome};

use super::DeclarationIndex;

/// Returns the file `path` that declares the types `names`.
fn file(path: &str, names: &[&str]) -> DeclaringFile {
    let declaration = |name: &&str| Declaration {
        name: (*name).to_owned(),
        signature: String::new(),
        container: String::new(),
        icon: CompletionEntryKind::Class,
        line: 1,
        column: 1,
    };
    DeclaringFile { path: path.to_owned(), declarations: names.iter().map(declaration).collect() }
}

/// Returns every name in `index`, sorted.
fn names(index: &DeclarationIndex) -> Vec<String> {
    let mut names: Vec<String> = index.files().iter().flat_map(|file| &file.declarations).map(|declaration| declaration.name.clone()).collect();
    names.sort();
    names
}

/// Covers GOTOALL-022: a file that is told again takes the place of what was known, and one without declarations goes.
#[test]
fn take_when_a_file_was_known_should_replace_what_it_declares() {
    // Arrange
    let index = DeclarationIndex::default();
    index.take(vec![file("a.cs", &["One"]), file("b.cs", &["Two"]), file("c.cs", &["Three"])]);

    // Act
    index.take(vec![file("a.cs", &["Four", "Five"]), file("b.cs", &[])]);

    // Assert
    assert_eq!(names(&index), ["Five", "Four", "Three"]);
}

/// Covers GOTOALL-022: after a whole list the files that it did not name are gone; after one of changes they stay.
#[test]
fn finish_when_the_list_is_whole_should_forget_the_files_that_were_not_told() {
    for (is_whole, expected) in [(true, vec!["Two"]), (false, vec!["One", "Two"])] {
        // Arrange
        let index = DeclarationIndex::default();
        index.take(vec![file("a.cs", &["One"])]);
        index.begin();
        index.take(vec![file("b.cs", &["Two"])]);

        // Act
        index.finish(&ListDeclarationsOutcome::Completed { revision: 7, is_whole });

        // Assert
        assert_eq!(names(&index), expected, "whole: {is_whole}");
        assert_eq!(index.begin(), Some(7), "whole: {is_whole}");
    }
}

/// Covers GOTOALL-022: a list that did not come to its end changes neither the revision nor what else is known.
#[test]
fn finish_when_the_list_was_broken_off_should_keep_the_revision_and_the_files() {
    for outcome in [ListDeclarationsOutcome::Cancelled, ListDeclarationsOutcome::Failed { message: "no".to_owned() }] {
        // Arrange
        let index = DeclarationIndex::default();
        index.take(vec![file("a.cs", &["One"])]);
        index.finish(&ListDeclarationsOutcome::Completed { revision: 3, is_whole: true });
        index.begin();
        index.take(vec![file("b.cs", &["Two"])]);

        // Act
        index.finish(&outcome);

        // Assert
        assert_eq!((names(&index), index.begin()), (vec!["One".to_owned(), "Two".to_owned()], Some(3)), "{outcome:?}");
    }
}
