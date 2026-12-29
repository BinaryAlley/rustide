//! The [`SearchedFile`] type.

use std::{path::PathBuf, sync::atomic::AtomicBool};

use gpui::App;
use regex::Regex;
use rustide_platform::PathDestination;
use rustide_text_search::FileText;
use rustide_user_interface::FileAccess;

use crate::{
    edited_files::EditedFiles,
    file_to_search::{FileToSearch, TextSource},
    matching_lines::MatchingLines,
    path_key::PathKey,
    replaced_files::UnwrittenFile,
    search_access::SearchAccess,
    search_result::SearchResult,
};

/// What a search found out about one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SearchedFile {
    /// It was searched.
    Searched {
        /// How many lines have a match.
        matching_line_count: u64,
        /// The file with its results, when it has any that are kept.
        found: Option<Box<FoundFile>>,
    },
    /// It could not be read (FINDFILES-018).
    Unread(UnreadFile),
    /// It was searched, and its matches were replaced (FINDFILES-051).
    Replaced {
        /// How many matches were.
        replacement_count: u64,
        /// How many lines have a new text.
        matching_line_count: u64,
        /// The file with its lines as they are now, when it has any that are kept.
        found: Option<Box<FoundFile>>,
    },
    /// It was searched and has matches, but it could not be changed (FINDFILES-055).
    Unwritten(UnwrittenFile),
    /// It holds no text and is left out.
    LeftOut,
}

/// A file with its results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundFile {
    /// The file's place among the others.
    pub(crate) key: PathKey,
    /// Its path, which is empty for the text of a tool window.
    pub(crate) path: PathBuf,
    /// Where the path leads, which decides whether an AI agent may open the file.
    pub(crate) destination: PathDestination,
    /// The number of the first edit that is not in the text in which the results were found, or `None` when that is every edit since the search began.
    pub(crate) first_edit: Option<u64>,
    /// Its results.
    pub(crate) lines: MatchingLines,
}

/// A file that was not searched although it should have been.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnreadFile {
    /// Its path.
    pub(crate) path: PathBuf,
    /// Why, in a sentence.
    pub(crate) reason: String,
}

impl FoundFile {
    /// Returns whether it is the text of a tool window, which is in no file.
    pub(crate) fn is_of_tool_window(&self) -> bool {
        self.path.as_os_str().is_empty()
    }

    /// Returns why somebody with `access` is not told the text of the line of `result`, which was found here: the file is in a folder that is closed to agents
    /// (MCPOPTIONS-054), or the line of a tool window is about such a file (OUTPUT-063). `None` means that they are told.
    pub(crate) fn withheld_text(&self, result: &SearchResult, access: &FileAccess, app: &App) -> Option<String> {
        if self.is_of_tool_window() {
            access.check_listed_text(app, result.file.as_deref()?).err()
        } else {
            access.check_text(&self.path, Some(&self.destination)).err()
        }
    }

    /// Returns the name of the file without its folder, or the whole path when it does not end in a name.
    pub(crate) fn name(&self) -> String {
        self.path.file_name().map_or_else(|| self.path.display().to_string(), |name| name.to_string_lossy().into_owned())
    }

    /// Returns the path of the folder that the file lies in, without a separator at its end.
    pub(crate) fn folder(&self) -> String {
        self.path.parent().unwrap_or(&self.path).display().to_string()
    }

    /// Returns what the name of the file ends in, from its last dot on, as the file has it. It is empty when there is none.
    pub(crate) fn extension(&self) -> String {
        let name = self.name();
        name.rfind('.').and_then(|dot| name.get(dot..)).filter(|extension| extension.len() > 1).unwrap_or_default().to_owned()
    }
}

impl SearchedFile {
    /// Searches `file` for `pattern` as far as `access` allows, or returns `None` when `is_stopped` was set meanwhile. With `should_keep_results` off the
    /// matching lines are only counted. It reads the file, so it runs off the user interface thread.
    pub(crate) fn search(
        file: FileToSearch,
        pattern: &Regex,
        (access, edited_files): (&SearchAccess, &EditedFiles),
        should_keep_results: bool,
        is_stopped: &AtomicBool,
    ) -> Option<Self> {
        let CurrentText { text: read, first_edit, destination } = text_of(&file, access, edited_files);
        let text = match read {
            FileText::Text(text) => text,
            FileText::Binary => return Some(Self::LeftOut),
            FileText::Unread(reason) => return Some(Self::Unread(UnreadFile { path: file.path, reason })),
        };
        let mut lines = if let Some(parts) = file.source.parts() {
            MatchingLines::find_within(&text, (pattern, parts), should_keep_results, is_stopped)?
        } else {
            MatchingLines::find(&text, pattern, should_keep_results, is_stopped)?
        };
        if let TextSource::ToolWindow { files, .. } = &file.source {
            lines.results.iter_mut().for_each(|result| result.take_file(files));
        }
        let matching_line_count = lines.count;
        let found = (!lines.results.is_empty()).then(|| {
            let destination = destination.unwrap_or_else(|| PathDestination::of(&file.path));
            Box::new(FoundFile { destination, first_edit, key: file.key, path: file.path, lines })
        });
        Some(Self::Searched { matching_line_count, found })
    }

    /// Returns the file with its results, when it has any.
    pub(crate) fn found(&self) -> Option<&FoundFile> {
        match self {
            Self::Searched { found, .. } | Self::Replaced { found, .. } => found.as_deref(),
            Self::Unread(_) | Self::Unwritten(_) | Self::LeftOut => None,
        }
    }

    /// Returns the file with its results for changing them, when it has any.
    pub(crate) fn found_mut(&mut self) -> Option<&mut FoundFile> {
        match self {
            Self::Searched { found, .. } | Self::Replaced { found, .. } => found.as_deref_mut(),
            Self::Unread(_) | Self::Unwritten(_) | Self::LeftOut => None,
        }
    }

    /// Leaves out the results. What was counted stays.
    pub(crate) fn drop_results(&mut self) {
        if let Self::Searched { found, .. } | Self::Replaced { found, .. } = self {
            *found = None;
        }
    }
}

/// The text of a file at the moment when the search came to it.
#[derive(Debug)]
pub(crate) struct CurrentText {
    /// The text, or why there is none.
    pub(crate) text: FileText,
    /// The number of the first edit that is not in it, if the file was edited since the search began.
    pub(crate) first_edit: Option<u64>,
    /// Where the path leads, if that had to be found out.
    destination: Option<PathDestination>,
}

/// Returns the text of `file` as it is now, which is that of the document when it is open. Whether it may be read is asked first, also for an open document,
/// whose text is that of its file (FINDFILES-064).
pub(crate) fn text_of(file: &FileToSearch, access: &SearchAccess, edited_files: &EditedFiles) -> CurrentText {
    let unread = |reason| CurrentText { text: FileText::Unread(reason), first_edit: None, destination: None };
    if let TextSource::Closed(reason) = &file.source {
        return unread(reason.clone());
    }
    // What a tool window shows is in no file, and whether it may be read was asked when the search was planned.
    if let (true, Some(text)) = (file.is_of_tool_window(), file.source.shown_text()) {
        return CurrentText { text: FileText::Text(text.to_text()), first_edit: None, destination: Some(PathDestination::by_name(&file.path)) };
    }
    let destination = match access.follow(&file.path) {
        Ok(destination) => destination,
        Err(reason) => return unread(reason),
    };
    if let TextSource::Part(text, _) = &file.source {
        return CurrentText { text: FileText::Text(text.to_text()), first_edit: None, destination };
    }
    let path = destination.as_ref().and_then(PathDestination::path).unwrap_or(&file.path);
    loop {
        let edited = edited_files.get(&file.key);
        let first_edit = edited.as_ref().map(|known| known.first_edit);
        let in_the_editor = match (&edited, &file.source) {
            (Some(known), _) => known.text.as_ref(),
            (None, TextSource::Document(text)) => Some(text),
            (None, TextSource::Disk | TextSource::Part(..) | TextSource::ToolWindow { .. } | TextSource::Closed(_)) => None,
        };
        if let Some(text) = in_the_editor {
            return CurrentText { text: FileText::Text(text.to_text()), first_edit, destination };
        }
        let read = FileText::read(path, access.detection());
        // When somebody edited the file meanwhile, nobody knows whether the edit is in what was read.
        if edited_files.get(&file.key).map(|known| known.first_edit) == first_edit {
            return CurrentText { text: read, first_edit, destination };
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/searched_file.rs"]
mod tests;
