//! Marking the statements with breakpoints in the open documents (BREAKPOINT-010, BREAKPOINT-011, BREAKPOINT-013, BREAKPOINT-014, BREAKPOINT-057,
//! BREAKPOINT-101). Each breakpoint has two marks: one of a kind with the look of the statement, and one of a kind with the glyph in the margin.

use std::{
    collections::HashMap,
    mem,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, LazyLock},
};

use gpui::{App, AppContext as _, Context, Entity, EntityId, Global, Subscription};
use rustide_editor::TextMarks;
use rustide_platform::is_same_path;
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_user_interface::{
    BreakpointService, ChangedBreakpoints, DocumentEntry, DocumentWell, HIGHLIGHT_STATEMENTS, MarkBorder, SettingsRegistry, TextMarkKind, TextSurfaceHandle,
};
use rustide_workspace::SourcePosition;

use crate::breakpoint_glyph::{BreakpointGlyph, GlyphState};

/// A breakpoint that is on. All kinds lie under the marks of a search and of the next statement.
const ENABLED: TextMarkKind = TextMarkKind {
    id: "debug.breakpoint",
    order: 10,
    fill: |colors| colors.breakpoint_fill,
    border: None,
    scroll_bar: Some(|colors| colors.breakpoint_scroll_bar),
    text: Some(|colors| colors.breakpoint_text),
    margin_icon: None,
    line_bar: None,
};

/// A breakpoint that is on, while statements are not highlighted.
const ENABLED_DOT: TextMarkKind = TextMarkKind { id: "debug.breakpoint-dot", fill: |colors| colors.breakpoint_no_fill, text: None, ..ENABLED };

/// A breakpoint that is off.
const DISABLED: TextMarkKind =
    TextMarkKind { id: "debug.breakpoint-disabled", border: Some(MarkBorder::Solid(|colors| colors.breakpoint_disabled_border)), ..ENABLED_DOT };

/// A breakpoint that no code of the debugged program belongs to.
const NOT_BOUND: TextMarkKind = TextMarkKind { id: "debug.breakpoint-not-bound", ..DISABLED };

/// How many kinds there are for the statements.
const STATEMENT_KIND_COUNT: usize = 7;

/// Every kind for the statements, in the order of [`Look::index`].
static STATEMENT_KINDS: [TextMarkKind; STATEMENT_KIND_COUNT] = [
    ENABLED,
    TextMarkKind {
        id: "debug.breakpoint-at-caret",
        fill: |colors| colors.breakpoint_caret_fill,
        border: Some(MarkBorder::Solid(|colors| colors.breakpoint_caret_border)),
        ..ENABLED
    },
    ENABLED_DOT,
    DISABLED,
    TextMarkKind { id: "debug.breakpoint-disabled-dot", border: None, ..DISABLED },
    NOT_BOUND,
    TextMarkKind { id: "debug.breakpoint-not-bound-dot", border: None, ..NOT_BOUND },
];

/// A kind for each glyph, with nothing but its icon in the margin.
static GLYPH_KINDS: LazyLock<Vec<TextMarkKind>> = LazyLock::new(|| {
    let kind = |glyph: BreakpointGlyph| TextMarkKind { id: glyph.icon(), scroll_bar: None, margin_icon: Some(glyph.icon()), ..ENABLED_DOT };
    BreakpointGlyph::all().map(kind).collect()
});

/// How the statement of a breakpoint is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// On, and maybe in the line of the caret.
    Enabled {
        /// Whether the caret is in its line.
        is_at_caret: bool,
    },
    /// Off.
    Disabled,
    /// On, and no code of the debugged program belongs to it.
    NotBound,
}

impl Look {
    /// Returns the place in [`STATEMENT_KINDS`] of the kind for this look, for statements that are highlighted or not.
    const fn index(self, is_highlighted: bool) -> usize {
        match (self, is_highlighted) {
            (Self::Enabled { is_at_caret: false }, true) => 0,
            (Self::Enabled { is_at_caret: true }, true) => 1,
            (Self::Enabled { .. }, false) => 2,
            (Self::Disabled, true) => 3,
            (Self::Disabled, false) => 4,
            (Self::NotBound, true) => 5,
            (Self::NotBound, false) => 6,
        }
    }
}

/// The marks of the application, which live as long as it does.
struct MarksInUse {
    /// What makes the marks.
    _marks: Entity<BreakpointMarks>,
}

impl Global for MarksInUse {}

/// Marks the breakpoints in the open documents. It follows the breakpoints, the documents, the line of the caret in each, and the setting.
struct BreakpointMarks {
    /// The breakpoints.
    service: Entity<BreakpointService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The texts that the documents show, by the view of the document.
    texts: HashMap<EntityId, MarkedText>,
    /// The subscriptions to all of them.
    _subscriptions: Vec<Subscription>,
}

/// The text of an open document.
struct MarkedText {
    /// The path of the document.
    path: PathBuf,
    /// The text.
    surface: TextSurfaceHandle,
    /// The line of the caret for which the marks were made.
    caret_line: Option<u32>,
    /// The kinds that have marks.
    kinds: Vec<&'static TextMarkKind>,
    /// Tells when the caret moves.
    _subscription: Option<Subscription>,
}

impl BreakpointMarks {
    /// Creates what marks the breakpoints of `service` in `documents`.
    fn new(service: &Entity<BreakpointService>, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = vec![
            context.subscribe(service, |this, _, changed, subscriber_context| match changed {
                ChangedBreakpoints::InFile(path) => this.mark_file(path, subscriber_context),
                ChangedBreakpoints::All => this.mark_all(subscriber_context),
            }),
            context.observe(documents, |this, _, observer_context| this.follow_documents(observer_context)),
            context.observe_global::<SettingsRegistry>(Self::mark_all),
        ];
        Self { service: service.clone(), documents: documents.clone(), texts: HashMap::new(), _subscriptions: subscriptions }
    }

    /// Takes in documents that were opened, or have loaded, and forgets those that were closed. This runs with every change of an open document, so there it
    /// only looks each one up.
    fn follow_documents(&mut self, context: &mut Context<'_, Self>) {
        let documents = self.documents.read(context);
        let second_views = documents.second_views(context);
        let entries: Vec<&DocumentEntry> = documents.documents().into_iter().chain(&second_views).collect();
        self.texts.retain(|view, text| entries.iter().any(|entry| entry.view().entity_id() == *view && entry.path() == text.path));
        let mut opened = Vec::new();
        for entry in entries {
            let view = entry.view().entity_id();
            if self.texts.contains_key(&view) || entry.is_loading(context) {
                continue;
            }
            if let Ok(Some(surface)) = entry.text_surface(context) {
                opened.push((view, entry.path().to_path_buf(), surface));
            }
        }
        for (view, path, surface) in opened {
            let this = context.weak_entity();
            let moved = move |moved_app: &mut App| {
                if this.update(moved_app, |marks, moved_context| marks.follow_caret(view, moved_context)).is_err() {
                    tracing::debug!("a caret moved after Rustide had let go of the marks of the breakpoints");
                }
            };
            let subscription = surface.observe(context, Rc::new(moved));
            self.texts.insert(view, MarkedText { path, surface, caret_line: None, kinds: Vec::new(), _subscription: subscription });
            self.mark(view, context);
        }
    }

    /// Makes the marks of the document with the view `view` again when its caret has come to another line and it has breakpoints. This runs with every change
    /// of the text.
    fn follow_caret(&mut self, view: EntityId, context: &mut Context<'_, Self>) {
        let Some(text) = self.texts.get(&view) else { return };
        if !text.kinds.is_empty() && caret_line(&text.surface, context) != text.caret_line {
            self.mark(view, context);
        }
    }

    /// Makes the marks of every document again.
    fn mark_all(&mut self, context: &mut Context<'_, Self>) {
        let views: Vec<EntityId> = self.texts.keys().copied().collect();
        for view in views {
            self.mark(view, context);
        }
    }

    /// Makes the marks of the documents that show the file at `path` again. This runs with every edit that moves a breakpoint.
    fn mark_file(&mut self, path: &Path, context: &mut Context<'_, Self>) {
        let is_of_file = |text: &MarkedText| text.path == path || is_same_path(&text.path, path);
        let views: Vec<EntityId> = self.texts.iter().filter(|(_, text)| is_of_file(text)).map(|(view, _)| *view).collect();
        for view in views {
            self.mark(view, context);
        }
    }

    /// Makes the marks of the document with the view `view` again.
    fn mark(&mut self, view: EntityId, context: &mut Context<'_, Self>) {
        let is_highlighted = SettingsRegistry::get(context, &HIGHLIGHT_STATEMENTS);
        let Some(text) = self.texts.get_mut(&view) else { return };
        let service = self.service.read(context);
        let line = caret_line(&text.surface, context);
        let mut places: Vec<(&'static TextMarkKind, Vec<Range<ByteOffset>>)> = Vec::new();
        let Some(snapshot) = text.surface.text_snapshot(context) else { return };
        for listed in service.in_file(&text.path) {
            let state = GlyphState::of(service, listed, context);
            let look = match state {
                GlyphState::Enabled => Look::Enabled { is_at_caret: line == Some(listed.breakpoint.line()) },
                GlyphState::Disabled => Look::Disabled,
                GlyphState::NotBound => Look::NotBound,
            };
            let Some(range) = range_in(&listed.breakpoint.statement, &snapshot) else { continue };
            let icon = BreakpointGlyph::of(&listed.breakpoint.settings, state).icon();
            let of_glyph = GLYPH_KINDS.iter().find(|kind| kind.id == icon);
            for kind in STATEMENT_KINDS.get(look.index(is_highlighted)).into_iter().chain(of_glyph) {
                add_place(&mut places, kind, range.clone());
            }
        }
        text.caret_line = line;
        let surface = text.surface.clone();
        let before = mem::take(&mut text.kinds);
        text.kinds = places.iter().map(|(kind, _)| *kind).collect();
        for gone in before.into_iter().filter(|kind| !text.kinds.iter().any(|known| known.id == kind.id)) {
            surface.set_marks(gone, None, context);
        }
        for (kind, ranges) in places {
            match TextMarks::new(Arc::from(ranges), snapshot.version()) {
                Ok(marks) => surface.set_marks(kind, Some(marks), context),
                Err(error) => tracing::warn!(%error, "breakpoints cannot be marked"),
            }
        }
    }
}

/// Returns the line of the caret in `surface`, counted from one.
fn caret_line(surface: &TextSurfaceHandle, app: &App) -> Option<u32> {
    Some(SourcePosition::of(surface.caret(app)?, &surface.text_snapshot(app)?).line)
}

/// Returns where `statement` is in `text`, or `None` when the text has no such line.
fn range_in(statement: &Range<SourcePosition>, text: &TextSnapshot) -> Option<Range<ByteOffset>> {
    let start = statement.start.offset_in(text)?;
    let end = statement.end.offset_in(text).unwrap_or(start).max(start);
    Some(start..end)
}

/// Adds `range` to the places of `kind` in `places`, which are in order. Marks of one kind cannot overlap, so a statement that holds this one ends where this
/// one begins.
fn add_place(places: &mut Vec<(&'static TextMarkKind, Vec<Range<ByteOffset>>)>, kind: &'static TextMarkKind, range: Range<ByteOffset>) {
    let Some((_, of_kind)) = places.iter_mut().find(|(known, _)| known.id == kind.id) else {
        places.push((kind, vec![range]));
        return;
    };
    if let Some(previous) = of_kind.last_mut() {
        previous.end = previous.end.min(range.start);
    }
    of_kind.push(range);
}

/// Marks the breakpoints of `service` in `documents` from now on.
pub(crate) fn register_breakpoint_marks(app: &mut App, service: &Entity<BreakpointService>, documents: &Entity<DocumentWell>) {
    let marks = app.new(|context| BreakpointMarks::new(service, documents, context));
    app.set_global(MarksInUse { _marks: marks });
}
