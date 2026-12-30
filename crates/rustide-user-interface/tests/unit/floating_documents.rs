//! Unit tests for [`FloatingDocuments`]: what the steps of a move do that the system tells of a window (DOCWELL-071), and a monitor that is gone (DOCWELL-074).

use std::path::{Path, PathBuf};

use gpui::{FocusHandle, Focusable, SharedString, Task, TestAppContext, VisualTestContext, px, size};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use super::*;
use crate::{DocumentEntry, DocumentView, FloatingBounds, MonitorId, register_shell_commands};

/// A document that shows nothing.
struct FakeView {
    /// The document's file.
    path: PathBuf,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for FakeView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FakeView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

impl DocumentView for FakeView {
    fn path(&self) -> &Path {
        &self.path
    }

    fn title(&self) -> SharedString {
        self.path.to_string_lossy().into_owned().into()
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({})
    }
}

/// The document well in the main window with two documents, and a third one in a window of its own.
struct DragShell {
    /// The main window.
    main: VisualTestContext,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The windows of the floating ones.
    floating: Entity<FloatingDocuments>,
    /// The document that floats.
    path: PathBuf,
    /// Its window.
    id: FloatingDocumentId,
}

impl DragShell {
    /// Opens both windows, that of the document at `place`.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new(context: &TestAppContext, place: FloatingDocumentPlace) -> Result<Self, String> {
        let path = PathBuf::from("third.txt");
        let (solution, documents) = context.update(|app| {
            let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            for name in ["first.txt", "second.txt", "third.txt"] {
                let view = app.new(|view_context| FakeView { path: PathBuf::from(name), focus_handle: view_context.focus_handle() });
                let entry = DocumentEntry::new(&view, app);
                documents.update(app, |well, well_context| well.open(entry, well_context));
            }
            Ok::<_, String>((solution, documents))
        })?;
        let well = documents.clone();
        let mut opening = context.clone();
        let (well_view, opened) = opening.add_window_view(move |window, view_context| DocumentWellView::new(well, window, view_context));
        let mut main = opened.clone();
        main.simulate_resize(size(px(1_200.0), px(800.0)));
        let windows_of = documents.clone();
        let floating = main.update(|window, app| app.new(|windows_context| FloatingDocuments::new(windows_of, solution, well_view, window, windows_context)));
        main.update(|_, app| documents.update(app, |open, open_context| open.float(&path, place, open_context))).map_err(|error| error.to_string())?;
        main.run_until_parked();
        let id = main.read(|app| documents.read(app).floating_place(&path).map(|found| found.id)).ok_or("the document does not float")?;
        Ok(Self { main, documents, floating, path, id })
    }

    /// Tells of `step` as the system does, and lets everything draw.
    fn tell(&mut self, step: FloatingMove) {
        let (floating, id) = (self.floating.clone(), self.id);
        self.main.update(|_, app| floating.update(app, |windows, windows_context| windows.window_moved(id, step, windows_context)));
        self.main.run_until_parked();
    }

    /// Returns where the document well is drawn.
    fn area(&self) -> gpui::Bounds<Pixels> {
        self.main.read(|app| self.floating.read(app).well_view.read(app).drawn_bounds()).unwrap_or_default()
    }

    /// Returns where the document would go if it were let go now.
    fn target(&self) -> Option<DocumentDrop> {
        self.main.read(|app| self.floating.read(app).target(app))
    }

    /// Returns whether the document floats.
    fn is_floating(&self) -> bool {
        self.main.read(|app| self.documents.read(app).is_floating(&self.path))
    }

    /// Returns the open windows without that of the document, of which only the main window is left once no guides are shown.
    fn window_count(&self) -> usize {
        self.main.windows().len()
    }
}

/// Returns a place that every monitor has.
fn place() -> FloatingDocumentPlace {
    FloatingDocumentPlace { bounds: FloatingBounds { x: 100.0, y: 100.0, width: 600.0, height: 400.0 }, monitor: None }
}

/// Covers DOCWELL-071: a window that is let go on the target in the middle becomes a tab again, its window closes, and so do the guides.
#[test]
fn window_moved_when_it_ends_on_the_target_in_the_middle_should_dock_the_document() {
    // Arrange
    let context = TestAppContext::single();
    let mut shell = DragShell::new(&context, place()).expect("the document floats");
    let middle = shell.area().center();
    shell.tell(FloatingMove::Moved { position: Some(middle), is_control_held: false });
    let (aimed, while_dragged) = (shell.target(), shell.window_count());

    // Act
    shell.tell(FloatingMove::Ended { position: Some(middle), is_control_held: false });

    // Assert
    assert_eq!((aimed, while_dragged), (Some(DocumentDrop::NewTab), 3), "the guides have a window");
    assert_eq!((shell.is_floating(), shell.window_count()), (false, 1));
}

/// Covers DOCWELL-071 and DOCK-027: with Ctrl held no target is there, and the window stays where it is let go.
#[test]
fn window_moved_when_control_is_held_should_dock_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let mut shell = DragShell::new(&context, place()).expect("the document floats");
    let middle = shell.area().center();
    shell.tell(FloatingMove::Moved { position: Some(middle), is_control_held: false });
    shell.tell(FloatingMove::Moved { position: Some(middle), is_control_held: true });
    let aimed = shell.target();

    // Act
    shell.tell(FloatingMove::Ended { position: Some(middle), is_control_held: true });

    // Assert
    assert_eq!((aimed, shell.is_floating(), shell.window_count()), (None, true, 2));
}

/// Covers DOCWELL-071: after Esc nothing docks, whatever the window is over, and the next drag begins anew.
#[test]
fn window_moved_when_it_is_cancelled_should_dock_nothing_until_the_next_drag() {
    // Arrange
    let context = TestAppContext::single();
    let mut shell = DragShell::new(&context, place()).expect("the document floats");
    let middle = shell.area().center();
    shell.tell(FloatingMove::Moved { position: Some(middle), is_control_held: false });

    // Act
    shell.tell(FloatingMove::Cancelled);

    // Assert
    assert_eq!((shell.target(), shell.is_floating(), shell.window_count()), (None, true, 2));
    shell.tell(FloatingMove::Moved { position: Some(middle), is_control_held: false });
    shell.tell(FloatingMove::Ended { position: Some(middle), is_control_held: false });
    assert!(!shell.is_floating(), "the next drag docks");
}

/// Covers DOCWELL-074: a window whose monitor is gone opens where it can be reached, and the document keeps its place for when the monitor is back.
#[test]
fn open_window_when_the_monitor_is_gone_should_open_in_reach_and_keep_the_place() {
    // Arrange
    let context = TestAppContext::single();
    let bounds = FloatingBounds { x: -30_000.0, y: -20_000.0, width: 600.0, height: 400.0 };
    let gone = FloatingDocumentPlace { bounds, monitor: Some(MonitorId::new("a monitor that is gone")) };

    // Act
    let shell = DragShell::new(&context, gone.clone()).expect("the document floats");

    // Assert
    let kept = shell.main.read(|app| shell.documents.read(app).floating_place(&shell.path).map(|found| found.place.clone()));
    assert_eq!(kept, Some(gone));
    let handle = shell.main.read(|app| shell.floating.read(app).windows.get(&shell.id).map(|open| open.window)).expect("the document has a window");
    let mut window = VisualTestContext::from_window(handle, &context);
    let corner = window.update(|drawn, _| drawn.bounds().origin);
    assert!(corner.x > px(-1_000.0) && corner.y > px(-1_000.0), "the window is out of reach at {corner:?}");
}
