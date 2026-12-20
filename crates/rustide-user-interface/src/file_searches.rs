//! The [`FileSearches`] type.

use std::{fmt, path::Path, rc::Rc};

use gpui::{App, Global};

/// Tells whoever started a search in many files how it ended.
///
/// Find in Files searches files, and other features search them through its commands, such as Quick Find in the places that are wider than the document
/// (QUICKFIND-035). Its commands answer with the number of the operation at once and go on in the background. Its contract:
///
/// - A feature that wants to know calls [`FileSearches::follow`] once. From then on it is told of every operation that ended, whoever started it, with the
///   number that the command answered with, and picks out its own.
/// - Every operation ends exactly once, also when another one takes its place, and never before its command has answered.
/// - It is told when everything is done: the document of a match is open and active, with the match selected as soon as it has loaded.
/// - The feature that searches may still be at work then, so the follower must not run commands of it before it returns.
#[derive(Default)]
pub struct FileSearches {
    /// Who is told, in the order in which they asked.
    followers: Vec<FileSearchFollower>,
}

/// The end of a search in many files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileSearchEnd<'event> {
    /// The number of the operation.
    pub operation: u64,
    /// What came of it.
    pub outcome: FileSearchOutcome<'event>,
    /// Whether there is only no other match, because a round of steps that visits each match once has come to its end (QUICKFIND-035). The outcome is
    /// [`FileSearchOutcome::NotFound`] then.
    pub is_end_of_round: bool,
}

/// What came of a search in many files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileSearchOutcome<'event> {
    /// It went to a match in the document at this path.
    WentTo(&'event Path),
    /// It went through all files and listed or replaced this many matches, or lines with matches.
    Listed(usize),
    /// There is no match.
    NotFound,
    /// It was ended before, or could not go on.
    Stopped,
}

/// Takes note of the end of a search.
pub type FileSearchFollower = Rc<dyn Fn(FileSearchEnd<'_>, &mut App)>;

impl Global for FileSearches {}

impl FileSearches {
    /// What the user is told at the end of a round of steps.
    pub const NO_MORE_MATCHES: &'static str = "There are no more matches in the documents that were searched.";

    /// Tells `follower` of the end of every search from now on.
    pub fn follow(app: &mut App, follower: FileSearchFollower) {
        app.default_global::<Self>().followers.push(follower);
    }

    /// Tells everybody who follows the searches that the one with the number `operation` ended with `outcome`. The feature that searches calls it.
    pub fn report(app: &mut App, operation: u64, outcome: FileSearchOutcome<'_>) {
        Self::tell(app, FileSearchEnd { operation, outcome, is_end_of_round: false });
    }

    /// Tells them that the one with the number `operation` found no other match, as the round that it belongs to has visited them all.
    pub fn report_end_of_round(app: &mut App, operation: u64) {
        Self::tell(app, FileSearchEnd { operation, outcome: FileSearchOutcome::NotFound, is_end_of_round: true });
    }

    /// Tells everybody who follows the searches of `end`.
    fn tell(app: &mut App, end: FileSearchEnd<'_>) {
        let followers = app.try_global::<Self>().map_or_default(|searches| searches.followers.clone());
        for follower in followers {
            follower(end, app);
        }
    }
}

impl fmt::Debug for FileSearches {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FileSearches").field("follower_count", &self.followers.len()).finish_non_exhaustive()
    }
}
