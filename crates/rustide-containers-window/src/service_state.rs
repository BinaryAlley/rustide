//! What the states `containers.window` and `containers.details` give of the [`ContainersService`] (CONTAINERS-103, CONTAINERS-121).

use gpui::App;
use rustide_user_interface::{AgentPermissions, ColumnList, StatePart, menu_rows_state, tool_window_tabs_state, toolbar_state};
use serde_json::{Map, Value, json};

use crate::{
    READ_CONTAINER_CONTENTS,
    containers_service::ContainersService,
    detail_rows::DetailRows,
    detail_tab::DetailTab,
    list_row::{ListRow, RowKind},
    list_tab::ListTab,
    selection::Selection,
    window_commands::SHOW_ALL_CONTAINERS,
    window_controls::{context_menu, detail_tabs, filter_rows, list_tabs, list_toolbar, logs_toolbar},
};

/// The state of the left pane.
pub(crate) const WINDOW_STATE: &str = "containers.window";

/// The state of the selected detail tab.
pub(crate) const DETAILS_STATE: &str = "containers.details";

/// What the state of the details says in place of what an AI agent may not read (CONTAINERS-103).
const WITHHELD_TEXT: &str = "Withheld from AI agents. The user can allow it with Read Container Contents in Tools > Options > MCP > Dangerous Actions.";

/// What the list says below its rows when the engine listed more than Rustide shows (CONTAINERS-114).
pub(crate) const MORE_ROWS_TEXT: &str = "The container engine listed more than Rustide shows.";

/// The field that holds the identifier of a row whose container or image has an identifier that another row has too (CONTAINERS-121).
const ROW_ID_FIELD: &str = "rowId";

impl ContainersService {
    /// Returns what the left pane shows: the list tabs, the toolbar, the rows of `part` of the selected list, the selection and the actions that ran last.
    pub(crate) fn window_state(&self, app: &App, part: StatePart) -> Value {
        let selected = self.selected_row();
        let shown = self.rows().iter().enumerate().skip(part.start());
        let rows = part.read_items(shown.map(|(position, row)| self.row_state(row, selected == Some(position))));
        let has_item = matches!(self.selection(), Some(Selection::Container { .. } | Selection::Image { .. }));
        let filter = match self.list_tab {
            ListTab::Containers => json!({ "selected": SHOW_ALL_CONTAINERS.as_str(), "rows": menu_rows_state(&filter_rows(), app) }),
            ListTab::Images => Value::Null,
        };
        json!({
            "listTab": self.list_tab.name(),
            "tabs": tool_window_tabs_state(&list_tabs(self.list_tab), app),
            "toolbar": toolbar_state(&list_toolbar(self.list_tab), app),
            "status": self.rows_status(self.list_tab).name(),
            "message": self.list_message(),
            "clientError": self.list_error().and_then(|error| error.client_error()),
            "notice": self.has_more_rows().then_some(MORE_ROWS_TEXT),
            "rows": rows,
            "rowCount": self.rows().len(),
            "firstRow": part.start(),
            "selected": self.selection_state(),
            "filter": filter,
            "operations": self.operations.to_json(),
            "contextMenu": if has_item { menu_rows_state(&context_menu(self.list_tab), app) } else { json!([]) },
        })
    }

    /// Returns what the right pane shows: the detail tabs and the rows of `part` of the selected one, for the selected container or image. The columns are
    /// those of `list`, as the user arranged them. What can hold secrets is left out while AI agents may not read what is inside containers, whoever reads the
    /// state (CONTAINERS-103).
    pub(crate) fn details_state(&self, list: &ColumnList<DetailRows>, app: &App, part: StatePart) -> Value {
        let tab = self.detail_tab();
        let read = self.detail_read(tab);
        let is_withheld = self.subject.is_some() && tab.holds_contents() && !AgentPermissions::is_on(app, &READ_CONTAINER_CONTENTS);
        let has_rows = !is_withheld || !tab.columns_without_contents().is_empty();
        let shown = self.detail_rows();
        let table_rows = shown.table().filter(|_| has_rows).map_or(&[][..], |table| table.rows.as_slice());
        let rows = part.read_items(table_rows.iter().skip(part.start()).map(|cells| detail_row_state(tab, cells, is_withheld)));
        let subject = match &self.subject {
            Some(Selection::Container { id, .. } | Selection::Image { id, .. }) => Some(id.as_str()),
            Some(Selection::Group(_)) | None => None,
        };
        json!({
            "detailTab": tab.name(),
            "tabs": tool_window_tabs_state(&detail_tabs(self.list_tab, tab), app),
            "subject": subject,
            "status": if subject.is_some() { read.status.name() } else { "not-read" },
            "message": self.detail_message(),
            "notice": self.detail_notice(),
            "clientError": read.client_error().filter(|_| subject.is_some() && !is_withheld),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "rows": rows,
            "rowCount": table_rows.len(),
            "firstRow": part.start(),
            "withheld": is_withheld.then_some(WITHHELD_TEXT),
            "toolbar": if tab == DetailTab::Logs { toolbar_state(&logs_toolbar(), app) } else { json!([]) },
        })
    }

    /// Returns `row` of the selected list as state, as the selected row when `is_selected`.
    fn row_state(&self, row: &ListRow, is_selected: bool) -> Value {
        let kind = match row.kind {
            RowKind::Group => "group",
            RowKind::Container(_) => "container",
            RowKind::Image(_) => "image",
        };
        let mut state = Map::new();
        state.insert("kind".to_owned(), json!(kind));
        state.insert("text".to_owned(), json!(row.text));
        state.insert("depth".to_owned(), json!(row.depth()));
        state.insert("isExpanded".to_owned(), json!(row.is_expanded));
        state.insert("isSelected".to_owned(), json!(is_selected));
        if let Some(entry) = self.container_of(row) {
            state.extend(
                [("id", &entry.id), ("name", &entry.name), ("image", &entry.image), ("state", &entry.state)].map(|(name, text)| (name.to_owned(), json!(text))),
            );
        }
        if let Some(entry) = self.image_of(row) {
            state.insert("id".to_owned(), json!(entry.id));
            state.insert("reference".to_owned(), json!(entry.reference));
        }
        if let Some(row_id) = self.needed_row_id(row.kind) {
            state.insert(ROW_ID_FIELD.to_owned(), json!(row_id));
        }
        Value::Object(state)
    }

    /// Returns the selected row of the selected list as state, or `null`.
    fn selection_state(&self) -> Value {
        let mut state = match self.selection() {
            Some(Selection::Group(name)) => json!({ "kind": "group", "name": name }),
            Some(selection @ Selection::Container { id, .. }) => {
                let name = self.container_selected_by(selection).map(|entry| entry.name.as_str());
                json!({ "kind": "container", "id": id, "name": name })
            }
            Some(Selection::Image { id, reference, .. }) => json!({ "kind": "image", "id": id, "reference": reference }),
            None => Value::Null,
        };
        if let (Some(fields), Some(row_id)) = (state.as_object_mut(), self.needed_row_id_of_selection()) {
            fields.insert(ROW_ID_FIELD.to_owned(), json!(row_id));
        }
        state
    }
}

/// Returns the row with the cells `cells` of the detail tab `tab` as state: each cell by the identifier of its column, or the line of a tab that shows text.
/// What can hold secrets is left out when `is_withheld`, such as the value of an environment variable.
fn detail_row_state(tab: DetailTab, cells: &[String], is_withheld: bool) -> Value {
    let columns = tab.columns();
    if columns.is_empty() {
        return json!({ "text": cells.first() });
    }
    let is_given = |id: &str| !is_withheld || tab.columns_without_contents().contains(&id);
    let fields = columns.iter().zip(cells).filter(|((id, _), _)| is_given(id)).map(|((id, _), cell)| ((*id).to_owned(), json!(cell)));
    Value::Object(fields.collect())
}
