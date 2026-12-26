//! The [`ShownCompletionList`] type.

use std::{cell::Cell, ops::Range, rc::Rc, time::Duration};

use gpui::{App, Context, Task};
use rustide_commands::CommandArguments;
use rustide_editor::{COMPLETION_PAGE_ROWS, CompletionMode, CompletionOpening, CompletionSelection, CompletionSession};
use rustide_language::{CompletionDescription, CompletionItemId, CompletionList, LanguageServiceError, PendingDescription};
use rustide_user_interface::SettingsRegistry;
use serde_json::{Value, json};

use crate::{
    completion_commands::CompletionAction,
    completion_list_view::{CompletionPreferences, accessibility_name, kind_name, mode_name, with_history},
    completion_settings::SHOW_UNIMPORTED_ITEMS,
};

/// How long the selection must stay on an item before its description is asked for (COMPLETION-140).
const DESCRIPTION_DELAY: Duration = Duration::from_millis(400);

/// An open completion list as it is shown, whatever text its word is in: its items, the selected one and what describes that, and how wide it is drawn.
///
/// The view with the text keeps it while the list is open, and drops it to close the list. It tells the list the word typed so far and runs the commands on it
/// ([`Self::run`]). After each it asks for the description ([`Self::describe_selected`]) and draws itself again, with the list in it
/// ([`Self::render`]).
#[derive(Debug)]
pub struct ShownCompletionList {
    /// Filters, orders and selects the items.
    pub(crate) session: CompletionSession,
    /// How wide the list has been drawn since it opened, as it is at 100% zoom (COMPLETION-104).
    pub(crate) width: Rc<Cell<f32>>,
    /// How many rows below the first row in view the selected item was when the selection or the items changed last. Its description stays there while the
    /// wheel scrolls the list (COMPLETION-064).
    pub(crate) described_row: usize,
    /// The item whose description is shown or asked for.
    described: Option<CompletionItemId>,
    /// The selected item's description, once the language service gave it.
    pub(crate) description: Option<CompletionDescription>,
    /// The wait before asking for the description, then the request; dropping it cancels the request.
    description_task: Option<Task<()>>,
}

impl ShownCompletionList {
    /// Returns the list just opened, with `session`.
    pub fn new(session: CompletionSession) -> Self {
        let mut shown = Self { session, width: Rc::default(), described_row: 0, described: None, description: None, description_task: None };
        shown.place_description();
        shown
    }

    /// Returns the items, filtered and ordered, with the selected one.
    pub const fn session(&self) -> &CompletionSession {
        &self.session
    }

    /// Filters the list by the word `filter_text`, as it is now (COMPLETION-040, COMPLETION-044).
    pub fn set_filter_text(&mut self, filter_text: &str, app: &App) {
        if self.session.filter_text() != filter_text {
            with_history(app, |history| self.session.set_filter_text(filter_text, history));
            self.place_description();
        }
    }

    /// Runs `action`, a command that selects, scrolls or filters the list, with `arguments` for the commands that take some. The other commands change nothing
    /// here: they belong to the view with the text. [`CompletionAction::CommitItem`] selects the item that the view then commits.
    ///
    /// # Errors
    ///
    /// Returns that an argument is missing or wrong.
    pub fn run(&mut self, action: CompletionAction, arguments: &CommandArguments, app: &App) -> Result<(), String> {
        let session = &mut self.session;
        match action {
            CompletionAction::SelectNext => session.select_next(),
            CompletionAction::SelectPrevious => session.select_previous(),
            CompletionAction::SelectNextPage => session.select_next_page(),
            CompletionAction::SelectPreviousPage => session.select_previous_page(),
            CompletionAction::SelectItem | CompletionAction::CommitItem => session.select_shown(index_argument(arguments, session.shown_items().len())?),
            CompletionAction::Scroll => session.scroll_by(rows_argument(arguments)?),
            CompletionAction::ToggleExpander => with_history(app, |history| session.toggle_expander(history)),
            CompletionAction::Filter(kind) => with_history(app, |history| session.toggle_kind_filter(kind, history)),
            CompletionAction::CompleteWord
            | CompletionAction::ListMembers
            | CompletionAction::ToggleMode
            | CompletionAction::Commit
            | CompletionAction::CommitOrNewLine
            | CompletionAction::Close => {}
        }
        if action != CompletionAction::Scroll {
            self.place_description();
        }
        Ok(())
    }

    /// Asks for the selected item's description with `ask` once the selection has stayed on it for [`DESCRIPTION_DELAY`], and hides the description shown at
    /// once when the selection has moved (COMPLETION-140). The view `Owner` finds its open list with `list_of` when the answer comes. Nothing happens while the
    /// same item stays selected.
    pub fn describe_selected<Owner: 'static>(
        &mut self,
        list_of: fn(&mut Owner) -> Option<&mut Self>,
        ask: fn(&mut Owner, CompletionItemId, &mut Context<'_, Owner>) -> Option<PendingDescription>,
        context: &Context<'_, Owner>,
    ) {
        let selected = self.session.selected_item().map(|item| item.id);
        if selected == self.described {
            return;
        }
        self.described = selected;
        self.description = None;
        self.description_task = None;
        let Some(id) = selected else { return };
        let executor = context.background_executor().clone();
        self.description_task = Some(context.spawn(async move |view, task_context| {
            executor.timer(DESCRIPTION_DELAY).await;
            let Ok(Some(request)) = view.update(task_context, |this, ask_context| ask(this, id, ask_context)) else {
                return;
            };
            let answer = request.await;
            let shown = view.update(task_context, |this, update_context| {
                let Some(list) = list_of(this).filter(|list| list.described == Some(id)) else { return };
                match answer {
                    Ok(description) => list.description = Some(description),
                    Err(error) => tracing::debug!(%error, "the selected item was not described"),
                }
                update_context.notify();
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "a view closed before the selected item was described");
            }
        }));
    }

    /// Returns what automation shows of the list, whose word is at the bytes `span` of its text (AGENTS.md rule 61).
    pub fn state(&self, span: Option<Range<usize>>) -> Value {
        let session = &self.session;
        let items: Vec<Value> = session
            .shown_items()
            .iter()
            .filter_map(|shown| {
                let item = session.item(shown)?;
                let matched: Vec<Value> = shown.matched_ranges.iter().map(|range| json!([range.start, range.end])).collect();
                Some(json!({
                    "id": item.id.get(),
                    "text": item.display_text,
                    "suffix": item.display_suffix,
                    "secondaryText": item.secondary_text,
                    "kind": kind_name(item.kind),
                    "accessibility": accessibility_name(item.accessibility),
                    "matchedRanges": matched,
                }))
            })
            .collect();
        let selection = session.selection().map_or(Value::Null, |selection| match selection {
            CompletionSelection::Full(index) => json!({ "index": index, "isSoft": false }),
            CompletionSelection::Soft(index) => json!({ "index": index, "isSoft": true }),
        });
        let kind_buttons: Vec<Value> =
            session.kind_buttons().iter().map(|button| json!({ "kind": kind_name(button.kind), "isOn": button.is_on, "isDimmed": button.is_dimmed })).collect();
        let description = self.description.as_ref().map_or(Value::Null, |description| {
            let parts: Vec<Value> = description
                .parts
                .iter()
                .map(|part| json!({ "text": part.text, "classification": part.classification.as_ref().map(|classification| classification.name()) }))
                .collect();
            json!({ "parts": parts })
        });
        json!({
            "mode": mode_name(session.mode()),
            "filterText": session.filter_text(),
            "typedTextRow": session.typed_text_row(),
            "span": span.map_or(Value::Null, |range| json!({ "start": range.start, "end": range.end })),
            "items": items,
            "selection": selection,
            "firstVisibleRow": session.first_visible_row(),
            "kindButtons": kind_buttons,
            "expander": { "isEnabled": session.is_expander_enabled(), "isFilled": session.is_expander_filled() },
            "description": description,
        })
    }

    /// Puts the description beside the selected item, wherever that is in the view now.
    fn place_description(&mut self) {
        let selected = self.session.selection().map_or(0, |selection| match selection {
            CompletionSelection::Full(index) | CompletionSelection::Soft(index) => index,
        });
        self.described_row = selected.saturating_sub(self.session.first_visible_row()).min(COMPLETION_PAGE_ROWS - 1);
    }
}

/// Returns the list of `answer`, which the language service gave for a list that was opened as `opening`, or `None` when it has none and there is nothing to
/// tell.
///
/// # Errors
///
/// Returns why the list could not be made, for the user who asked for it. Whoever types did not ask and need not hear of it again at every word
/// (COMPLETION-186).
pub fn answered_completion_list(
    answer: Result<Option<CompletionList>, LanguageServiceError>,
    opening: CompletionOpening,
) -> Result<Option<CompletionList>, String> {
    match answer {
        Ok(list) => Ok(list),
        Err(LanguageServiceError::Outdated) => Ok(None),
        Err(error) if opening == CompletionOpening::Typed => {
            tracing::debug!(%error, "the completion list could not be made");
            Ok(None)
        }
        Err(error) => Err(format!("The completion list could not be made: {error}")),
    }
}

/// Opens `list` for the word `filter_text`, in the mode and with the items that the user chose, or returns `None` when it has nothing to show.
pub fn open_completion_session(list: CompletionList, filter_text: &str, opening: CompletionOpening, app: &App) -> Option<CompletionSession> {
    let mode = app.try_global::<CompletionPreferences>().map_or_else(CompletionMode::default, |preferences| preferences.mode);
    let has_unimported_items = SettingsRegistry::get(app, &SHOW_UNIMPORTED_ITEMS);
    let session = with_history(app, |history| {
        let mut opened = CompletionSession::open(list, filter_text, opening, mode, history);
        if !has_unimported_items {
            opened.turn_expander_off(history);
        }
        opened
    });
    (!session.shown_items().is_empty()).then_some(session)
}

/// Returns the shown item the argument `index` names, when it is below `shown`.
fn index_argument(arguments: &CommandArguments, shown: usize) -> Result<usize, String> {
    let text = arguments.get("index").ok_or_else(|| "The argument index is missing.".to_owned())?;
    match text.parse::<usize>() {
        Ok(index) if index < shown => Ok(index),
        _ => Err(format!("The argument index must be the position of a shown item, from 0 to {}, not {text}.", shown.saturating_sub(1))),
    }
}

/// Returns the rows the argument `rows` scrolls by.
fn rows_argument(arguments: &CommandArguments) -> Result<isize, String> {
    let text = arguments.get("rows").ok_or_else(|| "The argument rows is missing.".to_owned())?;
    text.parse::<isize>().map_err(|_| format!("The argument rows must be a whole number of rows, not {text}."))
}
