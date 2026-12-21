//! Unit tests for the document editor registry.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render, SharedString, Task, TestAppContext, Window, div};
use serde_json::Value;

use super::{active_document, editor_for, main_document_well, open_document, set_main_document_well};
use crate::{DocumentEditorFactory, DocumentEntry, DocumentView, DocumentWell, register_document_editor};

/// Returns a factory called `id` that accepts the paths `can_open` accepts; it is never asked to open one.
fn factory(id: &'static str, can_open: fn(&Path) -> bool) -> DocumentEditorFactory {
    DocumentEditorFactory { id, can_open, open: Rc::new(|_, _| unreachable_entry()) }
}

/// Fails the test: the registry tests never open a document.
fn unreachable_entry() -> DocumentEntry {
    panic!("the registry tests never open a document")
}

#[test]
fn editor_for_when_several_editors_can_open_a_file_should_pick_the_last_registered() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| {
        register_document_editor(app, factory("text", |_| true));
        register_document_editor(app, factory("json", |path| path.extension().is_some_and(|extension| extension == "json")));
    });

    // Act
    let for_json = context.read(|app| editor_for(app, Path::new("/work/settings.json")).map(|found| found.id));
    let for_text = context.read(|app| editor_for(app, Path::new("/work/readme.txt")).map(|found| found.id));

    // Assert
    assert_eq!(for_json, Some("json"));
    assert_eq!(for_text, Some("text"));
}

#[test]
fn editor_for_when_no_editor_is_registered_or_none_can_open_the_file_should_find_none() {
    // Arrange
    let context = TestAppContext::single();
    let before_any = context.read(|app| editor_for(app, Path::new("/work/image.png")).map(|found| found.id));
    context.update(|app| register_document_editor(app, factory("json", |path| path.extension().is_some_and(|extension| extension == "json"))));

    // Act
    let after = context.read(|app| editor_for(app, Path::new("/work/image.png")).map(|found| found.id));

    // Assert
    assert_eq!(before_any, None);
    assert_eq!(after, None);
    assert!(format!("{:?}", factory("json", |_| false)).contains("json"));
}

/// A document view that only knows its path, for the lookup tests.
struct PathView {
    /// The document's file.
    path: PathBuf,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for PathView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for PathView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

impl DocumentView for PathView {
    fn title(&self) -> SharedString {
        SharedString::from(self.path.to_string_lossy().into_owned())
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }
}

/// Opens a document of `path` in `documents`.
fn open(context: &TestAppContext, documents: &Entity<DocumentWell>, path: &str) {
    context.update(|app| {
        let view = app.new(|view_context| PathView { path: PathBuf::from(path), focus_handle: view_context.focus_handle() });
        let entry = DocumentEntry::new(&view, app);
        documents.update(app, |well, well_context| well.open(entry, well_context));
    });
}

#[test]
fn active_document_and_open_document_when_no_document_well_is_set_up_should_find_nothing() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let (active, open, well) =
        context.read(|app| (active_document(app).is_some(), open_document(app, Path::new("/work/a.cs")).is_some(), main_document_well(app).is_some()));

    // Assert
    assert_eq!((active, open, well), (false, false, false));
}

#[test]
fn main_document_well_when_set_up_should_return_the_well_the_other_lookups_read() {
    // Arrange
    let context = TestAppContext::single();
    let documents = context.update(|app| app.new(|_| DocumentWell::new()));

    // Act
    context.update(|app| set_main_document_well(app, &documents));
    let found = context.read(main_document_well);

    // Assert
    assert_eq!(found, Some(documents));
}

#[test]
fn active_document_and_open_document_when_documents_are_open_should_find_them_in_the_main_document_well() {
    // Arrange
    let context = TestAppContext::single();
    let documents = context.update(|app| app.new(|_| DocumentWell::new()));
    context.update(|app| set_main_document_well(app, &documents));
    let empty = context.read(|app| active_document(app).is_some());
    open(&context, &documents, "/work/a.cs");
    open(&context, &documents, "/work/b.cs");

    // Act
    let active = context.read(|app| active_document(app).map(|entry| entry.path().to_path_buf()));
    let first = context.read(|app| open_document(app, Path::new("/work/a.cs")).map(|entry| entry.path().to_path_buf()));
    let missing = context.read(|app| open_document(app, Path::new("/work/c.cs")).is_some());
    let view = context.read(|app| active_document(app).map(|entry| entry.view().clone().downcast::<PathView>().is_ok()));

    // Assert
    assert!(!empty, "no document is open yet");
    assert_eq!(active, Some(PathBuf::from("/work/b.cs")));
    assert_eq!(first, Some(PathBuf::from("/work/a.cs")));
    assert!(!missing);
    assert_eq!(view, Some(true), "the entry turns back into the editor's own view");
}
