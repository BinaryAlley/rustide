//! What the user changes in the lists of Watch 1 to Watch 4 (VARIABLES-083 to VARIABLES-085, VARIABLES-089, VARIABLES-124).

use std::mem;

use gpui::{App, ClipboardItem, Context};
use rustide_user_interface::{CommandDispatcher, DebugPhase, DebugService, EffectsRule, SelectionChange};
use rustide_workspace::{LONGEST_WATCH, MOST_WATCHES, characters_in_one_line};

use crate::{
    variable_row::VariableRowKey,
    variables_service::VariablesService,
    variables_window_kind::VariablesWindowKind,
    watch::{Watch, WatchNeed},
    watch_holder::WatchHolder,
    watch_lists::WatchPlace,
    watch_number::WatchNumber,
};

/// Why nothing changes while the program runs.
const ONLY_WITHOUT_RUNNING: &str = "The program is running. Watches can be changed while it is paused, or without a session.";

/// Why a watch is not evaluated without a pause.
const ONLY_IN_A_PAUSE: &str = "An expression can be evaluated only while the program is paused.";

/// What marks rows of a window on the clipboard, each a line that begins with the name and a tab (VARIABLES-113).
pub(crate) const COPIED_ROWS: &str = "rustide-variable-rows";

/// The most watches that are pasted at once (VARIABLES-113).
const MOST_PASTED: usize = 100;

/// Why nothing is added to a full window.
const NO_ROOM: &str = "The window has room for 1,000 watches, and these would be more.";

/// Where text with several expressions comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinesSource {
    /// From the clipboard.
    Clipboard,
    /// From where the user has dragged it, or from an agent.
    Given,
}

impl LinesSource {
    /// Returns why nothing is added of a text without anything in it.
    const fn nothing(self) -> &'static str {
        match self {
            Self::Clipboard => "There is no text on the clipboard.",
            Self::Given => "There is no text that could be watched.",
        }
    }

    /// Returns why nothing is added of a text with too many lines.
    const fn too_many(self) -> &'static str {
        match self {
            Self::Clipboard => "The text on the clipboard has more than 100 lines, so nothing was added.",
            Self::Given => "The text has more than 100 lines, so nothing was added.",
        }
    }
}

/// Why nothing is done with a row that is no watch.
pub(crate) const ONLY_A_WATCH: &str = "Only a watch can be changed, moved, removed or evaluated, not a member of its value.";

impl VariablesService {
    /// Returns the Watch that was used last.
    pub(crate) const fn last_used_watch(&self) -> WatchNumber {
        self.watches.last_used
    }

    /// Adds a watch of `text` to the window `number`, before the row that a command calls `before` or at the end, selects it, and has it evaluated.
    ///
    /// # Errors
    ///
    /// Returns why nothing was added: the program runs, there is no such row, the window is full, or `text` is empty or too long.
    pub(crate) fn add_watch(&mut self, number: WatchNumber, text: &str, before: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.add_watch_with((number, before), text, self.need_of_added(), context)
    }

    /// Does what [`Self::add_watch`] does, and has the watch evaluated as `need` says.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::add_watch`] returns.
    pub(crate) fn add_watch_with(
        &mut self,
        (number, before): (WatchNumber, Option<&str>),
        text: &str,
        need: WatchNeed,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        check_lists_can_change(context)?;
        let expression = expression_of(text)?;
        let count = self.watches.lists.of(number).len();
        let index = before.map_or(Ok(count), |row| self.watch_index(number, row))?;
        if count >= MOST_WATCHES {
            return Err(NO_ROOM.to_owned());
        }
        self.insert_watches((number, index), vec![expression], need, context);
        Ok(())
    }

    /// Returns how a watch has to be evaluated that is added now: whatever that does in a pause, also before the debugger has listed its calls, and otherwise
    /// as one of an earlier session (VARIABLES-116).
    const fn need_of_added(&self) -> WatchNeed {
        if self.is_paused || self.awaits_frames { WatchNeed::Run } else { WatchNeed::Look }
    }

    /// Adds a watch for each line on the clipboard with something in it to the end of the window `number`, and selects the first of them (VARIABLES-113). Of
    /// rows that were copied in one of the windows it takes the names alone.
    ///
    /// # Errors
    ///
    /// Returns why nothing was added, as [`Self::add_lines`] does.
    pub(crate) fn paste_watches(&mut self, number: WatchNumber, context: &mut Context<'_, Self>) -> Result<(), String> {
        let item = context.read_from_clipboard();
        let has_columns = item.as_ref().and_then(ClipboardItem::metadata).is_some_and(|mark| mark == COPIED_ROWS);
        let text = item.and_then(|copied| copied.text()).unwrap_or_default();
        if has_columns {
            let names: Vec<&str> = text.split('\n').map(name_in_copied_row).collect();
            return self.add_lines(number, &names.join("\n"), LinesSource::Clipboard, context);
        }
        self.add_lines(number, &text, LinesSource::Clipboard, context)
    }

    /// Adds a watch for each line of `text`, which comes from `source`, with something in it to the end of the window `number`, and selects the first of them
    /// (VARIABLES-113, VARIABLES-114).
    ///
    /// # Errors
    ///
    /// Returns why nothing was added: the program runs, there is nothing in the text, it has too many lines or a too long one, or the window has no room for
    /// all.
    pub(crate) fn add_lines(&mut self, number: WatchNumber, text: &str, source: LinesSource, context: &mut Context<'_, Self>) -> Result<(), String> {
        check_lists_can_change(context)?;
        // Nothing is read beyond the first line that is too long or too many.
        let filled = text.split(['\r', '\n']).map(line_of).filter(|line| line.as_ref().map_or(true, |known| !known.is_empty()));
        let expressions = filled.take(MOST_PASTED.saturating_add(1)).collect::<Result<Vec<String>, String>>()?;
        if expressions.is_empty() {
            return Err(source.nothing().to_owned());
        }
        if expressions.len() > MOST_PASTED {
            return Err(source.too_many().to_owned());
        }
        let count = self.watches.lists.of(number).len();
        if count.saturating_add(expressions.len()) > MOST_WATCHES {
            return Err(NO_ROOM.to_owned());
        }
        self.insert_watches((number, count), expressions, self.need_of_added(), context);
        Ok(())
    }

    /// Gives the row that a command calls `row` in the window `number` the expression `text`, or removes it when that is empty.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed: the program runs, there is no such watch, or `text` is too long.
    pub(crate) fn change_watch(&mut self, number: WatchNumber, row: &str, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        check_lists_can_change(context)?;
        let index = self.watch_index(number, row)?;
        let expression = line_of(text)?;
        if expression.is_empty() {
            self.take_watches_away(number, &[index], context);
            return Ok(());
        }
        let changed = self.watches.lists.of_mut(number).remove(index);
        self.let_go_of_watch(WatchPlace { holder: number.into(), id: changed.id }, context);
        self.insert_watches((number, index), vec![expression], self.need_of_added(), context);
        Ok(())
    }

    /// Moves the row that a command calls `row` in the window `number` before the row `before`, or to the end.
    ///
    /// # Errors
    ///
    /// Returns why nothing was moved: the program runs, or there is no such watch.
    pub(crate) fn move_watch(&mut self, number: WatchNumber, row: &str, before: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        check_lists_can_change(context)?;
        let from = self.watch_index(number, row)?;
        let to = before.map(|other| self.watch_index(number, other)).transpose()?;
        let list = self.watches.lists.of_mut(number);
        let moved = list.remove(from);
        let id = moved.id;
        // The rows below the one that was taken out have moved up.
        let index = to.map_or(list.len(), |place| if place > from { place.saturating_sub(1) } else { place });
        list.insert(index, moved);
        self.finish_change(number, VariableRowKey::Variable(id), context);
        Ok(())
    }

    /// Removes the row that a command calls `row` from the window `number`, or without one all selected watches.
    ///
    /// # Errors
    ///
    /// Returns why nothing was removed: the program runs, or there is no such watch.
    pub(crate) fn remove_watches(&mut self, number: WatchNumber, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        check_lists_can_change(context)?;
        let indexes = match row {
            Some(name) => vec![self.watch_index(number, name)?],
            None => self.selected_watches(number)?,
        };
        self.take_watches_away(number, &indexes, context);
        Ok(())
    }

    /// Removes all watches of the window `number`.
    ///
    /// # Errors
    ///
    /// Returns why nothing was removed: the program runs, or there are none.
    pub(crate) fn clear_watches(&mut self, number: WatchNumber, context: &mut Context<'_, Self>) -> Result<(), String> {
        check_lists_can_change(context)?;
        let indexes: Vec<usize> = (0..self.watches.lists.of(number).len()).collect();
        if indexes.is_empty() {
            return Err("There are no watches in this window.".to_owned());
        }
        self.take_watches_away(number, &indexes, context);
        Ok(())
    }

    /// Adds the whole expression of the row that a command calls `row` in the window `kind`, or of the selected one, to the end of a Watch: the same window
    /// when it is one, and otherwise Watch 1 (VARIABLES-082, VARIABLES-110). Returns which one that is. What comes from the dialog is evaluated there only if
    /// that changes nothing (VARIABLES-136).
    ///
    /// # Errors
    ///
    /// Returns why nothing was added: the program runs, there is no such row or it names no expression, the window is full, or an agent asks for a row of the
    /// dialog that a person has.
    pub(crate) fn add_watch_of_row(&mut self, kind: VariablesWindowKind, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<WatchNumber, String> {
        let mut need = self.need_of_added();
        if kind == VariablesWindowKind::QuickWatch {
            self.use_quick_watch(context)?;
            need = WatchNeed::Look;
        }
        let view = self.view(kind);
        let found = match row {
            Some(name) => view.row_called(name)?,
            None => view.selection.current_selected(&view.rows).and_then(|key| view.rows.row_of(key)).ok_or("No variable is selected.")?,
        };
        let expression = found.expression().ok_or("This row names no expression that could be watched.")?.to_owned();
        let number = kind.watch().unwrap_or_default();
        self.add_watch_with((number, None), &expression, need, context)?;
        Ok(number)
    }

    /// Returns whether a watch is selected in the window `number`, and not only members and the empty row.
    pub(crate) fn has_selected_watch(&self, number: WatchNumber) -> bool {
        self.selected_watches(number).is_ok()
    }

    /// Has the row that a command calls `row` in `holder` evaluated again, whatever that does.
    ///
    /// # Errors
    ///
    /// Returns why it is not evaluated: there is no such watch, the program is not paused, it is being evaluated already, or an agent asks for the dialog that
    /// a person has.
    pub(crate) fn request_watch(&mut self, holder: WatchHolder, row: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if holder == WatchHolder::QuickWatch {
            self.use_quick_watch(context)?;
        }
        let index = self.watch_index(holder, row)?;
        if !self.is_paused {
            return Err(ONLY_IN_A_PAUSE.to_owned());
        }
        let Some(watch) = self.watches.lists.of(holder).get(index) else { return Err(ONLY_A_WATCH.to_owned()) };
        let (place, is_awaited) = (WatchPlace { holder, id: watch.id }, watch.need == WatchNeed::Run);
        let running = self.watches.running.as_ref().filter(|running| running.place == place && running.is_wanted);
        if is_awaited || running.is_some_and(|running| running.rule == EffectsRule::Run) {
            return Err("The expression is being evaluated already.".to_owned());
        }
        let origin = CommandDispatcher::origin(context);
        // What was begun without being asked for would leave out what has effects.
        self.abandon_watch(place, context);
        if let Some(requested) = self.watches.watch_mut(place) {
            requested.request(origin);
        }
        self.use_window(holder.into());
        self.evaluate_next(context);
        self.show_watch_windows([holder], context);
        Ok(())
    }

    /// Returns where the watch is in the list of `holder` whose row a command calls `row`.
    fn watch_index(&self, holder: impl Into<WatchHolder>, row: &str) -> Result<usize, String> {
        let holder = holder.into();
        let key = self.view(VariablesWindowKind::from(holder)).row_called(row)?.key;
        self.index_of_key(holder, key).ok_or_else(|| ONLY_A_WATCH.to_owned())
    }

    /// Returns where the watch is in the list of `holder` that has the row `key`.
    pub(crate) fn index_of_key(&self, holder: impl Into<WatchHolder>, key: VariableRowKey) -> Option<usize> {
        self.watches.lists.of(holder).iter().position(|watch| VariableRowKey::Variable(watch.id) == key)
    }

    /// Returns where the selected watches of the window `number` are in its list, top down. Members that are selected too do not count.
    fn selected_watches(&self, number: WatchNumber) -> Result<Vec<usize>, String> {
        let view = self.view(VariablesWindowKind::Watch(number));
        let selected = view.selection.positions(&view.rows);
        if selected.into_iter().all(|position| position >= view.rows.filled_count()) {
            return Err("No watch is selected.".to_owned());
        }
        let list = self.watches.lists.of(number).iter().enumerate();
        let indexes: Vec<usize> = list.filter(|(_, watch)| view.selection.contains(VariableRowKey::Variable(watch.id))).map(|(index, _)| index).collect();
        if indexes.is_empty() { Err(ONLY_A_WATCH.to_owned()) } else { Ok(indexes) }
    }

    /// Puts new watches of `expressions`, which have to be evaluated as `need` says, at `index` in the list of the window `number`, dims those with effects
    /// there, and selects the first of the new ones (VARIABLES-087).
    fn insert_watches(&mut self, (number, index): (WatchNumber, usize), expressions: Vec<String>, need: WatchNeed, context: &mut Context<'_, Self>) {
        let is_of_newest_call = self.frame.as_ref().is_some_and(|frame| frame.is_newest);
        let origin = CommandDispatcher::origin(context);
        let mut added: Vec<Watch> = expressions.into_iter().map(|expression| self.watches.create(expression, need)).collect();
        for watch in &mut added {
            watch.asked_by = origin;
            watch.is_for_coming_calls = self.awaits_frames;
        }
        let (first, list) = (added.first().map(|watch| watch.id), self.watches.lists.of_mut(number));
        for other in list.iter_mut() {
            other.leave_if_effectful(is_of_newest_call);
        }
        list.splice(index..index, added);
        self.finish_change(number, first.map_or(VariableRowKey::Empty, VariableRowKey::Variable), context);
    }

    /// Takes the watches at `indexes`, which go up, out of the list of the window `number`, and selects what takes the place of the first one, or else the
    /// last, or the empty row.
    fn take_watches_away(&mut self, number: WatchNumber, indexes: &[usize], context: &mut Context<'_, Self>) {
        let list = mem::take(self.watches.lists.of_mut(number));
        let (removed, kept): (Vec<_>, Vec<_>) = list.into_iter().enumerate().partition(|(index, _)| indexes.binary_search(index).is_ok());
        let kept: Vec<Watch> = kept.into_iter().map(|(_, watch)| watch).collect();
        let place = indexes.first().copied().unwrap_or_default().min(kept.len().saturating_sub(1));
        let next = kept.get(place).map_or(VariableRowKey::Empty, |watch| VariableRowKey::Variable(watch.id));
        *self.watches.lists.of_mut(number) = kept;
        for (_, watch) in removed {
            self.let_go_of_watch(WatchPlace { holder: number.into(), id: watch.id }, context);
        }
        self.finish_change(number, next, context);
    }

    /// Lets go of the evaluation, the open rows and the text box of the watch that was at `place`.
    pub(crate) fn let_go_of_watch(&mut self, place: WatchPlace, context: &mut Context<'_, Self>) {
        self.abandon_watch(place, context);
        let kind = VariablesWindowKind::from(place.holder);
        if self.text_box(kind).is_some_and(|open| open.key == VariableRowKey::Variable(place.id)) {
            self.close_box(kind, context);
        }
        self.watch_views.of_mut(place.holder).expanded.remove(&place.id);
    }

    /// Keeps and shows the list of the window `number` as it is now, has what is new in it evaluated, and selects the row `selected`.
    fn finish_change(&mut self, number: WatchNumber, selected: VariableRowKey, context: &mut Context<'_, Self>) {
        self.remember_watches();
        self.evaluate_next(context);
        self.show_watch_windows([number.into()], context);
        self.select_key(VariablesWindowKind::Watch(number), selected, SelectionChange::Only, context);
    }
}

/// Checks whether the lists can be changed now (VARIABLES-089).
///
/// # Errors
///
/// Returns that the program runs.
pub(crate) fn check_lists_can_change(app: &App) -> Result<(), String> {
    match DebugService::phase(app) {
        DebugPhase::Stopped | DebugPhase::Paused => Ok(()),
        DebugPhase::Starting | DebugPhase::Running => Err(ONLY_WITHOUT_RUNNING.to_owned()),
    }
}

/// Returns `text` as the expression of a watch: one line without spaces around it (VARIABLES-119, VARIABLES-130).
///
/// # Errors
///
/// Returns that it is empty or too long.
pub(crate) fn expression_of(text: &str) -> Result<String, String> {
    let expression = line_of(text)?;
    if expression.is_empty() { Err("An expression must not be empty.".to_owned()) } else { Ok(expression) }
}

/// Returns the name in `line`, a row as Copy puts it on the clipboard. The name comes first, and there is no tab inside of it (VARIABLES-067).
fn name_in_copied_row(line: &str) -> &str {
    line.split_once('\t').map_or(line, |(name, _)| name)
}

/// Returns `text` as one line without spaces around it, which is empty when there is nothing in it that could be an expression.
///
/// # Errors
///
/// Returns that it is too long, whatever its characters are: nothing is cut off (VARIABLES-139).
pub(crate) fn line_of(text: &str) -> Result<String, String> {
    // The limit is looked at first, so that a text of any length costs no more than one that fits.
    if text.encode_utf16().nth(LONGEST_WATCH).is_some() {
        return Err("An expression can have at most 4,096 characters.".to_owned());
    }
    let line: String = characters_in_one_line(text).collect();
    Ok(line.trim().to_owned())
}
