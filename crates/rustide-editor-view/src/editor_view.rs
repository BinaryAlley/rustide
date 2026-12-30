//! The [`EditorView`] type.

use std::{
    borrow::Cow,
    cell::Cell,
    collections::HashMap,
    fmt, mem,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use async_channel::Receiver;
use gpui::{
    App, AppContext as _, AsyncApp, Bounds, ClipboardItem, Context, Entity, FocusHandle, Focusable, Pixels, Point, SharedString, Subscription, Task,
    WeakEntity, px,
};
use parking_lot::Mutex;
use rustide_commands::CommandArguments;
use rustide_editor::{
    BracketPair, CommentAction, CopiedText, DisplayRow, EditorError, EditorModel, EditorSettings, Indentation, IndentationProvider, LetterCase, Movement,
    OpeningBraceStyle, PreparedChange, ReferenceHints, RegionIndex, SavePoint, Selection, SelectionMode, Selections, StepId, StructureProvider, TextToChange,
    TypingMode, VirtualSpace, ZoomLevel,
};
use rustide_language::{DocumentDiagnostics, FormattingTrigger, LanguageDocument, LanguageService, LanguageServiceError};
use rustide_platform::{PathDestination, with_own_separators};
use rustide_syntax::{ClassificationUpdate, DocumentClassifier};
use rustide_text::{
    Bias, ByteOffset, CodingConventions, EncodingDetection, LineEnding, LineIndex, ReversibleEdits, TextEncoding, TextPosition, TextSnapshot, TextVersion,
};
use rustide_user_interface::{
    ActiveTheme, CaretBlink, DocumentSave, DocumentSaveAs, DocumentVisibility, FileAccess, FilesInChange, HeldRepeat, LanguageKnowledge, MenuPopup,
    OpenSolutionSaves, PopupKeyboard, ReadingTurns, RecoveredText, SaveTarget, SettingsRegistry, Span, StatusMessage, SurfaceCorner, SystemEncoding, TextField,
    TextFieldEvent, TextFieldStyle, TextFromDisk, TextStep, TextSurfaceFocus, TextSurfaceHandle, TypingReceiver, UndoDirection, UnfinishedSaves, UnsavedText,
    WaitingAccess, WritingStart, copy_to_clipboard, drop_in_background, first_beside_corner, first_to_show, menu_rows_state, to_color,
};
use rustide_workspace::{ConventionFiles, DocumentPlace, FileFingerprint, FileSave, RecoveredSave, TextFile, TextFileError};
use serde_json::{Value, json};

use crate::{
    ReadyText, TextInTabLook,
    bottom_bar_items::BottomBarItems,
    change_tracking::ChangeTracking,
    classified_ranges::ClassifiedRanges,
    clipboard_history_list::{ClipboardList, copied_entry},
    code_formatting::EditorFormatting,
    coding_conventions::FollowedConventions,
    coming_back::{ComingBack, put_selections},
    compared_editor::next_version_text,
    comparison_summary::show_folded_caret,
    completion_list_view::{EditorCompletion, completion_mode_name},
    diagnostics::DiagnosticsRequests,
    editor_commands::{CaretAction, CaretTarget, EditAction, EditorAction, OutliningAction, ViewAction},
    editor_context_menu::editor_context_menu,
    editor_geometry::{EditorGeometry, hint_height_in_rows, to_float},
    editor_marks::EditorMarks,
    editor_navigation::NavigationReport,
    embedded_editor::{Embedding, FollowedText},
    failed_requests::FailedRequests,
    followed_settings::{EditorSwitch, FollowedSettings},
    go_to_line::GoToLineForm,
    held_track::HeldTrack,
    hint_box::{HintBoxFrame, WantedHintBox},
    horizontal_scroll_bar::{HeldThumb, HorizontalScrollBarPlace},
    inheritance_margin::InheritanceMargin,
    inheritance_menu::InheritanceMenu,
    language_support::{
        bracket_pairs_for, classifier_for, indentation_provider_for, language_service_for, line_comment_for, opening_brace_style_for, structure_provider_for,
    },
    last_zoom::{LAST_ZOOM, remember_zoom},
    left_reference_lists::LeftReferenceLists,
    navigation_bar::NavigationBarState,
    parameter_info::ParameterInfo,
    peek_definition::PeekSession,
    quick_action_menu::QuickActionPopup,
    quick_actions::QuickActions,
    reference_list_box::ReferenceListBox,
    region_memory::RegionMemory,
    region_opening::OpeningRegions,
    rename::RunningRename,
    rename_box::RenameBox,
    rename_marks::RenameMarks,
    rich_copy::add_colors,
    scroll_arrows::HeldArrow,
    scrolled_rows::TopRow,
    selection_count::{CountedSelections, with_selection_count},
    shared_language_document::SharedLanguageDocument,
    split_drag::SplitDrag,
    split_editor::EditorSplit,
    statement_button::StatementButtonState,
    sticky_scroll::DrawnCaret,
    symbol_information::InformationBox,
    symbol_results::SymbolResults,
    text_drag::TextDrag,
    text_room::TextRoom,
    text_with_notes::{MarginNote, MarginNoteActions},
    unnecessary_code::UnnecessaryCodeRequests,
    written_file::{WrittenFile, write_new_file},
};

/// How long the text must stay unchanged before its structure is worked out again, so typing does not start a new
/// computation for every key.
pub(crate) const STRUCTURE_DELAY: Duration = Duration::from_millis(150);

/// How long the text and the view must stay unchanged before the semantic pass asks for the lines in view, after an
/// edit or after scrolling to text it has not classified, so typing and scrolling do not send the language service a
/// request for every key or wheel notch. The rest of the text follows each answer at once.
const SEMANTIC_DELAY: Duration = Duration::from_millis(300);

/// How many requests for the text as it was opened do without [`SEMANTIC_DELAY`], since nobody is typing or scrolling yet (SYNTAX-093): the first, and the one
/// that takes its place once the editor was laid out and knows how many lines are in view.
const PROMPT_REQUESTS: usize = 2;

/// How many bytes of text a classification may be about for the user interface thread to work it into the document's itself. An edit changes the colors of far
/// less, unless it is one like opening a comment, and after the next background step the colors of more text come just as soon.
const LARGE_CLASSIFICATION: usize = 64 * 1024;

/// The clipboard metadata that marks a whole line copied with nothing selected (EDITOR-071).
pub(crate) const WHOLE_LINE_METADATA: &str = "rustide.whole-line";

/// The clipboard metadata that marks a rectangle that was copied as one box (EDITOR-144).
const BOX_METADATA: &str = "rustide.box";

/// The view of a text document: it loads the file in the background, shows its text with line numbers, outlining
/// and structure guides, and edits it through an [`EditorModel`].
pub struct EditorView {
    /// The document's file, or the identifier of a document that has none.
    path: PathBuf,
    /// The name of a document that has no file, or `None` when it has one.
    pub(crate) new_name: Option<SharedString>,
    /// Whether the file is loading, failed to load, or is open.
    state: DocumentState,
    /// The view's focus handle.
    pub(crate) focus_handle: FocusHandle,
    /// How far the view is scrolled down, in heights of a row, with the hints between the rows; fractional while scrolling by pixels.
    pub(crate) scroll_top: f32,
    /// The row that this brought to the top, which stays there when hints above it come or go.
    pub(crate) top_row: TopRow,
    /// How high a hint is, in heights of a row, as it was drawn last.
    pub(crate) hint_height: f32,
    /// The version of the text and the run of the language service that the counting of references knows, or `None` until the text is open.
    pub(crate) counted_state: Option<(TextVersion, u64)>,
    /// How many columns the view is scrolled right.
    pub(crate) scroll_left: f32,
    /// The place to show as soon as everything it takes for that was drawn. Scrolling ends it.
    pub(crate) waiting_place: Option<PlaceToShow>,
    /// Where the text area was drawn last, for hit testing; set while painting.
    pub(crate) text_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The geometry of the last frame.
    pub(crate) geometry: Option<EditorGeometry>,
    /// Where the horizontal scroll bar is (EDITOR-039).
    pub(crate) horizontal_scroll_bar: HorizontalScrollBarPlace,
    /// What the last frame showed of the caret, which sticky lines must not come over (STICKY-021).
    pub(crate) drawn_caret: DrawnCaret,
    /// The room of the caret position beside the horizontal scroll bar.
    pub(crate) caret_position_room: TextRoom,
    /// How much is selected, as it was counted last.
    pub(crate) counted_selections: CountedSelections,
    /// How much of the bottom bar is left beside the items that are always in it, in logical pixels; less than 0 when they are too much.
    pub(crate) bottom_bar_room: f32,
    /// The items that the bottom bar has room for (SPLIT-037).
    pub(crate) bottom_bar_items: BottomBarItems,
    /// The settings that the editor follows by itself, as they are now.
    pub(crate) followed_settings: FollowedSettings,
    /// What the pointer is dragging.
    pub(crate) drag: Option<PointerDrag>,
    /// Scrolls on while an arrow of a scroll bar is held (EDITOR-138).
    pub(crate) arrow_repeat: HeldRepeat,
    /// The text an input method is composing, at each caret, which it may still replace.
    pub(crate) marked: Option<Selections>,
    /// Finds the text's regions; `None` for files no provider serves.
    pub(crate) structure_provider: Option<Arc<dyn StructureProvider>>,
    /// The marker that starts a line comment in the file's language, for the comment commands; `None` when it has none.
    line_comment: Option<&'static str>,
    /// Decides the indentation of the file's lines, given to the model when the file is open; `None` for files no
    /// provider serves.
    indentation_provider: Option<Arc<dyn IndentationProvider>>,
    /// The brackets and quotes whose closers typing inserts in the file, given to the model when the file is open.
    bracket_pairs: &'static [BracketPair],
    /// Where Enter between braces puts the `{` in the file, given to the model when the file is open.
    opening_brace_style: OpeningBraceStyle,
    /// Works out the regions in the background; replacing it cancels the previous computation.
    structure_task: Option<Task<()>>,
    /// Measures the lines of a long text in the background (EDITOR-136); another text replaces it.
    pub(crate) measuring_task: Option<Task<()>>,
    /// Classifies the text for coloring; `None` for files no classifier serves.
    classification: Option<DocumentClassification>,
    /// The language's language service, until the file is open; `None` for files none serves.
    language_service: Option<Arc<dyn LanguageService>>,
    /// Classifies the text by meaning once the file is open; `None` for files no language service serves.
    semantics: Option<DocumentSemantics>,
    /// Whether the document is on screen, as the active one, so that its answers are kept up to date without anyone asking (SYNTAX-083).
    visibility: DocumentVisibility,
    /// Follows what the language services know, the edits of other documents, and the settings of the hints, of the marks, of the box about a symbol, of the
    /// inheritance margin and of the navigation bar, those that the editor follows by itself, and the files with coding conventions. The last one ends a
    /// command that formats when the editor closes.
    _subscriptions: [Subscription; 15],
    /// Loads the file.
    load_task: Option<Task<()>>,
    /// How the encoding of the file was found when it was opened, which goes on to count for this editor (ENCODING-006); `None` until then.
    pub(crate) detection: Option<EncodingDetection>,
    /// What the file was indented with when it was read, unless that could not be told (EDITOR-143).
    pub(crate) own_indentation: Option<Indentation>,
    /// The coding conventions that the document follows, with what its file is written like by itself (CONVENTION-001).
    pub(crate) conventions: FollowedConventions,
    /// Reads the coding conventions again.
    pub(crate) conventions_task: Option<Task<()>>,
    /// Closes when the save that was started last has ended. The next one waits for that.
    last_save: Option<Receiver<()>>,
    /// The fingerprint of the content that the file had when the document last read or wrote it, over which it can be saved without asking (OUTSIDE-040). A
    /// save changes it on its background thread, so that the save that waits for it knows what it wrote.
    disk_content: Arc<Mutex<Option<FileFingerprint>>>,
    /// Where the path was found to lead when the file was read, which decides whether agents may change the document; `None` until then.
    pub(crate) destination: Option<PathDestination>,
    /// The newest version that a text of this editor had which another one took the place of, or `None` without one.
    last_version: Option<TextVersion>,
    /// Whether the file was not read because it is closed to the agent that opened it.
    is_refused: bool,
    /// Why the file that was read is no text, without its path, when it is none.
    not_text: Option<String>,
    /// How many times reading the file has led to no text.
    failed_reading_count: u64,
    /// What is still to happen because the document came back with its solution.
    pub(crate) coming_back: ComingBack,
    /// The open zoom list and the subscription to its events.
    pub(crate) zoom_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The open context menu and the subscription to its events (EDCTX-003).
    pub(crate) context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where a context menu was asked for by a right click, opened at the next drawing where a window is at hand.
    pub(crate) pending_context_menu: Option<Point<Pixels>>,
    /// The request of Go To Definition, Go To Base or Go To Implementation that this editor has under way; dropping it cancels the request. The whole
    /// window has one at a time (GODEF-005).
    pub(crate) symbol_navigation_task: Option<Task<()>>,
    /// The request of Peek Definition that this editor has under way; dropping it cancels the request (PEEK-003).
    pub(crate) peek_definition_task: Option<Task<()>>,
    /// The caret's blinking.
    pub(crate) caret_blink: CaretBlink,
    /// The zoom box, where a zoom can be typed (EDITOR-042), and the subscription to what it reports.
    pub(crate) zoom_field: (Entity<TextField>, Subscription),
    /// Wheel movement with Ctrl not yet making a whole notch of zoom.
    pub(crate) wheel_zoom_notches: f32,
    /// The completion list and the requests behind it.
    pub(crate) completion: EditorCompletion,
    /// The requests to format code.
    pub(crate) formatting: EditorFormatting,
    /// The text and main caret the navigation history last heard about, to tell it what changed since
    /// (NAVHIST-020, NAVHIST-023); `None` until the file is open.
    pub(crate) navigation_point: Option<(TextSnapshot, TextPosition)>,
    /// Whether the pointer is dragging a selection, whose many small moves are not caret movements to report.
    pub(crate) is_following_pointer: bool,
    /// The marks on the text, those of features and the editor's own.
    pub(crate) marks: EditorMarks,
    /// The change marks beside added, changed and deleted lines (EDITOR-007).
    pub(crate) change_tracking: ChangeTracking,
    /// The box about the symbol under the pointer or at the caret.
    pub(crate) information: InformationBox,
    /// The box about the parameters of the call at the caret.
    pub(crate) parameter_info: ParameterInfo,
    /// The button beside the statement of the line under the pointer (DEBUGRUN-122).
    pub(crate) statement_button: StatementButtonState,
    /// The inheritance margin: its icons, its request and the list open from them.
    pub(crate) inheritance: InheritanceMargin,
    /// The quick actions at the caret and the request for them.
    pub(crate) quick_actions: QuickActions,
    /// The popup that shows their menu, while it is open.
    pub(crate) quick_action_popup: Option<QuickActionPopup>,
    /// The list of the clipboard history, while it is open.
    pub(crate) clipboard_list: Option<ClipboardList>,
    /// The rename that is under way.
    pub(crate) rename: Option<RunningRename>,
    /// The open rename, whose new name is typed into its box.
    pub(crate) rename_box: Option<RenameBox>,
    /// The field, the arrow and the check boxes of a box that has closed, until the next drawing gives their keyboard back.
    pub(crate) left_rename_controls: Vec<FocusHandle>,
    /// What is drawn of the open rename of the window (RENAME-011).
    pub(crate) rename_marks: RenameMarks,
    /// The popup that shows the list open from an inheritance icon, while it has one.
    pub(crate) inheritance_menu: Option<(Entity<InheritanceMenu>, Subscription)>,
    /// The list of references that a hint of this editor has opened, while it is open (REFHINT-059).
    pub(crate) reference_list: Option<(Entity<SymbolResults>, PopupKeyboard)>,
    /// How the lists of references were left that were open here before (REFHINT-064).
    pub(crate) left_reference_lists: LeftReferenceLists,
    /// The box that shows it, once it was drawn.
    pub(crate) reference_list_box: Option<Entity<ReferenceListBox>>,
    /// The box that a part of a hint of this editor is to have open (REFHINT-071).
    pub(crate) hint_box: Option<WantedHintBox>,
    /// The view of it, once it was drawn.
    pub(crate) hint_box_view: Option<Entity<HintBoxFrame>>,
    /// The request for the unnecessary code, which is faded, and the settings of that.
    pub(crate) unnecessary_code: UnnecessaryCodeRequests,
    /// The request for the errors, warnings and messages.
    pub(crate) diagnostics: DiagnosticsRequests,
    /// How many questions about the whole text were answered, so that a peek view that shows it sees when there is something new (DIAG-012).
    pub(crate) whole_text_answers: u64,
    /// The dialog that asks for a line number, while it is open.
    pub(crate) go_to_line: Option<GoToLineForm>,
    /// How often the user has clicked into the text.
    pub(crate) click_count: u64,
    /// The navigation bar's state: focus, open list and chosen project (DOCWELL-042 to DOCWELL-048).
    pub(crate) navigation: NavigationBarState,
    /// The upper right corner, with the box that a feature puts there.
    pub(crate) corner: SurfaceCorner,
    /// What gets the typed text in place of the document, while a feature wants it.
    pub(crate) typing_receiver: Option<Entity<TypingReceiver>>,
    /// What gets the focus with the next drawing.
    pub(crate) wanted_focus: Option<TextSurfaceFocus>,
    /// The version that the last Undo or Redo led to, and where that put the carets, for a second view of the document (COMPARE-049).
    pub(crate) place_of_step: Option<(TextVersion, Selections)>,
    /// What the steps that features have made are called.
    pub(crate) step_names: HashMap<StepId, SharedString>,
    /// What the file is written like on either side of the steps that put the text of the disk in place.
    pub(crate) loadings: HashMap<StepId, LoadedStep>,
    /// The split in two panes, while the editor is split (SPLIT-005). The fields above that are about what is in view and where the carets are, are then
    /// those of one pane.
    pub(crate) split: Option<EditorSplit>,
    /// What the pointer is dragging of the split: the split button or the divider (SPLIT-003, SPLIT-016).
    pub(crate) split_drag: Option<SplitDrag>,
    /// The selected text that the pointer has taken, of this document or of the peek view in it (TEXTDRAG-001).
    pub(crate) text_drag: Option<TextDrag>,
    /// The editor embedded between the lines of this one, and for an embedded editor what it is embedded in (PEEK-018).
    pub(crate) embedding: Embedding,
    /// The definitions peeked at from this document, while its peek view is open (PEEK-010).
    pub(crate) peek: Option<PeekSession>,
    /// The notes in the margin left of everything else, for a text that has such a margin (GITLINK-040).
    pub(crate) margin_notes: Option<Arc<[MarginNote]>>,
    /// What the feature adds in whose tab the text is (MERGEEDITOR-023).
    pub(crate) look_in_tab: Option<TextInTabLook>,
    /// What the notes do for the pointer, if the feature that has written them says so (GITLINK-043).
    pub(crate) margin_note_actions: Option<MarginNoteActions>,
}

/// Where a new editor view has its text from.
pub(crate) enum TextSource {
    /// From its file, which is read in the background.
    File,
    /// From an open document, for an editor that is embedded.
    Followed(Box<FollowedText>),
    /// From nowhere: it is a new document with this name, which has no file.
    New(SharedString),
    /// This one, for the left text of a comparison.
    Given(ReadyText),
    /// From an open document that is still being read and hands its text over when it has it, for the right text of a comparison.
    Awaited,
}

/// The text of a document as it is written into a file.
pub(crate) struct SavedText {
    /// The text with its line breaks.
    pub(crate) text: String,
    /// The encoding that it is written in.
    pub(crate) encoding: TextEncoding,
    /// The place in the document's steps at which its text is this one.
    pub(crate) point: SavePoint,
    /// The text as the document has it.
    pub(crate) snapshot: TextSnapshot,
}

/// How a file is written: its encoding and its line breaks.
pub(crate) type WrittenAs = (TextEncoding, LineEnding);

/// A step that put the text of the disk in place (OUTSIDE-016).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LoadedStep {
    /// What the file was written like before.
    pub(crate) before: WrittenAs,
    /// What it is written like since.
    pub(crate) after: WrittenAs,
}

/// A place in the text that the view scrolls to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlaceToShow {
    /// The main caret, wherever it is.
    Caret,
    /// The main caret too, in the middle of the view when it was out of view (GOTOLINE-004).
    CaretInMiddle,
    /// The main caret in the middle of the view, also when it was in view already (GODEF-019).
    CaretAlwaysInMiddle,
    /// The main caret a third of the view below its top, or at its top when the rows from its own on, this many, are more than the view has (COMPARE-040).
    CaretAboveRows(usize),
    /// A range of the text at a version, beside the box in the corner.
    Range(Range<ByteOffset>, TextVersion),
}

/// The coloring of an open document: its document classifier and how far it got (specs/editor/syntax-coloring.md).
struct DocumentClassification {
    /// The language's classifier for this document, shared with the background thread that runs it.
    document: Arc<Mutex<Box<dyn DocumentClassifier>>>,
    /// The version of the text the classifier was last given, or `None` before the first classification.
    classified_version: Option<TextVersion>,
    /// The running classification, if any.
    task: Option<Task<()>>,
    /// Whether the text changed while the classification ran, so it must run again.
    is_stale: bool,
}

impl DocumentClassification {
    /// Starts the coloring of the file at `path`, or returns `None` when no classifier serves it.
    fn start(app: &App, path: &Path) -> Option<Self> {
        let document = Arc::new(Mutex::new(classifier_for(app, path)?.start_document()));
        Some(Self { document, classified_version: None, task: None, is_stale: false })
    }
}

/// What was read and found together with the text of a file.
#[derive(Debug, Default)]
struct ReadBeside {
    /// The coding conventions of the file, when they were read.
    conventions: Option<CodingConventions>,
    /// The regions of the text, when some of them can start collapsed (EDITOR-150).
    regions: Option<OpeningRegions>,
}

/// What the app's language registrations give a new editor for its file.
struct OpenedDocument {
    /// Finds the file's regions for outlining and guides.
    structure_provider: Option<Arc<dyn StructureProvider>>,
    /// The marker that starts a line comment.
    line_comment: Option<&'static str>,
    /// Decides how deep a line must be indented.
    indentation_provider: Option<Arc<dyn IndentationProvider>>,
    /// The brackets and quotes whose closers typing inserts.
    bracket_pairs: &'static [BracketPair],
    /// Where Enter between braces puts the opening brace.
    opening_brace_style: OpeningBraceStyle,
    /// Tells what the file's pieces mean for coloring.
    language_service: Option<Arc<dyn LanguageService>>,
    /// The coloring of the file by its language's classifier.
    classification: Option<DocumentClassification>,
}

impl OpenedDocument {
    /// Returns what the language registrations of `app` give the file at `path`.
    fn of(app: &App, path: &Path) -> Self {
        Self {
            structure_provider: structure_provider_for(app, path),
            line_comment: line_comment_for(app, path),
            indentation_provider: indentation_provider_for(app, path),
            bracket_pairs: bracket_pairs_for(app, path).unwrap_or_default(),
            opening_brace_style: opening_brace_style_for(app, path).unwrap_or_default(),
            language_service: language_service_for(app, path),
            classification: DocumentClassification::start(app, path),
        }
    }
}

/// The semantic pass of an open document's coloring: its language document, how much of the text it has classified
/// and what it was last asked (SYNTAX-008).
struct DocumentSemantics {
    /// The language service's view of the document: its own, or for an embedded editor that of the document that has the file open (PEEK-006).
    document: SharedLanguageDocument,
    /// The version of the text the document was last given.
    given_version: TextVersion,
    /// The version of the text being classified, or `None` before the first request.
    classified_version: Option<TextVersion>,
    /// What [`LanguageKnowledge`] the answers in `classified` are from, by its number of changes.
    knowledge: u64,
    /// The parts of the text at `classified_version` whose classification has been applied.
    classified: ClassifiedRanges,
    /// The range of that text asked about and not classified yet: waiting for its delay or its answer.
    requested: Option<Range<ByteOffset>>,
    /// Whether `requested` was sent, so that it waits for its answer.
    is_sent: bool,
    /// The requests that failed since the last answer, for that text and knowledge.
    failed: FailedRequests,
    /// How many more requests need not wait for the text and the view to stay still; none once the text was edited.
    prompt_requests: usize,
    /// The request waiting for its delay or its answer; dropping it cancels it.
    task: Option<Task<()>>,
}

impl DocumentSemantics {
    /// Forgets the request under way, if any, which cancels it.
    fn drop_request(&mut self) {
        self.requested = None;
        self.is_sent = false;
        self.task = None;
    }
}

/// Whether the document's file is loading, failed to load, or is open.
#[derive(Debug)]
enum DocumentState {
    /// The file is being read.
    Loading,
    /// The file could not be opened; the message says why.
    Failed(String),
    /// The file is open.
    Ready {
        /// The text being edited.
        model: Box<EditorModel>,
        /// The encoding saving keeps.
        encoding: TextEncoding,
    },
}

/// What the pointer is dragging.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PointerDrag {
    /// A selection in the text, from the press.
    Text,
    /// Whole lines in the selection margin, from the line pressed (EDITOR-009).
    Lines(LineIndex),
    /// The selection of a caret added with Ctrl+Alt, from the offset pressed (EDITOR-096).
    AddedCaret(ByteOffset),
    /// A column rectangle with Alt, from the line and visual column pressed (EDITOR-104).
    Column(LineIndex, usize),
    /// The vertical scroll bar's thumb, held this far below its top.
    Thumb(f32),
    /// The horizontal scroll bar's thumb (EDITOR-137).
    HorizontalThumb(HeldThumb),
    /// An arrow of a scroll bar, held where it is (EDITOR-138).
    Arrow(HeldArrow),
    /// The track of a scroll bar beside its thumb (EDITOR-137).
    Track(HeldTrack),
}

impl fmt::Debug for EditorView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("EditorView").field("path", &self.path).field("state", &self.state).finish_non_exhaustive()
    }
}

impl EditorView {
    /// Opens the file at `path` in a new editor view, which shows that it is loading until the file has been read on
    /// a background thread. The document's path has the separators of this system, whoever wrote `path`, because the language host knows the files of a project
    /// by the text of their paths (COMPARE-036).
    #[expect(clippy::needless_pass_by_value, reason = "the view keeps the path, written with the separators of this system")]
    pub fn open(path: PathBuf, app: &mut App) -> Entity<Self> {
        Self::open_as(with_own_separators(&path), Embedding::default(), TextSource::File, app)
    }

    /// Opens a new, empty document called `name` that has no file. `identifier` is only what the document well keeps it by; its file name tells the language.
    pub fn open_new(identifier: PathBuf, name: SharedString, app: &mut App) -> Entity<Self> {
        Self::open_as(identifier, Embedding::default(), TextSource::New(name), app)
    }

    /// Opens the document at `path` in a new editor view that is embedded as `embedding` says and has its text from `source`.
    #[expect(clippy::too_many_lines, reason = "the view's fields and their subscriptions are set up in one place, which reads best in order")]
    pub(crate) fn open_as(path: PathBuf, embedding: Embedding, source: TextSource, app: &mut App) -> Entity<Self> {
        let opened = OpenedDocument::of(app, &path);
        app.new(|context: &mut Context<'_, Self>| {
            let mut view = Self {
                path,
                new_name: None,
                state: DocumentState::Loading,
                focus_handle: context.focus_handle(),
                scroll_top: 0.0,
                top_row: TopRow::default(),
                hint_height: hint_height_in_rows(&ActiveTheme::of(context).metrics, ZoomLevel::NORMAL),
                counted_state: None,
                scroll_left: 0.0,
                waiting_place: None,
                text_bounds: Rc::new(Cell::new(None)),
                geometry: None,
                horizontal_scroll_bar: HorizontalScrollBarPlace::new(context),
                drawn_caret: DrawnCaret::default(),
                caret_position_room: TextRoom::default(),
                counted_selections: CountedSelections::default(),
                bottom_bar_room: 0.0,
                bottom_bar_items: BottomBarItems::default(),
                followed_settings: FollowedSettings::read(context),
                drag: None,
                arrow_repeat: HeldRepeat::default(),
                marked: None,
                structure_provider: opened.structure_provider,
                line_comment: opened.line_comment,
                indentation_provider: opened.indentation_provider,
                bracket_pairs: opened.bracket_pairs,
                opening_brace_style: opened.opening_brace_style,
                structure_task: None,
                measuring_task: None,
                classification: opened.classification,
                language_service: opened.language_service,
                semantics: None,
                visibility: DocumentVisibility::Hidden,
                _subscriptions: Self::follow_surroundings(context),
                load_task: None,
                detection: None,
                own_indentation: None,
                conventions: FollowedConventions::default(),
                conventions_task: None,
                last_save: None,
                disk_content: Arc::default(),
                destination: None,
                is_refused: false,
                not_text: None,
                failed_reading_count: 0,
                last_version: None,
                coming_back: ComingBack::default(),
                zoom_menu: None,
                context_menu: None,
                pending_context_menu: None,
                symbol_navigation_task: None,
                peek_definition_task: None,
                caret_blink: CaretBlink::default(),
                zoom_field: Self::new_zoom_field(context),
                wheel_zoom_notches: 0.0,
                completion: EditorCompletion::default(),
                formatting: EditorFormatting::default(),
                navigation_point: None,
                is_following_pointer: false,
                marks: EditorMarks::default(),
                change_tracking: ChangeTracking::new(context),
                information: InformationBox::default(),
                parameter_info: ParameterInfo::default(),
                statement_button: StatementButtonState::default(),
                inheritance: InheritanceMargin::new(context),
                quick_actions: QuickActions::default(),
                quick_action_popup: None,
                clipboard_list: None,
                rename: None,
                rename_box: None,
                left_rename_controls: Vec::new(),
                rename_marks: RenameMarks::default(),
                inheritance_menu: None,
                reference_list: None,
                left_reference_lists: LeftReferenceLists::default(),
                reference_list_box: None,
                hint_box: None,
                hint_box_view: None,
                unnecessary_code: UnnecessaryCodeRequests::new(context),
                diagnostics: DiagnosticsRequests::default(),
                whole_text_answers: 0,
                go_to_line: None,
                click_count: 0,
                navigation: NavigationBarState::new(context),
                corner: SurfaceCorner::default(),
                typing_receiver: None,
                wanted_focus: None,
                place_of_step: None,
                step_names: HashMap::new(),
                loadings: HashMap::new(),
                split: None,
                split_drag: None,
                text_drag: None,
                embedding,
                peek: None,
                margin_notes: None,
                look_in_tab: None,
                margin_note_actions: None,
            };
            match source {
                TextSource::File => view.load(context),
                TextSource::Followed(text) => view.follow(*text, context),
                TextSource::Given(text) => view.finish_load(Ok(text), context),
                TextSource::Awaited => {}
                TextSource::New(name) => {
                    view.new_name = Some(name);
                    view.finish_load(Ok(TextFile { text: String::new(), encoding: TextEncoding::Utf8, line_ending: None }.into()), context);
                }
            }
            view
        })
    }

    /// Returns the text field of the zoom box (EDITOR-042) and the subscription that follows what is typed into it.
    pub(crate) fn new_zoom_field(context: &mut Context<'_, Self>) -> (Entity<TextField>, Subscription) {
        let theme = ActiveTheme::of(context);
        let style = TextFieldStyle {
            caret: to_color(theme.colors.caret),
            caret_width: px(theme.metrics.editor_caret_width.get()),
            selection: to_color(theme.colors.selection_fill),
        };
        let field = context.new(|field_context| TextField::new(&ZoomLevel::NORMAL.to_string(), style, field_context));
        let subscription = context.subscribe(&field, |this: &mut Self, typed_in, event: &TextFieldEvent, event_context| {
            this.zoom_typed(&typed_in, event, event_context);
        });
        (field, subscription)
    }

    /// Returns the document's file.
    pub fn file_path(&self) -> &Path {
        &self.path
    }

    /// Returns the model of the open text, or `None` while it loads or when it failed to.
    pub fn model(&self) -> Option<&EditorModel> {
        match &self.state {
            DocumentState::Ready { model, .. } => Some(model),
            DocumentState::Loading | DocumentState::Failed(_) => None,
        }
    }

    /// Returns why the file could not be opened, if it could not.
    pub fn load_error(&self) -> Option<&str> {
        match &self.state {
            DocumentState::Failed(message) => Some(message),
            DocumentState::Loading | DocumentState::Ready { .. } => None,
        }
    }

    /// Returns the model, or why there is none.
    pub(crate) fn model_mut(&mut self) -> Result<&mut EditorModel, String> {
        match &mut self.state {
            DocumentState::Ready { model, .. } => Ok(model),
            DocumentState::Loading => Err(format!("{} is still loading.", self.path.display())),
            DocumentState::Failed(message) => Err(message.clone()),
        }
    }

    /// Returns what the file is written like, once it is open: the encoding that saving uses, and the line ending that it has by itself, whatever the coding
    /// conventions say about new lines.
    pub(crate) fn written_as(&self) -> Option<WrittenAs> {
        match &self.state {
            DocumentState::Ready { encoding, .. } => Some((*encoding, self.conventions.own().1)),
            DocumentState::Loading | DocumentState::Failed(_) => None,
        }
    }

    /// Returns the fingerprint of what the file holds on the disk as far as this editor knows, once its text was read or saved.
    pub(crate) fn disk_fingerprint(&self) -> Option<FileFingerprint> {
        *self.disk_content.lock()
    }

    /// Lets saving use `encoding` from now on.
    pub(crate) const fn set_encoding(&mut self, encoding: TextEncoding) {
        if let DocumentState::Ready { encoding: used, .. } = &mut self.state {
            *used = encoding;
        }
    }

    /// Returns the model to change its text, unless the document is closed to whoever wants that (GITBASE-098, MCPOPTIONS-054). All changes of the text go
    /// through here. For a person this costs a comparison.
    ///
    /// # Errors
    ///
    /// Returns why the text cannot be changed: the document is closed to the agent on whose behalf something happens, or the file is not open.
    pub(crate) fn model_to_change(&mut self, app: &App) -> Result<&mut EditorModel, String> {
        self.check_access(app)?;
        if self.changes_document() {
            // What can be done in a comparison goes through `change_document`.
            return Err("This cannot be done in a comparison yet. Open the file by itself for it.".to_owned());
        }
        self.model_mut()
    }

    /// Checks that the document is not closed to the one on whose behalf something happens right now.
    ///
    /// # Errors
    ///
    /// Returns why it is.
    pub(crate) fn check_access(&self, app: &App) -> Result<(), String> {
        self.embedding.check_writable(&self.path)?;
        FileAccess::now(app).check(&self.path, self.destination.as_ref())
    }

    /// Starts reading the file on a background thread, when it is its turn, where it turns out first whether an agent that opens it may see it. An embedded
    /// editor reads on behalf of the one who asked for it. A document also waits for the settings, which are read when Rustide starts: they have the zoom
    /// that it opens at (EDITOR-139).
    pub(crate) fn load(&mut self, context: &mut Context<'_, Self>) {
        let path = self.path.clone();
        let access = self.embedding.access().cloned().unwrap_or_else(|| FileAccess::now(context));
        let files_in_change = FilesInChange::of(context);
        let detection = *self.detection.get_or_insert_with(|| SystemEncoding::detection(context));
        let pending = ReadingTurns::take(context, &path);
        self.coming_back.waits_to_be_shown = pending.is_in_line();
        let has_conventions = self.has_conventions();
        let region_finder = self.structure_provider.clone().filter(|_| self.remembers_regions());
        let read = context.background_spawn(async move {
            let turn = pending.begin().await;
            let destination = match access.follow(&path) {
                Ok(destination) => destination,
                Err(refusal) => return (Err(refusal), turn),
            };
            files_in_change.settled(&destination).await;
            // A save that was cut off is finished first, so that its text is the one that is read (FILECMD-042).
            let saves = RecoveredSave::of_file(&path);
            let file = TextFile::read_marked(&path, detection).map(|(file, fingerprint)| (ReadyText::from(file), fingerprint));
            let conventions = has_conventions.then(|| ConventionFiles::conventions_of(&path));
            let regions = region_finder.zip(file.as_ref().ok()).and_then(|(finder, (text, _))| OpeningRegions::find(finder.as_ref(), &text.snapshot));
            (Ok((destination, file, saves, ReadBeside { conventions, regions })), turn)
        });
        let settings_loaded = if self.embedding.is_inside() { Task::ready(()) } else { SettingsRegistry::loaded(context) };
        let regions_known = if self.remembers_regions() { RegionMemory::loaded(context) } else { Task::ready(()) };
        self.load_task = Some(context.spawn(async move |view, task_context| {
            // The next document is read once this one is shown.
            let (result, _turn) = read.await;
            settings_loaded.await;
            regions_known.await;
            let finished = view.update(task_context, |this, update_context| {
                this.is_refused = result.is_err();
                let file = result.and_then(|(destination, file, saves, beside)| {
                    this.destination = Some(destination);
                    for save in saves {
                        UnfinishedSaves::report(update_context, save);
                    }
                    this.not_text = file.as_ref().err().filter(|error| matches!(error, TextFileError::NotText { .. })).map(TextFileError::reason);
                    let (text, fingerprint) = file.map_err(|error| error.to_string())?;
                    *this.disk_content.lock() = Some(fingerprint);
                    Ok((text, beside))
                });
                this.show_read_text(file, update_context);
            });
            if let Err(error) = finished {
                tracing::debug!(%error, "an editor closed before its file loaded");
            }
        }));
    }

    /// Returns why the file is no text, without its path, when it was read and is none.
    pub(crate) fn reason_of_no_text(&self) -> Option<&str> {
        self.not_text.as_deref()
    }

    /// Returns which reading of the file has led to no text, when the last one has, so that what is told of one such file is not taken for another.
    pub(crate) fn failed_reading(&self) -> Option<u64> {
        self.load_error().map(|_| self.failed_reading_count)
    }

    /// Shows a text, or why there is none. Its coding conventions are those known last, until they are read again.
    pub(crate) fn finish_load(&mut self, result: Result<ReadyText, String>, context: &mut Context<'_, Self>) {
        self.show_read_text(result.map(|text| (text, ReadBeside::default())), context);
    }

    /// Shows the file read, with what was read and found beside its text, or why it could not be.
    fn show_read_text(&mut self, result: Result<(ReadyText, ReadBeside), String>, context: &mut Context<'_, Self>) {
        self.load_task = None;
        // The language service sees one document per file (PEEK-006): an embedded editor shows the text of whoever has the file open, and gives way to a
        // document that opens it.
        if self.follow_open_text(context) {
            return;
        }
        self.take_file_from_embedded(context);
        // An embedded editor that showed the text of a document until that closed keeps what it has beside its text.
        let kept = self.place_to_keep(context);
        // An embedded editor zooms by itself (EDITOR-140).
        let zoom = if self.embedding.is_peeked() { ZoomLevel::NORMAL } else { SettingsRegistry::get(context, &LAST_ZOOM) };
        let mut marked_block = None;
        // A version in a comparison can be another text later, which must not have the number of this one. A document that is read again goes on after the
        // versions that it had, so that whoever still knows one of them never takes the new text for it.
        let version = if self.shows_version() { next_version_text() } else { self.version_after_all().unwrap_or_default() };
        self.own_indentation = result.as_ref().ok().and_then(|(file, _)| file.indentation);
        let mut has_read_conventions = false;
        let opened = result.map(|(file, ReadBeside { conventions, regions })| {
            has_read_conventions = conventions.is_some();
            self.conventions = self.conventions.of_text(&file, conventions.filter(|_| self.has_conventions()));
            let mut model = EditorModel::of_snapshot(file.snapshot.at_version(version), self.conventions.own().1, EditorSettings::default());
            model.set_indentation_provider(self.indentation_provider.clone());
            model.set_bracket_pairs(self.bracket_pairs);
            model.set_opening_brace_style(self.opening_brace_style);
            model.set_zoom(zoom);
            if let Some(regions) = regions {
                regions.put_into(&mut model, self, context);
            }
            marked_block = kept.as_ref().and_then(|place| place.put(&mut model));
            if let Some(place) = &self.coming_back.place {
                put_selections(&mut model, place);
            }
            (model, file.encoding)
        });
        if kept.is_some() {
            self.set_marked_block(marked_block);
        }
        self.show_opened_text(opened, None, context);
        self.scroll_to_returning_place();
        if !has_read_conventions {
            // The option can have been switched on meanwhile.
            self.read_conventions(context);
        }
        self.give_text_to_embedded(context);
    }

    /// Returns the version after all that the texts of this editor have had, or `None` when it has had none.
    fn version_after_all(&self) -> Option<TextVersion> {
        self.model().map(EditorModel::version).max(self.last_version).map(TextVersion::next)
    }

    /// Shows `opened`, the text with its encoding or why there is none, and starts everything that follows the text. `document` is the language service's
    /// view of the text when another editor has the file open; without it the language service of the file opens one for this editor.
    pub(crate) fn show_opened_text(
        &mut self,
        opened: Result<(EditorModel, TextEncoding), String>,
        document: Option<SharedLanguageDocument>,
        context: &mut Context<'_, Self>,
    ) {
        self.stop_formatting(context);
        self.close_completion(context);
        self.drop_awaited_commits();
        // First, so that the language service hears of the closed document before the one that is opened for the same file.
        self.semantics = None;
        self.unnecessary_code.reset();
        self.diagnostics.reset();
        self.last_version = self.model().map(EditorModel::version).max(self.last_version);
        self.failed_reading_count = self.failed_reading_count.saturating_add(u64::from(opened.is_err()));
        let shown = match opened {
            Ok((model, encoding)) => DocumentState::Ready { model: Box::new(model), encoding },
            Err(message) => DocumentState::Failed(message),
        };
        drop_in_background(mem::replace(&mut self.state, shown), context);
        self.apply_followed_settings(context);
        self.stop_outlining_in_comparison();
        self.marks = EditorMarks::default();
        self.change_tracking_loaded(context);
        self.show_or_hide_hints(context);
        self.schedule_structure(Duration::ZERO, context);
        self.measuring_task = None;
        self.measure_lines(context);
        self.schedule_classification(context);
        self.open_language_document(document, context);
        self.show_embedded_place();
        self.refresh_semantics(context);
        self.follow_navigation(NavigationReport::Edits, context);
        context.notify();
    }

    /// Starts asking the language service about the text through `document`, its view of the text when another editor has the file open, or through one that
    /// the language service of the file opens for this editor.
    fn open_language_document(&mut self, document: Option<SharedLanguageDocument>, context: &Context<'_, Self>) {
        // The language service knows the file as it is now, and nothing of another version (COMPARE-036).
        if self.shows_version() {
            return;
        }
        let Some(snapshot) = self.model().map(EditorModel::snapshot) else { return };
        let document = document.or_else(|| {
            let service = self.language_service.take().or_else(|| language_service_for(context, &self.path))?;
            Some(SharedLanguageDocument::owning(service.open_document(&self.path, &snapshot), snapshot.clone()))
        });
        self.semantics = document.map(|document| DocumentSemantics {
            document,
            given_version: snapshot.version(),
            classified_version: None,
            knowledge: LanguageKnowledge::change_count(context),
            classified: ClassifiedRanges::default(),
            requested: None,
            is_sent: false,
            failed: FailedRequests::default(),
            prompt_requests: PROMPT_REQUESTS,
            task: None,
        });
    }

    /// Makes the document that of the file that `written` tells of, with its carets, its steps to undo and what is in view as they are (FILECMD-049). The
    /// language is that of the new name, and nothing that is known of the old file stays. What shows the old file in a peek view reads it from the disk.
    pub(crate) fn become_document_of(&mut self, written: WrittenFile, context: &mut Context<'_, Self>) {
        self.forget_file(context);
        self.give_up_rename("The document was saved as another file.", context);
        self.take_path((written.path, written.destination), context);
        // The content of the old file is no longer about this document, also when a save of it still goes on.
        self.disk_content = Arc::new(Mutex::new(Some(written.fingerprint)));
        if let Ok(model) = self.model_mut() {
            model.mark_saved_at(written.text.point);
        }
        self.note_written(written.text.encoding, context);
        self.change_tracking_loaded(context);
        self.change_tracking.note_saved(written.text.snapshot);
        self.follow_change_tracking_after_save(context);
        self.open_language_document(None, context);
        self.refresh_semantics(context);
        self.give_text_to_embedded(context);
        context.notify();
    }

    /// Makes the document that of the file at `path`, which leads to `destination`: its file was renamed. The text, its steps, the carets, the marks of what
    /// was changed, and what saving may replace stay as they are (FILEOP-078). A rename of a symbol that is just being made is what renamed the file, and goes
    /// on.
    fn follow_file_rename(&mut self, (path, destination): (PathBuf, PathDestination), context: &mut Context<'_, Self>) {
        self.forget_file(context);
        if !self.is_rename_changing() {
            self.give_up_rename("The file was renamed.", context);
        }
        self.take_path((path, Some(destination)), context);
        self.open_language_document(None, context);
        self.refresh_semantics(context);
        self.give_text_to_embedded(context);
        context.notify();
    }

    /// Ends what is under way for the document by the path that it has, and forgets what the language service has said about it.
    fn forget_file(&mut self, context: &mut Context<'_, Self>) {
        self.stop_formatting(context);
        self.close_completion(context);
        self.close_information(context);
        self.close_parameter_info(context);
        self.drop_awaited_commits();
        self.symbol_navigation_task = None;
        self.peek_definition_task = None;
        self.close_language_document();
        self.forget_inheritance();
        self.forget_quick_actions(context);
        self.counted_state = None;
    }

    /// Gives the document the file at `path`, which leads to `destination`, with the language of that name. An embedded editor on that file ends.
    fn take_path(&mut self, (path, destination): (PathBuf, Option<PathDestination>), context: &mut Context<'_, Self>) {
        let old_path = mem::replace(&mut self.path, path);
        self.new_name = None;
        self.destination = destination;
        Self::release_embedded_on(&old_path, context);
        self.take_file_from_embedded(context);
        self.take_language_of_path(context);
        self.read_conventions(context);
    }

    /// Takes over what the language of the document's path gives an editor, and takes away what the language before has found in the text.
    fn take_language_of_path(&mut self, context: &mut Context<'_, Self>) {
        let opened = OpenedDocument::of(context, &self.path);
        self.structure_provider = opened.structure_provider;
        self.line_comment = opened.line_comment;
        self.indentation_provider = opened.indentation_provider;
        self.bracket_pairs = opened.bracket_pairs;
        self.opening_brace_style = opened.opening_brace_style;
        self.language_service = opened.language_service;
        self.replace_classification(opened.classification, context);
        self.structure_task = None;
        let (indentation_provider, bracket_pairs, brace_style) = (self.indentation_provider.clone(), self.bracket_pairs, self.opening_brace_style);
        let (has_structure, has_colors) = (self.structure_provider.is_some(), self.classification.is_some());
        let Ok(model) = self.model_mut() else { return };
        model.set_indentation_provider(indentation_provider);
        model.set_bracket_pairs(bracket_pairs);
        model.set_opening_brace_style(brace_style);
        let snapshot = model.snapshot();
        let version = snapshot.version();
        let nothing = || ClassificationUpdate { range: ByteOffset::default()..snapshot.length(), spans: Vec::new() };
        model.apply_semantic_update(nothing(), version);
        model.set_unnecessary_code(Vec::new(), version);
        model.set_diagnostics(DocumentDiagnostics::default(), version);
        if !has_colors {
            model.apply_classification_update(nothing(), version);
        }
        if !has_structure {
            model.set_region_index(RegionIndex::default());
            model.set_reference_hints(ReferenceHints::default());
            model.set_navigation_outline(None);
        }
        self.follow_rows();
        self.schedule_structure(Duration::ZERO, context);
        self.schedule_classification(context);
    }

    /// Starts the coloring by syntax anew, for a text that is not the one colored so far.
    pub(crate) fn restart_classification(&mut self, context: &mut Context<'_, Self>) {
        self.replace_classification(DocumentClassification::start(context, &self.path), context);
    }

    /// Goes on with `classification`, and frees the syntax tree of the one before in the background.
    fn replace_classification(&mut self, classification: Option<DocumentClassification>, app: &mut App) {
        let replaced = mem::replace(&mut self.classification, classification);
        drop_in_background(replaced.map(|before| before.document), app);
    }

    /// Closes the language service's view of the document, so that another editor can open the file there.
    pub(crate) fn close_language_document(&mut self) {
        self.semantics = None;
        self.unnecessary_code.reset();
        self.diagnostics.reset();
    }

    /// Returns a follower of the language service's view of the document, given the current text first.
    pub(crate) fn language_document_to_follow(&mut self) -> Option<SharedLanguageDocument> {
        self.update_language_document();
        self.semantics.as_ref().map(|semantics| semantics.document.follower())
    }

    /// Returns whether the language service's view of the document is this editor's own.
    pub(crate) fn owns_language_document(&self) -> bool {
        self.semantics.as_ref().is_some_and(|semantics| !semantics.document.is_follower())
    }

    /// Notes whether this editor waits for what only the owner of the language document asks, and returns whether another editor is the owner.
    pub(crate) fn wait_for_owner(&mut self, is_waiting: bool) -> bool {
        let Some(semantics) = self.semantics.as_mut().filter(|semantics| semantics.document.is_follower()) else { return false };
        semantics.document.set_waiting(is_waiting);
        true
    }

    /// Returns whether an editor that shows this document's text elsewhere waits for what only this one asks.
    pub(crate) fn has_waiting_followers(&self) -> bool {
        self.semantics.as_ref().is_some_and(|semantics| semantics.document.has_waiting_followers())
    }

    /// Returns where the path was found to lead when the file was read.
    pub(crate) const fn path_destination(&self) -> Option<&PathDestination> {
        self.destination.as_ref()
    }

    /// Takes over where the path leads and whether the file is closed to the one who asked for this editor, from the document whose text it shows.
    pub(crate) fn set_path_destination(&mut self, destination: Option<PathDestination>, is_refused: bool) {
        self.destination = destination;
        self.is_refused = is_refused;
    }

    /// Stops reading the file, whose text another editor gives.
    pub(crate) fn stop_loading(&mut self) {
        self.load_task = None;
    }

    /// Follows what changes outside the document, while the returned subscriptions are kept.
    fn follow_surroundings(context: &mut Context<'_, Self>) -> [Subscription; 15] {
        [
            Self::follow_knowledge(context),
            Self::follow_host_stops(context),
            Self::follow_hint_setting(context),
            Self::follow_hint_parts(context),
            Self::follow_highlight_settings(context),
            Self::follow_information_settings(context),
            Self::follow_inheritance_settings(context),
            Self::follow_fading_settings(context),
            Self::follow_other_documents(context),
            Self::follow_navigation_setting(context),
            Self::follow_editor_settings(context),
            Self::follow_open_rename(context),
            Self::follow_convention_files(context),
            Self::follow_window_activation(context),
            context.on_release(Self::let_go),
        ]
    }

    /// Lets go of everything when nobody has the view any more. What grows with the text is freed in the background, because that takes long (COMPARE-111).
    fn let_go(&mut self, app: &mut App) {
        self.stop_formatting(app);
        self.take_from_error_list(app);
        self.close_own_hint_box(app);
        self.give_up_all_of_quick_actions("The document was closed.", app);
        self.give_up_rename("The document was closed.", app);
        let classifier = self.classification.take().map(|classification| classification.document);
        drop_in_background((mem::replace(&mut self.state, DocumentState::Loading), classifier), app);
    }

    /// Asks again when the language services know something else, while the document is on screen and the returned subscription is kept (SYNTAX-083).
    fn follow_knowledge(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<LanguageKnowledge>(|this, knowledge_context| {
            if this.visibility == DocumentVisibility::Shown {
                this.refresh_semantics(knowledge_context);
            }
        })
    }

    /// Gives the language document the current text when it changed, and keeps the semantic pass classifying the whole
    /// text (SYNTAX-008): when the text changed, or the view shows text that is neither classified nor asked about,
    /// drops the request under way and asks for the lines in view after [`SEMANTIC_DELAY`], or at once when the text was
    /// just opened (SYNTAX-093). When the language services know something else than for the last answers, it asks at once
    /// (SYNTAX-083). The counting of references, the marks of the symbol and the selected text, the boxes about a symbol and
    /// about parameters, the fading of unnecessary code, the errors, warnings and messages, and the quick actions follow
    /// too, and a waiting command that formats.
    pub(crate) fn refresh_semantics(&mut self, context: &mut Context<'_, Self>) {
        self.follow_formatting(context);
        self.count_edits(context);
        self.follow_rename_box(context);
        self.follow_rename_preview(context);
        if self.coming_back.waits_to_be_shown {
            self.update_language_document();
            return;
        }
        self.request_semantics(SEMANTIC_DELAY, context);
        self.follow_counting(context);
        self.follow_highlights(context);
        self.follow_information(context);
        self.follow_parameter_info(context);
        self.refresh_inheritance(context);
        self.follow_unnecessary_code(context);
        self.follow_diagnostics(context);
        self.follow_quick_actions(context);
    }

    /// Returns whether the document is on screen.
    pub(crate) const fn visibility(&self) -> DocumentVisibility {
        self.visibility
    }

    /// Returns in which run the language service is, or 0 when the file has none.
    pub(crate) fn service_run(&self) -> u64 {
        self.semantics.as_ref().map_or(0, |semantics| semantics.document.service_run())
    }

    /// Returns whether a part of the text waits for its colors by meaning.
    pub(crate) fn is_coloring_by_meaning(&self) -> bool {
        self.semantics.as_ref().is_some_and(|semantics| semantics.requested.is_some())
    }

    /// Returns whether a language service's view of the document exists, which alone can answer questions about its meaning.
    pub(crate) fn has_language_document(&self) -> bool {
        self.semantics.is_some()
    }

    /// Returns whether the document's language has a formatter (FORMAT-012).
    pub(crate) fn has_formatter(&self) -> bool {
        self.semantics.as_ref().is_some_and(|semantics| semantics.document.has_formatter())
    }

    /// Returns whether the document's language can remove and sort imports (USINGS-002).
    pub(crate) fn organizes_imports(&self) -> bool {
        self.semantics.as_ref().is_some_and(|semantics| semantics.document.organizes_imports())
    }

    /// Returns whether the document's language can offer quick actions (QUICKACT-020).
    pub(crate) fn has_quick_actions(&self) -> bool {
        self.semantics.as_ref().is_some_and(|semantics| semantics.document.has_quick_actions())
    }

    /// Returns whether the document's language can rename symbols (RENAME-001).
    pub(crate) fn can_rename(&self) -> bool {
        self.semantics.as_ref().is_some_and(|semantics| semantics.document.can_rename())
    }

    /// Returns whether the document's language formats code by itself after `trigger` (FORMAT-010).
    pub(crate) fn formats_after(&self, trigger: FormattingTrigger) -> bool {
        self.semantics.as_ref().is_some_and(|semantics| semantics.document.formats_after(trigger))
    }

    /// Returns whether the text in view, in either pane of a split editor, has the colors by meaning that it can get for now, of a language service that can be
    /// asked.
    pub(crate) fn has_colors_in_view(&self) -> bool {
        let (Some(model), Some(semantics)) = (self.model(), self.semantics.as_ref()) else { return false };
        let snapshot = model.snapshot();
        let is_of_this_text = semantics.classified_version == Some(snapshot.version());
        is_of_this_text && (semantics.requested.is_none() || self.scrolled_views().all(|view| semantics.classified.covers(&view.lines(&snapshot, 0), None)))
    }

    /// Asks, after `delay`, for the next part of the text to classify by meaning, one request at a time: the
    /// unclassified lines in view first, of a split editor those of the pane with the focus before those of the other one (SPLIT-015), then the rest of the
    /// text in pieces. A new version of the text starts over, dropping the request for the old one, and so does a change of what the language services know,
    /// without `delay`; a request that waits for the text to stay still is answered from the new knowledge and stays. The colors stay until
    /// the answer is there. Asks nothing while the request under way covers what the view lacks, nor once the whole
    /// current text is classified, so scrolling over classified text costs nothing. After a failure it waits as
    /// [`FailedRequests`] says.
    fn request_semantics(&mut self, delay: Duration, context: &mut Context<'_, Self>) {
        self.update_language_document();
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        let version = snapshot.version();
        let in_view: Vec<Range<ByteOffset>> = self.scrolled_views().map(|view| view.lines(&snapshot, 0)).collect();
        let knowledge = LanguageKnowledge::change_count(context);
        let executor = context.background_executor().clone();
        let Some(semantics) = self.semantics.as_mut() else { return };
        let has_new_text = semantics.classified_version != Some(version);
        let has_new_knowledge = semantics.knowledge != knowledge;
        if has_new_text && semantics.classified_version.is_some() {
            semantics.prompt_requests = 0;
        }
        if has_new_text || has_new_knowledge {
            semantics.classified_version = Some(version);
            semantics.knowledge = knowledge;
            semantics.classified = ClassifiedRanges::default();
            if has_new_text || semantics.is_sent || semantics.failed.are_there() {
                semantics.drop_request();
            }
            semantics.failed = FailedRequests::default();
        }
        let lacking = in_view.iter().find(|lines| !semantics.classified.covers(lines, None));
        let Some(wanted) = lacking.or_else(|| in_view.first()) else { return };
        if semantics.requested.is_some() && semantics.classified.covers(wanted, semantics.requested.as_ref()) {
            return;
        }
        let Some(range) = semantics.classified.next_request(wanted, &snapshot) else { return };
        let Some(pause) = semantics.failed.pause(executor.now(), semantics.document.service_run()) else { return };
        let is_prompt = semantics.prompt_requests > 0;
        semantics.prompt_requests = semantics.prompt_requests.saturating_sub(1);
        let delay = if has_new_knowledge && !has_new_text {
            Duration::ZERO
        } else if is_prompt {
            pause
        } else {
            delay.max(pause)
        };
        semantics.requested = Some(range.clone());
        semantics.is_sent = false;
        semantics.task = Some(context.spawn(async move |view, task_context| {
            if !delay.is_zero() {
                executor.timer(delay).await;
            }
            let asked = view.update(task_context, |this, _| {
                let current = this.semantics.as_mut()?;
                current.is_sent = true;
                Some(current.document.classify(&snapshot, range.clone()))
            });
            let Ok(Some(request)) = asked else { return };
            let answer = request.await;
            if let Err(error) = view.update(task_context, |this, update_context| this.finish_semantic_request(answer, version, range, update_context)) {
                tracing::debug!(%error, "an editor closed before its text was classified by meaning");
            }
        }));
    }

    /// Applies `answer`, the classification of `range` of the text at `version`, and asks at once for the next part of
    /// that text, which has stayed still since. Without an answer no color changes. After a failure a document
    /// on screen asks again by itself, when [`FailedRequests`] allows it; a hidden one, and any after a request that was
    /// cancelled or came too late, when the editor next looks at what its view lacks (SYNTAX-083).
    fn finish_semantic_request(
        &mut self,
        answer: Result<ClassificationUpdate, LanguageServiceError>,
        version: TextVersion,
        range: Range<ByteOffset>,
        context: &mut Context<'_, Self>,
    ) {
        self.follow_counting(context);
        if let Some(semantics) = self.semantics.as_mut() {
            semantics.drop_request();
        }
        let update = match answer {
            Ok(update) => update,
            Err(error) => {
                tracing::debug!(%error, "the text was not classified by meaning");
                let is_failure = matches!(error, LanguageServiceError::Failed { .. } | LanguageServiceError::Unavailable { .. });
                if let Some(semantics) = self.semantics.as_mut().filter(|_| is_failure) {
                    semantics.failed.add(context.background_executor().now(), semantics.document.service_run());
                }
                if is_failure && self.visibility == DocumentVisibility::Shown {
                    self.request_semantics(Duration::ZERO, context);
                }
                self.follow_unnecessary_code(context);
                self.follow_diagnostics(context);
                return;
            }
        };
        if let Ok(open) = self.model_mut() {
            open.apply_semantic_update(update, version);
        }
        let current = self.semantics.as_mut().filter(|semantics| semantics.classified_version == Some(version));
        if let Some(semantics) = current {
            semantics.classified.add(range);
            semantics.failed = FailedRequests::default();
            self.request_semantics(Duration::ZERO, context);
        }
        self.follow_unnecessary_code(context);
        self.follow_diagnostics(context);
        context.notify();
    }

    /// Gives the language document the current text when it changed since it was last given the text, and cancels the requests for the places of a symbol
    /// that were made for the text before (GODEF-005, PEEK-003).
    pub(crate) fn update_language_document(&mut self) {
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        let version = snapshot.version();
        let Some(given_version) = self.semantics.as_ref().map(|semantics| semantics.given_version) else { return };
        if given_version == version {
            return;
        }
        let changes = model.changed_places_since(given_version).ok().flatten();
        // Their answers would be for a text that is gone and could only be dropped, so the language service need not go on searching.
        self.symbol_navigation_task = None;
        self.peek_definition_task = None;
        if let Some(semantics) = self.semantics.as_mut() {
            semantics.document.update(&snapshot, changes);
            semantics.given_version = version;
        }
    }

    /// Returns the language service's view of the document, given the current text first; `None` for files no
    /// language service serves, and until the file is open.
    pub(crate) fn language_document(&mut self) -> Option<&mut (dyn LanguageDocument + 'static)> {
        self.update_language_document();
        let document: &mut (dyn LanguageDocument + 'static) = &mut self.semantics.as_mut()?.document;
        Some(document)
    }

    /// Follows text replaced outside the editor commands, as committing a completion does: works out the structure,
    /// colors and semantics of the new text, and shows the caret.
    pub(crate) fn text_replaced(&mut self, context: &mut Context<'_, Self>) {
        self.follow_navigation(NavigationReport::MovementsAndEdits, context);
        self.marked = None;
        self.schedule_structure(STRUCTURE_DELAY, context);
        self.schedule_classification(context);
        self.follow_change_tracking(context);
        self.reveal_caret();
        self.refresh_semantics(context);
        self.restart_caret_blink(context);
        context.notify();
    }

    /// Returns the bytes of the lines in view, in the pane with the focus: from the start of the first to the end of the last.
    pub(crate) fn lines_in_view(&self, model: &EditorModel, snapshot: &TextSnapshot) -> Range<ByteOffset> {
        self.own_view(model).lines(snapshot, 0)
    }

    /// Works out the text's regions on a background thread after `delay`, unless the text changes first.
    pub(crate) fn schedule_structure(&mut self, delay: Duration, context: &mut Context<'_, Self>) {
        let (Some(provider), Some(model)) = (self.structure_provider.clone(), self.model()) else { return };
        let snapshot = model.snapshot();
        let executor = context.background_executor().clone();
        self.structure_task = Some(context.spawn(async move |view, task_context| {
            if !delay.is_zero() {
                executor.timer(delay).await;
            }
            let found = executor.spawn(async move {
                let hints = ReferenceHints::new(provider.declared_names(&snapshot), &snapshot);
                let outline = provider.navigation_outline(&snapshot);
                (RegionIndex::new(provider.regions(&snapshot), &snapshot), hints, outline)
            });
            let (regions, hints, outline) = found.await;
            let applied = view.update(task_context, |this, update_context| {
                if let Ok(open) = this.model_mut() {
                    open.set_region_index(regions);
                    open.set_reference_hints(hints);
                    open.set_navigation_outline(outline);
                }
                this.follow_rows();
                this.follow_counting(update_context);
                update_context.notify();
            });
            if let Err(error) = applied {
                tracing::debug!(%error, "an editor closed before its structure was worked out");
            }
        }));
    }

    /// Measures the lines of a text that was too long for it when it was opened. The horizontal scroll bar follows when that is done, and nothing scrolls.
    /// While they are being measured nothing happens.
    pub(crate) fn measure_lines(&mut self, context: &mut Context<'_, Self>) {
        if self.measuring_task.is_some() {
            return;
        }
        self.measuring_task = self.model().and_then(EditorModel::line_measuring).map(|measuring| {
            context.spawn(async move |view, task_context| {
                let widths = task_context.background_spawn(async move { measuring.measure() }).await;
                let applied = view.update(task_context, |this, update_context| {
                    this.measuring_task = None;
                    if let Ok(open) = this.model_mut() {
                        open.finish_line_measuring(widths);
                    }
                    this.end_returning();
                    update_context.notify();
                });
                if let Err(error) = applied {
                    tracing::debug!(%error, "an editor closed before its lines were measured");
                }
            })
        });
    }

    /// Classifies the current text on a background thread, so its colors follow the edit (SYNTAX-004); when a
    /// classification is already running, runs again as soon as it ends, since the document classifier takes one text
    /// at a time, each as a change from the one before.
    pub(crate) fn schedule_classification(&mut self, context: &mut Context<'_, Self>) {
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        let version = snapshot.version();
        let Some(classification) = self.classification.as_ref() else { return };
        if classification.task.is_some() {
            if let Some(running) = self.classification.as_mut() {
                running.is_stale = true;
            }
            return;
        }
        let change = match classification.classified_version {
            Some(classified) if classified == version => return,
            Some(classified) => model.change_to_classify(classified),
            None => None,
        };
        let document = Arc::clone(&classification.document);
        let executor = context.background_executor().clone();
        let task = context.spawn(async move |view, task_context| {
            let update = executor.spawn(async move { document.lock().classify(&snapshot, change) }).await;
            if let Some(small_update) = work_in_if_large(&view, update, version, task_context).await {
                work_in_small(&view, small_update, version, task_context).await;
            }
            let applied = view.update(task_context, |this, update_context| {
                let should_rerun = this.classification.as_mut().is_some_and(|finished| {
                    finished.classified_version = Some(version);
                    finished.task = None;
                    mem::take(&mut finished.is_stale)
                });
                if should_rerun {
                    this.schedule_classification(update_context);
                }
                update_context.notify();
            });
            if let Err(error) = applied {
                tracing::debug!(%error, "an editor closed before its text was classified");
            }
        });
        if let Some(scheduled) = self.classification.as_mut() {
            scheduled.task = Some(task);
        }
    }

    /// Shows the caret and starts its blinking over, at the operating system's blink time, as after every key and
    /// click, so the caret never disappears while it moves (EDITOR-093). When the user turned blinking off, the caret
    /// Shows the caret and blinks it from now on.
    pub(crate) fn restart_caret_blink(&mut self, context: &mut Context<'_, Self>) {
        self.caret_blink.restart(|view: &mut Self| &mut view.caret_blink, context);
    }

    /// Blinks the caret while the view has the focus, and stops the blinking when it loses it.
    pub(crate) fn follow_focus(&mut self, is_focused: bool, context: &mut Context<'_, Self>) {
        self.caret_blink.follow_focus(is_focused, |view: &mut Self| &mut view.caret_blink, context);
    }

    /// Applies a zoom typed in the zoom box `field` on Enter, through the command automation runs, or shows the current zoom again on Esc or when the text
    /// is not a zoom (EDITOR-042). The zoom is that of the pane whose box `field` is, also when the other pane got the focus meanwhile (SPLIT-022).
    fn zoom_typed(&mut self, field: &Entity<TextField>, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        let typed = match event {
            TextFieldEvent::Changed => return,
            TextFieldEvent::Submitted(text) => Some(text),
            TextFieldEvent::Cancelled => None,
        };
        let is_of_other_pane = *field != self.zoom_field.0;
        if is_of_other_pane {
            self.exchange_panes();
        }
        if let Some(text) = typed {
            let arguments = CommandArguments::default().with("percent", text.clone());
            if let Err(message) = self.run_action(EditorAction::View(ViewAction::SetZoom), &arguments, context) {
                report(context, message);
            }
        }
        self.show_zoom(context);
        if is_of_other_pane {
            self.exchange_panes();
        }
    }

    /// Shows the current zoom in the zoom box.
    pub(crate) fn show_zoom(&self, context: &mut Context<'_, Self>) {
        let Some(zoom) = self.model().map(EditorModel::zoom) else { return };
        let text = zoom.to_string();
        self.zoom_field.0.update(context, |field, field_context| {
            if field.text() != text {
                field.set_text(&text, field_context);
            }
        });
    }

    /// Runs `action`, with `arguments` for the actions that take some, and redraws, leaving the completion list alone;
    /// commands go through `run_action`, which keeps the list in step.
    ///
    /// # Errors
    ///
    /// Returns why the action could not run: the file is not open, an argument is missing or wrong, or the edit was
    /// rejected.
    pub(crate) fn run_editor_action(&mut self, action: EditorAction, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_something_to_take(action)?;
        if matches!(action, EditorAction::Edit(EditAction::Copy)) {
            // An agent could put the text into a file of its own (MCPOPTIONS-054).
            self.check_text_may_be_taken(context)?;
            if let Some(text) = self.mixed_text() {
                self.check_other_text_may_be_taken(context)?;
                write_clipboard(&CopiedText { text, is_whole_line: false }, context);
                return Ok(());
            }
        }
        if self.compared_side().is_some() && !self.embedding.is_after_change() && matches!(action, EditorAction::Outlining(_)) {
            return Err("Parts of the text cannot be collapsed in a comparison.".to_owned());
        }
        if self.changes_document() && action.changes_text() {
            return self.change_document(context, |view, document_context| view.run_editor_action(action, arguments, document_context));
        }
        let page = self.rows_beside_sticky_lines(action, self.rows_of_caret_page());
        if let EditorAction::Caret(caret) = action
            && self.move_in_joined_rows(caret, page, context)
        {
            return Ok(());
        }
        let first_row = self.first_whole_uncovered_row().get();
        let anchor = self.outlining_anchor(action, arguments);
        let line_comment = self.line_comment;
        let model = if action.changes_text() { self.model_to_change(context)? } else { self.model_mut()? };
        let version = model.version();
        match action {
            EditorAction::Caret(caret) => {
                apply_caret(model, caret, arguments, page, first_row)?;
                show_folded_caret(model);
            }
            EditorAction::Edit(edit) => match edit_lines(model, edit, line_comment) {
                Some(result) => result?,
                None => apply_edit(model, edit, arguments, context)?,
            },
            EditorAction::Outlining(outlining) => self.run_outlining(outlining, arguments, context)?,
            EditorAction::View(view) => {
                self.apply_view(view, arguments, context)?;
                if self.embedded_part().is_some() {
                    self.fit_embedded(&ActiveTheme::of(context).metrics);
                }
                // What follows the caret would take that of the pane without the focus for the document's while the wheel zooms that one (SPLIT-022). The
                // lines that came into view there are looked at when the editor is drawn again.
                if self.holds_focused_pane() {
                    self.refresh_semantics(context);
                }
                context.notify();
                return Ok(());
            }
        }
        let report = match action {
            EditorAction::Caret(_) | EditorAction::Edit(_) => NavigationReport::MovementsAndEdits,
            EditorAction::Outlining(_) | EditorAction::View(_) => NavigationReport::Edits,
        };
        self.follow_action(version, report, anchor, context);
        Ok(())
    }

    /// Refuses `action` when it is Cut or Copy, nothing is selected, and the setting does not let them take the line of the caret (EDITOR-071).
    fn check_something_to_take(&self, action: EditorAction) -> Result<(), String> {
        let takes_selection = matches!(action, EditorAction::Edit(EditAction::Cut | EditAction::Copy));
        if !takes_selection || self.followed_settings.is_on(EditorSwitch::CutOrCopyLineWithoutSelection) {
            return Ok(());
        }
        let is_nothing_selected = self.model().is_some_and(|model| model.selections().all().all(|selection| selection.is_empty()));
        if is_nothing_selected { Err("Nothing is selected.".to_owned()) } else { Ok(()) }
    }

    /// Brings everything that follows the text and the caret up to date after an action that found the text at `version`: the navigation history, which hears
    /// of what `report` says, the colors, the structure and the semantic pass, once each, and the scroll position, which keeps the line
    /// of `anchor` where it was, or else shows the caret.
    pub(crate) fn follow_action(&mut self, version: TextVersion, report: NavigationReport, anchor: Option<(LineIndex, f32)>, context: &mut Context<'_, Self>) {
        let is_of_pointer = self.is_following_pointer && report == NavigationReport::MovementsAndEdits;
        self.follow_navigation(if is_of_pointer { NavigationReport::Edits } else { report }, context);
        if let Some(discarded) = self.model_mut().ok().and_then(EditorModel::take_discarded_steps) {
            drop_in_background(discarded, context);
        }
        if self.model().is_some_and(|current| current.version() != version) {
            self.marked = None;
            self.schedule_structure(STRUCTURE_DELAY, context);
            self.schedule_classification(context);
            self.follow_change_tracking(context);
        }
        self.follow_rows();
        match anchor {
            Some((line, offset_from_top)) => self.keep_line_at(line, offset_from_top),
            None => self.reveal_caret(),
        }
        self.refresh_semantics(context);
        self.restart_caret_blink(context);
        context.notify();
    }

    /// Returns, for an outlining action, the line that must stay where it is on screen and how many rows below the
    /// top of the view it is (EDITOR-094): the header line of the region toggled, moved to the top of the view when a
    /// keyboard toggle finds it scrolled out above (EDITOR-095), or the line at the top of the view for the actions
    /// that change every region. Other actions get `None`: they scroll the caret into view instead.
    fn outlining_anchor(&self, action: EditorAction, arguments: &CommandArguments) -> Option<(LineIndex, f32)> {
        let EditorAction::Outlining(outlining) = action else { return None };
        let model = self.model()?;
        let snapshot = model.snapshot();
        let display = model.outlining().display_map();
        let offset_of = |line: LineIndex| self.offset_of_row(display.row_of_line(line)) - self.scroll_top;
        match outlining {
            OutliningAction::ToggleAtLine => line_argument(arguments).ok().map(|line| (line, offset_of(line))),
            OutliningAction::ToggleExpansion => {
                let header = model.outlining().innermost_at(model.caret_line(), &snapshot)?.header_line(&snapshot);
                let row = self.offset_of_row(display.row_of_line(header));
                Some((header, row - self.top_showing_row(row, self.scroll_top.min(row))))
            }
            OutliningAction::ToggleAll | OutliningAction::Stop | OutliningAction::Start => {
                let top_line = display.line_of_row(self.row_at_top());
                Some((top_line, offset_of(top_line)))
            }
        }
    }

    /// Scrolls so that `line` is `offset_from_top` rows below the top of the view, as it was before outlining changed
    /// the rows around it (EDITOR-094).
    pub(crate) fn keep_line_at(&mut self, line: LineIndex, offset_from_top: f32) {
        let Some(row) = self.model().map(|model| model.outlining().display_map().row_of_line(line)) else { return };
        self.scroll_to(self.offset_of_row(row) - offset_from_top, self.scroll_left);
    }

    /// Scrolls or zooms the view. Every way of zooming comes here, so this is where the zoom of a document is remembered (EDITOR-140).
    fn apply_view(&mut self, action: ViewAction, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let zoom = match action {
            ViewAction::ScrollLineUp => {
                self.scroll_to(self.scroll_top - 1.0, self.scroll_left);
                return Ok(());
            }
            ViewAction::ScrollLineDown => {
                self.scroll_to(self.scroll_top + 1.0, self.scroll_left);
                return Ok(());
            }
            ViewAction::ZoomIn => self.model().map(|current| current.zoom().zoomed_in()),
            ViewAction::ZoomOut => self.model().map(|current| current.zoom().zoomed_out()),
            ViewAction::Zoom(percent) => Some(ZoomLevel::new(percent)),
            ViewAction::SetZoom => {
                let text = arguments.get("percent").ok_or_else(|| "The argument percent is missing.".to_owned())?;
                Some(ZoomLevel::parse(text).ok_or_else(|| format!("The zoom must be a whole number from 20 to 400, such as 150 or 150%, not {text}."))?)
            }
        };
        if let (Some(zoom), Ok(model)) = (zoom, self.model_mut()) {
            model.set_zoom(zoom);
            if !self.embedding.is_peeked() {
                remember_zoom(context, zoom);
            }
        }
        Ok(())
    }

    /// Returns the number of rows a page moves: the rows that fit in the view, or a default before it is drawn.
    pub(crate) fn page_rows(&self) -> usize {
        rows_of_page(self.geometry, self.text_bounds.get())
    }

    /// Returns how many whole rows fit in the view, or a default before it is drawn.
    pub(crate) fn whole_rows(&self) -> usize {
        whole_rows_in(self.geometry, self.text_bounds.get())
    }

    /// Scrolls to `top` rows and `left` columns, kept so that the last line can reach the top of the view
    /// (EDITOR-029) and the view never scrolls left of the text.
    pub(crate) fn scroll_to(&mut self, top: f32, left: f32) {
        self.scroll_top = top.clamp(0.0, self.last_scroll_top());
        self.note_top_row();
        self.scroll_left = left.max(0.0);
        self.waiting_place = None;
    }

    /// Scrolls so that `place` is inside the view, as well as that is possible now, and again as soon as the text was drawn, or the box that could cover a
    /// range.
    pub(crate) fn show_place(&mut self, place: PlaceToShow) {
        let is_text_drawn = self.geometry.is_some() && self.text_bounds.get().is_some();
        let is_box_waiting = match &place {
            PlaceToShow::Caret => {
                self.reveal_caret();
                false
            }
            PlaceToShow::CaretInMiddle => {
                self.reveal_caret_in_middle(false);
                false
            }
            PlaceToShow::CaretAlwaysInMiddle => {
                self.reveal_caret_in_middle(true);
                false
            }
            PlaceToShow::CaretAboveRows(rows) => {
                self.reveal_caret_above(*rows);
                false
            }
            PlaceToShow::Range(range, version) => {
                self.reveal_range(range, *version);
                self.corner.is_waiting()
            }
        };
        self.waiting_place = (!is_text_drawn || is_box_waiting).then_some(place);
    }

    /// Scrolls to the place that waits for something to be drawn, if there is one.
    pub(crate) fn reveal_waiting_place(&mut self) {
        if let Some(place) = self.waiting_place.take() {
            self.show_place(place);
        }
    }

    /// Scrolls so that the caret is inside the view, and its row in the middle of it when that was out of view, or `also_when_in_view`.
    fn reveal_caret_in_middle(&mut self, also_when_in_view: bool) {
        self.follow_rows();
        if let (Some(model), Some(geometry), Some(bounds)) = (self.model(), self.geometry, self.text_bounds.get()) {
            let row = self.offset_of_row(model.outlining().display_map().row_of_line(model.caret_line()));
            let shown_rows = to_float(geometry.rows_in(f32::from(bounds.size.height)));
            if also_when_in_view || !self.is_caret_row_in_view() {
                self.scroll_to((row - (shown_rows - 1.0) / 2.0).floor(), self.scroll_left);
            }
        }
        self.reveal_caret();
    }

    /// Scrolls so that the caret's row is a third of the view below its top, or at its top when the view is less than `rows` high.
    fn reveal_caret_above(&mut self, rows: usize) {
        self.follow_rows();
        if let (Some(model), Some(geometry), Some(bounds)) = (self.model(), self.geometry, self.text_bounds.get()) {
            let row = self.offset_of_row(model.outlining().display_map().row_of_line(model.caret_line()));
            let shown_rows = geometry.rows_in(f32::from(bounds.size.height));
            let above = if rows > shown_rows { 0.0 } else { to_float(shown_rows / 3) };
            self.scroll_to(row - above, self.scroll_left);
        }
        self.reveal_caret();
    }

    /// Returns whether the whole row of the main caret is in view, also before the text was drawn.
    pub(crate) fn is_caret_row_in_view(&self) -> bool {
        let (Some(model), Some(geometry), Some(bounds)) = (self.model(), self.geometry, self.text_bounds.get()) else { return true };
        let row = self.offset_of_row(model.outlining().display_map().row_of_line(model.caret_line()));
        let shown_rows = to_float(geometry.rows_in(f32::from(bounds.size.height)));
        row >= self.scroll_top + self.covered_height() && row + 1.0 <= self.scroll_top + shown_rows
    }

    /// Scrolls so that the caret is inside the view.
    pub(crate) fn reveal_caret(&mut self) {
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        let head = model.selection().head;
        let row = self.offset_of_row(model.outlining().display_map().row_of_line(snapshot.line_of(head)));
        let column = to_float(model.visual_column(head));
        self.reveal(Span { start: row, end: row + 1.0 }, Span { start: column, end: column + 1.0 }, None);
    }

    /// Scrolls so that `range` of the text at `version` is inside the view and not under the box in the corner. Of a range in a collapsed region, the line that
    /// stands for it is shown.
    fn reveal_range(&mut self, range: &Range<ByteOffset>, version: TextVersion) {
        let Some(model) = self.model() else { return };
        let (Ok(start), Ok(end)) = (model.map_offset(range.start, version, Bias::Left), model.map_offset(range.end, version, Bias::Right)) else { return };
        let (snapshot, display) = (model.snapshot(), model.outlining().display_map());
        let (first_line, last_line) = (snapshot.line_of(start), snapshot.line_of(end));
        let (first_row, last_row) = (display.row_of_line(first_line), display.row_of_line(last_line));
        let column_of = |offset: ByteOffset| to_float(model.visual_column(offset));
        let columns = if display.is_hidden(first_line) {
            Span { start: self.scroll_left, end: self.scroll_left + 1.0 }
        } else {
            let first = column_of(start);
            Span { start: first, end: if first_line == last_line { column_of(end).max(first + 1.0) } else { first + 1.0 } }
        };
        // What goes on in the next line can reach the right edge.
        let taken = if first_row == last_row { columns } else { Span { end: f32::INFINITY, ..columns } };
        self.reveal(Span { start: self.offset_of_row(first_row), end: self.offset_of_row(last_row) + 1.0 }, columns, Some(taken));
    }

    /// Scrolls no further than it takes so that `rows` and `columns` are inside the view and, with `taken`, so that the box in the corner does not lie over
    /// these columns of the rows.
    fn reveal(&mut self, rows: Span, columns: Span, taken: Option<Span>) {
        self.follow_rows();
        let (Some(model), Some(geometry), Some(bounds)) = (self.model(), self.geometry, self.text_bounds.get()) else { return };
        let left = first_to_show(columns, self.scroll_left, to_float(geometry.columns_in(f32::from(bounds.size.width))));
        // What was edited, or scrolling to the right, can bring the horizontal scroll bar, whose row then takes its room from the rows that are in view.
        let room_gained = self.horizontal_scroll_bar.room_gained(self.needs_horizontal_scroll_bar(model, left));
        let shown_rows = to_float(geometry.rows_in(f32::from(bounds.size.height) + room_gained));
        let first_row = first_to_show(rows, self.scroll_top, shown_rows);
        // Scrolling up to a row brings the hint above it into view too.
        let display = model.outlining().display_map();
        let has_hint = first_row < self.scroll_top && display.has_hint(display.place_at(rows.start, self.hint_height).row);
        let first = (if has_hint { (first_row - self.hint_height).max(0.0) } else { first_row }, left);
        let beside_corner = taken.and_then(|span| {
            Some(first_beside_corner(
                rows,
                span,
                first,
                shown_rows,
                self.corner.covered(bounds, geometry.text_left, (geometry.character_width, geometry.line_height))?,
            ))
        });
        let place = beside_corner.unwrap_or(first);
        self.scroll_to(self.top_showing_row(rows.start, place.0), place.1);
    }

    /// Scrolls no further than it takes so that everything from `first` to `end`, in heights of a row below the beginning of the text, is inside the view,
    /// or its beginning when it is higher than the view.
    pub(crate) fn reveal_rows(&mut self, first: f32, end: f32) {
        self.reveal(Span { start: first, end }, Span { start: self.scroll_left, end: self.scroll_left + 1.0 }, None);
    }

    /// Returns whether the horizontal scroll bar is needed while the view is scrolled `scroll_left` columns right: the widest line is wider than the text
    /// area, or the view is scrolled to the right at all (EDITOR-136). It stays while its thumb is dragged (EDITOR-137) and while one of its arrows is held
    /// (EDITOR-138).
    pub(crate) fn needs_horizontal_scroll_bar(&self, model: &EditorModel, scroll_left: f32) -> bool {
        let is_too_wide = || self.shown_columns().is_some_and(|columns| model.widest_columns() > columns);
        scroll_left > 0.0 || is_too_wide() || self.held_horizontal_thumb().is_some() || self.holds_horizontal_arrow_or_track()
    }

    /// Returns how many whole columns of text are in view, or `None` before the text was drawn.
    pub(crate) fn shown_columns(&self) -> Option<usize> {
        Some(self.geometry?.columns_in(f32::from(self.text_bounds.get()?.size.width)))
    }

    /// Returns the line and the visual column of `offset`.
    pub(crate) fn cell_of(&self, offset: ByteOffset) -> Option<(LineIndex, usize)> {
        let model = self.model()?;
        let snapshot = model.snapshot();
        Some((snapshot.line_of(offset), model.visual_column(offset)))
    }

    /// Returns the line and the visual column at `position` in the window, the column past the line's end when the
    /// point is (EDITOR-104).
    pub(crate) fn cell_at(&self, position: Point<Pixels>) -> Option<(LineIndex, usize)> {
        let (geometry, bounds) = (self.geometry?, self.text_bounds.get()?);
        let column = geometry.column_at(f32::from(position.x - bounds.origin.x), self.scroll_left);
        Some((self.line_at(position)?, column))
    }

    /// Returns the text offset at `position` in the window: the nearest character boundary on the row there. On a
    /// collapsed row, a point past the text gives the end of the hidden text.
    pub(crate) fn offset_at(&self, position: Point<Pixels>) -> Option<ByteOffset> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let local_x = f32::from(position.x - bounds.origin.x);
        let local_y = f32::from(position.y - bounds.origin.y);
        let snapshot = model.snapshot();
        let display = model.outlining().display_map();
        let row = geometry.place_at(display, local_y.max(0.0), self.scroll_top).row;
        let line = display.line_of_row(row);
        if display.folded_at(line).is_some() {
            return snapshot.line_start(line);
        }
        let column = geometry.column_at(local_x, self.scroll_left);
        let offset = model.offset_at_visual_column(line, column);
        let line_end = snapshot.line_end(line).unwrap_or(offset);
        let collapsed = model.outlining().region_at_header(line, &snapshot).filter(|region| model.outlining().is_collapsed(region));
        let past_text = column > model.visual_column(line_end);
        Some(match collapsed {
            Some(region) if offset == line_end && past_text => rustide_editor::Outlining::collapsed_range(&region, &snapshot).end,
            _ => offset,
        })
    }

    /// Returns the line shown at `position` in the window.
    pub(crate) fn line_at(&self, position: Point<Pixels>) -> Option<LineIndex> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let display = model.outlining().display_map();
        let place = geometry.place_at(display, f32::from(position.y - bounds.origin.y).max(0.0), self.scroll_top);
        Some(display.line_of_row(place.row))
    }

    /// Starts saving the text to its file on a background thread, keeping the file's encoding and line endings. It waits for the save before it, so that the
    /// newest text is the last one to reach the file (FILECMD-037). Nothing is written when another program has changed the file, unless to the content with
    /// the fingerprint `decided` (OUTSIDE-040), or once `start` is forbidden (FILEOP-218).
    fn start_save(&mut self, decided: Option<FileFingerprint>, start: WritingStart, context: &mut Context<'_, Self>) -> Task<Result<DocumentSave, String>> {
        if self.new_name.is_some() {
            return Task::ready(Err("it has no file yet".to_owned()));
        }
        let SavedText { text, encoding, point, snapshot: saved_snapshot } = match self.text_to_save() {
            Ok(saved) => saved,
            Err(message) => return Task::ready(Err(message)),
        };
        let path = self.path.clone();
        let saved_path = path.clone();
        let (access, saves) = (FileAccess::now(context), OpenSolutionSaves::now(context));
        // The channel closes when both parts of this save have ended or were dropped.
        let (writing, ended) = async_channel::bounded::<()>(1);
        let marking = writing.clone();
        let earlier_save = self.last_save.replace(ended);
        let disk_content = Arc::clone(&self.disk_content);
        let write = context.background_spawn(async move {
            if let Some(earlier_ended) = earlier_save {
                let _closed = earlier_ended.recv().await;
            }
            let known: Vec<FileFingerprint> = disk_content.lock().iter().copied().chain(decided).collect();
            let written = access.place_to_write(&path).and_then(|place| {
                start.begin()?;
                saves.save(&place, (&text, encoding), &known).map_err(|error| error.to_string())
            });
            if let Ok(FileSave::Saved(fingerprint)) = written {
                *disk_content.lock() = Some(fingerprint);
            }
            drop(writing);
            written
        });
        context.spawn(async move |view, task_context| {
            let _marking = marking;
            if let FileSave::Changed(fingerprint) = write.await? {
                return Ok(DocumentSave::ChangedOnDisk(fingerprint));
            }
            view.update(task_context, |this, update_context| {
                // The document may be that of another file by now, which this text is not in.
                if this.path != saved_path {
                    return DocumentSave::Saved;
                }
                if let Ok(saved) = this.model_mut() {
                    saved.mark_saved_at(point);
                }
                this.change_tracking.note_saved(saved_snapshot);
                this.note_written(encoding, update_context);
                this.follow_change_tracking_after_save(update_context);
                update_context.notify();
                DocumentSave::Saved
            })
            .map_err(|error| error.to_string())
        })
    }

    /// Returns the text to write into a file now, with what the document needs to know once it is written.
    ///
    /// # Errors
    ///
    /// Returns why there is none: the file is loading or could not be opened.
    fn text_to_save(&self) -> Result<SavedText, String> {
        match &self.state {
            DocumentState::Ready { model, encoding } => {
                let snapshot = model.snapshot();
                Ok(SavedText { text: snapshot.to_text(), encoding: *encoding, point: model.save_point(), snapshot })
            }
            DocumentState::Loading => Err(format!("{} is still loading.", self.path.display())),
            DocumentState::Failed(message) => Err(message.clone()),
        }
    }

    /// Starts writing the text to the file of `target` on a background thread, as [`Self::start_save`] writes it to the document's own file, after the save
    /// before it. The document is that of the new file once the caller says so (FILECMD-048, FILECMD-049).
    fn start_save_as(&mut self, target: SaveTarget, context: &mut Context<'_, Self>) -> Task<Result<DocumentSaveAs, String>> {
        let text = match self.text_to_save() {
            Ok(text) => text,
            Err(message) => return Task::ready(Err(message)),
        };
        let ((access, following), saves) = (WaitingAccess::follow(context), OpenSolutionSaves::now(context));
        // The channel closes when the file is written.
        let (writing, ended) = async_channel::bounded::<()>(1);
        let earlier_save = self.last_save.replace(ended);
        let write = context.background_spawn(async move {
            if let Some(earlier_ended) = earlier_save {
                let _closed = earlier_ended.recv().await;
            }
            let written = write_new_file(target, text, &access, &saves);
            drop(writing);
            written
        });
        context.spawn(async move |view, _| {
            let outcome = write.await;
            drop(following);
            Ok(match outcome? {
                Some(written) => DocumentSaveAs::Written(Box::new(move |app| {
                    if let Err(error) = view.update(app, |this, taken_context| this.become_document_of(written, taken_context)) {
                        tracing::debug!(%error, "an editor closed while its text was written to another file");
                    }
                })),
                None => DocumentSaveAs::FileExists,
            })
        })
    }

    /// Returns the classified spans of the visible lines that have any, for automation (AGENTS.md rule 61): each
    /// line's 1-based number and its spans, each with its 1-based starting character, its length in characters and its
    /// classification's name.
    fn classified_lines(&self, model: &EditorModel, snapshot: &TextSnapshot) -> Vec<Value> {
        self.lines_in_sight(model)
            .into_iter()
            .filter_map(|line| {
                let spans = model.colored_spans_on_line(line);
                let text = snapshot.line_text(line)?;
                let characters_before = |offset: usize| text.get(..offset.min(text.len())).map_or(0, |before| before.chars().count());
                let reported: Vec<Value> = spans
                    .iter()
                    .map(|span| {
                        let start = characters_before(span.range.start.get());
                        let length = characters_before(span.range.end.get()).saturating_sub(start);
                        json!({ "character": start.saturating_add(1), "length": length, "classification": span.classification.name() })
                    })
                    .collect();
                (!reported.is_empty()).then(|| json!({ "line": line.get().saturating_add(1), "spans": reported }))
            })
            .collect()
    }

    /// Returns the lines of `model` that can be seen, from top to bottom: the sticky lines and those below them (STICKY-040).
    pub(crate) fn lines_in_sight(&self, model: &EditorModel) -> Vec<LineIndex> {
        let display = model.outlining().display_map();
        let end = self.row_at_top().get().saturating_add(self.rows_below_top().saturating_add(1)).min(display.row_count());
        let below = (self.first_uncovered_row().get()..end).map(|row| display.line_of_row(DisplayRow::new(row)));
        self.sticky_lines().into_iter().map(|sticky| sticky.line).chain(below).collect()
    }

    /// Returns what automation shows about the document (AGENTS.md rule 61).
    fn document_state(&self, app: &App) -> Value {
        let path = self.path.display().to_string();
        let state = match &self.state {
            DocumentState::Loading => json!({ "path": path, "status": "loading" }),
            DocumentState::Failed(message) => json!({ "path": path, "status": "failed", "error": message }),
            DocumentState::Ready { model, encoding } => {
                let snapshot = model.snapshot();
                let outlining = model.outlining();
                let first_row = self.first_uncovered_row();
                let regions: Vec<Value> = outlining
                    .regions()
                    .iter()
                    .filter(|region| region.is_collapsible())
                    .map(|region| {
                        json!({
                            "headerLine": region.header_line(&snapshot).get().saturating_add(1),
                            "closeLine": region.close_line(&snapshot).get().saturating_add(1),
                            "isCollapsed": outlining.is_collapsed(&region),
                        })
                    })
                    .collect();
                json!({
                    "path": path,
                    "status": "ready",
                    "text": snapshot.to_text(),
                    "version": model.version().get(),
                    "lineCount": snapshot.line_count(),
                    "isModified": model.is_modified(),
                    "selection": { "anchor": model.selection().anchor.get(), "head": model.selection().head.get() },
                    "selections": selections_state(model.selections()),
                    "primarySelection": model.selections().primary_index(),
                    "caret": { "line": model.caret_line().get().saturating_add(1), "character": model.caret_character_column().saturating_add(1) },
                    "zoomPercent": model.zoom().get(),
                    "lineSpacing": self.line_spacing_state(),
                    "encoding": encoding.name(),
                    "lineEnding": model.line_ending().name(),
                    "indentation": model.settings().indentation.short_name(),
                    "isOverwriting": model.typing_mode() == TypingMode::Overwriting,
                    "isOutliningOn": model.settings().should_show_outlining,
                    "regions": regions,
                    "classifiedLines": self.classified_lines(model, &snapshot),
                    "firstVisibleLine": outlining.display_map().line_of_row(first_row).get().saturating_add(1),
                    "scrollLeft": f64::from(self.scroll_left),
                    "stickyLines": self.sticky_lines_state(),
                    "referenceHints": self.hints_state(app),
                    "symbolHighlights": self.highlights_state(),
                    "matchingBrackets": self.matching_brackets_state(),
                    "symbolInformation": self.information_state(app),
                    "parameterInfo": self.parameter_info_state(),
                    "goToLine": self.go_to_line_state(),
                    "visibleRowCount": self.rows_below_top().saturating_add(1).saturating_sub(first_row.get().saturating_sub(self.row_at_top().get())),
                    "completionMode": completion_mode_name(app),
                    "completionList": self.completion_state(),
                    "navigationBar": self.navigation_bar_state(app),
                    "bars": self.text_bars_state(app),
                })
            }
        };
        let state = self.with_quick_actions(self.with_invisible_characters(with_selection_count(state, self.model())), app);
        let state = self.with_change_tracking(self.with_fading(self.with_diagnostics(self.with_inheritance(self.with_context_menu(state, app)), app)));
        self.with_text_drag(self.with_peek_view(self.with_split(self.with_coding_conventions(state)), app), app)
    }

    /// Returns `state` with the inheritance margin's fields added (INHERIT-041).
    fn with_inheritance(&self, mut state: Value) -> Value {
        if let Some(fields) = state.as_object_mut() {
            fields.insert("inheritanceMargin".to_owned(), json!(self.inheritance_state()));
            fields.insert("inheritanceMarginMenu".to_owned(), self.inheritance_menu_state());
        }
        state
    }

    /// Returns `state` with the quick actions at the caret and those at the pointer added (QUICKACT-005, QUICKACT-018).
    fn with_quick_actions(&self, mut state: Value, app: &App) -> Value {
        if let Some(fields) = state.as_object_mut() {
            fields.insert("quickActions".to_owned(), self.quick_actions_state(app));
            fields.insert("quickActionsAtPointer".to_owned(), self.quick_actions_at_pointer_state(app));
        }
        state
    }

    /// Returns `state` with the faded code added (SYNTAX-090).
    fn with_fading(&self, mut state: Value) -> Value {
        if let Some(fields) = state.as_object_mut() {
            fields.insert("fadedCode".to_owned(), self.faded_code_state());
        }
        state
    }

    /// Returns `state` with the context menu rows and whether the menu is open added (EDCTX-007).
    fn with_context_menu(&self, mut state: Value, app: &App) -> Value {
        if let Some(fields) = state.as_object_mut() {
            fields.insert("contextMenu".to_owned(), menu_rows_state(&editor_context_menu(app), app));
            fields.insert("isContextMenuOpen".to_owned(), self.context_menu.is_some().into());
        }
        state
    }

    /// Returns `state` with the change tracking fields added (EDITOR-135).
    fn with_change_tracking(&self, mut state: Value) -> Value {
        let tracking = self.change_tracking_state();
        if let (Some(fields), Some(tracking_fields)) = (state.as_object_mut(), tracking.as_object()) {
            for (name, value) in tracking_fields {
                fields.insert(name.clone(), value.clone());
            }
        }
        state
    }
}

/// The rows a page moves before the view has been drawn.
pub(crate) const DEFAULT_PAGE_ROWS: usize = 30;

/// Returns the number of rows that a page moves in a view that was drawn with `geometry` in `text_bounds`: the rows that fit in it, or a default before it
/// is drawn.
pub(crate) fn rows_of_page(geometry: Option<EditorGeometry>, text_bounds: Option<Bounds<Pixels>>) -> usize {
    whole_rows_in(geometry, text_bounds).saturating_sub(1).max(1)
}

/// Returns how many whole rows fit in a view that was drawn with `geometry` in `text_bounds`, or as many as a page is by default and one more before it is
/// drawn.
pub(crate) fn whole_rows_in(geometry: Option<EditorGeometry>, text_bounds: Option<Bounds<Pixels>>) -> usize {
    match (geometry, text_bounds) {
        (Some(geometry), Some(bounds)) => geometry.rows_in(f32::from(bounds.size.height)),
        _ => DEFAULT_PAGE_ROWS.saturating_add(1),
    }
}

/// Moves the caret or changes the selection of `model`. A page is `page` rows, and the view's first whole row is
/// `first_row`.
fn apply_caret(model: &mut EditorModel, action: CaretAction, arguments: &CommandArguments, page: usize, first_row: usize) -> Result<(), String> {
    let has_worked = match action {
        CaretAction::Move(target) => {
            model.move_caret(movement_to(target, page, first_row), SelectionMode::Move);
            true
        }
        CaretAction::Select(target) => {
            model.move_caret(movement_to(target, page, first_row), SelectionMode::Extend);
            true
        }
        CaretAction::Column(target) => {
            model.extend_column_selection(movement_to(target, page, first_row));
            true
        }
        CaretAction::SelectAll => {
            model.select_all();
            true
        }
        CaretAction::ClearSelection => {
            model.clear_selection();
            true
        }
        CaretAction::SwapAnchor => {
            model.swap_anchor();
            true
        }
        CaretAction::SetSelection => {
            model.set_selection(selection_argument(model, arguments)?);
            true
        }
        CaretAction::AddSelection => {
            model.add_selection(selection_argument(model, arguments)?);
            true
        }
        CaretAction::SetPrimarySelection => {
            model.set_primary_selection(selection_argument(model, arguments)?);
            true
        }
        CaretAction::ColumnRectangle => {
            select_column_rectangle(model, arguments)?;
            true
        }
        CaretAction::InsertNextMatching | CaretAction::SkipNextMatching | CaretAction::InsertAllMatching => return find_matches(model, action),
        CaretAction::GoToBrace => model.go_to_brace(SelectionMode::Move),
        CaretAction::GoToBraceExtend => model.go_to_brace(SelectionMode::Extend),
        CaretAction::ExpandSelection => model.expand_selection(),
        CaretAction::ContractSelection => model.contract_selection(),
        CaretAction::ExpandToBlock => model.expand_to_containing_block(),
    };
    has_worked.then_some(()).ok_or_else(|| refusal_of(action).to_owned())
}

/// Returns why `action` did nothing (AGENTS.md rule 30).
const fn refusal_of(action: CaretAction) -> &'static str {
    match action {
        CaretAction::GoToBrace | CaretAction::GoToBraceExtend => "No caret is next to a bracket that has a match.",
        CaretAction::ExpandSelection | CaretAction::ExpandToBlock => "The selection cannot grow any further.",
        CaretAction::ContractSelection => "The selection was not expanded.",
        CaretAction::InsertNextMatching | CaretAction::SkipNextMatching | CaretAction::InsertAllMatching => "No further occurrence of the selected text.",
        CaretAction::Move(_)
        | CaretAction::Select(_)
        | CaretAction::Column(_)
        | CaretAction::SelectAll
        | CaretAction::ClearSelection
        | CaretAction::SwapAnchor
        | CaretAction::SetSelection
        | CaretAction::AddSelection
        | CaretAction::SetPrimarySelection
        | CaretAction::ColumnRectangle => "",
    }
}

/// Returns the selection given as the arguments `anchor` and `head`, the head being the anchor when left out, both where a caret of `model` can stand.
fn selection_argument(model: &EditorModel, arguments: &CommandArguments) -> Result<Selection, String> {
    let anchor = offset_argument(arguments, "anchor")?;
    let head = arguments.get("head").map_or(Ok(anchor), |_| offset_argument(arguments, "head"))?;
    Ok(Selection::new(model.caret_place_at(anchor), model.caret_place_at(head)))
}

/// Selects the column rectangle the arguments give, as lines and visual columns from 1 (EDITOR-104).
fn select_column_rectangle(model: &mut EditorModel, arguments: &CommandArguments) -> Result<(), String> {
    let anchor = (LineIndex::new(number_argument(arguments, "anchorLine")?), number_argument(arguments, "anchorColumn")?);
    let head = (LineIndex::new(number_argument(arguments, "headLine")?), number_argument(arguments, "headColumn")?);
    model.select_column_rectangle(anchor, head);
    Ok(())
}

/// Adds or moves selections at the occurrences of the selected text, saying so when there is none (EDITOR-097 to
/// EDITOR-099).
fn find_matches(model: &mut EditorModel, action: CaretAction) -> Result<(), String> {
    let has_found = match action {
        CaretAction::SkipNextMatching => model.skip_next_matching_caret(),
        CaretAction::InsertAllMatching => model.insert_carets_at_all_matching(),
        CaretAction::InsertNextMatching
        | CaretAction::Move(_)
        | CaretAction::Select(_)
        | CaretAction::Column(_)
        | CaretAction::SelectAll
        | CaretAction::ClearSelection
        | CaretAction::SwapAnchor
        | CaretAction::SetSelection
        | CaretAction::AddSelection
        | CaretAction::SetPrimarySelection
        | CaretAction::ColumnRectangle
        | CaretAction::GoToBrace
        | CaretAction::GoToBraceExtend
        | CaretAction::ExpandSelection
        | CaretAction::ContractSelection
        | CaretAction::ExpandToBlock => model.insert_next_matching_caret(),
    };
    has_found.then_some(()).ok_or_else(|| refusal_of(action).to_owned())
}

/// Runs the line and selection commands of EDITOR-105 to EDITOR-114 on `model`, commenting with `line_comment`; `None`
/// for the other edit actions.
fn edit_lines(model: &mut EditorModel, action: EditAction, line_comment: Option<&str>) -> Option<Result<(), String>> {
    let comment = |editor: &mut EditorModel, comment_action: CommentAction| match line_comment {
        Some(marker) => editor.comment_lines(marker, comment_action),
        None => Ok(true),
    };
    let result = match action {
        EditAction::MoveLinesUp => model.move_lines_up(),
        EditAction::MoveLinesDown => model.move_lines_down(),
        EditAction::TransposeLines => model.transpose_lines(),
        EditAction::TransposeWords => model.transpose_words(),
        EditAction::Uppercase => model.change_case(LetterCase::Upper),
        EditAction::Lowercase => model.change_case(LetterCase::Lower),
        EditAction::Comment | EditAction::Uncomment | EditAction::ToggleComment if line_comment.is_none() => {
            return Some(Err("This file's language has no line comments.".to_owned()));
        }
        EditAction::Comment => comment(model, CommentAction::Comment),
        EditAction::Uncomment => comment(model, CommentAction::Uncomment),
        EditAction::ToggleComment => comment(model, CommentAction::Toggle),
        EditAction::Duplicate => model.duplicate().map(|()| true),
        EditAction::OpenLineAbove => model.open_line_above().map(|()| true),
        EditAction::OpenLineBelow => model.open_line_below().map(|()| true),
        EditAction::DeleteHorizontalWhiteSpace => model.delete_horizontal_white_space().map(|()| true),
        EditAction::DeleteBackward
        | EditAction::DeleteForward
        | EditAction::DeleteWordBackward
        | EditAction::DeleteWordForward
        | EditAction::NewLine
        | EditAction::Indent
        | EditAction::Outdent
        | EditAction::CutLines
        | EditAction::DeleteLines
        | EditAction::Cut
        | EditAction::Copy
        | EditAction::Paste
        | EditAction::PasteFromHistory
        | EditAction::InsertText
        | EditAction::ToggleOverwriteMode => return None,
    };
    Some(match result {
        Ok(true) => Ok(()),
        Ok(false) => Err("There is nothing for this command to change here.".to_owned()),
        Err(error) => Err(error.to_string()),
    })
}

/// Returns the movement to `target`, for a page of `page` rows in a view whose first whole row is `first_row`.
const fn movement_to(target: CaretTarget, page: usize, first_row: usize) -> Movement {
    match target {
        CaretTarget::Left => Movement::Left,
        CaretTarget::Right => Movement::Right,
        CaretTarget::WordLeft => Movement::WordLeft,
        CaretTarget::WordRight => Movement::WordRight,
        CaretTarget::Up => Movement::Up,
        CaretTarget::Down => Movement::Down,
        CaretTarget::PageUp => Movement::PageUp(page),
        CaretTarget::PageDown => Movement::PageDown(page),
        CaretTarget::LineStart => Movement::LineStart,
        CaretTarget::LineEnd => Movement::LineEnd,
        CaretTarget::DocumentStart => Movement::DocumentStart,
        CaretTarget::DocumentEnd => Movement::DocumentEnd,
        CaretTarget::ViewTop => Movement::Row(DisplayRow::new(first_row)),
        CaretTarget::ViewBottom => Movement::Row(DisplayRow::new(first_row.saturating_add(page))),
    }
}

/// Changes the text of `model`, or copies it, using the clipboard of `app`.
fn apply_edit(model: &mut EditorModel, action: EditAction, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let edited = match action {
        EditAction::DeleteBackward => model.delete_backward(),
        EditAction::DeleteForward => model.delete_forward(),
        EditAction::DeleteWordBackward => model.delete_word_backward(),
        EditAction::DeleteWordForward => model.delete_word_forward(),
        EditAction::NewLine => model.insert_newline(),
        EditAction::Indent => model.indent(),
        EditAction::Outdent => model.outdent(),
        EditAction::DeleteLines => model.delete_lines(),
        EditAction::CutLines => {
            let colored = model.colored_copy(true);
            model.cut_lines().map(|copied| {
                write_clipboard(&copied, app);
                add_colors(&copied, colored, app);
            })
        }
        EditAction::Cut => {
            let (is_box, colored) = (model.has_box(), model.colored_copy(false));
            model.cut().map(|copied| {
                write_copied(&copied, is_box, app);
                add_colors(&copied, colored, app);
            })
        }
        EditAction::Copy => {
            let copied = model.copy();
            write_copied(&copied, model.has_box(), app);
            add_colors(&copied, model.colored_copy(false), app);
            Ok(())
        }
        EditAction::Paste => paste_marked(model, read_clipboard(app).ok_or_else(|| "The clipboard holds no text.".to_owned())?),
        EditAction::PasteFromHistory => {
            let entry = copied_entry(arguments, app)?;
            paste_marked(model, marked_text(entry.text.to_string(), entry.metadata.as_deref()))
        }
        EditAction::InsertText => model.insert_text(arguments.get("text").ok_or_else(|| "The text to insert is missing.".to_owned())?),
        EditAction::ToggleOverwriteMode => {
            model.set_typing_mode(model.typing_mode().other());
            Ok(())
        }
        EditAction::MoveLinesUp
        | EditAction::MoveLinesDown
        | EditAction::Duplicate
        | EditAction::OpenLineAbove
        | EditAction::OpenLineBelow
        | EditAction::Uppercase
        | EditAction::Lowercase
        | EditAction::Comment
        | EditAction::Uncomment
        | EditAction::ToggleComment
        | EditAction::TransposeLines
        | EditAction::TransposeWords
        | EditAction::DeleteHorizontalWhiteSpace => return edit_lines(model, action, None).unwrap_or(Ok(())),
    };
    edited.map_err(|error| error.to_string())
}

/// Collapses or expands regions of `model`.
pub(crate) fn apply_outlining(model: &mut EditorModel, action: OutliningAction, arguments: &CommandArguments) -> Result<(), String> {
    match action {
        OutliningAction::ToggleExpansion => {
            if !model.toggle_outlining_expansion() {
                return Err("The caret is not inside a collapsible region.".to_owned());
            }
        }
        OutliningAction::ToggleAtLine => {
            let line = line_argument(arguments)?;
            if !model.toggle_outlining_at_line(line) {
                return Err(format!("No collapsible region starts on line {}.", line.get().saturating_add(1)));
            }
        }
        OutliningAction::ToggleAll => model.toggle_all_outlining(),
        OutliningAction::Stop => model.stop_outlining(),
        OutliningAction::Start => model.start_outlining(),
    }
    Ok(())
}

/// Returns the byte offset given as the argument `name`.
fn offset_argument(arguments: &CommandArguments, name: &str) -> Result<ByteOffset, String> {
    let text = arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))?;
    text.parse::<usize>().map(ByteOffset::new).map_err(|_| format!("The argument {name} must be a byte offset, not {text}."))
}

/// Returns the 0-based number given as the 1-based argument `name`.
fn number_argument(arguments: &CommandArguments, name: &str) -> Result<usize, String> {
    let text = arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))?;
    text.parse::<usize>().ok().and_then(|number| number.checked_sub(1)).ok_or_else(|| format!("The argument {name} must be a number from 1, not {text}."))
}

/// Returns the line given as the 1-based argument `line`.
fn line_argument(arguments: &CommandArguments) -> Result<LineIndex, String> {
    let text = arguments.get("line").ok_or_else(|| "The argument line is missing.".to_owned())?;
    match text.parse::<usize>() {
        Ok(number) if number > 0 => Ok(LineIndex::new(number.saturating_sub(1))),
        _ => Err(format!("The argument line must be a line number from 1, not {text}.")),
    }
}

/// Puts `copied`, which is no box, on the clipboard.
fn write_clipboard(copied: &CopiedText, app: &mut App) {
    write_copied(copied, false, app);
}

/// Puts `copied` on the clipboard, marking a whole line so that pasting puts it above the caret's line, and a box so that it is pasted as one.
fn write_copied(copied: &CopiedText, is_box: bool, app: &mut App) {
    let metadata = if copied.is_whole_line { Some(WHOLE_LINE_METADATA) } else { is_box.then_some(BOX_METADATA) };
    let text = copied.text.clone();
    let item = match metadata {
        Some(metadata) => ClipboardItem::new_string_with_metadata(text, metadata.to_owned()),
        None => ClipboardItem::new_string(text),
    };
    copy_to_clipboard(item, app);
}

/// Returns the text on the clipboard with whether it is a whole line that the editor copied, and whether it is a box that it copied.
fn read_clipboard(app: &App) -> Option<(CopiedText, bool)> {
    let item = app.read_from_clipboard()?;
    Some(marked_text(item.text()?, item.metadata().map(String::as_str)))
}

/// Returns `text`, beside which the clipboard had `metadata`, with whether it is a whole line that the editor copied, and whether it is a box that it copied.
fn marked_text(text: String, metadata: Option<&str>) -> (CopiedText, bool) {
    (CopiedText { text, is_whole_line: metadata == Some(WHOLE_LINE_METADATA) }, metadata == Some(BOX_METADATA))
}

/// Pastes `copied` into `model`, as a box if it `is_box`.
fn paste_marked(model: &mut EditorModel, (copied, is_box): (CopiedText, bool)) -> Result<(), EditorError> {
    if is_box { model.paste_box(&copied) } else { model.paste(&copied) }
}

impl Focusable for EditorView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl rustide_user_interface::DocumentView for EditorView {
    fn title(&self) -> SharedString {
        if let Some(name) = &self.new_name {
            return name.clone();
        }
        self.path.file_name().map_or_else(|| self.path.display().to_string(), |name| name.to_string_lossy().into_owned()).into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        self.new_name.is_none()
    }

    fn is_dirty(&self) -> bool {
        self.model().is_some_and(EditorModel::is_modified)
    }

    fn shows_modified_marker(&self) -> bool {
        self.is_dirty() || self.draws_other_name()
    }

    fn prepare_save(&mut self, context: &mut Context<'_, Self>) -> Option<Task<Result<(), String>>> {
        self.tidy_before_saving(context)
    }

    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        let saving = self.start_save(None, WritingStart::default(), context);
        context.background_spawn(async move {
            match saving.await? {
                DocumentSave::Saved => Ok(()),
                DocumentSave::ChangedOnDisk(_) => Err("another program has changed the file".to_owned()),
            }
        })
    }

    fn save_over(&mut self, decided: Option<FileFingerprint>, start: WritingStart, context: &mut Context<'_, Self>) -> Task<Result<DocumentSave, String>> {
        self.start_save(decided, start, context)
    }

    fn save_as(&mut self, target: SaveTarget, context: &mut Context<'_, Self>) -> Task<Result<DocumentSaveAs, String>> {
        self.start_save_as(target, context)
    }

    fn set_disk_content(&mut self, fingerprint: FileFingerprint, _: &mut Context<'_, Self>) {
        *self.disk_content.lock() = Some(fingerprint);
    }

    fn disk_content(&self) -> Option<FileFingerprint> {
        self.disk_fingerprint()
    }

    fn state(&self, app: &App) -> Value {
        self.document_state(app)
    }

    fn set_visibility(&mut self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        if (self.visibility, visibility) == (DocumentVisibility::Hidden, DocumentVisibility::Shown) {
            self.read_conventions(context);
        }
        self.visibility = visibility;
        self.show_or_hide_embedded(visibility, context);
        match visibility {
            DocumentVisibility::Shown => {
                if mem::take(&mut self.coming_back.waits_to_be_shown) {
                    self.follow_change_tracking(context);
                }
                self.resume_inheritance();
                self.refresh_semantics(context);
            }
            DocumentVisibility::Hidden => {
                self.pause_inheritance();
                self.close_own_reference_list(context);
                self.close_own_hint_box(context);
                self.pause_symbol();
                self.forget_quick_actions(context);
                self.clipboard_list = None;
                self.close_rename_box("The document is not on the screen any more.", context);
                self.close_information(context);
                self.close_parameter_info(context);
                self.wait_for_owner(false);
                // A request that waits to be repeated after a failure can wait until the document is shown.
                if let Some(semantics) = self.semantics.as_mut().filter(|semantics| !semantics.is_sent && semantics.failed.are_there()) {
                    semantics.drop_request();
                }
            }
        }
    }

    fn is_loading(&self) -> bool {
        matches!(self.state, DocumentState::Loading)
    }

    fn destination(&self) -> Option<&PathDestination> {
        self.destination.as_ref()
    }

    fn is_refused(&self) -> bool {
        self.is_refused
    }

    fn place(&self) -> Option<DocumentPlace> {
        self.current_place()
    }

    fn put_place(&mut self, place: DocumentPlace, context: &mut Context<'_, Self>) {
        self.return_to(place, context);
    }

    fn is_not_showable(&self) -> bool {
        self.not_text.is_some()
    }

    fn caret_position(&self) -> Option<TextPosition> {
        let model = self.model()?;
        Some(model.snapshot().position_of(model.selection().head))
    }

    fn go_to_position(&mut self, position: TextPosition, context: &mut Context<'_, Self>) {
        self.go_to_navigation_place(position..position, context);
    }

    fn text_snapshot(&self) -> Option<TextSnapshot> {
        self.model().map(EditorModel::snapshot)
    }

    fn unsaved_text(&self) -> Option<UnsavedText> {
        let (encoding, line_ending) = self.written_as()?;
        Some(UnsavedText { text: self.text_snapshot()?, encoding, line_ending: Some(line_ending), disk_content: *self.disk_content.lock() })
    }

    fn selected_range(&self) -> Option<Range<TextPosition>> {
        let model = self.model()?;
        let (snapshot, selected) = (model.snapshot(), model.selection().range());
        Some(snapshot.position_of(selected.start)..snapshot.position_of(selected.end))
    }

    fn select_range(&mut self, range: Range<TextPosition>, context: &mut Context<'_, Self>) {
        self.go_to_navigation_place(range, context);
    }

    fn go_to_position_in_middle(&mut self, position: TextPosition, context: &mut Context<'_, Self>) {
        self.go_to_place(position..position, PlaceToShow::CaretAlwaysInMiddle, NavigationReport::Edits, context);
    }

    fn text_surface(view: &Entity<Self>) -> Option<TextSurfaceHandle> {
        Some(TextSurfaceHandle::new(view))
    }

    fn line_text(&self, line: LineIndex) -> Option<String> {
        self.model()?.snapshot().line_text(line).map(Cow::into_owned)
    }

    fn step_count(&self, direction: UndoDirection) -> usize {
        self.model().map_or(0, |model| match direction {
            UndoDirection::Undo => model.undo_step_count(),
            UndoDirection::Redo => model.redo_step_count(),
        })
    }

    fn step_names(&self, direction: UndoDirection, range: Range<usize>) -> Vec<SharedString> {
        self.names_of_steps(direction, range)
    }

    fn step_version(&self) -> u64 {
        self.model().map_or(0, |model| model.version().get())
    }

    fn take_steps(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.undo_or_redo(direction, count, context)
    }

    fn step_ids(&self, direction: UndoDirection, range: Range<usize>) -> Vec<StepId> {
        self.steps_at(direction, range)
    }

    fn change_text(&mut self, step: TextStep, context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        self.make_step(step, context)
    }

    fn text_to_change(&self) -> Option<TextToChange> {
        self.model().map(EditorModel::text_to_change)
    }

    fn encoding_detection(&self) -> Option<EncodingDetection> {
        self.detection
    }

    fn takes_change(&self, change: &PreparedChange) -> bool {
        self.model().is_some_and(|model| model.takes(change))
    }

    fn put_change(&mut self, change: PreparedChange, name: SharedString, context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        self.make_prepared_step(change, name, context)
    }

    fn take_from_disk(&mut self, text: TextFromDisk, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.put_loaded_text(text, context)
    }

    fn recover_text(&mut self, text: RecoveredText, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.put_recovered_text(text, context)
    }

    fn can_follow_rename(&self) -> bool {
        // A version of a file, as a comparison shows it, is no file.
        !self.shows_version()
    }

    fn follow_rename(&mut self, file: (PathBuf, PathDestination), context: &mut Context<'_, Self>) {
        self.follow_file_rename(file, context);
    }

    fn mark_file_missing(&mut self, context: &mut Context<'_, Self>) {
        self.mark_file_missing_text(context);
    }

    fn take_back_change(&mut self, change: &ReversibleEdits, name: SharedString, context: &mut Context<'_, Self>) -> Result<StepId, String> {
        self.reverse_change(change, name, context)
    }
}

/// Works `update`, worked out for the text at `version` of the document in `view`, into its classifications in the background when it is about much text, again
/// each time that the text was edited meanwhile. Returns it when it is about little, which the user interface thread does itself.
async fn work_in_if_large(
    view: &WeakEntity<EditorView>,
    update: ClassificationUpdate,
    version: TextVersion,
    task_context: &mut AsyncApp,
) -> Option<ClassificationUpdate> {
    if update.range.end.get().saturating_sub(update.range.start.get()) <= LARGE_CLASSIFICATION {
        return Some(update);
    }
    let shared = Arc::new(update);
    loop {
        let base = view.read_with(task_context, |this, _| this.model().map(EditorModel::classification_to_update)).ok().flatten()?;
        let taken = Arc::clone(&shared);
        let updated = task_context.background_spawn(async move { base.update(&taken, version) }).await;
        let is_done = view.update(task_context, |this, context| {
            let before = this.model_mut().ok().and_then(|model| model.put_classification(updated));
            let is_taken = before.is_some();
            drop_in_background(before, context);
            is_taken
        });
        if is_done.unwrap_or(true) {
            task_context.background_spawn(async move { drop(shared) }).detach();
            return None;
        }
    }
}

/// Works `update`, worked out for the text at `version` of the document in `view`, into its classifications at once, and lets the brackets of very long lines
/// beside it be found in the background (BRACKET-031).
async fn work_in_small(view: &WeakEntity<EditorView>, update: ClassificationUpdate, version: TextVersion, task_context: &mut AsyncApp) {
    let to_find = view.update(task_context, |this, context| {
        let model = this.model_mut().ok()?;
        model.apply_classification_update(update, version);
        let to_find = model.brackets_to_find();
        context.notify();
        to_find
    });
    if let Some(classification) = to_find.ok().flatten() {
        task_context.background_spawn(async move { classification.find_brackets() }).await;
    }
}

/// Shows `message` in the status bar.
pub(crate) fn report(app: &mut App, message: String) {
    StatusMessage::set(app, message);
}

/// Returns `selections` as automation shows them: the ends of each as offsets into the text, and how many columns past the end of its line each end is.
pub(crate) fn selections_state(selections: &Selections) -> Vec<Value> {
    let state = |(each, space): (Selection, VirtualSpace)| {
        json!({
            "anchor": each.anchor.get(),
            "head": each.head.get(),
            "anchorColumnsPastLineEnd": space.anchor,
            "headColumnsPastLineEnd": space.head,
        })
    };
    selections.all().zip(selections.virtual_spaces()).map(state).collect()
}

#[cfg(test)]
#[path = "../tests/unit/editor_view.rs"]
mod tests;
