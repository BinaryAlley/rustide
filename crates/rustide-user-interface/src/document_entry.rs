//! The [`DocumentEntry`] type.

use std::{
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{AnyView, App, Entity, FocusHandle, SharedString, Subscription, Task};
use rustide_text::{LineIndex, TextPosition};
use serde_json::Value;

use crate::DocumentView;

/// Reads something from a document's view.
type DocumentReader<T> = Rc<dyn Fn(&App) -> T>;

/// Starts saving a document and returns the task that ends with the outcome.
type DocumentSaver = Rc<dyn Fn(&mut App) -> Task<Result<(), String>>>;

/// Puts the document's caret at a position.
type DocumentPositioner = Rc<dyn Fn(TextPosition, &mut App)>;

/// Reads the text of one of the document's lines.
type DocumentLineReader = Rc<dyn Fn(LineIndex, &App) -> Option<String>>;

/// Calls the given function each time the document's view changes, for as long as the subscription is kept.
type DocumentObserver = Rc<dyn Fn(&mut App, Rc<dyn Fn(&mut App)>) -> Subscription>;

/// An open document as the document well holds it: its view, whatever kind of editor shows it.
#[derive(Clone)]
pub struct DocumentEntry {
    /// The document's file, which identifies it in the well.
    path: PathBuf,
    /// The view.
    view: AnyView,
    /// The view's focus handle.
    focus_handle: FocusHandle,
    /// Reads the tab's name.
    title: DocumentReader<SharedString>,
    /// Reads whether there are unsaved changes.
    is_dirty: DocumentReader<bool>,
    /// Reads the automation state.
    state: DocumentReader<Value>,
    /// Starts saving.
    save: DocumentSaver,
    /// Reads where the main caret is.
    caret_position: DocumentReader<Option<TextPosition>>,
    /// Puts a single caret at a position.
    go_to_position: DocumentPositioner,
    /// Reads a line's text.
    line_text: DocumentLineReader,
    /// Watches the view for changes.
    observe: DocumentObserver,
}

impl fmt::Debug for DocumentEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("DocumentEntry").field("path", &self.path).finish_non_exhaustive()
    }
}

impl DocumentEntry {
    /// Creates the entry of the document shown by `view`.
    pub fn new<V: DocumentView>(view: &Entity<V>, app: &App) -> Self {
        let title_view = view.clone();
        let dirty_view = view.clone();
        let state_view = view.clone();
        let save_view = view.clone();
        let caret_view = view.clone();
        let positioned_view = view.clone();
        let line_view = view.clone();
        let observed_view = view.clone();
        Self {
            path: view.read(app).path().to_path_buf(),
            view: view.clone().into(),
            focus_handle: view.read(app).focus_handle(app),
            title: Rc::new(move |reader_app| title_view.read(reader_app).title()),
            is_dirty: Rc::new(move |reader_app| dirty_view.read(reader_app).is_dirty()),
            state: Rc::new(move |reader_app| state_view.read(reader_app).state(reader_app)),
            save: Rc::new(move |save_app| save_view.update(save_app, V::save)),
            caret_position: Rc::new(move |reader_app| caret_view.read(reader_app).caret_position()),
            go_to_position: Rc::new(move |position, positioner_app| {
                positioned_view.update(positioner_app, |positioned, context| positioned.go_to_position(position, context));
            }),
            line_text: Rc::new(move |line, reader_app| line_view.read(reader_app).line_text(line)),
            observe: Rc::new(move |observer_app, callback| observer_app.observe(&observed_view, move |_, changed_app| callback(changed_app))),
        }
    }

    /// Returns the path of the document's file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the view.
    pub const fn view(&self) -> &AnyView {
        &self.view
    }

    /// Returns the view's focus handle.
    pub const fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Returns the name shown on the tab.
    pub fn title(&self, app: &App) -> SharedString {
        (self.title)(app)
    }

    /// Returns the name lists show for the document: its title, followed by "*" when it has unsaved changes.
    pub fn label(&self, app: &App) -> SharedString {
        let title = self.title(app);
        if self.is_dirty(app) { format!("{title}*").into() } else { title }
    }

    /// Returns whether the document has unsaved changes.
    pub fn is_dirty(&self, app: &App) -> bool {
        (self.is_dirty)(app)
    }

    /// Returns the document's automation state.
    pub fn state(&self, app: &App) -> Value {
        (self.state)(app)
    }

    /// Starts saving the document.
    pub fn save(&self, app: &mut App) -> Task<Result<(), String>> {
        (self.save)(app)
    }

    /// Returns where the document's main caret is, or `None` while it has none.
    pub fn caret_position(&self, app: &App) -> Option<TextPosition> {
        (self.caret_position)(app)
    }

    /// Puts a single caret at `position` in the document, without editing it (NAVHIST-030).
    pub fn go_to_position(&self, position: TextPosition, app: &mut App) {
        (self.go_to_position)(position, app);
    }

    /// Returns the text of the document's `line`, or `None` when it has no such line.
    pub fn line_text(&self, line: LineIndex, app: &App) -> Option<String> {
        (self.line_text)(line, app)
    }

    /// Calls `callback` each time the document's view changes, while the returned subscription is kept.
    pub fn observe(&self, app: &mut App, callback: Rc<dyn Fn(&mut App)>) -> Subscription {
        (self.observe)(app, callback)
    }
}
