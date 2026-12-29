//! What the box shows as state, for agents and tests (GOTOALL-019, GOTOALL-021).

use std::rc::Rc;

use gpui::{App, Entity, Task};
use rustide_text_search::SearchOption;
use rustide_user_interface::{AgentPermissions, FileAccess, RegistrationError, StatePart, StateRegistry};
use serde_json::{Map, Value, json};

use crate::{
    GoToAll,
    box_session::{BoxOwner, BoxSession},
    found_row::FoundRow,
    search_filter::SearchFilter,
};

/// The identifier of the state.
pub(crate) const STATE: &str = "go-to-all";

/// What agents read about it.
const DESCRIPTION: &str = "Go To All, which finds files, types, members and lines of text. Its list is `rows`, from firstRow on out of rowCount, the best match first: each with its number, its kind (type, member, file, line, recent-file), title, detail, place, path, line and column, and which is selected; marks are the bytes of the title that match, and placeMarks those of the place. text is the whole text of the field, with filter, scope and the options for text. isSearching says that rows are still coming, isIncomplete that the solution is not known completely yet, hasMore that more was found than is kept, and message why there is no search or why a row could not be gone to. Without a text, and with the filter recent-files, the rows are the files that were open last. preview has the lines around the selected row. Rows in files that are closed to the agent are left out and not counted; isPartWithheld says so, in place of hasMore. isOpen says whether anybody has it open, and isOpenByPerson that a person has, in which case agents can only read.";

/// The lines of the preview that the state tells, before and behind that of the selected row.
const PREVIEW_LINES: usize = 10;

/// Registers the state. Before an agent reads it, it is looked up where the files lie now.
///
/// # Errors
///
/// Returns that a state with the identifier is registered already.
pub(crate) fn register_state(app: &mut App, feature: &Entity<GoToAll>) -> Result<(), RegistrationError> {
    let (read, prepared) = (feature.clone(), feature.clone());
    let reader = move |reader_app: &App, part: StatePart| state(read.read(reader_app), part, reader_app);
    StateRegistry::register_long(app, STATE, DESCRIPTION, Rc::new(reader)).map_err(|id| RegistrationError::DuplicateState { id })?;
    let prepare = move |prepare_app: &mut App| -> Task<()> { prepared.update(prepare_app, GoToAll::look_for_reading) };
    StateRegistry::set_preparation(app, STATE, Rc::new(prepare));
    Ok(())
}

/// Returns the state with `part` of the rows.
fn state(feature: &GoToAll, part: StatePart, app: &App) -> Value {
    let Some(session) = &feature.session else {
        return json!({ "isOpen": false, "isOpenByPerson": false, "rowCount": 0, "firstRow": part.start(), "rows": [] });
    };
    let mut fields = Map::new();
    fields.insert("isOpen".to_owned(), true.into());
    fields.insert("isOpenByPerson".to_owned(), (session.owner == BoxOwner::Person).into());
    let text = match AgentPermissions::read(app, &session.typed) {
        Ok(text) => text,
        Err(withheld) => {
            // The rows would tell the word too.
            fields.insert("withheld".to_owned(), withheld.into());
            fields.insert("rowCount".to_owned(), 0.into());
            fields.insert("firstRow".to_owned(), part.start().into());
            fields.insert("rows".to_owned(), json!([]));
            return Value::Object(fields);
        }
    };
    let filter = session.query().filter;
    let told = feature.told_rows(app);
    let is_part_withheld = told.len() < session.rows.len();
    let access = FileAccess::now(app);
    let rows = told.iter().enumerate().skip(part.start()).filter_map(|(number, position)| {
        let row = session.rows.get(*position)?;
        Some(row_state(row, (number, *position == session.selected), &access))
    });
    fields.insert("text".to_owned(), text.clone().into());
    fields.insert("filter".to_owned(), filter.map(SearchFilter::name).into());
    fields.insert("scope".to_owned(), session.choices.scope(filter).name().into());
    let options: Map<String, Value> = SearchOption::ALL.into_iter().map(|option| (option.name().to_owned(), session.choices.is_on(option).into())).collect();
    fields.insert("options".to_owned(), options.into());
    fields.insert("isSearching".to_owned(), session.is_searching().into());
    fields.insert("isIncomplete".to_owned(), feature.is_incomplete(app).into());
    let message = session.message.as_ref().map(|message| AgentPermissions::read(app, message).cloned().unwrap_or_else(|withheld| withheld));
    fields.insert("message".to_owned(), message.into());
    fields.insert("rowCount".to_owned(), told.len().into());
    fields.insert("firstRow".to_owned(), part.start().into());
    if is_part_withheld {
        fields.insert("isPartWithheld".to_owned(), true.into());
    } else {
        fields.insert("hasMore".to_owned(), session.has_more.into());
    }
    fields.insert("showsPreview".to_owned(), session.choices.shows_preview.into());
    fields.insert("preview".to_owned(), preview_state(feature, session, app));
    fields.insert("rows".to_owned(), part.read_items(rows).into());
    Value::Object(fields)
}

/// Returns `row` as state, with its number and whether it is selected, for somebody with `access`.
fn row_state(row: &FoundRow, (number, is_selected): (usize, bool), access: &FileAccess) -> Value {
    json!({
        "number": number,
        "kind": row.kind.name(),
        "title": row.title,
        "marks": row.title_marks.iter().map(|mark| [mark.start, mark.end]).collect::<Vec<_>>(),
        "detail": row.detail,
        "place": row.place.text(access),
        "placeMarks": row.place.marks().iter().map(|mark| [mark.start, mark.end]).collect::<Vec<_>>(),
        "path": row.path.display().to_string(),
        "line": row.position.map(|position| position.line),
        "column": row.position.and_then(|position| position.column),
        "isSelected": is_selected,
    })
}

/// Returns the preview as state, or `null` when there is none or nothing of it may be told.
fn preview_state(feature: &GoToAll, session: &BoxSession, app: &App) -> Value {
    let Some(preview) = &session.preview else { return Value::Null };
    let access = FileAccess::now(app);
    if !access.is_unrestricted() && !preview.row.is_for(&access, feature.destinations.get(&preview.row.path)) {
        return Value::Null;
    }
    let path = preview.row.path.display().to_string();
    if let Err(withheld) = access.check_text(&preview.row.path, feature.destinations.get(&preview.row.path)) {
        return json!({ "path": path, "withheld": withheld });
    }
    match preview.editor.read(app).lines_around_caret(PREVIEW_LINES) {
        Ok(Some((first_line, lines))) => json!({ "path": path, "isLoading": false, "firstLine": first_line, "lines": lines }),
        Ok(None) => json!({ "path": path, "isLoading": true }),
        Err(message) => json!({ "path": path, "isLoading": false, "message": message }),
    }
}
