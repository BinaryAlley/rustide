//! The comparison of a document with an earlier version of its file, between the lines of the document (COMPARE-087): where it opens, its strip and its state.
//! It is a peek view as that of Peek Definition, whose commands close, promote and resize it ([`crate::peek_definition`]).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{AnyElement, AnyView, App, AppContext as _, Context, Entity, Focusable as _, IntoElement as _, ParentElement as _, Task, WeakEntity, Window};
use rustide_commands::{CommandId, CommandParameter, ParameterKind};
use rustide_editor::EditorModel;
use rustide_platform::is_same_path;
use rustide_text::{Bias, ByteOffset, LineIndex, TextVersion};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DocumentEntry, DocumentView as _, FileAccess, StateRegistry, main_document_well, open_document};
use serde_json::{Value, json};

use crate::{
    ComparisonDocument, ComparisonWithFile, EditorView, EmbeddedBox, EmbeddedStrip,
    comparison_access::number_of_name,
    comparison_document::{ComparisonPlace, RightSource, RightText},
    editor_commands::document_editor,
    editor_geometry::{RowSize, height_of_rows},
    editor_view::PlaceToShow,
    embedded_tab::{embedded_strip_row, embedded_tab},
    peek_definition::{peek_tab_buttons, resize_by_command},
    split_editor::{EditorSplit, SplitPane},
};

/// Shows the comparison of a document with the last commit below one of its lines (COMPARE-087). The editor runs it for a click on a change mark and has it in
/// its context menu. The feature that gives the change marks registers it, with [`PEEK_DIFFERENCE_ARGUMENTS`], and does it with a [`DifferencePlace`].
pub const PEEK_DIFFERENCE: CommandId = CommandId::new("git.peek-difference");

/// The input of [`PEEK_DIFFERENCE`].
pub const PEEK_DIFFERENCE_ARGUMENTS: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The absolute path of an open document; the active document when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "line",
        description: "The line that the comparison opens below, counted from 1; that of the caret when left out. Without a change there it shows the next one.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The state with the open documents, which tells the comparison between the lines of each.
const OPEN_DOCUMENTS: &str = "shell.documents";

/// How many rows of the document the view has at first (COMPARE-087).
const ROWS_AT_FIRST: usize = 28;

/// Where a comparison opens between the lines of a document.
///
/// # The contract
///
/// A feature that has the earlier version of a file finds the place when its command runs, reads that version in the background, and shows it there with
/// [`Self::show`]. Until then the place stays at its line while the text is edited. In return the comparison is a peek view of that document: it closes, gets
/// another height and becomes a tab as every peek view does, and the commands of comparisons act on it while it has the keyboard.
#[derive(Debug, Clone)]
pub struct DifferencePlace {
    /// The editor of the document.
    host: WeakEntity<EditorView>,
    /// The file of the document.
    file: PathBuf,
    /// The start of the line, in the text at the version.
    offset: (ByteOffset, TextVersion),
    /// The pane of a split editor that had the focus.
    pane: Option<SplitPane>,
}

impl DifferencePlace {
    /// Finds the place at `line`, counted from 1, or at the caret, of the open document at `path`, or of the active one. A line past the end is the last one.
    ///
    /// # Errors
    ///
    /// Returns why there is none: no such document is open in the text editor, its text is not there yet, or `line` is no line number.
    pub fn find(path: Option<&str>, line: Option<&str>, app: &App) -> Result<Self, String> {
        let host = document_editor(path, app)?;
        let view = host.read(app);
        if view.embedding.is_inside() {
            return Err("The active tab shows a comparison already.".to_owned());
        }
        let file = view.file_path().to_path_buf();
        let model = view.model().ok_or_else(|| "The text of the document is not open yet.".to_owned())?;
        let number = line.map(|text| {
            let number = text.trim().parse::<usize>().ok().and_then(|number| number.checked_sub(1));
            number.ok_or_else(|| format!("The line is a whole number from 1 on, not \"{text}\"."))
        });
        let snapshot = model.snapshot();
        let wanted = number.transpose()?.map_or_else(|| model.caret_line(), LineIndex::new).min(snapshot.last_line());
        let offset = (snapshot.line_start(wanted).unwrap_or_default(), snapshot.version());
        Ok(Self { host: host.downgrade(), file, offset, pane: view.split().map(EditorSplit::focused) })
    }

    /// Returns the file of the document.
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Checks that the marks of the document are those of the changes since the last commit, as far as that is known.
    ///
    /// # Errors
    ///
    /// Returns why they are not, in a sentence (COMPARE-087).
    pub fn check_marks(&self, app: &App) -> Result<(), String> {
        let host = self.host.upgrade().ok_or_else(closed_meanwhile)?;
        host.read(app).change_tracking.reason_against_last_commit().map_or(Ok(()), |reason| Err(reason.to_owned()))
    }

    /// Shows `comparison` at the place, with the keyboard, at the change there. A comparison that the document shows between its lines already moves to the
    /// place and takes the earlier version over. When it is promoted, its tab is kept as [`ComparisonWithFile::open_kept_as`] keeps one for `earlier`.
    ///
    /// # Errors
    ///
    /// Returns why nothing is shown: the document was closed or has another file since, its text was read anew, an agent wants it that may not use one of the
    /// files, or what is shown between the lines of the document has to stay.
    pub fn show(&self, comparison: ComparisonWithFile, earlier: &str, app: &mut App) -> Result<WeakEntity<ComparisonDocument>, String> {
        let access = FileAccess::now(app);
        access.check(&comparison.earlier_path, None)?;
        access.check(&comparison.file, None)?;
        let host = self.host.upgrade().filter(|host| self.is_open(host, app)).ok_or_else(closed_meanwhile)?;
        let line = self.line_now(host.read(app)).ok_or_else(|| "The text of the document was read again meanwhile.".to_owned())?;
        let shown = host.read(app).peeked_comparison();
        let view = if let Some(known) = shown {
            known.update(app, |view, context| view.take_earlier_version(comparison, context));
            known
        } else {
            let well = main_document_well(app).ok_or_else(|| "There is no window to show a comparison in.".to_owned())?;
            let identifier = PathBuf::from(format!("comparison:{}:{}", number_of_name(earlier, app), comparison.file.display()));
            let source = RightSource::Document(host.clone());
            app.new(|context| {
                let mut view = ComparisonDocument::new(comparison, (identifier, RightText::File), source, &well, context);
                view.put_at(ComparisonPlace::BetweenLines, context);
                view
            })
        };
        host.update(app, |document, context| document.embed_comparison(&view, line, self.pane, context))?;
        view.update(app, |shown_view, context| shown_view.show_change_at(line, context));
        Ok(view.downgrade())
    }

    /// Returns whether `host` is still the editor of the open document of the file.
    fn is_open(&self, host: &Entity<EditorView>, app: &App) -> bool {
        is_same_path(host.read(app).file_path(), &self.file) && open_document(app, &self.file).is_some_and(|entry| entry.view().entity_id() == host.entity_id())
    }

    /// Returns the line of the place in the text that `host` has now.
    fn line_now(&self, host: &EditorView) -> Option<LineIndex> {
        let (offset, version) = self.offset;
        let model = host.model()?;
        Some(model.snapshot().line_of(model.map_offset(offset, version, Bias::Right).ok()?))
    }
}

impl EditorView {
    /// Returns the comparison that is shown between the lines of this document, if there is one.
    pub fn peeked_comparison(&self) -> Option<Entity<ComparisonDocument>> {
        self.embedded_box()?.view.clone().downcast::<ComparisonDocument>().ok()
    }

    /// Returns that comparison while it has the keyboard, and not the text of this document.
    pub(crate) fn comparison_with_keyboard(&self) -> Option<Entity<ComparisonDocument>> {
        self.peeked_comparison().filter(|_| self.has_keyboard_inside())
    }

    /// Shows `view` below `line` with the keyboard, in `pane` of a split editor. One that is there already moves and keeps its height.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be shown.
    fn embed_comparison(
        &mut self,
        view: &Entity<ComparisonDocument>,
        line: LineIndex,
        pane: Option<SplitPane>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        let is_there = self.peeked_comparison().is_some_and(|known| known == *view);
        if let Some(asked) = pane.filter(|_| !is_there) {
            self.focus_pane(asked, context);
        }
        let metrics = ActiveTheme::of(context).metrics;
        let size = self.model().map(RowSize::of).ok_or_else(|| "The text of the document is not open yet.".to_owned())?;
        let height = self.embedding.height().filter(|_| is_there).unwrap_or_else(|| height_of_rows(ROWS_AT_FIRST, &metrics, size));
        let titled = view.downgrade();
        let strip = EmbeddedStrip {
            height: metrics.peek_strip_height.get(),
            render: Rc::new(move |window: &mut Window, app: &mut App| render_strip(&titled, window, app)),
        };
        let focus_handle = view.read(context).focus_handle(context);
        self.embed_box(EmbeddedBox { view: AnyView::from(view.clone()), focus_handle, line, height, strip: Some(strip), finish: None }, context)?;
        if is_there {
            self.reveal_embedded();
            self.set_keyboard_inside(true, context);
        } else {
            self.set_embedded_resize(resize_by_command());
        }
        Ok(())
    }

    /// Closes the comparison between the lines, if there is one: the document goes or has another file, whose changes are others.
    pub(crate) fn close_peeked_comparison(&mut self, context: &mut Context<'_, Self>) {
        if self.peeked_comparison().is_some() {
            self.remove_embedded_box(context);
        }
    }

    /// Returns what automation shows about the comparison between the lines, or `None` without one. An agent that may not use both files learns only that it
    /// is there (COMPARE-105). What it shows is the state `comparison.active` while it has the keyboard.
    pub(crate) fn peeked_comparison_state(&self, app: &App) -> Option<Value> {
        let shown = self.peeked_comparison()?;
        let comparison = shown.read(app);
        if !comparison.is_told(app) {
            return Some(json!({ "withheld": true }));
        }
        let (line, rows) = self.embedded_place()?;
        Some(json!({
            "line": line.get().saturating_add(1),
            "rows": rows,
            "hasKeyboard": self.has_keyboard_inside(),
            "pane": self.embedded_pane().map(SplitPane::name),
            "title": comparison.title(),
            "changes": comparison.counts_text(app),
            "lineActions": comparison.line_actions(app).into_iter().map(|(_, label, _)| label).collect::<Vec<_>>(),
        }))
    }
}

/// Puts `comparison`, which `host` shows between its lines, into a tab of its own and closes the view there. When the same comparison has a tab already, that
/// one is shown, with the caret where it is in the view.
///
/// # Errors
///
/// Returns why nothing changes: there is no main window.
pub(crate) fn promote_comparison(host: &Entity<EditorView>, comparison: &Entity<ComparisonDocument>, app: &mut App) -> Result<(), String> {
    let well = main_document_well(app).ok_or_else(|| "No document well is open.".to_owned())?;
    let identifier = comparison.read(app).path().to_path_buf();
    let known = well.read(app).find(&identifier).and_then(|entry| entry.view().clone().downcast::<ComparisonDocument>().ok());
    host.update(app, |document, context| {
        document.set_keyboard_inside(false, context);
        document.close_peeked_comparison(context);
    });
    let Some(tab) = known else {
        comparison.update(app, |view, context| {
            view.put_at(ComparisonPlace::Tab, context);
        });
        let entry = DocumentEntry::new(comparison, app);
        well.update(app, |open, context| open.open(entry, context));
        return Ok(());
    };
    let side = comparison.read(app).keyboard_side();
    let caret = comparison.read(app).editor(side).read(app).model().map(|model: &EditorModel| model.snapshot().position_of(model.selection().head));
    if let Some(position) = caret {
        tab.update(app, |view, context| view.put_caret(side, position, PlaceToShow::CaretInMiddle, context));
    }
    well.update(app, |open, context| open.keep_open(&identifier, context).and_then(|()| open.activate(&identifier, context))).map_err(|error| error.to_string())
}

/// Lets the state with the open documents look up where the files of the comparisons between their lines lie now, before each reading of an agent
/// (COMPARE-101, COMPARE-105). A document without one costs nothing.
pub(crate) fn prepare_documents_state(app: &mut App) {
    let prepare = |prepare_app: &mut App| {
        let Some(well) = main_document_well(prepare_app) else { return Task::ready(()) };
        let documents = well.read(prepare_app).documents();
        let editors: Vec<_> = documents.into_iter().filter_map(|entry| entry.view().clone().downcast::<EditorView>().ok()).collect();
        let comparisons: Vec<_> = editors.iter().filter_map(|editor| editor.read(prepare_app).peeked_comparison()).collect();
        let looks: Vec<Task<()>> =
            comparisons.into_iter().map(|comparison| comparison.update(prepare_app, |view, context| view.look_for_reading(context))).collect();
        if looks.is_empty() {
            return Task::ready(());
        }
        // Each look is under way already, so they are waited for together.
        prepare_app.foreground_executor().spawn(async move {
            for look in looks {
                look.await;
            }
        })
    };
    StateRegistry::set_preparation(app, OPEN_DOCUMENTS, Rc::new(prepare));
}

/// Returns whether the caret of the active document is at a change since the last commit and a feature brings the command, for the row of the context menu.
pub(crate) fn offers_difference(app: &App) -> bool {
    CommandDispatcher::is_implemented(app, PEEK_DIFFERENCE)
        && document_editor(None, app).is_ok_and(|editor| {
            let view = editor.read(app);
            !view.embedding.is_inside() && view.model().is_some_and(|model| view.change_tracking.has_change_since_commit(model.caret_line()))
        })
}

/// Draws the strip above the comparison, with the tab that names it and has the buttons of every peek view.
fn render_strip(comparison: &WeakEntity<ComparisonDocument>, window: &Window, app: &App) -> AnyElement {
    let title = comparison.upgrade().map_or_default(|view| view.read(app).title());
    embedded_strip_row(&ActiveTheme::of(app)).child(embedded_tab("peek-comparison-tab", title, peek_tab_buttons(), window, app)).into_any_element()
}

/// Returns what is said when the document is not there any more for which a comparison was read.
fn closed_meanwhile() -> String {
    "The document was closed or renamed before its changes were read.".to_owned()
}
