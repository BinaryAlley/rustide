//! Marking the statements with breakpoints in the open documents (BREAKPOINT-010, BREAKPOINT-011, BREAKPOINT-013, BREAKPOINT-014, BREAKPOINT-057).

use std::{collections::HashMap, mem, ops::Range, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{App, AppContext as _, Context, Entity, EntityId, Global, Subscription};
use rustide_editor::TextMarks;
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_user_interface::{BreakpointService, DocumentWell, SettingsRegistry, TextMarkKind, TextSurfaceHandle};
use rustide_workspace::{BreakpointBinding, SourcePosition};

use crate::breakpoint_settings::HIGHLIGHT_BREAKPOINTS;

/// A breakpoint that is on. All kinds lie under the marks of a search and of the next statement.
const ENABLED: TextMarkKind = TextMarkKind {
    id: "debug.breakpoint",
    order: 10,
    fill: |colors| colors.breakpoint_fill,
    border: None,
    scroll_bar: Some(|colors| colors.breakpoint_scroll_bar),
    text: Some(|colors| colors.breakpoint_text),
    margin_icon: Some("breakpoint"),
};

/// A breakpoint that is on, while statements are not highlighted.
const ENABLED_DOT: TextMarkKind = TextMarkKind { id: "debug.breakpoint-dot", fill: |colors| colors.breakpoint_no_fill, text: None, ..ENABLED };

/// A breakpoint that is off.
const DISABLED: TextMarkKind = TextMarkKind {
    id: "debug.breakpoint-disabled",
    border: Some(|colors| colors.breakpoint_disabled_border),
    margin_icon: Some("breakpoint-disabled"),
    ..ENABLED_DOT
};

/// A breakpoint that no code of the debugged program belongs to.
const NOT_BOUND: TextMarkKind = TextMarkKind { id: "debug.breakpoint-not-bound", margin_icon: Some("breakpoint-not-bound"), ..DISABLED };

/// How many kinds there are.
const KIND_COUNT: usize = 7;

/// Every kind, in the order of [`Look::index`].
static KINDS: [TextMarkKind; KIND_COUNT] = [
    ENABLED,
    TextMarkKind {
        id: "debug.breakpoint-at-caret",
        fill: |colors| colors.breakpoint_caret_fill,
        border: Some(|colors| colors.breakpoint_caret_border),
        ..ENABLED
    },
    ENABLED_DOT,
    DISABLED,
    TextMarkKind { id: "debug.breakpoint-disabled-dot", border: None, ..DISABLED },
    NOT_BOUND,
    TextMarkKind { id: "debug.breakpoint-not-bound-dot", border: None, ..NOT_BOUND },
];

/// How a breakpoint is marked.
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
    /// Returns the place in [`KINDS`] of the kind for this look, for statements that are highlighted or not.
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
    /// The places in [`KINDS`] of the kinds that have marks.
    kinds: Vec<usize>,
    /// Tells when the caret moves.
    _subscription: Option<Subscription>,
}

impl BreakpointMarks {
    /// Creates what marks the breakpoints of `service` in `documents`.
    fn new(service: &Entity<BreakpointService>, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = vec![
            context.observe(service, |this, _, observer_context| this.mark_all(observer_context)),
            context.observe(documents, |this, _, observer_context| this.follow_documents(observer_context)),
            context.observe_global::<SettingsRegistry>(Self::mark_all),
        ];
        Self { service: service.clone(), documents: documents.clone(), texts: HashMap::new(), _subscriptions: subscriptions }
    }

    /// Takes in documents that were opened, or have loaded, and forgets those that were closed. This runs with every change of an open document, so there it
    /// only looks each one up.
    fn follow_documents(&mut self, context: &mut Context<'_, Self>) {
        let entries = self.documents.read(context).documents();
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

    /// Makes the marks of the document with the view `view` again.
    fn mark(&mut self, view: EntityId, context: &mut Context<'_, Self>) {
        let is_highlighted = SettingsRegistry::get(context, &HIGHLIGHT_BREAKPOINTS);
        let Some(text) = self.texts.get_mut(&view) else { return };
        let service = self.service.read(context);
        let line = caret_line(&text.surface, context);
        let mut places: [Vec<Range<ByteOffset>>; KIND_COUNT] = Default::default();
        let Some(snapshot) = text.surface.text_snapshot(context) else { return };
        for listed in service.in_file(&text.path) {
            let look = match service.binding(listed.id, context) {
                _ if !listed.breakpoint.is_enabled => Look::Disabled,
                Some(BreakpointBinding::NotBound { .. }) => Look::NotBound,
                Some(BreakpointBinding::Unknown | BreakpointBinding::Bound { .. }) | None => {
                    Look::Enabled { is_at_caret: line == Some(listed.breakpoint.line()) }
                }
            };
            let range = range_in(&listed.breakpoint.statement, &snapshot);
            if let (Some(of_kind), Some(range)) = (places.get_mut(look.index(is_highlighted)), range) {
                add_place(of_kind, range);
            }
        }
        text.caret_line = line;
        let surface = text.surface.clone();
        let before = mem::take(&mut text.kinds);
        text.kinds = (0..KIND_COUNT).filter(|index| places.get(*index).is_some_and(|of_kind| !of_kind.is_empty())).collect();
        for (index, (kind, ranges)) in KINDS.iter().zip(places).enumerate() {
            if ranges.is_empty() {
                if before.contains(&index) {
                    surface.set_marks(kind, None, context);
                }
                continue;
            }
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

/// Adds `range` to `places`, which are in order. Marks of one kind cannot overlap, so a statement that holds this one ends where this one begins.
fn add_place(places: &mut Vec<Range<ByteOffset>>, range: Range<ByteOffset>) {
    if let Some(previous) = places.last_mut() {
        previous.end = previous.end.min(range.start);
    }
    places.push(range);
}

/// Marks the breakpoints of `service` in `documents` from now on.
pub(crate) fn register_breakpoint_marks(app: &mut App, service: &Entity<BreakpointService>, documents: &Entity<DocumentWell>) {
    let marks = app.new(|context| BreakpointMarks::new(service, documents, context));
    app.set_global(MarksInUse { _marks: marks });
}
