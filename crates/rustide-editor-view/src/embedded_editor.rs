//! Editors embedded between the lines of another editor: the editor decoration "embedded editor" (PEEK-018), which Peek Definition is built on.

use std::{
    fmt, mem,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AnyElement, App, BorrowAppContext as _, Context, Entity, EntityId, Global, InteractiveElement as _, IntoElement as _, MouseDownEvent, ParentElement as _,
    Styled as _, Subscription, WeakEntity, Window, div, px,
};
use rustide_editor::{DisplayRow, EditorModel, EditorSettings, Indentation, PreparedChange, RegionIndex, Selection};
use rustide_platform::{PathDestination, is_same_path};
use rustide_text::{Bias, ByteOffset, ComparedSide, EncodingDetection, LineIndex, TextSnapshot, TextVersion};
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{ActiveTheme, DocumentVisibility, FileAccess, SettingsRegistry, TextSurfaceFocus, drop_in_background, open_document, to_color};
use rustide_workspace::SourcePosition;

use crate::{
    EditorView, TextInTabEditing,
    coding_conventions::FollowedConventions,
    compared_editor::{ComparedRole, LoneText},
    editor_geometry::{EditorGeometry, RowSize, rows_to_hold, to_float},
    editor_view::{PlaceToShow, STRUCTURE_DELAY, TextSource},
    embedded_drag::EmbeddedEdges,
    embedded_part::EmbeddedPart,
    kept_view::KeptView,
    last_zoom::LAST_ZOOM,
    shared_language_document::SharedLanguageDocument,
    split_editor::SplitPane,
};

/// The word in the key context of the text of an embedded editor, beside the editor's own, so that a key can mean something else there.
pub(crate) const EMBEDDED_KEY_CONTEXT: &str = "EmbeddedEditor";

/// An editor that stands between the lines of another editor, its host: the editor decoration that a feature such as Peek Definition is built on (PEEK-018).
///
/// # The contract
///
/// A feature provides:
///
/// - the editor inside, which it makes with [`EditorView::open_embedded`] on the host, for a file and a place in it;
/// - the line of the host that the editor stands below, its height with the strip, and optionally a strip of its own above the editor, which it draws;
/// - the moment: it shows the editor with [`EditorView::embed`] and takes it away with [`EditorView::remove_embedded`]. One editor is embedded in a host at a
///   time: embedding another replaces the one that was there, which stays alive for as long as the feature keeps it, with its caret and scroll position.
///
/// It gets in return:
///
/// - room between the lines (PEEK-004): whole rows of the host, below the row that shows the line, which stay with the line while the text is edited and
///   outlining hides it, and which everything that draws rows moves around;
/// - the same editor as a document's on the file (PEEK-005), without navigation bar, zoom box, reference hints and change marks, on the background of embedded
///   editors, with the caret at the place and that line second from the top, and a bar beside the block that the place opens (PEEK-008);
/// - the text of the open document when the file is open in a tab, the host's included, followed at the cost of each change, and the file's text from the disk
///   otherwise; the language service sees one document per file throughout, and when a tab on the file opens or closes, the editor inside keeps what it has
///   beside its text: its carets and selections, its zoom, the lines in view and the regions that are collapsed (PEEK-006);
/// - a text that cannot be changed (PEEK-007);
/// - the keyboard (PEEK-013): the editor inside has it from the moment it is embedded, a click moves it, [`EditorView::set_keyboard_inside`] moves it for the
///   feature, and every editor command that names no document acts on the part that has it;
/// - one pane of a split host (PEEK-020 to PEEK-022): the editor inside shows in the pane that has the focus when it is embedded, and the other pane has the
///   room empty at those lines, because both panes show the same rows. The rows are those that the height takes at the zoom of the pane that shows the editor
///   inside, and the other pane draws them at its own zoom (SPLIT-022). The editor inside has the keyboard only while its pane has the focus. A feature that
///   embeds another editor in place of the one that is there gives that pane the focus first, with [`EditorView::focus_embedded_pane`], when the editor is to
///   stay in its pane. Splitting the host leaves the editor inside in the lower pane, and removing the split in the pane that stays;
/// - another height when it asks for one with [`EditorView::set_embedded_rows`], within limits that leave the editor inside a few rows and keep it no higher
///   than the host shows (PEEK-027). A feature that lets the user drag the bottom and the top edge says so with [`EditorView::set_embedded_resize`] after each
///   [`EditorView::embed`], and gets each step of a drag there, to run its command. The host scrolls with the top edge, whose place is the line below the
///   strip.
///
/// The room is shared with the decoration [`EmbeddedBox`](crate::EmbeddedBox): a box takes the place of the editor, and the other way round.
///
/// It may rely on this: nothing of the editor inside is drawn while its room is scrolled out of view, opening it reads no file on the user interface
/// thread, and typing in the host costs what it cost without it (PEEK-017). The file is read on behalf of whoever the [`FileAccess`] stands for that the
/// feature passes, so an embedded editor that an agent asked for shows no text of a file that the agent may not open (PEEK-016).
#[derive(Debug)]
pub struct EmbeddedEditor {
    /// The editor inside, made by [`EditorView::open_embedded`] on the host.
    pub editor: Entity<EditorView>,
    /// The line of the host that the editor stands below.
    pub line: LineIndex,
    /// How high the editor is with its strip, in pixels. The room is as many whole rows of the host as it takes to hold that.
    pub height: f32,
    /// The strip above the editor inside.
    pub strip: Option<EmbeddedStrip>,
}

/// Draws what is in the strip above an embedded editor, over its whole width. It is called while the host is drawn, so it reads nothing of the host.
pub type EmbeddedStripContent = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// The strip above an embedded editor, which the feature draws that embedded it.
#[derive(Clone)]
pub struct EmbeddedStrip {
    /// How high the strip is, in pixels.
    pub height: f32,
    /// Draws what is in the strip.
    pub render: EmbeddedStripContent,
}

impl fmt::Debug for EmbeddedStrip {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("EmbeddedStrip").field("height", &self.height).finish_non_exhaustive()
    }
}

/// The editor embedded in an editor, and for an embedded editor what it is embedded in.
#[derive(Default)]
pub(crate) struct Embedding {
    /// What an embedded editor is inside of; `None` for the editor of a document.
    inside: Option<InsideHost>,
    /// What is embedded in this editor.
    slot: Option<EmbeddedSlot>,
    /// The edges of the editor embedded in this one.
    pub(crate) edges: EmbeddedEdges,
}

/// What an embedded editor knows about where it is.
struct InsideHost {
    /// The editor it is embedded in; `None` for an editor of a comparison.
    host: Option<WeakEntity<EditorView>>,
    /// What it knows about the comparison that it is in; `None` for an editor in another editor.
    compared: Option<ComparedRole>,
    /// What the one may do who asked for it, on whose behalf the file is read.
    access: FileAccess,
    /// The place to show as soon as the text is there.
    place: Option<ShownPlace>,
    /// Where the block begins that the bar marks, in the text at a version (PEEK-008).
    marked_block: Option<(ByteOffset, TextVersion)>,
    /// The document whose text is shown in place of the file's.
    followed: Option<FollowedSource>,
}

/// The place that an editor is opened for, and how it is shown.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ShownPlace {
    /// With its line second from the top, below which its block is marked (PEEK-005, PEEK-008).
    SecondLine(SourcePosition),
    /// With so many UTF-16 code units selected, near the middle (GOTOALL-013).
    Middle(SourcePosition, u32),
}

/// The document whose text an embedded editor shows, or the embedded editor that read the file first.
struct FollowedSource {
    /// The editor of the document, or the embedded one.
    source: WeakEntity<EditorView>,
    /// The version of that text which the embedded editor shows.
    version: TextVersion,
    /// Whether it is a document, and not an embedded editor that read the file.
    is_document: bool,
    /// How many of the answers about the whole text that the editor had by then the embedded one has taken over (DIAG-012).
    taken_answers: u64,
    /// Follow the document's changes and its closing.
    _subscriptions: [Subscription; 2],
}

/// What is embedded in a host.
struct EmbeddedSlot {
    /// The editor or the box, and what its feature said about it.
    embedded: EmbeddedPart,
    /// Whether it has the keyboard, and not the host's own text.
    has_keyboard: bool,
    /// Whether the focus must go to the part that has the keyboard, with the next drawing.
    wants_focus: bool,
    /// Whether the focus must leave it with the next drawing, if it is still there: its pane lost the focus (PEEK-022).
    leaves: bool,
}

/// Where the room of what is embedded is drawn, from the top of the text area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RoomPlace {
    /// Where it begins.
    pub(crate) top: f32,
    /// How high it is.
    pub(crate) height: f32,
    /// Whether some of it is in view.
    pub(crate) is_in_view: bool,
}

/// What an embedded editor gets of the document whose text it shows, or of the embedded editor that read the file first.
pub(crate) struct FollowedText {
    /// The editor whose text it is.
    source: WeakEntity<EditorView>,
    /// Whether that is the editor of a document.
    is_document: bool,
    /// The document's text.
    snapshot: TextSnapshot,
    /// The conventions that the document follows, with what its file is written like.
    conventions: FollowedConventions,
    /// How the encoding of the file was found.
    detection: Option<EncodingDetection>,
    /// The document's settings.
    settings: EditorSettings,
    /// What the file was indented with when it was read (EDITOR-143).
    own_indentation: Option<Indentation>,
    /// Where the document's path was found to lead.
    destination: Option<PathDestination>,
    /// The language service's view of the document, to ask through.
    language_document: Option<SharedLanguageDocument>,
}

/// What an embedded editor has beside its text, kept while its text is put in place anew: the text of a document in place of the file's, or the other way
/// round (PEEK-006).
pub(crate) struct KeptPlace {
    /// The carets with their selections, and the zoom.
    view: KeptView,
    /// The regions of the text that goes, of which those that are collapsed stay collapsed.
    regions: RegionIndex,
    /// Whether outlining is on.
    shows_outlining: bool,
    /// Where the marked block begins.
    marked_block: Option<ByteOffset>,
}

/// Every embedded editor there is, so that a document which opens a file finds those that show it (PEEK-006).
#[derive(Default)]
struct EmbeddedEditors {
    /// The editors, with those that are gone until the list is next read.
    editors: Vec<WeakEntity<EditorView>>,
}

impl Global for EmbeddedEditors {}

impl Embedding {
    /// Returns what an editor has that is embedded in `host`, reads its file with `access` and shows `place`.
    fn inside(host: WeakEntity<EditorView>, access: FileAccess, place: SourcePosition) -> Self {
        Self {
            inside: Some(InsideHost {
                host: Some(host),
                compared: None,
                access,
                place: Some(ShownPlace::SecondLine(place)),
                marked_block: None,
                followed: None,
            }),
            ..Self::default()
        }
    }

    /// Returns what an editor has that shows a file beside other work, reads it with `access` and shows `place`.
    pub(crate) fn preview(access: FileAccess, place: ShownPlace) -> Self {
        Self { inside: Some(InsideHost { host: None, compared: None, access, place: Some(place), marked_block: None, followed: None }), ..Self::default() }
    }

    /// Lets the editor show `place` when it is asked next.
    pub(crate) fn set_place(&mut self, place: ShownPlace) {
        if let Some(inside) = self.inside.as_mut() {
            inside.place = Some(place);
        }
    }

    /// Returns what an editor of a comparison has that is there as `role` and reads its file with `access`.
    pub(crate) fn compared(role: ComparedRole, access: FileAccess) -> Self {
        Self { inside: Some(InsideHost { host: None, compared: Some(role), access, place: None, marked_block: None, followed: None }), ..Self::default() }
    }

    /// Returns whether this is an embedded editor or one of a comparison, and not the editor of a document.
    pub(crate) const fn is_inside(&self) -> bool {
        self.inside.is_some()
    }

    /// Returns whether this is an editor embedded in another editor, and not a preview, which stands in a view of its own (GOTOALL-013).
    pub(crate) fn is_in_editor(&self) -> bool {
        self.inside.as_ref().is_some_and(|inside| inside.host.is_some())
    }

    /// Returns whether this is an editor embedded in another editor, or a preview.
    pub(crate) fn is_peeked(&self) -> bool {
        self.inside.as_ref().is_some_and(|inside| inside.compared.is_none())
    }

    /// Returns whether this editor shows the text that a file would have after a change (QUICKACT-011).
    pub(crate) fn is_after_change(&self) -> bool {
        self.compared_role().is_some_and(|role| role.lone == Some(LoneText::AfterChange))
    }

    /// Returns whether this editor is drawn between the lines of another one: an embedded editor, or one of a comparison there. It then has no navigation bar,
    /// zoom box and reference hints of its own (PEEK-005, COMPARE-087).
    pub(crate) fn is_between_lines(&self) -> bool {
        self.is_peeked() || self.compared_role().is_some_and(|role| role.is_between_lines)
    }

    /// Returns what the editor knows about the comparison that it is in, if it is in one.
    pub(crate) fn compared_role(&self) -> Option<&ComparedRole> {
        self.inside.as_ref()?.compared.as_ref()
    }

    /// Returns what the editor knows about the comparison that it is in, to change it.
    pub(crate) fn compared_role_mut(&mut self) -> Option<&mut ComparedRole> {
        self.inside.as_mut()?.compared.as_mut()
    }

    /// Returns the editor whose text this one shows, while there is one.
    pub(crate) fn followed_editor(&self) -> Option<Entity<EditorView>> {
        self.inside.as_ref()?.followed.as_ref()?.source.upgrade()
    }

    /// Returns how high the editor embedded in this one is with its strip, in pixels.
    pub(crate) fn height(&self) -> Option<f32> {
        self.slot.as_ref().map(|slot| slot.embedded.height())
    }

    /// Returns what the one may do who asked for an embedded editor.
    pub(crate) fn access(&self) -> Option<&FileAccess> {
        self.inside.as_ref().map(|inside| &inside.access)
    }

    /// Returns the editor that an embedded editor is in, while there is one.
    pub(crate) fn host(&self) -> Option<Entity<EditorView>> {
        self.inside.as_ref()?.host.as_ref()?.upgrade()
    }

    /// Checks that the text can be changed, which the text of an embedded editor and the left text of a comparison cannot (PEEK-007, COMPARE-048).
    ///
    /// # Errors
    ///
    /// Returns what the status bar says about such an editor on the file at `path`.
    pub(crate) fn check_writable(&self, path: &Path) -> Result<(), String> {
        let Some(inside) = &self.inside else { return Ok(()) };
        let side = inside.compared.as_ref().map(|role| role.side);
        let lone = inside.compared.as_ref().and_then(|role| role.lone);
        if side == Some(ComparedSide::Right) || lone == Some(LoneText::PartOfTab(TextInTabEditing::Allowed)) {
            return Ok(());
        }
        let file = path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned());
        Err(match side {
            Some(_) if lone == Some(LoneText::PartOfTab(TextInTabEditing::ReadOnly)) => {
                format!("This part of the tab only shows a version of {file}. It cannot be edited here.")
            }
            Some(_) if lone == Some(LoneText::BesideNotes) => {
                format!("This tab shows {file} read-only, with notes beside its lines. Open the file to edit it.")
            }
            Some(_) if lone == Some(LoneText::AfterChange) => {
                format!("This shows {file} as it would be after the change. It cannot be edited here.")
            }
            Some(_) => format!("This is an earlier version of {file}, which cannot be changed. Edit the text at the right."),
            None if inside.host.is_none() => format!("The preview shows {file} read-only. Go to the file to edit it."),
            None => format!("The peek view shows {file} read-only. Promote it to a document to edit it."),
        })
    }

    /// Returns whether an embedded editor shows the text of an open document, and not that of its file.
    pub(crate) fn follows_document(&self) -> bool {
        self.inside.as_ref().and_then(|inside| inside.followed.as_ref()).is_some_and(|followed| followed.is_document)
    }
}

impl KeptPlace {
    /// Puts everything into `model`, which holds the text anew, at the same places of that text as far as it reaches: a region stays collapsed when the
    /// text has it there, so the rows are what they were and the view shows the lines that it showed. Returns where the marked block begins.
    pub(crate) fn put(&self, model: &mut EditorModel) -> Option<(ByteOffset, TextVersion)> {
        self.view.put_into(model);
        model.collapse_as_in(&self.regions);
        if self.shows_outlining {
            model.start_outlining();
        } else {
            model.stop_outlining();
        }
        let snapshot = model.snapshot();
        self.marked_block.map(|offset| (snapshot.floor_to_character(offset), snapshot.version()))
    }
}

impl EditorView {
    /// Opens the file at `path` in an editor to embed in this one, with [`Self::embed`]. Its caret goes to `place` and that line is the second from the top,
    /// as soon as the text is there. The file is read with `access`, in the background; when a document has it open, that document's text is shown.
    pub fn open_embedded(&mut self, path: PathBuf, place: SourcePosition, access: FileAccess, context: &mut Context<'_, Self>) -> Entity<Self> {
        let host = context.weak_entity();
        let text = if is_same_path(&path, self.file_path()) {
            self.text_to_follow(host.clone())
        } else {
            editor_with_file(&path, context.entity_id(), context).and_then(|source| {
                let followed = source.downgrade();
                source.update(context, |view, _| view.text_to_follow(followed))
            })
        };
        let editor = Self::open_as(
            path,
            Embedding::inside(host, access, place),
            text.map_or(TextSource::File, |followed| TextSource::Followed(Box::new(followed))),
            context,
        );
        Self::register_embedded(&editor, context);
        editor
    }

    /// Lets `editor` be found by a document that opens its file.
    pub(crate) fn register_embedded(editor: &Entity<Self>, app: &mut App) {
        app.default_global::<EmbeddedEditors>().editors.push(editor.downgrade());
    }

    /// Returns the editors on the screen in which the text of the document's editor `document` is changed too, as a comparison has one.
    pub(crate) fn shown_second_views_of(document: EntityId, app: &App) -> Vec<Entity<Self>> {
        let Some(embedded) = app.try_global::<EmbeddedEditors>() else { return Vec::new() };
        let is_one = |view: &Self| {
            let is_shown = view.visibility() == DocumentVisibility::Shown && view.changes_document();
            is_shown && view.embedding.followed_editor().is_some_and(|followed| followed.entity_id() == document)
        };
        embedded.editors.iter().filter_map(WeakEntity::upgrade).filter(|editor| is_one(editor.read(app))).collect()
    }

    /// Shows `embedded` below its line, in place of the editor that was embedded before, gives it the keyboard, and scrolls no further than it takes to show
    /// the line and the editor. In a split editor it shows in the pane that has the focus (PEEK-020).
    ///
    /// # Errors
    ///
    /// Returns why nothing was embedded: the text of this editor is not open, or a box has to stay ([`crate::EmbeddedBox::finish`]).
    pub fn embed(&mut self, embedded: EmbeddedEditor, context: &mut Context<'_, Self>) -> Result<(), String> {
        let line = embedded.line;
        self.embed_part(EmbeddedPart::Editor(embedded), line, context)
    }

    /// Shows `embedded` below `line`, in place of what was embedded before, as [`Self::embed`] and [`Self::embed_box`] say.
    ///
    /// # Errors
    ///
    /// Returns why nothing was embedded: the text of this editor is not open, or a box has to stay. Everything is as it was then.
    pub(crate) fn embed_part(&mut self, embedded: EmbeddedPart, line: LineIndex, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.compared_side() == Some(ComparedSide::Left) {
            return Err("Nothing can be shown between the lines of an earlier text.".to_owned());
        }
        let metrics = ActiveTheme::of(context).metrics;
        let visibility = self.visibility();
        self.model_mut()?;
        if let Some(finish) = self.embedded_box().and_then(|known| known.finish.clone()) {
            finish(context)?;
        }
        let model = self.model_mut()?;
        let below = line.min(model.snapshot().last_line());
        model.set_row_gap(Some((below, rows_to_hold(embedded.height(), &metrics, RowSize::of(model)))));
        if let Some(before) = self.embedding.slot.take() {
            let editors = (before.embedded.as_editor(), embedded.as_editor());
            if !matches!(editors, (Some(known), Some(new)) if known.editor == new.editor) {
                before.embedded.set_visibility(DocumentVisibility::Hidden, context);
            }
        }
        embedded.set_visibility(visibility, context);
        self.embedding.slot = Some(EmbeddedSlot { embedded, has_keyboard: true, wants_focus: true, leaves: false });
        self.embedding.edges = EmbeddedEdges::default();
        self.show_embedded_in_focused_pane();
        self.reveal_embedded();
        context.notify();
        Ok(())
    }

    /// Puts what is embedded below `line`, with the room that its height takes, and leaves everything else as it is.
    ///
    /// # Errors
    ///
    /// Returns that the text of this editor is not open.
    pub(crate) fn move_embedded(&mut self, line: LineIndex, metrics: &ThemeMetrics) -> Result<(), String> {
        let size = self.row_size_of_embedded_pane();
        let height = self.embedding.height();
        let model = self.model_mut()?;
        let below = line.min(model.snapshot().last_line());
        if let Some((height, size)) = height.zip(size) {
            model.set_row_gap(Some((below, rows_to_hold(height, metrics, size))));
        }
        self.follow_rows();
        self.settle_other_pane();
        Ok(())
    }

    /// Takes the embedded editor away and returns it. The rows get their places back, and the keyboard returns to this editor's text when the editor inside
    /// had it.
    pub fn remove_embedded(&mut self, context: &mut Context<'_, Self>) -> Option<EmbeddedEditor> {
        self.embedded()?;
        match self.remove_part(context)? {
            EmbeddedPart::Editor(embedded) => Some(embedded),
            EmbeddedPart::Box(_) => None,
        }
    }

    /// Takes away what is embedded and returns it, as [`Self::remove_embedded`] and [`Self::remove_embedded_box`] say.
    pub(crate) fn remove_part(&mut self, context: &mut Context<'_, Self>) -> Option<EmbeddedPart> {
        let slot = self.embedding.slot.take()?;
        self.embedding.edges = EmbeddedEdges::default();
        if let Ok(model) = self.model_mut() {
            model.set_row_gap(None);
        }
        self.follow_rows();
        self.settle_other_pane();
        if slot.has_keyboard {
            self.wanted_focus = Some(TextSurfaceFocus::Text);
        }
        slot.embedded.set_visibility(DocumentVisibility::Hidden, context);
        context.notify();
        Some(slot.embedded)
    }

    /// Returns the editor embedded in this one.
    pub fn embedded(&self) -> Option<&EmbeddedEditor> {
        self.embedded_part()?.as_editor()
    }

    /// Returns what is embedded in this editor.
    pub(crate) fn embedded_part(&self) -> Option<&EmbeddedPart> {
        self.embedding.slot.as_ref().map(|slot| &slot.embedded)
    }

    /// Returns what is embedded in this editor, to change what its feature said about it.
    pub(crate) fn embedded_part_mut(&mut self) -> Option<&mut EmbeddedPart> {
        self.embedding.slot.as_mut().map(|slot| &mut slot.embedded)
    }

    /// Returns the line that the embedded editor or box stands below now, and how many rows of this editor it takes.
    pub fn embedded_place(&self) -> Option<(LineIndex, usize)> {
        self.embedding.slot.as_ref()?;
        self.model()?.row_gap()
    }

    /// Returns whether the embedded editor or box has the keyboard, and not this editor's own text.
    pub fn has_keyboard_inside(&self) -> bool {
        self.embedding.slot.as_ref().is_some_and(|slot| slot.has_keyboard)
    }

    /// Gives the keyboard to the embedded editor or box, or back to this editor's own text. The focus follows with the next drawing. In a split editor the pane
    /// of the embedded editor gets the focus with it (PEEK-022).
    pub fn set_keyboard_inside(&mut self, is_inside: bool, context: &mut Context<'_, Self>) {
        if is_inside {
            self.focus_embedded_pane(context);
        }
        let Some(slot) = self.embedding.slot.as_mut() else { return };
        slot.has_keyboard = is_inside;
        slot.wants_focus = true;
        context.notify();
    }

    /// Gives the pane of a split editor that shows the embedded editor the focus (PEEK-022). Nothing changes without an embedded editor, in an editor of
    /// one pane, and when that pane has the focus.
    pub fn focus_embedded_pane(&mut self, context: &mut Context<'_, Self>) {
        if let Some(pane) = self.embedded_pane().filter(|_| self.embedding.slot.is_some()) {
            self.focus_pane(pane, context);
        }
    }

    /// Takes the keyboard from the embedded editor, whose pane lost the focus. The focus leaves it with the next drawing (PEEK-022).
    pub(crate) fn leave_embedded(&mut self) {
        if let Some(slot) = self.embedding.slot.as_mut().filter(|slot| slot.has_keyboard) {
            slot.has_keyboard = false;
            slot.leaves = true;
        }
    }

    /// Returns the first and the last line of the block that the bar of an embedded editor marks: from the line of its place to the last line of the block
    /// which that line opens (PEEK-008).
    pub fn marked_block_lines(&self) -> Option<(LineIndex, LineIndex)> {
        let (offset, version) = self.embedding.inside.as_ref()?.marked_block?;
        let model = self.model()?;
        let snapshot = model.snapshot();
        let first = snapshot.line_of(model.map_offset(offset, version, Bias::Right).ok()?);
        let last = model.outlining().region_at_header(first, &snapshot).map_or(first, |region| region.close_line(&snapshot));
        Some((first, last.max(first)))
    }

    /// Returns whether this embedded editor shows the text of an open document, and not that of its file.
    pub fn follows_document(&self) -> bool {
        self.embedding.follows_document()
    }

    /// Tells the host of an embedded editor that the editor inside has the keyboard, a comparison which of its texts has it, and an editor of a document that
    /// its own text has it.
    pub(crate) fn take_keyboard(&mut self, context: &mut Context<'_, Self>) {
        if let Some(role) = self.embedding.compared_role() {
            role.keyboard.set(role.side);
            context.notify();
            return;
        }
        match self.embedding.host() {
            Some(host) => host.update(context, |view, host_context| view.set_keyboard_inside(true, host_context)),
            None => self.set_keyboard_inside(false, context),
        }
    }

    /// Returns what an embedded editor needs to show this document's text, or `None` while the text is not open.
    pub(crate) fn text_to_follow(&mut self, source: WeakEntity<Self>) -> Option<FollowedText> {
        let language_document = self.language_document_to_follow();
        let model = self.model()?;
        Some(FollowedText {
            source,
            is_document: !self.embedding.is_inside(),
            snapshot: model.snapshot(),
            conventions: self.conventions,
            detection: self.detection,
            settings: *model.settings(),
            own_indentation: self.own_indentation,
            destination: self.path_destination().cloned(),
            language_document,
        })
    }

    /// Returns what an embedded editor that has a text has beside it, for the text that is put in place of it: everything that the model of the text holds
    /// for the view, which is taken out of that model. How far the view is scrolled is the view's own and stays as it is. The coloring by syntax starts
    /// anew then, since it knows the old text.
    pub(crate) fn place_to_keep(&mut self, context: &mut Context<'_, Self>) -> Option<KeptPlace> {
        let marked = self.embedding.inside.as_ref()?.marked_block;
        let model = self.model_mut().ok()?;
        let marked_block = marked.and_then(|(offset, version)| model.map_offset(offset, version, Bias::Right).ok());
        let mut view = KeptView::at_start(model.version(), model.zoom());
        view.exchange_with(model);
        let kept = KeptPlace { view, regions: model.outlining().regions().clone(), shows_outlining: model.settings().should_show_outlining, marked_block };
        self.restart_classification(context);
        Some(kept)
    }

    /// Takes over where the marked block begins in the text that was put in place.
    pub(crate) fn set_marked_block(&mut self, marked_block: Option<(ByteOffset, TextVersion)>) {
        if let Some(inside) = self.embedding.inside.as_mut() {
            inside.marked_block = marked_block;
        }
    }

    /// Shows the text of the document that `text` is of, in place of the file's, and follows it from now on (PEEK-006). The one who asked for this editor
    /// must be allowed to see the file; otherwise the editor says why not.
    pub(crate) fn follow(&mut self, text: FollowedText, context: &mut Context<'_, Self>) {
        self.stop_loading();
        self.detection = text.detection;
        self.own_indentation = text.own_indentation;
        let refusal = self.embedding.access().and_then(|access| access.check(self.file_path(), text.destination.as_ref()).err());
        let subscriptions = text.source.upgrade().map(|source| {
            [
                context.observe(&source, |this, changed, observe_context| {
                    this.follow_source_change(&changed, observe_context);
                    this.take_over_answers(&changed, observe_context);
                }),
                context.observe_release(&source, |this, _, release_context| this.read_file_again(release_context)),
            ]
        });
        let (Some(subscriptions), None) = (subscriptions, &refusal) else {
            self.set_followed(None);
            self.set_path_destination(text.destination, refusal.is_some());
            match refusal {
                Some(message) => self.show_opened_text(Err(message), None, context),
                None => self.load(context),
            }
            return;
        };
        let kept = self.place_to_keep(context);
        let mut model = EditorModel::of_snapshot(text.snapshot.clone(), text.conventions.own().1, text.settings);
        self.conventions = text.conventions;
        if self.compared_side().is_some() {
            model.set_zoom(SettingsRegistry::get(context, &LAST_ZOOM));
        }
        let marked_block = kept.and_then(|place| place.put(&mut model));
        self.set_marked_block(marked_block);
        self.set_followed(Some(FollowedSource {
            source: text.source.clone(),
            version: text.snapshot.version(),
            is_document: text.is_document,
            taken_answers: 0,
            _subscriptions: subscriptions,
        }));
        self.set_path_destination(text.destination, false);
        let can_edit = self.changes_document();
        let language_document = text.language_document.map(|document| if can_edit { document.for_editing() } else { document });
        self.show_opened_text(Ok((model, text.conventions.own().0)), language_document, context);
        // The document may be the one that opens this editor right now, and can be read when that is done.
        let view = context.weak_entity();
        context.defer(move |app| {
            if let Some((editor, source)) = view.upgrade().zip(text.source.upgrade()) {
                editor.update(app, |this, answers_context| this.take_over_answers(&source, answers_context));
            }
        });
    }

    /// Takes over which document's text this embedded editor shows.
    fn set_followed(&mut self, followed: Option<FollowedSource>) {
        if let Some(inside) = self.embedding.inside.as_mut() {
            inside.followed = followed;
        }
    }

    /// Reads the file again when the document closes whose text this embedded editor showed (PEEK-006).
    fn read_file_again(&mut self, context: &mut Context<'_, Self>) {
        self.set_followed(None);
        self.close_language_document();
        self.load(context);
    }

    /// Brings the text up to that of the document `source`, edit by edit and at the cost of those edits, so that the caret, the marked block and the line
    /// at the top of the view stay at their text wherever a change edits the document, in one place or in many (PEEK-006, PEEK-008, PEEK-017). Nothing of
    /// it is kept as a step to undo, since this text is never edited by itself (PEEK-007). When the edits are not known, the whole text is taken over anew.
    pub(crate) fn follow_source_change(&mut self, source: &Entity<Self>, context: &mut Context<'_, Self>) {
        self.follow_change_of_source(source, None, context);
    }

    /// Does what [`Self::follow_source_change`] does. When the document has just taken over a change that was worked out for this text too, `prepared` is that,
    /// and is put in place without looking at its edits again.
    pub(crate) fn follow_change_of_source(&mut self, source: &Entity<Self>, prepared: Option<PreparedChange>, context: &mut Context<'_, Self>) {
        let Some(known) = self.embedding.inside.as_ref().and_then(|inside| inside.followed.as_ref()).map(|followed| followed.version) else { return };
        // The document says that it changed whenever anything of it did; mostly its text is the same.
        let newer = source.read(context).model().filter(|model| model.version() != known).map(EditorModel::version);
        let Some(version) = newer else { return };
        let prepared = prepared.filter(|change| self.model().is_some_and(|model| model.takes(change)));
        let edits = if prepared.is_some() { Some(Vec::new()) } else { source.read(context).model().and_then(|model| model.edits_since(known).ok()) };
        let Some(edits) = edits else { return self.follow_anew(source, context) };
        let top = self.top_line_place();
        let before = self.model().map(EditorModel::version);
        if let Some(change) = prepared {
            match self.model_mut().and_then(|model| model.follow_change(change).map_err(|error| error.to_string())) {
                Ok(left) => drop_in_background(left, context),
                Err(_) => return self.follow_anew(source, context),
            }
        } else if !edits.is_empty() {
            let followed = self.model_mut().and_then(|model| model.follow_edits(edits).map_err(|error| error.to_string()));
            if followed.is_err() {
                return self.follow_anew(source, context);
            }
        }
        if let Some(followed) = self.embedding.inside.as_mut().and_then(|inside| inside.followed.as_mut()) {
            followed.version = version;
        }
        self.follow_text_change(before, top, context);
        self.show_place_of_step(source, version, context);
    }

    /// Takes over the unnecessary code and the diagnostics that the document `source` was told, when there was an answer since the last time (DIAG-012).
    fn take_over_answers(&mut self, source: &Entity<Self>, context: &mut Context<'_, Self>) {
        let Some(followed) = self.embedding.inside.as_mut().and_then(|inside| inside.followed.as_mut()) else { return };
        let owner = source.read(context);
        let Some(told) = owner.model().filter(|model| model.version() == followed.version && owner.whole_text_answers != followed.taken_answers) else {
            return;
        };
        followed.taken_answers = owner.whole_text_answers;
        let (unnecessary_code, diagnostics) = (told.unnecessary_code().to_vec(), told.diagnostics().cloned());
        let Ok(model) = self.model_mut() else { return };
        let version = model.version();
        model.set_unnecessary_code(unnecessary_code, version);
        if let Some(found) = diagnostics {
            model.set_diagnostics(found, version);
        }
        self.follow_diagnostics_in_box(context);
        context.notify();
    }

    /// Returns whether this editor has taken over the text that the document `source` has now.
    pub(crate) fn has_text_of(&self, source: &Entity<Self>, app: &App) -> bool {
        let followed = self.embedding.inside.as_ref().and_then(|inside| inside.followed.as_ref());
        followed.is_some_and(|followed| source.read(app).model().is_some_and(|model| model.version() == followed.version))
    }

    /// Lets the editor whose text this one shows ask about the whole text with `follow`, when this one is on screen and has its colors, and returns whether
    /// there is such an editor. The answer comes with a change of that editor (DIAG-012, SYNTAX-087).
    pub(crate) fn let_owner_ask(&mut self, follow: fn(&mut Self, &mut Context<'_, Self>), context: &mut Context<'_, Self>) -> bool {
        let is_waiting = self.visibility() == DocumentVisibility::Shown && self.has_colors_in_view();
        if !self.wait_for_owner(is_waiting) {
            return false;
        }
        let source = self.embedding.inside.as_ref().and_then(|inside| inside.followed.as_ref()).map(|followed| followed.source.clone());
        if let Some(source) = source.filter(|_| is_waiting) {
            // That editor may be the one that is changing this one right now.
            context.defer(move |app| {
                if let Err(error) = source.update(app, follow) {
                    tracing::debug!(%error, "a document closed before it was asked about for a peek view");
                }
            });
        }
        true
    }

    /// Takes the whole text of the document `source` over anew.
    fn follow_anew(&mut self, source: &Entity<Self>, context: &mut Context<'_, Self>) {
        let followed = source.downgrade();
        match source.update(context, |view, _| view.text_to_follow(followed)) {
            Some(text) => self.follow(text, context),
            None => self.read_file_again(context),
        }
    }

    /// Returns where the line at the top of the view begins, at which version of the text, and how far below the top of the view its row is.
    fn top_line_place(&self) -> Option<(ByteOffset, TextVersion, f32)> {
        let model = self.model()?;
        let row = self.row_at_top();
        let line = model.outlining().display_map().line_of_row(row);
        Some((model.snapshot().line_start(line)?, model.version(), self.offset_of_row(row) - self.scroll_top))
    }

    /// Brings everything up to date that follows the text, after it was brought up to the followed document's from the version `before`, with the line of
    /// `top` where it was.
    fn follow_text_change(&mut self, before: Option<TextVersion>, top: Option<(ByteOffset, TextVersion, f32)>, context: &mut Context<'_, Self>) {
        if self.model().map(EditorModel::version) != before {
            self.marked = None;
            self.schedule_structure(STRUCTURE_DELAY, context);
            self.schedule_classification(context);
        }
        self.follow_rows();
        let kept_line = top.and_then(|(offset, version, below_top)| {
            let model = self.model()?;
            Some((model.snapshot().line_of(model.map_offset(offset, version, Bias::Right).ok()?), below_top))
        });
        if let Some((line, below_top)) = kept_line {
            self.keep_line_at(line, below_top);
        }
        if self.visibility() == DocumentVisibility::Shown {
            self.refresh_semantics(context);
        }
        context.notify();
    }

    /// Shows the text of the document or embedded editor that has this embedded editor's file open, if there is one, and returns whether it does (PEEK-006).
    /// The editor of a document never follows another.
    pub(crate) fn follow_open_text(&mut self, context: &mut Context<'_, Self>) -> bool {
        if !self.embedding.is_inside() || self.shows_version() {
            return false;
        }
        let Some(source) = editor_with_file(self.file_path(), context.entity_id(), context) else { return false };
        let followed = source.downgrade();
        let Some(text) = source.update(context, |view, _| view.text_to_follow(followed)) else { return false };
        self.follow(text, context);
        true
    }

    /// Lets the embedded editors that show this document's file close what the language service has open for them, before the document opens the file
    /// there itself (PEEK-006).
    pub(crate) fn take_file_from_embedded(&self, context: &mut Context<'_, Self>) {
        if self.embedding.is_inside() {
            return;
        }
        for editor in embedded_on(self.file_path(), context) {
            editor.update(context, |view, _| view.close_language_document());
        }
    }

    /// Lets the embedded editors that show the file at `old_path` read it again, because this document is that of another file now (FILECMD-049).
    pub(crate) fn release_embedded_on(old_path: &Path, context: &mut Context<'_, Self>) {
        for editor in embedded_on(old_path, context) {
            editor.update(context, Self::read_file_again);
        }
    }

    /// Lets the embedded editors that show this document's file show the document's text from now on (PEEK-006). When the document has none, they read the
    /// file again.
    pub(crate) fn give_text_to_embedded(&mut self, context: &mut Context<'_, Self>) {
        if self.embedding.is_inside() {
            return;
        }
        let source = context.weak_entity();
        for editor in embedded_on(self.file_path(), context) {
            let text = self.text_to_follow(source.clone());
            editor.update(context, |view, view_context| match text {
                Some(text) => view.follow(text, view_context),
                None => view.load(view_context),
            });
        }
    }

    /// Puts the caret of an embedded editor at the place it was opened for, once, with that line second from the top, and marks the block there (PEEK-005,
    /// PEEK-008). A preview has the name there selected, near the middle (GOTOALL-013). A place past the end of the text is in the last line.
    pub(crate) fn show_embedded_place(&mut self) {
        if self.model().is_none() {
            return;
        }
        let Some(shown) = self.embedding.inside.as_mut().and_then(|inside| inside.place.take()) else { return };
        let (ShownPlace::SecondLine(place) | ShownPlace::Middle(place, _)) = shown;
        let Ok(model) = self.model_mut() else { return };
        let snapshot = model.snapshot();
        let index = |number: u32| usize::try_from(number).unwrap_or(usize::MAX).saturating_sub(1);
        let line = LineIndex::new(index(place.line)).min(snapshot.last_line());
        let line_text = snapshot.line_text(line).unwrap_or_default();
        let column = place.column.map_or(0, index);
        let offset_at = |unit: usize| {
            let in_line = TextSnapshot::new(&line_text, TextVersion::default()).offset_of_utf16(unit);
            ByteOffset::new(snapshot.line_start(line).unwrap_or_default().get().saturating_add(in_line.get())).min(snapshot.length())
        };
        let offset = offset_at(column);
        if let ShownPlace::Middle(_, length) = shown {
            model.set_selection(Selection::new(offset, offset_at(column.saturating_add(usize::try_from(length).unwrap_or(usize::MAX)))));
            self.show_place(PlaceToShow::CaretAlwaysInMiddle);
            return;
        }
        model.set_selection(Selection::new(offset, offset));
        let version = model.version();
        let row = model.outlining().display_map().row_of_line(line);
        self.set_marked_block(Some((offset, version)));
        self.scroll_to(self.offset_of_row(DisplayRow::new(row.get().saturating_sub(1))), 0.0);
    }

    /// Shows or hides the embedded editor with this one, so that it asks the language service only while it is on screen.
    pub(crate) fn show_or_hide_embedded(&self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        if let Some(embedded) = self.embedded_part() {
            embedded.set_visibility(visibility, context);
        }
    }

    /// Scrolls no further than it takes to show the line of the embedded editor and the editor, or as much of it as fits (PEEK-004).
    pub(crate) fn reveal_embedded(&mut self) {
        self.follow_rows();
        let Some((row, rows)) = self.model().and_then(|model| model.outlining().display_map().gap()).map(|gap| (gap.row, gap.rows)) else { return };
        let top = self.offset_of_row(row);
        self.reveal_rows(top, top + 1.0 + to_float(rows));
    }

    /// Gives the focus to the part that has the keyboard, and keeps the room of the embedded editor fitting. Called with every drawing.
    pub(crate) fn follow_embedded(&mut self, metrics: &ThemeMetrics, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(slot) = self.embedding.slot.as_mut() else { return };
        let inside = slot.embedded.focus_handle(context);
        // The editor inside whose pane lost the focus gives the focus up, unless something else took it meanwhile.
        let leaves = mem::take(&mut slot.leaves) && inside.contains_focused(window, context);
        // The focus comes back to the text of this editor when its document is activated; the keyboard stays where it was.
        // A control of a box that has it already keeps it.
        let is_there = slot.has_keyboard && slot.embedded.as_box().is_some() && inside.contains_focused(window, context);
        if (mem::take(&mut slot.wants_focus) && !is_there) || leaves || (slot.has_keyboard && self.focus_handle.is_focused(window)) {
            let handle = if slot.has_keyboard { inside } else { self.focus_handle.clone() };
            window.defer(context, move |deferred_window, app| deferred_window.focus(&handle, app));
        }
        self.fit_embedded(metrics);
    }

    /// Keeps the room of the embedded editor as many rows high as its height takes at the line spacing and the zoom of this editor (PEEK-004), which in a split
    /// editor is the zoom of the pane that shows the embedded editor (SPLIT-022).
    pub(crate) fn fit_embedded(&mut self, metrics: &ThemeMetrics) {
        let Some(height) = self.embedding.slot.as_ref().map(|slot| slot.embedded.height()) else { return };
        let Some(size) = self.row_size_of_embedded_pane() else { return };
        let Ok(model) = self.model_mut() else { return };
        let rows = rows_to_hold(height, metrics, size);
        if let Some((line, _)) = model.row_gap().filter(|(_, known)| *known != rows) {
            model.set_row_gap(Some((line, rows)));
            self.follow_rows();
        }
    }

    /// Returns where the room of what is embedded is drawn in the pane that this editor's own fields are about, or `None` without room.
    pub(crate) fn drawn_room(&self, geometry: &EditorGeometry) -> Option<RoomPlace> {
        let display = self.model()?.outlining().display_map();
        let gap = display.gap()?;
        let top = geometry.y_of_shown_row(display, gap.row, self.scroll_top) + geometry.line_height;
        let height = to_float(gap.rows) * geometry.line_height;
        let view_height = self.text_bounds.get().map_or(f32::INFINITY, |bounds| f32::from(bounds.size.height));
        Some(RoomPlace { top, height, is_in_view: top + height > 0.0 && top < view_height })
    }

    /// Returns the embedded editor with its strip, where its room is, and what keeps the pointer in the margins beside it from reaching the rows. Nothing
    /// is drawn while the room is out of view (PEEK-017). The pane of a split editor that the embedded editor is not in gets the room empty (PEEK-021). An
    /// embedded box is drawn by [`Self::render_embedded_box`], beside the text.
    pub(crate) fn render_embedded(
        &self,
        geometry: &EditorGeometry,
        scroll_bar_width: f32,
        theme: &Theme,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let (Some(part), Some(RoomPlace { top, height, is_in_view: true })) = (self.embedded_part(), self.drawn_room(geometry)) else { return Vec::new() };
        let pane = self.held_pane();
        let frame_line = || div().flex_none().h(px(theme.metrics.embedded_editor_frame.get())).bg(to_color(theme.colors.embedded_editor_frame));
        if let Some(other) = pane.filter(|held| self.embedded_pane() != Some(*held)) {
            let room = div()
                .debug_selector(|| "editor-embedded-room".to_owned())
                .ml(px(geometry.text_left))
                .h_full()
                .flex()
                .flex_col()
                .bg(to_color(theme.colors.embedded_editor_surface))
                .child(frame_line())
                .child(div().flex_1())
                .child(frame_line());
            // The room is no text of this pane either: a press there gives the pane the focus and no more, and the wheel passes to the pane.
            let pressed = context.listener(move |view, _: &MouseDownEvent, pressed_window, press_context| {
                view.focus_pane(other, press_context);
                pressed_window.focus(&view.focus_handle, press_context);
            });
            let place = div().absolute().top(px(top)).left_0().right(px(scroll_bar_width)).h(px(height));
            return vec![place.block_mouse_except_scroll().on_any_mouse_down(pressed).child(room).into_any_element()];
        }
        let Some(embedded) = part.as_editor() else { return Vec::new() };
        let strip = part.strip().map(|strip| div().flex_none().h(px(strip.height)).child((strip.render)(window, context)));
        let view = div()
            .debug_selector(|| "editor-embedded".to_owned())
            .absolute()
            .top(px(top))
            .left(px(geometry.text_left))
            .right(px(scroll_bar_width))
            .h(px(height))
            .occlude()
            .on_any_mouse_down(Self::focusing(pane, context))
            .flex()
            .flex_col()
            .bg(to_color(theme.colors.editor_surface))
            .children(strip)
            .child(frame_line())
            .child(div().flex_1().min_h_0().child(embedded.editor.clone()))
            .child(frame_line())
            .children(self.render_embedded_edges(&theme.metrics, context));
        let margins = div().absolute().top(px(top)).left_0().w(px(geometry.text_left)).h(px(height)).occlude().on_any_mouse_down(Self::focusing(pane, context));
        vec![margins.into_any_element(), view.into_any_element()]
    }

    /// Returns what gives `pane` the focus when the pointer is pressed, as a press anywhere in a pane does (SPLIT-013), for the places of the pane where
    /// the embedded editor keeps the press from the rows. It does nothing in an editor of one pane.
    pub(crate) fn focusing(pane: Option<SplitPane>, context: &Context<'_, Self>) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        context.listener(move |view, _: &MouseDownEvent, _, press_context| {
            if let Some(pressed) = pane {
                view.focus_pane(pressed, press_context);
            }
        })
    }

    /// Returns the bar beside the marked block of an embedded editor, over its rows in view (PEEK-008).
    pub(crate) fn render_marked_block(&self, geometry: &EditorGeometry, theme: &Theme) -> Option<AnyElement> {
        let (first, last) = self.marked_block_lines()?;
        let display = self.model()?.outlining().display_map();
        let view_height = self.text_bounds.get().map_or(f32::INFINITY, |bounds| f32::from(bounds.size.height));
        let top = geometry.y_of_shown_row(display, display.row_of_line(first), self.scroll_top).max(0.0);
        let bottom = (geometry.y_of_shown_row(display, display.row_of_line(last), self.scroll_top) + geometry.line_height).min(view_height);
        (bottom > top).then(|| {
            div()
                .debug_selector(|| "editor-marked-block".to_owned())
                .absolute()
                .top(px(top))
                .left(px(geometry.change_mark_left))
                .w(px(theme.metrics.peek_definition_bar_width.get() * geometry.scale))
                .h(px(bottom - top))
                .bg(to_color(theme.colors.peek_definition_bar))
                .into_any_element()
        })
    }
}

/// Returns the editor that has the keyboard where `editor` is: the editor embedded in it while that has it, the side with the keyboard of the comparison there,
/// or `editor` itself (PEEK-013, COMPARE-087).
///
/// # Errors
///
/// Returns that the earlier text of the comparison is closed to the agent that wants it.
pub(crate) fn editor_with_keyboard(editor: Entity<EditorView>, app: &App) -> Result<Entity<EditorView>, String> {
    let view = editor.read(app);
    if let Some(comparison) = view.comparison_with_keyboard() {
        return comparison.read(app).side_in_use(app);
    }
    let inside = view.embedded().filter(|_| view.has_keyboard_inside()).map(|embedded| embedded.editor.clone());
    Ok(inside.unwrap_or(editor))
}

/// Returns the editor that has the file at `path` open for the language service, other than the editor `asking`: that of the document, or else an embedded
/// editor that read the file.
fn editor_with_file(path: &Path, asking: EntityId, app: &App) -> Option<Entity<EditorView>> {
    let of_document = open_document(app, path).and_then(|entry| entry.view().clone().downcast::<EditorView>().ok());
    let embedded = || {
        let editors = &app.try_global::<EmbeddedEditors>()?.editors;
        // The one that asks is being changed right now, and must not be read.
        editors.iter().filter_map(WeakEntity::upgrade).filter(|editor| editor.entity_id() != asking).find(|editor| {
            let view = editor.read(app);
            view.owns_language_document() && is_same_path(view.file_path(), path)
        })
    };
    of_document.filter(|editor| editor.entity_id() != asking).or_else(embedded)
}

/// Returns the embedded editors on the file at `path`, and forgets those that are gone.
fn embedded_on(path: &Path, app: &mut App) -> Vec<Entity<EditorView>> {
    let Some(mut editors) = app.try_global::<EmbeddedEditors>().map(|embedded| embedded.editors.clone()) else { return Vec::new() };
    editors.retain(|editor| editor.upgrade().is_some());
    let on_path = editors.iter().filter_map(WeakEntity::upgrade).filter(|editor| is_same_path(editor.read(app).file_path(), path)).collect();
    app.update_global::<EmbeddedEditors, ()>(|embedded, _| embedded.editors = editors);
    on_path
}

#[cfg(test)]
#[path = "../tests/unit/embedded_editor.rs"]
mod tests;
