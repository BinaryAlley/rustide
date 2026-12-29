//! The [`RowArgument`] type: how commands and states name a row of the Bookmarks window (BOOKMARK-060).

use std::path::Path;

use gpui::App;
use rustide_commands::{CommandArguments, CommandParameter, ParameterKind};
use rustide_platform::plain_path;
use rustide_user_interface::FileAccess;

use crate::{
    bookmark::{BookmarkId, FolderId},
    bookmark_rows::{BookmarkRow, BookmarkRowKey},
    bookmark_target::{FILE, LINE, line_number},
    bookmarks_view::BookmarksView,
};

/// The name of the argument with a folder.
pub(crate) const FOLDER: &str = "folder";

/// What a command says about a bookmark that is not there, or that the agent who runs it is not given.
const NO_SUCH_BOOKMARK: &str = "There is no such bookmark.";

/// The parameters that name a bookmark.
pub(crate) const FILE_PARAMETER: CommandParameter = CommandParameter {
    name: FILE,
    description: "The path of the file with the bookmark, as the state gives it. It goes with the line.",
    kind: ParameterKind::Path,
    is_required: false,
};

/// See [`FILE_PARAMETER`].
pub(crate) const LINE_PARAMETER: CommandParameter =
    CommandParameter { name: LINE, description: "The line of the bookmark, counted from one.", kind: ParameterKind::Text, is_required: false };

/// The parameter that names a folder.
pub(crate) const FOLDER_PARAMETER: CommandParameter = CommandParameter {
    name: FOLDER,
    description: "The name of a folder for bookmarks, whatever its capitals. It takes the place of the file and the line.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// A row that the arguments of a command name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RowArgument(pub(crate) BookmarkRowKey);

impl RowArgument {
    /// Returns what `arguments` name in `view`, or `None` when they name nothing.
    ///
    /// # Errors
    ///
    /// Returns that they name two things or only a part of one, or that there is no such thing.
    pub(crate) fn of(arguments: &CommandArguments, view: &BookmarksView, app: &App) -> Result<Option<Self>, String> {
        match ((arguments.get(FILE), arguments.get(LINE)), arguments.get(FOLDER)) {
            ((None, None), None) => Ok(None),
            ((None, None), Some(name)) => folder_called(name, view, app).map(|id| Some(Self(BookmarkRowKey::Folder(id)))),
            ((Some(file), Some(line)), None) => bookmark_at(file, line, view, app).map(|id| Some(Self(BookmarkRowKey::Bookmark(id)))),
            (_, Some(_)) => Err("Give either a bookmark or a folder, not both.".to_owned()),
            (_, None) => Err("The file and the line go together: give both.".to_owned()),
        }
    }

    /// Returns what `arguments` name in `view`.
    ///
    /// # Errors
    ///
    /// Returns what [`RowArgument::of`] does, or that they name nothing.
    pub(crate) fn required(arguments: &CommandArguments, view: &BookmarksView, app: &App) -> Result<Self, String> {
        Self::of(arguments, view, app)?.ok_or_else(|| "Give a bookmark with its file and line, or a folder.".to_owned())
    }

    /// Returns the arguments that name `row`.
    pub(crate) fn arguments_for(row: &BookmarkRow) -> CommandArguments {
        match row {
            BookmarkRow::Bookmark { bookmark, .. } => {
                CommandArguments::default().with(FILE, bookmark.path.to_string_lossy()).with(LINE, bookmark.place.line.to_string())
            }
            BookmarkRow::Folder { folder, .. } => CommandArguments::default().with(FOLDER, &*folder.name),
        }
    }

    /// Returns the bookmarks of `view` that are meant: the one, or those in the folder.
    pub(crate) fn bookmarks(self, view: &BookmarksView, app: &App) -> Vec<BookmarkId> {
        match self.0 {
            BookmarkRowKey::Bookmark(id) => vec![id],
            BookmarkRowKey::Folder(folder) => view.given(app).into_iter().filter(|(_, bookmark)| bookmark.folder == Some(folder)).map(|(id, _)| id).collect(),
        }
    }
}

/// Returns the folder of `view` that is called `name`.
///
/// # Errors
///
/// Returns that there is none.
pub(crate) fn folder_called(name: &str, view: &BookmarksView, app: &App) -> Result<FolderId, String> {
    let found = view.service().read(app).list().folder_called(name);
    let given = found.filter(|folder| view.folders(app).iter().any(|other| other.id == folder.id));
    given.map(|folder| folder.id).ok_or_else(|| "There is no such folder for bookmarks.".to_owned())
}

/// Returns the bookmark of `view` on `line` of `file`.
///
/// # Errors
///
/// Returns that the line is no number, or that there is no such bookmark.
pub(crate) fn bookmark_at(file: &str, line: &str, view: &BookmarksView, app: &App) -> Result<BookmarkId, String> {
    let line = line_number(line)?;
    let (service, access) = (view.service().read(app), FileAccess::now(app));
    let path = plain_path(Path::new(file)).unwrap_or_else(|| Path::new(file).to_path_buf());
    let found = service.list().on_line(&path, line);
    let is_given = |id: &BookmarkId| service.list().get(*id).is_some_and(|bookmark| service.may_use(bookmark, &access));
    found.filter(is_given).ok_or_else(|| NO_SUCH_BOOKMARK.to_owned())
}
