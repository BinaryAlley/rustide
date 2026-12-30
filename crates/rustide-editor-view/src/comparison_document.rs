//! The [`ComparisonDocument`] type: a tab with two texts beside each other (COMPARE-010 to COMPARE-015, COMPARE-042 to COMPARE-050).

use std::{
    cell::Cell,
    fmt, mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle, Focusable, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled as _, StyledText,
    Subscription, Task, WeakEntity, Window, canvas, div, px,
};
use rustide_commands::{
    AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, Guarded, ParameterKind, ReadingNeeds,
};
use rustide_editor::{ComparedRows, DisplayRow, EditorModel, RowGap, Selection, ZoomLevel};
use rustide_platform::is_same_path;
use rustide_text::{ComparedSide, ComparisonSummary, LineIndex, TextComparison, TextPosition, TextVersion, WhiteSpaceAtEnds};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentEntry, DocumentView, DocumentVisibility, DocumentWell, DocumentWellEvent, FileAccess, SEARCH_CLOSED_TO_AGENTS,
    SecondView, SettingsRegistry, TextPart, TextSurfaceHandle, TooltipView, active_document, file_icon, icon, main_document_well, open_document,
    pointer_capture, to_color, to_pixels,
};
use rustide_workspace::{DocumentPlace, FileKind, TabWords};
use serde_json::{Value, json};

use crate::{
    AGENT_OPERATION_NOTE, ComparisonOfVersions, EditorView, ReadyText, StepDirection, VersionName,
    compared_editor::{ComparedRole, KeyboardSide, join_editors},
    comparison_access::{FollowedPaths, after_look, number_of_name},
    comparison_file_list::PlaceInFileList,
    comparison_modes::{ComparisonMode, DISPLAY_MODE, DifferenceDisplay, OptionsMenu, VIEW_MODE},
    comparison_moving::LeftPlace,
    comparison_options::ComparisonOptions,
    comparison_overview::ComparisonOverview,
    comparison_state::lines_on,
    comparison_summary::{ShownLines, compared_rows},
    comparison_upper_line::render_failure,
    difference_actions::DifferenceActions,
    earlier_text::{EarlierSide, EarlierText, HiddenDifference, empty_text},
    editor_view::PlaceToShow,
    file_action::FileActions,
    held_documents::{document_to_compare, hold_document, keep_changed},
    joined_selection::JoinedSelection,
    prepared_left_text::LeftTextPreparation,
    whole_versions::WholeVersions,
};

/// Moves the line between the two texts, as dragging it does (COMPARE-044).
pub(crate) const MOVE_COMPARISON_DIVIDER: CommandId = CommandId::new("window.move-comparison-divider");

/// The input of [`MOVE_COMPARISON_DIVIDER`].
const MOVE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "share",
    description: "The left text's part of the width that both texts have together: a number above 0 and below 1.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The context in which the keys of comparisons are bound.
pub(crate) const COMPARISON_KEY_CONTEXT: &str = "Comparison";

/// Both sides, the left one first.
const SIDES: [ComparedSide; 2] = [ComparedSide::Left, ComparedSide::Right];

/// A comparison of an earlier version of a file with the file itself, for whoever has versions of files, such as a version control system.
///
/// # The contract
///
/// A feature provides the text of the earlier version, which it has read in the background, and what the version is called. [`Self::open`] shows it in a tab at
/// the left of the file. The editor knows nothing about where the version is from.
///
/// It gets in return: the right side is the open document itself, with its unsaved text, its steps to undo and its saving, and the differences follow each
/// edit. When the same version of the file is compared already, that tab is shown. An agent opens one only when the paths of
/// both versions are in its folders (COMPARE-105). Here only the names are checked, because the user interface thread does not look at the disk. So whoever
/// opens a comparison for an agent has asked [`rustide_user_interface::FileAccess::follow`] about both paths before, in the background, and opens it on
/// behalf of the agent. The text at the right and the state `comparison.active` look again themselves.
#[derive(Debug, Clone)]
pub struct ComparisonWithFile {
    /// The file.
    pub file: PathBuf,
    /// What the file is called in this version, which differs when it was renamed since. Its extension tells the language.
    pub earlier_path: PathBuf,
    /// What the earlier version is called, such as the short id of a commit.
    pub earlier_version: VersionName,
    /// What the earlier version is: a text, or why there is none.
    pub earlier_text: EarlierText,
    /// What the file as it is now is called, such as "Working tree".
    pub version: VersionName,
}

/// What a comparison shows at its right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RightText {
    /// The file, compared with an earlier version of it.
    File,
    /// The file, compared with another one, so that neither text has a version (COMPARE-066).
    BesideOtherFile,
    /// Another version of the file, which cannot be edited either (COMPARE-073), or that the file does not exist any more.
    Version,
}

/// Where the text at the right is from.
pub(crate) enum RightSource {
    /// An open document.
    Document(Entity<EditorView>),
    /// A version that belongs to no document and cannot be edited.
    Version(EarlierText),
}

impl RightSource {
    /// Opens the editor at the right for the file `file`, with the keyboard shared in `keyboard`. Returns the document, which is that editor when there is
    /// none, the editor, and what the version is when there is no document.
    fn open(self, file: &Path, keyboard: &KeyboardSide, context: &mut Context<'_, ComparisonDocument>) -> OpenedRight {
        match self {
            Self::Document(open) => {
                hold_document(&open, context);
                let right = EditorView::open_compared_document(&open, Rc::clone(keyboard), context);
                (open, right, None)
            }
            Self::Version(version) => {
                let (later, text) = version.into_side();
                let role = ComparedRole::new(ComparedSide::Right, Rc::clone(keyboard));
                let right = open_version(file, text, role, context);
                (right.clone(), right, Some(later))
            }
        }
    }
}

/// The document at the right, the editor there, and what the version is when there is no document.
type OpenedRight = (Entity<EditorView>, Entity<EditorView>, Option<EarlierSide>);

/// How far an editor is scrolled, and how large it draws.
type SeenView = (f32, f32, Option<ZoomLevel>);

/// The version of a text, with the hints, the gap and the folded lines that its rows have.
pub(crate) type PlacedRows = (TextVersion, Arc<[DisplayRow]>, Option<RowGap>, Option<ComparisonSummary>);

/// Two texts that are compared, the left one first, and how.
pub(crate) type ComparedVersions = (TextVersion, TextVersion, WhiteSpaceAtEnds);

/// Where a comparison is shown (COMPARE-087).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComparisonPlace {
    /// In a tab of its own.
    Tab,
    /// Between the lines of its document.
    BetweenLines,
}

impl ComparisonPlace {
    /// Returns the key contexts there: that of every comparison, and between lines one for the keys of a peek view, which hold also while a text that cannot be
    /// shown has the keyboard.
    const fn key_contexts(self) -> &'static str {
        match self {
            Self::Tab => COMPARISON_KEY_CONTEXT,
            Self::BetweenLines => "Comparison PeekedComparison",
        }
    }
}

/// What a document has or shows of changes that are not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DocumentChanges {
    /// Nothing.
    None,
    /// A change that is only drawn, such as the new name while a rename is open (RENAME-011).
    Previewed,
    /// Changes of the text.
    Unsaved,
}

impl DocumentChanges {
    /// Returns what `document` has or shows.
    fn of(document: &EditorView) -> Self {
        if document.is_dirty() {
            Self::Unsaved
        } else if document.shows_modified_marker() {
            Self::Previewed
        } else {
            Self::None
        }
    }
}

/// The two editors of a comparison with what is above them.
pub struct ComparisonDocument {
    /// What the file was called in the version at the left.
    pub(crate) earlier_path: PathBuf,
    /// What the versions are called, the left one first.
    pub(crate) versions: [VersionName; 2],
    /// Where the paths of both versions lead, as far as somebody looked: what decides about agents.
    pub(crate) followed: FollowedPaths,
    /// The identifier under which the document well keeps the tab.
    identifier: PathBuf,
    /// The title without the star, with what an agent needs to read it.
    title: Guarded<SharedString>,
    /// The title that agents read in its place, when the title names a commit, which they learn only from the state (COMPARE-011, COMPARE-105).
    title_for_agents: Option<SharedString>,
    /// The names of the texts with their versions, the left one first (COMPARE-012), each with its full path for the tooltip.
    names: [(SharedString, SharedString); 2],
    /// The document whose text is at the right. It stays open for as long as the comparison is (COMPARE-049).
    /// For a version that is no document it is the editor at the right, which belongs to no file.
    document: Entity<EditorView>,
    /// What is at the right: the document, or a version.
    right_text: RightText,
    /// What the version at the left is, beside its text.
    pub(crate) earlier: EarlierSide,
    /// What the version at the right is, beside its text, unless that is the document.
    pub(crate) later: Option<EarlierSide>,
    /// What is known of the versions as a whole, when one has no text to show.
    pub(crate) whole: WholeVersions,
    /// Which lines are shown (COMPARE-055).
    pub(crate) shown_lines: ShownLines,
    /// Whether the left text is a new one whose differences are not known, so that the rows known until now do not fit it.
    pub(crate) is_left_text_new: bool,
    /// The editors, the left one first.
    editors: [Entity<EditorView>; 2],
    /// Which side has the keyboard.
    keyboard: KeyboardSide,
    /// The focus handle of the tab, which hands the focus on to that side.
    focus_handle: FocusHandle,
    /// How far each editor was scrolled when both were brought together last.
    seen: [SeenView; 2],
    /// The rows of the right text that the left one was last placed beside: its version, the hints, the gap and what the summary folds.
    pub(crate) placed_beside: Option<PlacedRows>,
    /// The versions of both texts whose differences are found or being looked for, and whether white space at the ends of lines counts for them.
    pub(crate) compared: Option<ComparedVersions>,
    /// What looks for the differences, and what stops it.
    pub(crate) comparing: Option<(Task<()>, Arc<AtomicBool>)>,
    /// Whether the first difference is still to be shown, which it is when it is found, unless somebody has scrolled by then (COMPARE-015).
    pub(crate) shows_first_difference: bool,
    /// The place of a difference that is about to go away, from which the caret goes on (COMPARE-051).
    pub(crate) leaves: Option<LeftPlace>,
    /// Which way the file was gone to: backwards, the last difference is shown in place of the first one (COMPARE-041).
    pub(crate) begins_going: StepDirection,
    /// The list of files that the comparison belongs to, if it does.
    pub(crate) in_list: Option<PlaceInFileList>,
    /// The left text's part of the width (COMPARE-044).
    left_share: f32,
    /// How far right of its left edge the pointer holds the line between the texts, while it is dragged.
    drag: Option<Pixels>,
    /// Where the texts were drawn last, with the line between them.
    area: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// How the texts are shown.
    pub(crate) mode: ComparisonMode,
    /// How the differences are marked.
    pub(crate) display: DifferenceDisplay,
    /// What is switched on and off in the menu of the gear.
    pub(crate) options: ComparisonOptions,
    /// The margin at the right edge.
    pub(crate) overview: ComparisonOverview,
    /// The step that undoes the last difference, worked out ahead.
    pub(crate) left_text: LeftTextPreparation,
    /// What can be done with a difference.
    pub(crate) actions: DifferenceActions,
    /// What can be done with the whole file.
    pub(crate) file_actions: FileActions,
    /// The selection of both texts, while they are in one editor.
    pub(crate) joined_selection: Option<JoinedSelection>,
    /// The comparison itself, for what it hands out.
    pub(crate) this: WeakEntity<Self>,
    /// The menu of the gear.
    pub(crate) options_menu: OptionsMenu,
    /// Where it is shown.
    pub(crate) place: ComparisonPlace,
    /// The line of the right text whose difference is to be shown once the differences are found.
    pub(crate) wanted_line: Option<LineIndex>,
    /// The line of the right text to go to once the differences are found (COMPARE-089).
    pub(crate) line_to_go_to: Option<LineIndex>,
    /// What the tab shows, told in words from which whoever opened it opens it again (COMPARE-016).
    words: Option<TabWords>,
    /// Where the user was in the text at the right when the tab closed with its solution, until the differences are found and it is gone to.
    returns_to: Option<DocumentPlace>,
    /// Whether the document has or shows changes that are not saved.
    changes: DocumentChanges,
    /// The version of the document's text that was given up when its tab or its solution closed, until the text of the file is there (COMPARE-109).
    given_up: Option<TextVersion>,
    /// Follow both editors, the document and the open tabs.
    _subscriptions: Vec<Subscription>,
}

impl ComparisonWithFile {
    /// Shows the comparison in a tab, or the tab that shows it already.
    ///
    /// # Errors
    ///
    /// Returns why it was not opened: an agent wants it that may not use one of the files, or there is no main window.
    pub fn open(self, app: &mut App) -> Result<(), String> {
        let version = self.earlier_version.shown().clone();
        self.open_kept_as(&version, app).map(drop)
    }

    /// Shows the comparison in a tab, or in the tab that shows the comparison of this file with what `earlier` names, such as the last commit, whichever
    /// that is. The one that is there takes the earlier version over (COMPARE-051). Returns the comparison, so that whoever has the versions can hand in
    /// another one later. The tab is not kept under the name itself but under a number for it, because agents can read that (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::open`] returns.
    pub fn open_kept_as(self, earlier: &str, app: &mut App) -> Result<WeakEntity<ComparisonDocument>, String> {
        let identifier = Self::kept_identifier(&self.file, earlier, app);
        self.open_in_tab(identifier, RightText::File, app)
    }

    /// Shows the comparison as [`Self::open_kept_as`] does for a file that was deleted: the text at the right is empty and cannot be edited (COMPARE-064).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::open`] returns.
    pub fn open_deleted(self, earlier: &str, app: &mut App) -> Result<WeakEntity<ComparisonDocument>, String> {
        let identifier = Self::deleted_identifier(&self.file, earlier, app);
        self.open_in_tab(identifier, RightText::Version, app)
    }

    /// Shows the comparison as [`Self::open_kept_as`] does in the place of `before`, which shows that the file does not exist, when the file is there again
    /// (COMPARE-051, COMPARE-064). Which tab is the active one stays.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::open`] returns, or that `before` was closed.
    pub fn open_in_place_of(self, before: &WeakEntity<ComparisonDocument>, earlier: &str, app: &mut App) -> Result<WeakEntity<ComparisonDocument>, String> {
        let gone = || "The comparison was closed.".to_owned();
        let access = FileAccess::now(app);
        access.check(&self.earlier_path, None)?;
        access.check(&self.file, None)?;
        let identifier = Self::kept_identifier(&self.file, earlier, app);
        let well = main_document_well(app).ok_or_else(|| "There is no window to show a comparison in.".to_owned())?;
        let place = before.upgrade().ok_or_else(gone)?.read(app).identifier.clone();
        let open = well.read(app).find(&identifier).and_then(|entry| entry.view().clone().downcast::<ComparisonDocument>().ok());
        let view = if let Some(known) = open {
            known
        } else {
            let source = RightSource::Document(document_to_compare(&self.file, app)?);
            app.new(|context| ComparisonDocument::new(self, (identifier, RightText::File), source, &well, context))
        };
        let entry = DocumentEntry::new(&view, app);
        well.update(app, |documents, context| documents.open_in_place_of(&place, entry, context)).map_err(|error| error.to_string())?;
        Ok(view.downgrade())
    }

    /// Returns what [`Self::open_kept_as`] keeps the tab as in which `file` is compared with what `earlier` names, for a tab that comes back
    /// ([`rustide_user_interface::ReturningTab::identifier`]).
    pub fn kept_identifier(file: &Path, earlier: &str, app: &mut App) -> PathBuf {
        PathBuf::from(format!("comparison:{}:{}", number_of_name(earlier, app), file.display()))
    }

    /// Returns what [`Self::open_deleted`] keeps the tab as, like [`Self::kept_identifier`].
    pub fn deleted_identifier(file: &Path, earlier: &str, app: &mut App) -> PathBuf {
        PathBuf::from(format!("comparison:{}:deleted:{}", number_of_name(earlier, app), file.display()))
    }

    /// Shows the comparison as [`Self::open`] does when the text at the left is that of another file and not an earlier version. What the versions are called
    /// is not shown then (COMPARE-012). The tab comes back from `words` (COMPARE-016).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::open`] returns.
    pub(crate) fn open_with_other_file(self, words: TabWords, app: &mut App) -> Result<(), String> {
        let identifier = Self::identifier_with_other_file(&self.earlier_path, &self.file, app);
        let view = self.open_in_tab(identifier, RightText::BesideOtherFile, app)?;
        if let Err(error) = view.update(app, |comparison, _| comparison.remember_as(words)) {
            tracing::debug!(%error, "a comparison closed as it was opened");
        }
        Ok(())
    }

    /// Returns what [`Self::open_with_other_file`] keeps the tab as that compares the file at `left` with that at `right`.
    pub(crate) fn identifier_with_other_file(left: &Path, right: &Path, app: &mut App) -> PathBuf {
        // The path of the other file can be closed to agents, which can read what the tab is kept as.
        Self::kept_identifier(right, &format!("file:{}", left.display()), app)
    }

    /// Shows the comparison in the tab kept as `identifier`, a new one as a preview (COMPARE-013).
    fn open_in_tab(self, identifier: PathBuf, right: RightText, app: &mut App) -> Result<WeakEntity<ComparisonDocument>, String> {
        let access = FileAccess::now(app);
        access.check(&self.earlier_path, None)?;
        access.check(&self.file, None)?;
        let well = main_document_well(app).ok_or_else(|| "There is no window to show a comparison in.".to_owned())?;
        let shown = well.read(app).find(&identifier).and_then(|entry| entry.view().clone().downcast::<ComparisonDocument>().ok());
        if let Some(view) = shown {
            view.update(app, |known, context| known.take_earlier_version(self, context));
            well.update(app, |open, context| open.activate(&identifier, context)).map_err(|error| error.to_string())?;
            return Ok(view.downgrade());
        }
        let source = match right {
            RightText::File | RightText::BesideOtherFile => RightSource::Document(document_to_compare(&self.file, app)?),
            RightText::Version => RightSource::Version(EarlierText::Missing),
        };
        let view = app.new(|context| ComparisonDocument::new(self, (identifier, right), source, &well, context));
        let entry = DocumentEntry::new(&view, app);
        well.update(app, |open, context| open.open_as_preview(entry, context));
        Ok(view.downgrade())
    }
}

impl ComparisonDocument {
    /// Creates the tab kept as `identifier` with `comparison`, which has `right_text` at its right, from `source`, beside the tabs of `well`.
    pub(crate) fn new(
        comparison: ComparisonWithFile,
        (identifier, right_text): (PathBuf, RightText),
        source: RightSource,
        well: &Entity<DocumentWell>,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let ComparisonWithFile { file, earlier_path, earlier_version, earlier_text, version } = comparison;
        let keyboard = Rc::new(Cell::new(ComparedSide::Right));
        let (earlier, earlier_text) = earlier_text.into_side();
        let left = open_version(&earlier_path, earlier_text, ComparedRole::new(ComparedSide::Left, Rc::clone(&keyboard)), context);
        let (document, right, later) = source.open(&file, &keyboard, context);
        let subscriptions = Self::subscriptions([&left, &right], &document, well, context);
        let mode = SettingsRegistry::get(context, &VIEW_MODE);
        keyboard.set(mode.only_side().unwrap_or(ComparedSide::Right));
        join_editors(&left, &right, context);
        let mut view = Self {
            mode,
            display: SettingsRegistry::get(context, &DISPLAY_MODE),
            options: ComparisonOptions::now(context),
            this: context.weak_entity(),
            overview: ComparisonOverview::default(),
            left_text: LeftTextPreparation::default(),
            actions: DifferenceActions::default(),
            file_actions: FileActions::default(),
            joined_selection: None,
            options_menu: OptionsMenu::default(),
            place: ComparisonPlace::Tab,
            wanted_line: None,
            line_to_go_to: None,
            identifier,
            title: title_of(right_text, &earlier_path, &file),
            title_for_agents: None,
            versions: [earlier_version.clone(), version.clone()],
            followed: FollowedPaths::default(),
            names: [name_of(&earlier_path, &earlier_version), name_of(&file, &version)],
            earlier_path,
            words: None,
            returns_to: None,
            changes: DocumentChanges::of(document.read(context)),
            given_up: None,
            document,
            right_text,
            earlier,
            later,
            whole: WholeVersions::default(),
            shown_lines: ShownLines::default(),
            is_left_text_new: false,
            editors: [left, right],
            keyboard,
            focus_handle: context.focus_handle(),
            seen: [(0.0, 0.0, None); 2],
            placed_beside: None,
            compared: None,
            comparing: None,
            shows_first_difference: true,
            leaves: None,
            begins_going: StepDirection::Next,
            in_list: None,
            left_share: 0.5,
            drag: None,
            area: Rc::default(),
            _subscriptions: subscriptions,
        };
        view.start(context);
        view
    }

    /// Follows the files, and lets the versions be compared for the first time.
    fn start(&mut self, context: &mut Context<'_, Self>) {
        self.follow_paths(context);
        self.look_at_whole_versions(context);
        self.compare(context);
    }

    /// Follows both `editors`, the left one first, the `document`, the settings and the tabs of `well`.
    fn subscriptions(
        [left, right]: [&Entity<EditorView>; 2],
        document: &Entity<EditorView>,
        well: &Entity<DocumentWell>,
        context: &mut Context<'_, Self>,
    ) -> Vec<Subscription> {
        vec![
            context.observe(left, |this, _, observe_context| this.follow_editor(ComparedSide::Left, observe_context)),
            context.observe(right, |this, _, observe_context| this.follow_editor(ComparedSide::Right, observe_context)),
            context.observe(document, |this, _, observe_context| this.follow_document(observe_context)),
            context.observe_global::<SettingsRegistry>(Self::follow_settings),
            context.subscribe(well, |this, _, event: &DocumentWellEvent, event_context| this.follow_tabs(event, event_context)),
        ]
    }

    /// Puts the comparison at `place`. Between the lines of a document its editors have no bars and reference hints of their own (COMPARE-087).
    pub(crate) fn put_at(&mut self, place: ComparisonPlace, context: &mut Context<'_, Self>) {
        self.place = place;
        for editor in &self.editors {
            editor.update(context, |view, editor_context| {
                if let Some(role) = view.embedding.compared_role_mut() {
                    role.is_between_lines = place == ComparisonPlace::BetweenLines;
                }
                view.show_or_hide_hints(editor_context);
                editor_context.notify();
            });
        }
        context.notify();
    }

    /// Returns whether the text at the right is that of a document, because the file exists.
    pub const fn has_document(&self) -> bool {
        matches!(self.right_text, RightText::File | RightText::BesideOtherFile)
    }

    /// Returns what the file was called in the version at the left.
    pub fn earlier_path(&self) -> &Path {
        &self.earlier_path
    }

    /// Returns whether the texts are those of two files and not versions of one.
    pub(crate) const fn is_of_two_files(&self) -> bool {
        matches!(self.right_text, RightText::BesideOtherFile)
    }

    /// Returns the editor of the text on `side`.
    pub const fn editor(&self, side: ComparedSide) -> &Entity<EditorView> {
        let [left, right] = &self.editors;
        match side {
            ComparedSide::Left => left,
            ComparedSide::Right => right,
        }
    }

    /// Returns the name of the text on `side` with its version (COMPARE-012).
    pub fn name(&self, side: ComparedSide) -> SharedString {
        let [(left, _), (right, _)] = &self.names;
        match side {
            ComparedSide::Left => left.clone(),
            ComparedSide::Right => right.clone(),
        }
    }

    /// Returns what stands above the text on `side` (COMPARE-012).
    pub fn name_above(&self, side: ComparedSide, app: &App) -> SharedString {
        if self.drawn_mode(app) != ComparisonMode::Inline {
            return self.name(side);
        }
        format!("{} {} {}", self.name(ComparedSide::Left), self.word_between_names(), self.name(ComparedSide::Right)).into()
    }

    /// Returns what stands between both names where one editor shows both texts (COMPARE-012).
    const fn word_between_names(&self) -> &'static str {
        if self.is_of_two_files() { "vs." } else { "\u{2192}" }
    }

    /// Shows the earlier version that `comparison` has in place of the one at the left, unless it is that. What is in view stays (COMPARE-051).
    pub fn take_earlier_version(&mut self, comparison: ComparisonWithFile, context: &mut Context<'_, Self>) {
        let ComparisonWithFile { earlier_path, earlier_version, earlier_text, .. } = comparison;
        let [left_name, _] = &mut self.names;
        *left_name = name_of(&earlier_path, &earlier_version);
        let [left_version, _] = &mut self.versions;
        *left_version = earlier_version;
        self.earlier_path = earlier_path;
        self.follow_paths(context);
        self.take_text(ComparedSide::Left, earlier_text, context);
    }

    /// Shows the two versions of `versions` in place of those that are there, unless they are the same. What is in view stays (COMPARE-051). A comparison with
    /// a document at its right keeps that.
    pub fn take_versions(&mut self, versions: ComparisonOfVersions, context: &mut Context<'_, Self>) {
        let ComparisonOfVersions { left, right } = versions;
        self.names = [name_of(&left.path, &left.version), name_of(&right.path, &right.version)];
        self.versions = [left.version, right.version];
        self.earlier_path = left.path;
        self.follow_paths(context);
        self.take_text(ComparedSide::Left, left.text, context);
        if !self.has_document() {
            self.take_text(ComparedSide::Right, right.text, context);
        }
    }

    /// Makes `words` what the tab is told in when its solution closes, for whoever opened it and opens it again from them
    /// ([`rustide_user_interface::ReturningTab`], COMPARE-016). The comparison adds where the user is in the text at the right.
    pub fn remember_as(&mut self, words: TabWords) {
        self.words = Some(words);
    }

    /// Puts `commit`, the short id of the commit that the right version is of, after the title (COMPARE-011).
    pub(crate) fn name_commit(&mut self, commit: &str) {
        let title = self.title.unguarded().clone();
        self.title = Guarded::new(format!("{title} ({commit})").into(), ReadingNeeds::of_closed_file());
        self.title_for_agents = Some(title);
    }

    /// Returns what is said about equal texts of which something that is not shown differs (COMPARE-061): their line endings, their encoding and white
    /// space that is ignored.
    pub fn message(&self, app: &App) -> Option<SharedString> {
        let hidden = self.lines_hidden_in_equal_texts(app)?;
        let (encoding, line_ending) = self.document.read(app).written_as()?;
        // An editor writes new lines in some way whatever its text has, which says nothing of a version.
        let line_ending = self.later.as_ref().and_then(EarlierSide::line_ending).unwrap_or(line_ending);
        let mut differences = self.earlier.differences_from((encoding, line_ending));
        if hidden > 0 {
            differences.push(HiddenDifference::of_white_space(hidden));
        }
        HiddenDifference::sentence(&differences).map(|what_differs| format!("The texts are the same. Only {what_differs}").into())
    }

    /// Returns how many lines of texts without any difference are equal only because white space at their ends is ignored, or `None` when the texts differ or
    /// that is not known.
    pub(crate) fn lines_hidden_in_equal_texts(&self, app: &App) -> Option<usize> {
        let is_right_missing = self.later.as_ref().is_some_and(EarlierSide::is_missing);
        let comparison = self.comparison(app).filter(|_| !is_right_missing && !self.is_comparing())?;
        (comparison.difference_count() == 0).then(|| comparison.hidden_line_count())
    }

    /// Returns which side has the keyboard: what commands act on (COMPARE-046).
    pub fn keyboard_side(&self) -> ComparedSide {
        self.keyboard.get()
    }

    /// Returns the editor of the side that has the keyboard, for a command that names no document (COMPARE-046).
    ///
    /// # Errors
    ///
    /// Returns that the earlier text is closed to the agent that wants this (COMPARE-105). The text at the right is the document, whose own rules hold wherever
    /// it is shown.
    pub(crate) fn side_in_use(&self, app: &App) -> Result<Entity<EditorView>, String> {
        if self.keyboard_side() == ComparedSide::Left {
            self.check_open_to_asker(app)?;
        }
        Ok(self.editor(self.keyboard_side()).clone())
    }

    /// Gives the keyboard to `side`. The focus follows when the tab is drawn.
    pub(crate) fn give_keyboard(&self, side: ComparedSide) {
        self.keyboard.set(side);
    }

    /// Returns how wide the tab was drawn last, in pixels.
    pub(crate) fn width(&self) -> Option<f32> {
        self.area.get().map(|area| f32::from(area.size.width) + self.overview.width())
    }

    /// Returns the document whose text is at the right.
    pub const fn document(&self) -> &Entity<EditorView> {
        &self.document
    }

    /// Returns whether the differences are still being looked for.
    pub const fn is_comparing(&self) -> bool {
        self.comparing.is_some() || self.whole.is_busy()
    }

    /// Returns how far each text is scrolled, in rows and columns, and its zoom in percent, the left one first.
    pub fn scrolled(&self, app: &App) -> [(f32, f32, Option<u16>); 2] {
        SIDES.map(|side| {
            let (top, left, zoom) = view_of(self.editor(side), app);
            (top, left, zoom.map(ZoomLevel::get))
        })
    }

    /// Returns the left text's part of the width that both have together.
    pub const fn left_share(&self) -> f32 {
        self.left_share
    }

    /// Brings everything up to date after the editor on `side` changed: its scrolling and zoom go to the other side, an edited text is compared anew, and the
    /// left rows stay beside the right ones.
    fn follow_editor(&mut self, side: ComparedSide, context: &mut Context<'_, Self>) {
        self.compare(context);
        self.follow_opened_lines(side, context);
        self.place_left_beside_right(context);
        self.scroll_together(side, context);
        self.follow_joined_selection(side, context);
        self.follow_caret_after_press(context);
        self.prepare_left_text(context);
        context.notify();
    }

    /// Takes in whether the document has unsaved changes. The document well hears of one that has, so that everything that asks about unsaved changes, saves or
    /// recovers them finds it there, also without a tab of its own (COMPARE-049, COMPARE-109).
    fn follow_document(&mut self, context: &mut Context<'_, Self>) {
        self.prepare_left_text(context);
        if !self.followed.are_of(&self.paths(context)) {
            // The document has another file since.
            self.follow_paths(context);
        }
        self.look_at_whole_versions(context);
        let document = self.document.read(context);
        let changes = DocumentChanges::of(document);
        if self.given_up.is_some() && self.given_up == document.model().map(EditorModel::version) {
            // The file is being read again, and nobody wants the text that is still there.
            return;
        }
        let was_given_up = self.given_up.take().is_some();
        if changes == self.changes && !was_given_up {
            return;
        }
        self.changes = changes;
        context.notify();
        if changes == DocumentChanges::Unsaved {
            let unsaved = self.document.clone();
            context.defer(move |app| keep_changed(&unsaved, app));
        }
    }

    /// Reads the file at the right again when it is one of those at `paths`, which changed on the disk, and has no text, so that whether the versions are the
    /// same is asked again (COMPARE-062). A document with a text takes the new one by itself.
    fn follow_file_without_text(&self, paths: &[PathBuf], context: &mut Context<'_, Self>) {
        let document = self.document.read(context);
        let is_changed = || paths.iter().any(|path| is_same_path(path, document.file_path()));
        if !self.has_document() || !document.is_not_showable() || !is_changed() {
            return;
        }
        let editor = self.document.clone();
        // This goes on with what is open, whoever has changed the file.
        context.defer(move |app| CommandDispatcher::run_for(app, CommandOrigin::Rustide, |load_app| editor.update(load_app, EditorView::load)));
    }

    /// Reads the file again when the document's tab closed and its changes were given up, because the comparison goes on showing the document. Between the
    /// lines of the document it goes with it, and when the document has another file (COMPARE-087).
    fn follow_tabs(&mut self, event: &DocumentWellEvent, context: &mut Context<'_, Self>) {
        if self.place == ComparisonPlace::BetweenLines {
            let (DocumentWellEvent::Closed(path) | DocumentWellEvent::PathChanged { to: path, .. }) = event else { return };
            if is_same_path(path, self.document.read(context).file_path()) {
                let host = self.document.clone();
                context.defer(move |app| host.update(app, EditorView::close_peeked_comparison));
            }
            return;
        }
        match event {
            DocumentWellEvent::ChangesDiscarded(path) if is_same_path(path, self.document.read(context).file_path()) => {
                self.comparing = None;
                self.given_up = self.document.read(context).model().map(EditorModel::version);
                self.document.update(context, EditorView::load);
            }
            DocumentWellEvent::ChangedOnDisk(paths) => self.follow_file_without_text(paths, context),
            DocumentWellEvent::ChangesDiscarded(_) | DocumentWellEvent::Activated(_) | DocumentWellEvent::Closed(_) | DocumentWellEvent::PathChanged { .. } => {
            }
        }
    }

    /// Looks for the differences between the texts as they are now, in the background, unless that is done or under way. What was looked for before is of no
    /// use any more. Until the result is there, the old differences stay, moved along with the edits (COMPARE-050).
    pub(crate) fn compare(&mut self, context: &mut Context<'_, Self>) {
        let [Some(left), Some(right)] = self.editors.each_ref().map(|editor| editor.read(context).model().map(EditorModel::snapshot)) else { return };
        let white_space = self.options.white_space;
        let versions = (left.version(), right.version(), white_space);
        // A document whose text was shown anew has no rows beside the other text yet.
        let has_rows = self.editor(ComparedSide::Right).read(context).model().is_some_and(|model| model.outlining().display_map().compared_rows().is_some());
        if self.compared == Some(versions) && (has_rows || self.comparing.is_some()) {
            return;
        }
        if let Some((_, is_stopped)) = self.comparing.take() {
            is_stopped.store(true, Ordering::Relaxed);
        }
        self.compared = Some(versions);
        self.forget_left_text(context);
        let is_stopped = Arc::new(AtomicBool::new(false));
        let stops = Arc::clone(&is_stopped);
        let found = context.background_spawn(async move { TextComparison::try_new(&left, &right, white_space, &stops) });
        let task = context.spawn(async move |view, task_context| {
            let Some(comparison) = found.await else { return };
            let shown = view.update(task_context, |this, update_context| this.show_differences(&comparison, versions, update_context));
            if let Err(error) = shown {
                tracing::debug!(%error, "a comparison closed before its texts were compared");
            }
        });
        self.comparing = Some((task, is_stopped));
    }

    /// Shows `comparison`, found for the texts at `versions`, on both sides together.
    fn show_differences(&mut self, comparison: &TextComparison, versions: ComparedVersions, context: &mut Context<'_, Self>) {
        if self.compared != Some(versions) {
            return;
        }
        self.comparing = None;
        let is_left_text_new = mem::take(&mut self.is_left_text_new);
        if is_left_text_new {
            // The new left text is at its start, and comes to where the right one is.
            self.seen = [(f32::NAN, f32::NAN, None); 2];
        }
        let is_untouched = SIDES.iter().all(|side| {
            let (top, left, _) = view_of(self.editor(*side), context);
            top <= 0.0 && left <= 0.0
        });
        let rows = ComparedRows::new(comparison.clone(), ComparedSide::Right).with_arrangement(self.mode.arrangement());
        // What was opened is known by the lines of the left text.
        let known = compared_rows(self.editor(ComparedSide::Right).read(context)).filter(|_| !is_left_text_new);
        let summary = self.summary_of(&rows, known);
        let rows = rows.with_summary(summary);
        self.editor(ComparedSide::Right).clone().update(context, |view, editor_context| view.place_beside(rows, editor_context));
        self.placed_beside = None;
        self.place_left_beside_right(context);
        self.scroll_together(ComparedSide::Right, context);
        let shows_first = mem::take(&mut self.shows_first_difference);
        if let Some(line) = self.line_to_go_to.take() {
            self.go_to_line(line, context);
        } else if let Some(line) = self.wanted_line.take() {
            self.show_change_at(line, context);
        } else if let Some(place) = self.returns_to.take() {
            self.editor(ComparedSide::Right).clone().update(context, |view, editor_context| view.return_to(place, editor_context));
            self.bring_together(ComparedSide::Right, context);
        } else if shows_first && is_untouched {
            self.show_difference_at_start(comparison, context);
            self.bring_together(self.keyboard_side(), context);
        }
        if is_left_text_new {
            if self.mode == ComparisonMode::Inline {
                // The caret of the text at the right was carried along all the time, also while it was in a removed line, which can be gone now.
                self.joined_selection = None;
                self.follow_joined_selection(ComparedSide::Right, context);
            }
            self.go_on(comparison, context);
        }
        self.mark_overview(context);
        self.prepare_left_text(context);
        context.notify();
    }

    /// Puts the caret in the first line of the first difference, in the right text, or in the left one when nothing was added there (COMPARE-014). In a file
    /// that was gone to backwards it is the last difference (COMPARE-041).
    fn show_difference_at_start(&self, comparison: &TextComparison, context: &mut Context<'_, Self>) {
        let index = match self.begins_going {
            StepDirection::Next => 0,
            StepDirection::Previous => comparison.difference_count().saturating_sub(1),
        };
        let Some(difference) = comparison.difference(index) else { return };
        let difference_shown = difference.clone();
        let (side, lines) =
            if difference.right_lines.is_empty() { (ComparedSide::Left, difference.left_lines) } else { (ComparedSide::Right, difference.right_lines) };
        let (side, line) = match self.mode.only_side() {
            Some(only) => (only, lines_on(&difference_shown, only).start.min(comparison.text(only).last_line())),
            None => (side, lines.start),
        };
        self.put_caret(side, TextPosition { line, ..TextPosition::default() }, PlaceToShow::CaretInMiddle, context);
    }

    /// Places the rows of the left text beside those of the right one, whose comparison has followed each edit, when these have changed.
    fn place_left_beside_right(&mut self, context: &mut Context<'_, Self>) {
        if self.is_left_text_new {
            return;
        }
        let right = self.editor(ComparedSide::Right).read(context).model();
        let Some((rows, hint_rows, gap, version)) = right.and_then(|model| {
            let display = model.outlining().display_map();
            Some((display.compared_rows()?.clone(), display.all_hint_rows(), display.gap(), model.version()))
        }) else {
            return;
        };
        let is_placed = self.placed_beside.as_ref().is_some_and(|(known, hints, room, summary)| {
            *known == version && Arc::ptr_eq(hints, &hint_rows) && *room == gap && summary.as_ref() == rows.summary()
        });
        if is_placed {
            return;
        }
        self.placed_beside = Some((version, Arc::clone(&hint_rows), gap, rows.summary().cloned()));
        let beside = rows.on_side(ComparedSide::Left).with_hints_beside(hint_rows).with_gap_beside(gap);
        self.editor(ComparedSide::Left).clone().update(context, |view, editor_context| view.place_beside(beside, editor_context));
    }

    /// Brings the other editor to the rows, the columns and the zoom of the one on `side`, when that has moved since both were brought together
    /// (COMPARE-042, COMPARE-044). While each side scrolls by itself, only the zoom goes along (COMPARE-043).
    fn scroll_together(&mut self, side: ComparedSide, context: &mut Context<'_, Self>) {
        // A text that is shown alone has rows of its own, which are not those of the other one.
        if self.is_left_text_new || self.mode.only_side().is_some() {
            return;
        }
        let moved = view_of(self.editor(side), context);
        let [seen_left, seen_right] = self.seen;
        let seen = match side {
            ComparedSide::Left => seen_left,
            ComparedSide::Right => seen_right,
        };
        if moved == seen {
            return;
        }
        let (top, left, zoom) = moved;
        // Each side scrolls by itself, unless both are to be brought together now.
        let (seen_top, _, seen_zoom) = seen;
        let is_apart = self.mode == ComparisonMode::SideBySide && !self.options.synchronizes_views && !seen_top.is_nan();
        if is_apart && zoom == seen_zoom {
            self.seen = SIDES.map(|each| view_of(self.editor(each), context));
            return;
        }
        self.editor(side.other()).clone().update(context, |view, editor_context| {
            if let Some(zoom) = zoom {
                view.take_zoom(zoom, editor_context);
            }
            if !is_apart {
                view.scroll_to(top, left);
            }
            editor_context.notify();
        });
        // The other one stops at the end of its text while the differences are not known, which is no scrolling of its own.
        self.seen = SIDES.map(|each| view_of(self.editor(each), context));
    }

    /// Brings the other editor to where the one on `side` is, whichever was moved last.
    pub(crate) fn bring_together(&mut self, side: ComparedSide, context: &mut Context<'_, Self>) {
        self.seen = [(f32::NAN, f32::NAN, None); 2];
        self.scroll_together(side, context);
    }

    /// Arranges the rows of both texts as the mode says, with or without the equal lines far from what differs.
    pub(crate) fn arrange_rows(&mut self, context: &mut Context<'_, Self>) {
        let right = self.editor(ComparedSide::Right).clone();
        if let Some(rows) = compared_rows(right.read(context)).cloned() {
            let summary = self.summary_of(&rows, Some(&rows));
            let arranged = rows.with_arrangement(self.mode.arrangement()).with_summary(summary);
            right.update(context, |view, editor_context| view.place_beside(arranged, editor_context));
        }
        self.placed_beside = None;
        self.place_left_beside_right(context);
    }

    /// Makes `position` the caret of the text on `side`, without scrolling to it.
    pub(crate) fn move_caret(&self, side: ComparedSide, position: TextPosition, context: &mut Context<'_, Self>) {
        self.editor(side).clone().update(context, |view, editor_context| {
            if let Ok(model) = view.model_mut() {
                model.set_selection(Selection::caret(model.snapshot().offset_of(position)));
            }
            editor_context.notify();
        });
    }

    /// Returns what of the two texts the mode shows, below their names.
    fn render_texts(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> [Div; 2] {
        let mode = self.drawn_mode(context);
        let shown = match mode {
            ComparisonMode::SideBySide => {
                let gap = div().flex_none().w(to_pixels(theme.metrics.splitter_width)).into_any_element();
                let names = self.beside(
                    self.render_name(ComparedSide::Left, theme, window, context),
                    gap,
                    self.render_name(ComparedSide::Right, theme, window, context),
                    theme,
                );
                let divider = Self::render_divider(theme, context);
                return [names, self.beside(self.render_text(ComparedSide::Left, context), divider, self.render_text(ComparedSide::Right, context), theme)];
            }
            ComparisonMode::LeftOnly => ComparedSide::Left,
            // The removed lines are drawn over the room for them in the editor of the right text.
            ComparisonMode::Inline | ComparisonMode::RightOnly => ComparedSide::Right,
        };
        [div().w_full().child(self.render_name(shown, theme, window, context)), div().w_full().child(self.render_text(shown, context))]
    }

    /// Gives the left text `share` of the width. How little each side can have depends on how wide they are drawn ([`Self::kept_share`]).
    fn move_divider(&mut self, share: f32, context: &mut Context<'_, Self>) {
        let theme = ActiveTheme::of(context);
        self.left_share = self.kept_share(share, &theme);
        context.notify();
    }

    /// Returns `share` changed so that each side keeps its least width where the texts are drawn, or half when there is no room for both (COMPARE-044).
    fn kept_share(&self, share: f32, theme: &Theme) -> f32 {
        let Some(room) = self.room(theme) else { return share };
        let least = theme.metrics.comparison_smallest_side_width.get() / room;
        if least >= 0.5 { 0.5 } else { share.clamp(least, 1.0 - least) }
    }

    /// Returns the width that both texts have together, once they were drawn.
    fn room(&self, theme: &Theme) -> Option<f32> {
        Some(f32::from(self.area.get()?.size.width) - theme.metrics.splitter_width.get()).filter(|room| *room > 0.0)
    }

    /// Takes a press on the line between the texts, which begins to drag it. A double click makes both equally wide again.
    fn press_divider(&mut self, event: &MouseDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        if event.click_count == 2 {
            self.drag = None;
            context.defer(|app| run_move(0.5, app));
            return;
        }
        let theme = ActiveTheme::of(context);
        let Some((area, room)) = self.area.get().zip(self.room(&theme)) else { return };
        self.drag = Some(event.position.x - area.origin.x - px(self.left_share * room));
        context.notify();
    }

    /// Returns the element that follows the pointer anywhere in the window while the line between the texts is dragged. Each step runs the command.
    fn render_drag(&self, context: &Context<'_, Self>) -> Option<AnyElement> {
        let grab = self.drag?;
        let (moved, released) = (context.entity(), context.entity());
        Some(pointer_capture(
            move |event, _, app| {
                let view = moved.read(app);
                let Some((area, room)) = view.area.get().zip(view.room(&ActiveTheme::of(app))) else { return };
                run_move(f32::from(event.position.x - grab - area.origin.x) / room, app);
            },
            move |_, _, app| {
                released.update(app, |view, release_context| {
                    view.drag = None;
                    release_context.notify();
                });
            },
        ))
    }

    /// Returns the line with the name of the text on `side`, or of both where one editor shows them (COMPARE-012), as wide as that text.
    fn render_name(&self, side: ComparedSide, theme: &Theme, window: &Window, app: &App) -> AnyElement {
        let [(_, left), (_, right)] = &self.names;
        let is_of_both = self.drawn_mode(app) == ComparisonMode::Inline;
        let (full_path, selector) = match side {
            _ if is_of_both => (format!("{left}\n{right}").into(), "comparison-name-right"),
            ComparedSide::Left => (left.clone(), "comparison-name-left"),
            ComparedSide::Right => (right.clone(), "comparison-name-right"),
        };
        let line = div()
            .id(selector)
            .debug_selector(move || selector.to_owned())
            .size_full()
            .px(to_pixels(theme.metrics.comparison_names_inset))
            .flex()
            .items_center()
            .gap(to_pixels(theme.metrics.comparison_names_inset));
        let named = if is_of_both {
            line.child(self.render_version(ComparedSide::Left, theme, window))
                .child(div().flex_none().child(self.word_between_names()))
                .child(self.render_version(ComparedSide::Right, theme, window))
        } else {
            line.child(self.render_version(side, theme, window))
        };
        named.tooltip(TooltipView::builder(full_path)).into_any_element()
    }

    /// Returns the icon of the file on `side`, its name in bold letters and its version (COMPARE-012).
    fn render_version(&self, side: ComparedSide, theme: &Theme, window: &Window) -> Div {
        let [(left_name, left_path), (right_name, right_path)] = &self.names;
        let (name, full_path, selector) = match side {
            ComparedSide::Left => (left_name, left_path, "comparison-name-icon-left"),
            ComparedSide::Right => (right_name, right_path, "comparison-name-icon-right"),
        };
        let path = Path::new(full_path.as_ref());
        let bold = HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() };
        let text = StyledText::new(name.clone()).with_highlights([(0..file_name(path).len().min(name.len()), bold)]);
        let picture = div().debug_selector(move || selector.to_owned()).flex_none().child(icon(file_icon(FileKind::of_path(path)), window));
        let gap = to_pixels(theme.metrics.comparison_name_icon_gap);
        div().flex().items_center().min_w_0().gap(gap).child(picture).child(div().min_w_0().truncate().child(text))
    }

    /// Returns `left` and `right` beside each other as wide as the texts, with `divider` between them.
    fn beside(&self, left: AnyElement, divider: AnyElement, right: AnyElement, theme: &Theme) -> Div {
        let share = self.kept_share(self.left_share, theme);
        let part = |content: AnyElement, grow: f32| {
            let mut placed = div().flex_basis(px(0.0)).min_w_0().h_full().overflow_hidden().child(content);
            placed.style().flex_grow = Some(grow);
            placed
        };
        div().flex().w_full().child(part(left, share)).child(divider).child(part(right, 1.0 - share))
    }

    /// Returns the editor of the text on `side`, which fills its place.
    fn render_text(&self, side: ComparedSide, context: &Context<'_, Self>) -> AnyElement {
        let selector = match side {
            ComparedSide::Left => "comparison-text-left",
            ComparedSide::Right => "comparison-text-right",
        };
        // A press on anything of a side, such as its find box, lets commands act on that side.
        let press = context.listener(move |this, _: &MouseDownEvent, _, press_context| {
            this.give_keyboard(side);
            press_context.notify();
        });
        let theme = ActiveTheme::of(context);
        let failure = self.failure_of(side, context).map(|reason| render_failure(reason, &theme));
        let in_its_place = failure.or_else(|| self.without_text(side, context).map(|version| version.render(side, &theme)));
        let shown = in_its_place.map_or_else(
            || self.editor(side).clone().into_any_element(),
            |told| {
                // The editor is not drawn, but it has the keyboard. A focus that nothing in the window holds would be given back for ever.
                let focus = self.editor(side).focus_handle(context);
                div().size_full().track_focus(&focus).child(told).into_any_element()
            },
        );
        div().debug_selector(move || selector.to_owned()).size_full().capture_any_mouse_down(press).child(shown).into_any_element()
    }

    /// Returns the line between the texts, which can be dragged (COMPARE-044).
    fn render_divider(theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        div()
            .id("comparison-divider")
            .debug_selector(|| "comparison-divider".to_owned())
            .flex_none()
            .w(to_pixels(theme.metrics.splitter_width))
            .h_full()
            .bg(to_color(theme.colors.tool_window_background))
            .occlude()
            .cursor_col_resize()
            .on_mouse_down(MouseButton::Left, context.listener(Self::press_divider))
            .into_any_element()
    }

    /// Returns `title` with a star while the document has unsaved changes (COMPARE-011) or looks so (RENAME-011).
    fn with_star(&self, title: SharedString) -> SharedString {
        if self.changes == DocumentChanges::None { title } else { format!("{title}*").into() }
    }

    /// Hands the focus on to the side with the keyboard, when the tab or the other side has it.
    fn hand_focus_on(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        let side = self.keyboard.get();
        if self.focus_handle.is_focused(window) || self.editor(side.other()).focus_handle(context).is_focused(window) {
            let handle = self.editor(side).focus_handle(context);
            window.defer(context, move |deferred_window, app| deferred_window.focus(&handle, app));
        }
    }
}

/// Registers the command that moves the line between two compared texts.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_comparisons(app: &mut App) -> Result<(), CommandError> {
    let command = Command::new(MOVE_COMPARISON_DIVIDER, "Move Comparison Divider")
        .with_parameters(MOVE_PARAMETERS)
        .with_agent_access(AgentAccess::Harmless)
        .with_result_note(AGENT_OPERATION_NOTE);
    enable_in_comparison(app, MOVE_COMPARISON_DIVIDER, |_, _| true);
    let check = |arguments: &CommandArguments, _: &App| wanted_share(arguments).map(drop);
    let run = after_look(shown_comparison, check, |arguments, run_app| {
        let comparison = active_comparison(run_app)?;
        let share = wanted_share(arguments)?;
        comparison.update(run_app, |view, context| view.move_divider(share, context));
        Ok(())
    });
    CommandDispatcher::register_maybe_starting(app, command, run)
}

/// Returns the share of the width that `arguments` give the left text.
///
/// # Errors
///
/// Returns that they give none.
fn wanted_share(arguments: &CommandArguments) -> Result<f32, String> {
    let text = arguments.get("share").ok_or_else(|| "The argument share is missing.".to_owned())?;
    let share = text.trim().parse::<f32>().ok().filter(|share| *share > 0.0 && *share < 1.0);
    share.ok_or_else(|| format!("The share of the left text is a number above 0 and below 1, such as 0.5, not \"{text}\"."))
}

/// Lets the command `id` act on the active comparison while `can_run` says so of it. Whoever may not read that comparison is told so before anything else is
/// looked at, and finds the command disabled whatever the comparison holds (COMPARE-105).
pub(crate) fn enable_in_comparison(app: &mut App, id: CommandId, can_run: impl Fn(&Entity<ComparisonDocument>, &App) -> bool + 'static) {
    let check = |checked_app: &App| active_comparison(checked_app).map_or(Ok(()), |comparison| comparison.read(checked_app).check_open_to_asker(checked_app));
    CommandDispatcher::set_run_check(app, id, Rc::new(check));
    let is_enabled =
        move |enabled_app: &App| check(enabled_app).is_ok() && active_comparison(enabled_app).is_ok_and(|comparison| can_run(&comparison, enabled_app));
    CommandDispatcher::set_enablement(app, id, Rc::new(is_enabled));
}

/// Returns the comparison in the active tab, also when the tab holds it beside something else ([`DocumentView::held_view`]), or the one between the lines of
/// the active document while that has the keyboard (COMPARE-100).
///
/// # Errors
///
/// Returns that there is none.
pub fn active_comparison(app: &App) -> Result<Entity<ComparisonDocument>, String> {
    let shown = active_document(app).and_then(|entry| match entry.main_view(app).downcast::<ComparisonDocument>() {
        Ok(comparison) => Some(comparison),
        Err(view) => view.downcast::<EditorView>().ok()?.read(app).comparison_with_keyboard(),
    });
    shown.ok_or_else(|| "The active tab shows no comparison.".to_owned())
}

/// Returns the comparison that [`active_comparison`] finds, for [`after_look`].
pub(crate) fn shown_comparison(app: &App) -> Option<Entity<ComparisonDocument>> {
    active_comparison(app).ok()
}

/// Runs the command that gives the left text `share` of the width, or as much of it as the command takes.
fn run_move(share: f32, app: &mut App) {
    let share = share.clamp(f32::EPSILON, 1.0 - f32::EPSILON);
    let outcome = CommandDispatcher::run(MOVE_COMPARISON_DIVIDER, &CommandArguments::default().with("share", share.to_string()), app);
    tracing::trace!(?outcome, "the line between two compared texts was dragged");
}

/// Returns an editor with `text`, that of a version in which the file was called `path`, or one that says why there is none.
fn open_version(path: &Path, text: Result<ReadyText, String>, role: ComparedRole, app: &mut App) -> Entity<EditorView> {
    match text {
        Ok(file) => EditorView::open_compared_text(path.to_path_buf(), file, role, app),
        Err(reason) => {
            let editor = EditorView::open_compared_text(path.to_path_buf(), empty_text().into(), role, app);
            editor.update(app, |view, context| view.finish_load(Err(reason), context));
            editor
        }
    }
}

/// Returns how far `editor` is scrolled, and its zoom once it has a text.
fn view_of(editor: &Entity<EditorView>, app: &App) -> SeenView {
    let view = editor.read(app);
    (view.scroll_top, view.scroll_left, view.model().map(EditorModel::zoom))
}

/// Returns the title of a comparison that has `right` at its right: with the names of both files when it is of two. No agent reads that one, because the title
/// is the same for all of them and one can have the folder of the file at `left` closed; `comparison.active` tells the names (COMPARE-011, COMPARE-105).
pub(crate) fn title_of(right: RightText, left: &Path, file: &Path) -> Guarded<SharedString> {
    match right {
        RightText::File | RightText::Version => Guarded::open(format!("Diff - {}", file_name(file)).into()),
        RightText::BesideOtherFile => Guarded::new(format!("Compare - {} vs. {}", file_name(left), file_name(file)).into(), ReadingNeeds::of_closed_file()),
    }
}

/// Returns the name of the file at `path` with `version`, if it has one, and the full path for the tooltip.
fn name_of(path: &Path, version: &VersionName) -> (SharedString, SharedString) {
    let version = version.shown();
    if version.is_empty() {
        return (file_name(path).into(), path.display().to_string().into());
    }
    (format!("{} ({version})", file_name(path)).into(), path.display().to_string().into())
}

/// Returns what `side` is called in the state.
pub(crate) const fn side_name(side: ComparedSide) -> &'static str {
    match side {
        ComparedSide::Left => "left",
        ComparedSide::Right => "right",
    }
}

/// Returns the name of the file at `path`.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

impl Render for ComparisonDocument {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.hand_focus_on(window, context);
        let theme = ActiveTheme::of(context);
        let area = Rc::clone(&self.area);
        self.open_wanted_options(window, context);
        let actions = self.area.get().and_then(|place| self.render_actions(place, &theme, context));
        let point = context.listener(|this, event: &MouseMoveEvent, _, move_context| this.point_at(Some(event.position), move_context));
        let leave = context.listener(|this, is_over: &bool, _, hover_context| {
            if !*is_over {
                this.point_at(None, hover_context);
            }
        });
        let [names, texts] = self.render_texts(&theme, window, context);
        let overview = self.render_overview(&theme, context);
        // The names are as wide as the texts, and nothing is above the margin.
        let beside_names = if overview.is_some() { to_pixels(theme.metrics.comparison_overview_width) } else { px(0.0) };
        let names = (self.place == ComparisonPlace::Tab).then(|| names.flex_none().h(to_pixels(theme.metrics.comparison_names_height)).pr(beside_names));
        div()
            .key_context(self.place.key_contexts())
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .child(self.render_upper_line(&theme, context))
            .children(self.render_message(&theme, context))
            .children(names)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .id("comparison-texts")
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .on_mouse_move(point)
                            .on_hover(leave)
                            .child(canvas(move |bounds, _, _| area.set(Some(bounds)), |_, (), _, _| {}).absolute().size_full())
                            .child(texts.h_full())
                            .children(actions),
                    )
                    .children(overview),
            )
            .children(self.render_drag(context))
            .children(self.render_overview_drag(context))
    }
}

impl fmt::Debug for ComparisonDocument {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ComparisonDocument").field("identifier", &self.identifier).finish_non_exhaustive()
    }
}

impl Focusable for ComparisonDocument {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl DocumentView for ComparisonDocument {
    fn title(&self) -> SharedString {
        // Saving and closing ask the document about its changes, so this only shows that there are some (COMPARE-011).
        let title = if self.is_of_two_files() {
            format!("Compare - {}", self.name(ComparedSide::Right)).into()
        } else {
            self.title_for_agents.clone().unwrap_or_else(|| self.title.unguarded().clone())
        };
        self.with_star(title)
    }

    fn guarded_title(&self) -> Option<Guarded<SharedString>> {
        (self.is_of_two_files() || self.title_for_agents.is_some()).then(|| self.title.clone().map(|title| self.with_star(title)))
    }

    fn tooltip(&self) -> SharedString {
        let [(left_name, left_path), (right_name, right_path)] = &self.names;
        format!("{left_name}: {left_path}\n{right_name}: {right_path}").into()
    }

    fn path(&self) -> &Path {
        &self.identifier
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn closes_with_solution(&self) -> bool {
        true
    }

    fn icon_name(&self) -> &'static str {
        "compare"
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn shows_unsaved_text(&self) -> bool {
        self.changes == DocumentChanges::Unsaved
    }

    fn save(&mut self, _: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn text_parts(&self, app: &App) -> Result<Vec<TextPart>, String> {
        // Searching a comparison stays closed to agents until it is decided what they may learn from it.
        if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            return Err(SEARCH_CLOSED_TO_AGENTS.to_owned());
        }
        let with_keyboard = self.keyboard_side();
        // In one editor the removed lines belong to the text at the right, which is the only one to search (COMPARE-053).
        let hidden = if self.mode == ComparisonMode::Inline { Some(ComparedSide::Left) } else { self.mode.only_side().map(ComparedSide::other) };
        let part = |side: ComparedSide| {
            let editor = self.editor(side);
            let changes = (side == ComparedSide::Right && self.has_document()).then(|| DocumentEntry::new(editor, app));
            let joined = if side == ComparedSide::Right { self.joined_text(app) } else { None };
            TextPart { name: side_name(side), surface: TextSurfaceHandle::new(editor), changes, joined }
        };
        Ok([with_keyboard, with_keyboard.other()].into_iter().filter(|side| Some(*side) != hidden).map(part).collect())
    }

    fn second_view(&self, app: &App) -> Option<SecondView> {
        let entry = self.has_document().then(|| DocumentEntry::new(self.editor(ComparedSide::Right), app))?;
        Some(SecondView { entry, has_keyboard: self.keyboard_side() == ComparedSide::Right })
    }

    fn shown_document(&self, app: &App) -> Option<DocumentEntry> {
        self.has_document().then(|| open_document(app, self.document.read(app).file_path()).unwrap_or_else(|| DocumentEntry::new(&self.document, app)))
    }

    fn state(&self, _: &App) -> Value {
        json!({ "kind": "comparison", "isComparing": self.is_comparing() })
    }

    fn words(&self, app: &App) -> Option<TabWords> {
        let place = self.returns_to.clone().or_else(|| self.editor(ComparedSide::Right).read(app).current_place());
        self.words.clone().map(|words| words.at_place(place))
    }

    fn put_place(&mut self, place: DocumentPlace, context: &mut Context<'_, Self>) {
        self.returns_to = Some(place);
        if self.compared.is_some() && self.comparing.is_none() {
            // The differences are known already, so nothing else would go there.
            self.compared = None;
            self.compare(context);
        }
    }

    fn set_visibility(&mut self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        for editor in &self.editors {
            editor.update(context, |view, editor_context| view.set_visibility(visibility, editor_context));
        }
        if visibility == DocumentVisibility::Shown {
            self.prepare_left_text(context);
        } else {
            self.forget_left_text(context);
        }
    }
}
