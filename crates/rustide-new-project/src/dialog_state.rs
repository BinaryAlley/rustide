//! What the state `new-project.dialog` says of the dialog for new projects: [`dialog_state`] (NEWPROJ-102).

use rustide_host_protocol::ProjectKindOptionType;
use rustide_user_interface::{FileAccess, StatePart};
use serde_json::{Map, Value, json};

use crate::{
    dialog_form::DialogPage,
    kind_filters::{KindFilter, KindFilters},
    kind_row::KindRow,
    kind_rows::KindRows,
    new_project_dialog::NewProjectDialog,
    option_page::{OptionPage, OptionRow},
    place_page::PlacePage,
};

/// Returns the part `part` of `dialog`, with the kinds `used` last, as state for the one who has `access`, or null while the dialog is closed. An agent reads
/// that it is open and on which page, and nothing of the kinds, among which the user's own can be, nor of what the user looks for or types.
pub(crate) fn dialog_state(dialog: &NewProjectDialog, used: &KindRows, access: &FileAccess, part: StatePart) -> Value {
    let Some(form) = dialog.form() else { return Value::Null };
    let is_a_persons = access.is_unrestricted();
    let page = &form.kinds;
    let none = KindRows::default();
    let rows = if is_a_persons { page.rows() } else { &none };
    let for_person = |value: Value| if is_a_persons { value } else { Value::Null };
    json!({
        "page": form.page.word(),
        "heading": form.heading(),
        "purpose": form.purpose.word(),
        "solutionFolder": for_person(json!(form.purpose.solution_folder())),
        "isListing": page.is_listing(),
        "listMessage": page.message().filter(|_| is_a_persons).map(|message| message.text().to_owned()),
        "search": for_person(json!(page.search_text())),
        "filters": for_person(filters_state(page.filters())),
        "filterValues": for_person(values_state(page.rows())),
        "usedKinds": for_person(used.shown_rows().map(name_state).collect()),
        "selectedKind": for_person(json!(dialog.selected_kind().map(name_state))),
        // After the first page it says something about the disk.
        "canGoOn": (is_a_persons || form.page == DialogPage::Kind).then(|| dialog.can_go_on()),
        "place": (is_a_persons && form.page == DialogPage::Place).then(|| place_state(&form.place)),
        "options": (is_a_persons && form.page == DialogPage::Options).then(|| options_state(&form.options)),
        "isCreating": dialog.is_creating(),
        "failure": for_person(json!(form.failure)),
        "kindCount": rows.shown_rows().count(),
        "firstKind": part.start(),
        "kinds": part.read_items(rows.shown_rows().skip(part.start()).map(row_state)),
    })
}

/// Returns what a person sees on the second page.
fn place_state(place: &PlacePage) -> Value {
    let problems = place.problems();
    let solution_name = place.solution_name();
    json!({
        "projectName": place.name(),
        "projectNameProblem": problems.name,
        "location": place.location(),
        "locationProblem": problems.location,
        "locations": place.locations(),
        "solution": place.goal().word(),
        "canChooseSolution": place.is_goal_free(),
        "canChangeSolutionName": solution_name.as_ref().map(|_| place.can_name_solution()),
        "solutionName": solution_name,
        "solutionNameProblem": problems.solution_name,
        "isSameDirectory": place.is_same_directory(),
        "folder": place.folder(),
        "folderProblem": problems.folder,
        "isLooking": place.question().is_some(),
    })
}

/// Returns what a person sees on the third page.
fn options_state(options: &OptionPage) -> Value {
    json!({
        "framework": options.framework(),
        "frameworks": options.frameworks().into_iter().map(|framework| json!({ "value": framework.value, "name": framework.name })).collect::<Vec<_>>(),
        "options": options.rows().iter().map(option_state).collect::<Vec<_>>(),
    })
}

/// Returns what a person sees of the option in `row`.
fn option_state(row: &OptionRow) -> Value {
    let option = &row.option;
    let (word, choices) = match &option.option_type {
        ProjectKindOptionType::Choice { choices } => ("choice", choices.as_slice()),
        ProjectKindOptionType::YesNo => ("yesNo", &[][..]),
        ProjectKindOptionType::Text => ("text", &[][..]),
        ProjectKindOptionType::Number => ("number", &[][..]),
    };
    json!({
        "name": option.name,
        "displayName": option.display_name,
        "description": option.description,
        "type": word,
        "choices": choices.iter().map(|choice| json!({ "value": choice.value, "displayName": choice.display_name })).collect::<Vec<_>>(),
        "value": row.value,
        "canChange": row.is_usable,
        "problem": row.problem(),
    })
}

/// Returns what each filter is set to, with null for the row that leaves out nothing.
fn filters_state(filters: &KindFilters) -> Value {
    KindFilter::ALL.into_iter().map(|filter| (filter.word().to_owned(), json!(filters.value(filter)))).collect::<Map<_, _>>().into()
}

/// Returns the values that each filter offers for `rows`.
fn values_state(rows: &KindRows) -> Value {
    KindFilter::ALL.into_iter().map(|filter| (filter.word().to_owned(), json!(rows.values(filter)))).collect::<Map<_, _>>().into()
}

/// Returns what tells the kind in `row` apart from the others.
fn name_state(row: &KindRow) -> Value {
    with_group(row, json!({ "kind": row.name.kind, "language": row.name.language }))
}

/// Returns `state`, what is said of the kind in `row`, with its group when nothing else tells it apart (NEWPROJ-117).
fn with_group(row: &KindRow, mut state: Value) -> Value {
    if let Some(fields) = state.as_object_mut().filter(|_| row.has_double) {
        fields.insert("group".to_owned(), json!(row.kind.group));
    }
    state
}

/// Returns what a person sees in `row`.
fn row_state(row: &KindRow) -> Value {
    let state = json!({
        "kind": row.name.kind,
        "language": row.name.language,
        "name": row.kind.name,
        "description": row.description,
        "labels": row.labels().collect::<Vec<_>>(),
    });
    with_group(row, state)
}
