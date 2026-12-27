//! [`RememberingDocumentView`]: the view of a document that waits for its turn to be read and has a place, for the tests of the documents that come back with a
//! solution (specs/shell/solution-folder-state.md).

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, Context, FocusHandle, Focusable, IntoElement, Render, SharedString, Task, Window, div};
use rustide_user_interface::{DocumentView, ReadingTurn, ReadingTurns};
use rustide_workspace::{DocumentPlace, TabWords};
use serde_json::{Value, json};

/// What the editor of a test has read.
#[derive(Debug, Default)]
pub(crate) struct Readings {
    /// The files that the editor began to read, in their order.
    pub(crate) begun: Vec<PathBuf>,
    /// Whether reading a file lasts until the test lets it end.
    pub(crate) lasts: bool,
    /// The turns of the files that are being read.
    pub(crate) under_way: HashMap<PathBuf, ReadingTurn>,
    /// The names of the files that are no text.
    pub(crate) no_text: Vec<&'static str>,
}

/// A document view that is loading until its turn was over, and keeps the place that it is given.
pub(crate) struct RememberingDocumentView {
    /// The document's file.
    path: PathBuf,
    /// Its focus handle.
    focus_handle: FocusHandle,
    /// Whether it is still being read.
    is_loading: bool,
    /// What the editor has read, and which files are no text.
    readings: Rc<RefCell<Readings>>,
    /// Where the user is in it.
    pub(crate) place: Option<DocumentPlace>,
    /// Whether it has unsaved changes.
    pub(crate) is_dirty: bool,
    /// What it shows, in words, when it is no file and can be opened again.
    pub(crate) words: Option<TabWords>,
    /// Whether it is a file.
    is_file: bool,
    /// Waits for its turn.
    _reading: Task<()>,
}

impl RememberingDocumentView {
    /// Creates the view of `path`, whose reading `readings` follows.
    pub(crate) fn new(path: PathBuf, readings: &Rc<RefCell<Readings>>, context: &mut Context<'_, Self>) -> Self {
        let pending = ReadingTurns::take(context, &path);
        let (read_path, read) = (path.clone(), Rc::clone(readings));
        let reading = context.spawn(async move |view, task_context| {
            let turn = pending.begin().await;
            let lasts = {
                let mut all = read.borrow_mut();
                all.begun.push(read_path.clone());
                all.lasts
            };
            if lasts {
                read.borrow_mut().under_way.insert(read_path, turn);
                return;
            }
            let ended = view.update(task_context, |this: &mut Self, update_context| {
                this.is_loading = false;
                update_context.notify();
            });
            drop(turn);
            assert!(ended.is_ok(), "a view that is gone waits for nothing");
        });
        let focus_handle = context.focus_handle();
        Self {
            path,
            focus_handle,
            is_loading: true,
            readings: Rc::clone(readings),
            place: None,
            is_dirty: false,
            words: None,
            is_file: true,
            _reading: reading,
        }
    }

    /// Creates the view of a document that is no file, with the identifier `name`.
    pub(crate) fn without_file(name: &str, context: &Context<'_, Self>) -> Self {
        Self {
            path: PathBuf::from(name),
            focus_handle: context.focus_handle(),
            is_loading: false,
            readings: Rc::default(),
            place: None,
            is_dirty: false,
            words: None,
            is_file: false,
            _reading: Task::ready(()),
        }
    }
}

impl Focusable for RememberingDocumentView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for RememberingDocumentView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

impl DocumentView for RememberingDocumentView {
    fn title(&self) -> SharedString {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned().into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        self.is_file
    }

    fn is_dirty(&self) -> bool {
        self.is_dirty
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "isLoading": self.is_loading })
    }

    fn is_loading(&self) -> bool {
        self.is_loading
    }

    fn place(&self) -> Option<DocumentPlace> {
        self.place.clone()
    }

    fn put_place(&mut self, place: DocumentPlace, context: &mut Context<'_, Self>) {
        self.place = Some(place);
        context.notify();
    }

    fn words(&self, _app: &App) -> Option<TabWords> {
        self.words.clone().map(|words| words.at_place(self.place.clone()))
    }

    fn is_not_showable(&self) -> bool {
        !self.is_loading && self.readings.borrow().no_text.iter().any(|name| self.path.ends_with(name))
    }
}
