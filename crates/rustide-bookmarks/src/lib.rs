//! Bookmarks: the lines that the user wants to come back to, with their marks in the editor, the commands that go from one to the next, the folders, the
//! Bookmarks window, and the states `editor.bookmarks` and `bookmarks.window`.
//!
//! They follow the text while it is edited, and are kept in the state folder of the solution. The behavior is specified in `specs/editor/bookmarks.md`.

mod bookmark;
mod bookmark_column;
mod bookmark_commands;
mod bookmark_list;
mod bookmark_marks;
mod bookmark_memory;
mod bookmark_rows;
mod bookmark_service;
mod bookmark_target;
mod bookmarks_registration;
mod bookmarks_state;
mod bookmarks_view;
mod bookmarks_window;
mod clearing;
mod deleting;
mod row_argument;
mod window_commands;

pub use bookmarks_registration::register_bookmarks;
