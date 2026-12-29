//! What the user selects among the results, and going to them (FINDFILES-034, FINDFILES-035).

use std::collections::HashSet;

use gpui::{App, ClipboardItem, Entity};
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_text::ByteOffset;
use rustide_user_interface::{
    CommandDispatcher, DocumentFocus, FileAccess, ListRows as _, SHOW_TOOL_WINDOW, SelectionChange, TextSurfaceFocus, TextSurfaceHandle, ToolWindowId,
    copy_to_clipboard, drop_in_background, go_to_place,
};

use crate::{result_columns::result_line, result_row_key::ResultRowKey, result_set::ResultSet, search_access::SearchAccess};

/// What is answered when there is nothing to go to.
const NO_RESULT: &str = "There is no result to go to.";

impl ResultSet {
    /// Does what choosing the row `text` of the results means. When it becomes the only selected row and is a result, its place is shown, with the focus as
    /// `focus` says. A group is only selected, and so is a row that joins others, because the document can show one place.
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: there is no such row, or the file of the result may not or cannot be opened.
    pub(crate) fn go_to_result(service: &Entity<Self>, text: &str, (change, focus): (SelectionChange, DocumentFocus), app: &mut App) -> Result<(), String> {
        let (key, position) = service.read(app).find_row(text, app)?;
        if let Some(found) = position.filter(|_| change == SelectionChange::Only) {
            return Self::go_to_position(service, found, focus, app);
        }
        Self::select(service, key, change, app);
        Ok(())
    }

    /// Selects the row `text` of the results in the way `change` says, without going there (FINDFILES-074).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: there is no such row, or the file of the result may not be opened.
    pub(crate) fn select_result(service: &Entity<Self>, text: &str, change: SelectionChange, app: &mut App) -> Result<(), String> {
        let (key, _) = service.read(app).find_row(text, app)?;
        Self::select(service, key, change, app);
        Ok(())
    }

    /// Returns the key of the row `text`, and its position among the results when it is one. An agent from which the results are withheld is told that, whether
    /// there is such a row or not (DEBUGRUN-082).
    fn find_row(&self, text: &str, app: &App) -> Result<(ResultRowKey, Option<usize>), String> {
        self.check_reading(app)?;
        // A result that the filters hide is still in the state, which agents read.
        let is_there = |key: &ResultRowKey| self.position_of_result(*key).is_some() || self.results.rows().position(*key).is_some();
        let key = ResultRowKey::from_text(text).filter(is_there).ok_or_else(|| format!("There is no result with the id \"{text}\"."))?;
        let position = self.position_of_result(key);
        position.map_or(Ok(()), |found| self.check_result(found, app))?;
        Ok((key, position))
    }

    /// Goes to the result after the row that was selected last, or with `is_forward` off to the one before it, and begins again at the other end
    /// (FINDFILES-035). Results that are hidden are left out. An agent skips the results in files that it may not use (FINDFILES-064).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened. For an agent from which the results are withheld that is always the same.
    pub(crate) fn go_to_neighbor(service: &Entity<Self>, is_forward: bool, app: &mut App) -> Result<(), String> {
        let this = service.read(app);
        this.check_reading(app)?;
        let rows = this.results.rows();
        let count = rows.shown_count();
        let (mut position, mut remaining) = (this.position_to_go_on_from(is_forward), count);
        // In another order than that of the search the results of a file can stand far apart.
        let mut closed_files = HashSet::new();
        while remaining > 0 {
            position = if is_forward {
                position.saturating_add(1).checked_rem(count).unwrap_or_default()
            } else {
                position.checked_sub(1).unwrap_or_else(|| count.saturating_sub(1))
            };
            let found = rows.position_of_shown(position).map(|found| (found, rows.file_index(found)));
            if let Some((found, file)) = found.filter(|(_, file)| !closed_files.contains(file)) {
                if this.check_result(found, app).is_ok() {
                    return Self::go_to_position(service, found, DocumentFocus::Moves, app);
                }
                closed_files.insert(file);
            }
            // The other results in the file are as closed as this one.
            let closed = rows.shown_in_same_file(position);
            remaining = remaining.saturating_sub(closed.len().max(1));
            position = if is_forward { closed.end.saturating_sub(1) } else { closed.start };
        }
        Err(NO_RESULT.to_owned())
    }

    /// Puts a line for each selected result that is shown on the clipboard, in the order of the list: the path, the line in parentheses and the text
    /// (FINDFILES-034).
    ///
    /// # Errors
    ///
    /// Returns that there is none, that the results are withheld from the agent that copies, or that one is in a file from a folder that is closed to agents
    /// (MCPOPTIONS-054) or is a line of a tool window about such a file (OUTPUT-063).
    pub(crate) fn copy_selected(&self, app: &App) -> Result<(), String> {
        self.check_reading(app)?;
        let rows = self.results.rows();
        let shown = self.selection.keys().filter(|key| rows.is_shown_result(*key));
        // They are copied as they stand in the list.
        let mut positions: Vec<(usize, usize)> = shown.filter_map(|key| rows.position(key).zip(self.position_of_result(key))).collect();
        positions.sort_unstable();
        let access = FileAccess::now(app);
        if !access.is_unrestricted() {
            for listed in positions.iter().filter_map(|(_, position)| self.results.at(*position)) {
                if listed.file.is_of_tool_window() {
                    listed.file.withheld_text(listed.result, &access, app).map_or(Ok(()), Err)?;
                } else {
                    access.check_not_closed(&listed.file.path, Some(&listed.file.destination))?;
                }
            }
        }
        let line = |(_, position)| {
            let listed = self.results.at(position)?;
            Some(result_line(&listed.file.path, listed.place(&self.edits).line, &listed.result.text))
        };
        let lines: Vec<String> = positions.into_iter().filter_map(line).collect();
        if lines.is_empty() {
            return Err("No result is selected.".to_owned());
        }
        copy_to_clipboard(ClipboardItem::new_string(lines.join("\n")), app);
        Ok(())
    }

    /// Returns the position among the results of the row `key`, or `None` when it is a group or gone.
    fn position_of_result(&self, key: ResultRowKey) -> Option<usize> {
        match key {
            ResultRowKey::Result(id) => self.results.position_of(id),
            ResultRowKey::Folder { .. } | ResultRowKey::File { .. } | ResultRowKey::Group { .. } | ResultRowKey::Search => None,
        }
    }

    /// Returns the position among the shown results from which the next or the previous result is looked for: that of the result selected last, or one that
    /// leads to the first result in the group selected last, or to the last one before it. Going on from before the first result, or from behind the last one,
    /// leads to all of them.
    fn position_to_go_on_from(&self, is_forward: bool) -> usize {
        let rows = self.results.rows();
        let before_first = if is_forward { rows.shown_count().saturating_sub(1) } else { 0 };
        let Some(key) = self.selection.current(rows) else { return before_first };
        let found = rows.position(key).map_or(0, |row| rows.result_in_or_behind(row));
        let is_group = self.position_of_result(key).is_none();
        if is_group && is_forward { found.checked_sub(1).unwrap_or(before_first) } else { found }
    }

    /// Selects the row `key` in the way `change` says.
    pub(crate) fn select(service: &Entity<Self>, key: ResultRowKey, change: SelectionChange, app: &mut App) {
        service.update(app, |this, context| {
            let released = this.selection.select(this.results.rows(), key, change);
            drop_in_background(released, context);
            context.notify();
        });
    }

    /// Checks whether whoever asks right now may open the file of the result at `position` (FINDFILES-064).
    ///
    /// # Errors
    ///
    /// Returns why not, or that there is no such result.
    fn check_result(&self, position: usize, app: &App) -> Result<(), String> {
        let listed = self.results.at(position).ok_or_else(|| NO_RESULT.to_owned())?;
        if listed.file.is_of_tool_window() {
            return self.check_reading(app);
        }
        SearchAccess::check_for(&FileAccess::now(app), &listed.file.path, &listed.file.destination)
    }

    /// Goes to the result at `position`, with the focus as `focus` says, and selects it.
    fn go_to_position(service: &Entity<Self>, position: usize, focus: DocumentFocus, app: &mut App) -> Result<(), String> {
        let this = service.read(app);
        let listed = this.results.at(position).ok_or_else(|| NO_RESULT.to_owned())?;
        let (id, place) = (listed.id, listed.place(&this.edits));
        if listed.file.is_of_tool_window() {
            let found = this.searched_tool_windows().find_map(|part| Some((part.tool_window()?, part.surface().clone(), part.place_of(listed.result, app)?)));
            let (tool_window, surface, offset) = found.ok_or("This line is not there any more.")?;
            show_in_tool_window(tool_window, &surface, offset, focus, app)?;
            Self::select(service, ResultRowKey::Result(id), SelectionChange::Only, app);
            return Ok(());
        }
        // The file may have been opened since, by another way to write its path.
        let path = this.places.open_path(&listed.file.path, app).unwrap_or_else(|| listed.file.path.clone());
        let documents = this.places.documents().clone();
        go_to_place(&documents, &path, Some(place..place), focus, app)?;
        Self::select(service, ResultRowKey::Result(id), SelectionChange::Only, app);
        Ok(())
    }
}

/// Selects `offset` in the text of `tool_window`. When the focus moves there, as `focus` says, the tool window is shown too. Otherwise it stays as it is,
/// because it can lie in the same place as the results.
///
/// # Errors
///
/// Returns why the tool window cannot be shown.
fn show_in_tool_window(tool_window: ToolWindowId, surface: &TextSurfaceHandle, offset: ByteOffset, focus: DocumentFocus, app: &mut App) -> Result<(), String> {
    if focus == DocumentFocus::Moves {
        let arguments = CommandArguments::default().with("toolWindow", tool_window.as_str());
        if let CommandOutcome::Failed { message } = CommandDispatcher::run(SHOW_TOOL_WINDOW, &arguments, app) {
            return Err(message);
        }
        surface.focus(TextSurfaceFocus::Text, app);
    }
    surface.select_range(offset..offset, app);
    Ok(())
}
