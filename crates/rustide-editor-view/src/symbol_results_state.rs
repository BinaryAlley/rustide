//! The [`ToldResults`] type: what whoever reads the state of a results window is told of its places (FINDREF-022).

use std::collections::HashMap;

use gpui::App;
use rustide_language::{DescriptionPart, ReferenceDefinition, ReferenceKind};
use rustide_syntax::Classification;
use rustide_user_interface::{AgentPermissions, FileAccess, StatePart};
use serde_json::{Map, Value, json};

use crate::{
    symbol_result_arrangement::SymbolResultGroup,
    symbol_result_files::SymbolResultFile,
    symbol_result_grouping::GroupLevel,
    symbol_results::{SEARCH_FAILED, SearchedRelation, SymbolResults},
    symbol_results_rows::{SymbolResultEntry, SymbolResultKey, SymbolResultsRows},
};

/// The places of a results window that a reader is told. A person is told all; an agent only those of references in files that it may read, and every number
/// counts only them.
pub(crate) struct ToldResults<'results> {
    /// The results.
    results: &'results SymbolResults,
    /// What the reader may read.
    access: FileAccess,
    /// The positions of the places that are told among all places, or `None` when all are.
    indexes: Option<Vec<usize>>,
    /// The rows with only these places.
    pub(crate) rows: SymbolResultsRows,
}

impl<'results> ToldResults<'results> {
    /// Returns what of `results` is told with `access`.
    pub(crate) fn new(results: &'results SymbolResults, access: FileAccess) -> Self {
        if access.is_unrestricted() || results.searched() == SearchedRelation::Implementations {
            return Self { results, access, indexes: None, rows: results.rows() };
        }
        let mut asked: HashMap<usize, bool> = HashMap::new();
        let mut is_told = |entry: &SymbolResultEntry| *asked.entry(entry.file.number).or_insert_with(|| can_read(results, &access, &entry.file));
        let indexes: Vec<usize> = results.places().iter_from(0).filter(|(_, entry)| is_told(entry)).map(|(index, _)| index).collect();
        let shown = results.rows();
        let kept = shown.arranged().arrangement.keeping(|index| indexes.binary_search(&index).is_ok());
        let rows = results.rows_of(kept);
        Self { results, access, indexes: Some(indexes), rows }
    }

    /// Returns `text`, which names the symbol, or why the reader is not told of it: the question was asked in a closed file (MCPOPTIONS-054).
    pub(crate) fn named(&self, text: String, app: &App) -> String {
        AgentPermissions::check_needs(app, self.results.symbol_needs()).map_or_else(|refusal| refusal, |()| text)
    }

    /// Returns why the search has not found everything. A reader who may not know the reason is told only that it failed.
    pub(crate) fn problem(&self, app: &App) -> Option<String> {
        let problem = self.results.problem()?;
        Some(AgentPermissions::read(app, problem).cloned().unwrap_or_else(|refusal| format!("{SEARCH_FAILED}. {refusal}")))
    }

    /// Returns how many places are told.
    pub(crate) fn count(&self) -> usize {
        self.indexes.as_ref().map_or_else(|| self.results.places().count(), Vec::len)
    }

    /// Returns the position among all places of the place that the reader knows as `row`.
    pub(crate) fn place_of_row(&self, row: usize) -> Option<usize> {
        match &self.indexes {
            Some(indexes) => indexes.get(row).copied(),
            None => (row < self.results.places().count()).then_some(row),
        }
    }

    /// Returns what the reader knows the place with the position `index` among all places as.
    pub(crate) fn row_of_place(&self, index: usize) -> Option<usize> {
        match &self.indexes {
            Some(indexes) => indexes.binary_search(&index).ok(),
            None => Some(index),
        }
    }

    /// Returns why the reader is not told the code of the place `entry`: its file is in a closed folder (MCPOPTIONS-054). `None` means that it is told.
    pub(crate) fn withheld_code(&self, entry: &SymbolResultEntry) -> Option<String> {
        self.access.check_text(&entry.file.path, self.results.destination(entry.file.number)).err()
    }

    /// Returns whether the reader is told the code around the place with the position `index` among all places.
    pub(crate) fn is_code_told(&self, index: usize) -> bool {
        self.row_of_place(index).is_some() && self.results.places().get(index).is_some_and(|entry| self.withheld_code(entry).is_none())
    }

    /// Returns whether the reader is told of the group `id`.
    pub(crate) fn has_group(&self, id: &str) -> bool {
        self.indexes.is_none() || self.rows.arranged().arrangement.groups().iter().any(|group| group.id() == id)
    }

    /// Returns whether the reader is told that a search runs: until it is known of every file whether the reader may read it, there may be more to come.
    pub(crate) fn is_searching(&self) -> bool {
        self.results.is_searching() || (self.indexes.is_some() && !self.results.knows_all_destinations())
    }

    /// Returns the groups as the state shows them, in the order shown.
    pub(crate) fn groups(&self) -> Vec<Value> {
        let arranged = self.rows.arranged();
        let group_state = |(group, number): (&SymbolResultGroup, &usize)| {
            let mut told = json!({
                "id": group.id(),
                "level": group.level,
                "project": (group.level > 0 || group.named == GroupLevel::Project).then_some(&group.project),
                "definition": group.definition,
                "count": group.count,
                "isCollapsed": self.results.is_collapsed(*number),
                "isSelected": self.results.is_selected(SymbolResultKey::Group(*number)),
            });
            if let Some(fields) = told.as_object_mut().filter(|_| group.named == GroupLevel::File) {
                fields.insert("path".to_owned(), json!(group.project));
            }
            told
        };
        arranged.arrangement.groups().iter().zip(arranged.group_numbers.iter()).map(group_state).collect()
    }

    /// Returns the definitions of references of which a place is told, or all of them for a reader who is told everything.
    pub(crate) fn definitions(&self) -> Vec<Value> {
        let mut counts: HashMap<u32, usize> = HashMap::new();
        let mut count = |entry: &SymbolResultEntry| {
            if let Some(usage) = &entry.usage {
                let known = counts.entry(usage.definition).or_default();
                *known = known.saturating_add(1);
            }
        };
        match &self.indexes {
            Some(indexes) => indexes.iter().filter_map(|index| self.results.places().get(*index)).for_each(&mut count),
            None => self.results.places().iter_from(0).for_each(|(_, entry)| count(entry)),
        }
        let edits = self.results.places().edits();
        let definition_state = |definition: &ReferenceDefinition| {
            let location_count = counts.get(&definition.number).copied().unwrap_or_default();
            if self.indexes.is_some() && location_count == 0 {
                return None;
            }
            let mut told = json!({
                "number": definition.number,
                "code": definition.code.iter().map(|part| part.text.as_str()).collect::<String>(),
                "codeParts": parts_state(&definition.code),
                "locationCount": location_count,
            });
            let declaration = self.results.definitions().declaration(definition.number, &edits);
            let readable = declaration.filter(|(path, _)| self.results.file(path).is_some_and(|file| self.can_read(&file)));
            if let (Some((path, place)), Some(fields)) = (readable, told.as_object_mut()) {
                fields.insert("path".to_owned(), json!(path.to_string_lossy()));
                fields.insert("line".to_owned(), json!(place.line));
                fields.insert("column".to_owned(), json!(place.column));
            }
            Some(told)
        };
        self.results.definitions().iter().filter_map(definition_state).collect()
    }

    /// Returns whether the reader may read `file`.
    fn can_read(&self, file: &SymbolResultFile) -> bool {
        can_read(self.results, &self.access, file)
    }

    /// Returns the places of `part` as the state shows them. Only these are looked at, however many places there are (GODEF-014).
    pub(crate) fn locations(&self, part: StatePart) -> Vec<Value> {
        let places = self.results.places();
        match &self.indexes {
            Some(indexes) => {
                let told = indexes.iter().skip(part.start()).filter_map(|index| Some((*index, places.get(*index)?)));
                part.read_items(told.map(|(index, entry)| self.location(index, entry)))
            }
            None => part.read_items(places.iter_from(part.start()).map(|(index, entry)| self.location(index, entry))),
        }
    }

    /// Returns the place `entry` with the position `index` among all places.
    fn location(&self, index: usize, entry: &SymbolResultEntry) -> Value {
        let start = self.results.places().span(entry).start;
        let withheld = self.withheld_code(entry);
        let mut told = json!({
            "code": withheld.is_none().then_some(&entry.code),
            "codeParts": withheld.is_none().then(|| parts_state(&entry.code_parts)),
            "file": entry.file.name,
            "line": start.line,
            "column": start.column,
            "project": entry.project,
            "path": entry.file.path_text,
            "isSelected": self.results.is_selected(SymbolResultKey::Location(index)),
        });
        if let (Some(usage), Some(fields)) = (&entry.usage, told.as_object_mut()) {
            // Offsets are counted as those of the lines and columns are.
            let units_before = |offset: usize| entry.code.get(..offset).map(|before| before.encode_utf16().count());
            fields.extend(Map::from_iter([
                ("definition".to_owned(), json!(usage.definition)),
                ("kind".to_owned(), json!(kind_name(usage.kind))),
                ("codeStart".to_owned(), json!(units_before(usage.name.start))),
                ("codeEnd".to_owned(), json!(units_before(usage.name.end))),
                ("isShown".to_owned(), json!(self.rows.arranged().arrangement.position(index).is_some())),
            ]));
        }
        if let (Some(words), Some(fields)) = (withheld, told.as_object_mut()) {
            fields.insert("withheld".to_owned(), words.into());
        }
        told
    }
}

/// Returns whether `file` of `results` may be read with `access`. As long as it is not known where its path leads, it may not.
fn can_read(results: &SymbolResults, access: &FileAccess, file: &SymbolResultFile) -> bool {
    access.is_unrestricted() || results.destination(file.number).is_some_and(|known| access.check(&file.path, Some(known)).is_ok())
}

/// Returns the parts of a text with what colors them, as the state shows them.
fn parts_state(parts: &[DescriptionPart]) -> Vec<Value> {
    parts.iter().map(|part| json!({ "text": part.text, "classification": part.classification.map(Classification::name) })).collect()
}

/// Returns what the state calls the way in which a place uses a symbol, as the messages of the language host do (FINDREF-025).
const fn kind_name(kind: ReferenceKind) -> &'static str {
    match kind {
        ReferenceKind::Read => "read",
        ReferenceKind::Write => "write",
        ReferenceKind::ReadWrite => "readWrite",
        ReferenceKind::Constructor => "constructor",
        ReferenceKind::Name => "name",
        ReferenceKind::Other => "other",
    }
}
