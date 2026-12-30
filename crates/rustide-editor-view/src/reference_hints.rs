//! The hints above declarations that say how often they are used, as the editor shows them and as agents read them (specs/editor/reference-hints.md).

use std::{ops::Range, sync::Arc};

use gpui::{App, Context, Subscription};
use rustide_commands::{CommandError, CommandId};
use rustide_editor::{DisplayRow, EditorModel, ReferenceHint};
use rustide_language::{CallingMethod, LanguageServiceError, ReferenceCount};
use rustide_text::{ByteOffset, TextVersion};
use rustide_user_interface::{
    DocumentVisibility, GroupPlace, OptionsEntry, OptionsItem, OptionsPage, OptionsSetting, Setting, SettingsRegistry, register_options_page,
};
use serde_json::{Value, json};

use crate::{EditorView, reference_counting::ReferenceCounting, scrolled_rows::ScrolledView};

/// Whether editors show the hints (REFHINT-040, OPTEDITOR-006).
pub(crate) const SHOW_REFERENCE_HINTS: Setting<bool> = Setting {
    name: "editor.show-reference-hints",
    default: true,
    description: "Whether a small line above each type and member says how often it is used. While it is off, nothing is counted.",
};

/// The page of the options window with the setting.
const REFERENCE_HINTS_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.reference-hints",
    name: "Reference Hints",
    parent: Some("text-editor"),
    place: Some(GroupPlace::new(100)),
    search_words: &["references", "usages"],
};

/// Which hints of an editor are looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HintReach {
    /// Those in view.
    InView,
    /// Those in the screenful below the view.
    BelowView,
}

/// Returns the rows of `view` in `reach`.
fn rows_in_reach(view: &ScrolledView<'_>, reach: HintReach) -> Range<DisplayRow> {
    let top = view.row_at_top().get();
    let end = top.saturating_add(view.rows_below_top()).saturating_add(1);
    match reach {
        HintReach::InView => DisplayRow::new(top)..DisplayRow::new(end),
        HintReach::BelowView => DisplayRow::new(end)..DisplayRow::new(end.saturating_add(view.page_rows)),
    }
}

/// Registers the setting of the hints and its page of the options window.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the setting or the page is already registered.
pub(crate) fn register_reference_hints(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |id| CommandError::DuplicateId { id: CommandId::new(id) };
    SettingsRegistry::register(app, &SHOW_REFERENCE_HINTS).map_err(duplicate)?;
    let contents = vec![OptionsItem::Setting(OptionsSetting::check_box(&SHOW_REFERENCE_HINTS, "Enable reference hints").harmless_for_agents())];
    register_options_page(app, OptionsPage { entry: REFERENCE_HINTS_PAGE, contents }).map_err(|_| duplicate(REFERENCE_HINTS_PAGE.id))
}

impl EditorView {
    /// Shows or hides the hints when the setting changes, while the returned subscription is kept (REFHINT-040).
    pub(crate) fn follow_hint_setting(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<SettingsRegistry>(Self::show_or_hide_hints)
    }

    /// Shows the hints or hides them, as the setting says. What is at the top of the view stays there (REFHINT-011).
    pub(crate) fn show_or_hide_hints(&mut self, context: &mut Context<'_, Self>) {
        let should_show = SettingsRegistry::get(context, &SHOW_REFERENCE_HINTS) && self.can_have_hints();
        let Ok(model) = self.model_mut() else { return };
        if model.outlining().shows_reference_hints() == should_show {
            return;
        }
        if should_show {
            model.show_reference_hints();
        } else {
            model.hide_reference_hints();
        }
        self.follow_rows();
        self.follow_counting(context);
        context.notify();
    }

    /// Returns whether this editor shows hints when the setting is on: that of a document, and the second view of one in a comparison (COMPARE-036). An
    /// editor between the lines of another one (PEEK-005, COMPARE-087) and a version that no document has, at either side of a comparison, have none.
    fn can_have_hints(&self) -> bool {
        !self.embedding.is_inside() || (self.changes_document() && !self.shows_version() && !self.embedding.is_between_lines())
    }

    /// Tells the counting what has changed in this document since it was told last, and lets it go on.
    pub(crate) fn follow_counting(&mut self, context: &mut Context<'_, Self>) {
        if !self.can_have_hints() {
            return;
        }
        let Some(version) = self.model().map(EditorModel::version) else { return };
        let service_run = self.service_run();
        match self.counted_state.replace((version, service_run)) {
            None => ReferenceCounting::add_editor(context.weak_entity(), context),
            Some((known, _)) if known != version => ReferenceCounting::text_changed(context),
            Some((_, known)) if known != service_run => ReferenceCounting::service_restarted(context),
            Some(_) => {}
        }
        App::defer(context, ReferenceCounting::go_on);
    }

    /// Returns where the name of the first hint in `reach` begins that has not been counted in the state `code_state` of the code, if numbers are wanted here
    /// now: the document is on the screen and its colors are there (REFHINT-010, REFHINT-012). Of a split
    /// editor, the hints of the pane with the focus come before those of the other one (SPLIT-015).
    pub(crate) fn next_to_count(&self, code_state: u64, reach: HintReach) -> Option<ByteOffset> {
        if self.visibility() != DocumentVisibility::Shown || !self.has_colors_in_view() {
            return None;
        }
        let next_in = |view: ScrolledView<'_>| self.hints_in(rows_in_reach(&view, reach)).find(|hint| hint.counted_at != Some(code_state));
        Some(self.scrolled_views().find_map(next_in)?.declaration.name.start)
    }

    /// Returns where the name of the first hint in `reach` begins whose callers were not looked for in the state `caller_state`, if they are wanted here now
    /// (REFHINT-034): what [`Self::next_to_count`] says holds, the declaration is a member, and something uses it.
    pub(crate) fn next_to_find_callers(&self, caller_state: u64, reach: HintReach) -> Option<ByteOffset> {
        if self.visibility() != DocumentVisibility::Shown || !self.has_colors_in_view() {
            return None;
        }
        let model = self.model()?;
        let is_next = |hint: &&ReferenceHint| {
            hint.callers_found_at != Some(caller_state)
                && hint.count.is_some_and(|known| known.count > 0)
                && self.member_of_hint(model, hint).is_some()
        };
        let next_in = |view: ScrolledView<'_>| self.hints_in(rows_in_reach(&view, reach)).find(is_next);
        Some(self.scrolled_views().find_map(next_in)?.declaration.name.start)
    }

    /// Notes `answer`, the callers of the declaration with the name at `name` in the text at a version, in the state `caller_state`. When the search failed,
    /// what was known stays.
    pub(crate) fn take_callers(
        &mut self,
        name: (ByteOffset, TextVersion),
        answer: Result<Vec<CallingMethod>, LanguageServiceError>,
        caller_state: u64,
        context: &mut Context<'_, Self>,
    ) {
        let callers = answer.map(Arc::from).inspect_err(|error| tracing::debug!(%error, "callers were not found")).ok();
        if let Ok(model) = self.model_mut() {
            model.set_hint_callers(name, callers, caller_state);
        }
        context.notify();
    }

    /// Returns whether the number of the declaration with the name at `name` is still wanted here: its hint is in view or in the screenful below,
    /// in either pane of a split editor (SPLIT-015).
    pub(crate) fn wants_count_of(&self, name: ByteOffset) -> bool {
        let is_in = |view: &ScrolledView<'_>, reach| self.hints_in(rows_in_reach(view, reach)).any(|hint| hint.declaration.name.start == name);
        let is_near = |view: ScrolledView<'_>| is_in(&view, HintReach::InView) || is_in(&view, HintReach::BelowView);
        self.visibility() == DocumentVisibility::Shown && self.scrolled_views().any(is_near)
    }

    /// Shows `answer`, how often the declaration with the name at `name` in the text at a version is used in the state `code_state` of the code. When counting
    /// failed, what was shown stays (REFHINT-015).
    pub(crate) fn take_count(
        &mut self,
        name: (ByteOffset, TextVersion),
        answer: Result<Option<ReferenceCount>, LanguageServiceError>,
        code_state: u64,
        context: &mut Context<'_, Self>,
    ) {
        let count = answer.unwrap_or_else(|error| {
            tracing::debug!(%error, "references were not counted");
            None
        });
        if let Ok(model) = self.model_mut() {
            model.set_reference_count(name, count, code_state);
        }
        context.notify();
    }

    /// Returns the hints in view for automation (REFHINT-041).
    pub(crate) fn hints_state(&self, app: &App) -> Vec<Value> {
        let Some(model) = self.model() else { return Vec::new() };
        let state_of = |hint: &ReferenceHint| {
            json!({
                "line": hint.line.get().saturating_add(1),
                "text": hint.text(),
                "count": hint.count.map(|known| known.count),
                "parts": self.hint_parts_state(model, hint, app),
            })
        };
        self.hints_in(rows_in_reach(&self.own_view(model), HintReach::InView)).map(state_of).collect()
    }

    /// Returns the hints above `rows`, from top to bottom.
    fn hints_in(&self, rows: Range<DisplayRow>) -> impl Iterator<Item = &ReferenceHint> {
        self.model().into_iter().flat_map(move |model| {
            let outlining = model.outlining();
            let display = outlining.display_map();
            display.hint_rows(rows.clone()).iter().filter_map(move |row| outlining.reference_hints().at_line(display.line_of_row(*row)))
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/reference_hints.rs"]
mod tests;
