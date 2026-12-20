//! Unit tests for [`SearchedFile`].

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use gpui::TestAppContext;
use regex::Regex;
use rustide_commands::CommandOrigin;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_text_search::SearchedParts;
use rustide_user_interface::{CommandDispatcher, FileAccess};
use tempfile::TempDir;

use crate::{
    edited_files::{EditedFile, EditedFiles},
    file_to_search::{FileToSearch, TextSource},
    path_key::PathKey,
    search_access::SearchAccess,
    searched_file::SearchedFile,
};

/// Returns what `origin` may read while no solution is open.
fn access_of(origin: CommandOrigin) -> SearchAccess {
    let files = TestAppContext::single().update(|app| CommandDispatcher::run_for(app, origin, |origin_app| FileAccess::now(origin_app)));
    SearchAccess::new(files)
}

/// Covers FINDFILES-011 and FINDFILES-064: an open document is searched without its file, but an agent gets nothing of one outside its folder.
#[test]
fn search_when_the_file_is_an_open_document_should_ask_whether_it_may_be_read() {
    // Arrange
    let pattern = Regex::new("Total").expect("the expression is valid");
    let text = TextSnapshot::new("Total", TextVersion::default());

    for (origin, is_searched) in [(CommandOrigin::User, true), (CommandOrigin::Agent(None), false)] {
        let file = FileToSearch::new(Path::new("/nowhere/Cart.cs"), TextSource::Document(text.clone()));
        let access = access_of(origin);

        // Act
        let searched = SearchedFile::search(file, &pattern, (&access, &EditedFiles::default()), true, &AtomicBool::new(false));

        // Assert
        assert_eq!(searched.as_ref().and_then(SearchedFile::found).is_some(), is_searched, "{origin:?}: {searched:?}");
        assert_eq!(matches!(searched, Some(SearchedFile::Unread(_))), !is_searched, "{origin:?}");
    }
}

/// Covers QUICKFIND-036: the text of a tool window is in no file, so nobody is asked whether it may be read, and only its searched parts count.
#[test]
fn search_when_the_text_is_of_a_tool_window_should_search_it_for_everybody() {
    // Arrange
    let pattern = Regex::new("Total").expect("the expression is valid");
    let text = TextSnapshot::new("Total\nTotal", TextVersion::default());
    let second_line: SearchedParts = "6-11".parse().expect("the part is valid");

    for origin in [CommandOrigin::User, CommandOrigin::Agent(None)] {
        for (source, expected) in
            [(TextSource::Document(text.clone()), vec![1, 2]), (TextSource::Part(text.clone(), SearchedParts::clone(&second_line)), vec![2])]
        {
            let file = FileToSearch { key: PathKey::new(Path::new("Build")), path: PathBuf::new(), source };

            // Act
            let searched = SearchedFile::search(file, &pattern, (&access_of(origin), &EditedFiles::default()), true, &AtomicBool::new(false));

            // Assert
            let found = searched.as_ref().and_then(SearchedFile::found).expect("the text is found");
            assert_eq!(found.lines.results.iter().map(|result| result.position.line).collect::<Vec<_>>(), expected, "{origin:?}");
            assert!(found.is_of_tool_window() && found.name().is_empty(), "{origin:?}");
        }
    }
}

/// Covers FINDFILES-011 and FINDFILES-039: a file that is edited in Rustide before the search comes to it is searched as it is then, and the places follow
/// only the edits that come later. Once it is closed without saving, the file has the text.
#[test]
fn search_when_the_file_was_edited_meanwhile_should_search_its_text_of_now() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let path = folder.path().join("Cart.txt");
    fs::write(&path, "first\nTotal").expect("the file can be written");
    let pattern = Regex::new("Total").expect("the expression is valid");
    let text = |text: &str| TextSnapshot::new(text, TextVersion::default());
    let access = access_of(CommandOrigin::User);
    let cases = [(Some("new\nnew\nfirst\nTotal"), 4), (None, 2)];

    for source in [TextSource::Disk, TextSource::Document(text("Total"))] {
        for (edited, expected_line) in cases {
            let file = FileToSearch::new(&path, source.clone());
            let edited_files = EditedFiles::default();
            edited_files.set(&file.key, EditedFile { text: Some(text("Total")), first_edit: 6 });
            edited_files.set(&file.key, EditedFile { text: edited.map(text), first_edit: 7 });

            // Act
            let searched = SearchedFile::search(file, &pattern, (&access, &edited_files), true, &AtomicBool::new(false));

            // Assert
            let found = searched.as_ref().and_then(SearchedFile::found).expect("the text is found");
            assert_eq!(found.lines.results.iter().map(|result| result.position.line).collect::<Vec<_>>(), [expected_line], "{edited:?}");
            assert_eq!(found.first_edit, Some(7), "{edited:?}");
        }
    }
}
