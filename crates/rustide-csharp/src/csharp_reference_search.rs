//! The [`CSharpReferenceSearch`] type.

use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    mem,
    ops::Range,
    path::Path,
    sync::Arc,
};

use rustide_host_protocol::{
    FindReferencesOutcome, MessageFromHost, ReferenceDefinition as ProtocolReferenceDefinition, ReferenceKind as ProtocolReferenceKind,
    ReferencePlace as ProtocolReferencePlace, ReferencesFoundNotification,
};
use rustide_language::{
    DeclarationPlace, DescriptionPart, FoundReferences, LanguageServiceError, PendingReferenceSearchStep, ReferenceDefinition, ReferenceKind, ReferencePlace,
    ReferenceSearch, ReferenceSearchStep,
};
use rustide_text::ByteOffset;
use rustide_workspace::{DocumentEdit, LanguageHostClient, PendingAnswers, SourcePosition};

use crate::{
    csharp_language_service::{kind_of, parts_of},
    edits_since_searches::EditsSinceSearch,
};

/// The most places that are taken of one search (FINDREF-027).
const MAXIMUM_PLACE_COUNT: usize = 100_000;

/// A search for the references of a symbol that the language host runs.
///
/// It leaves out what makes no sense (FINDREF-028) and maps the places through the edits since the search began (FINDREF-029). The host hears that a batch was
/// taken once the next one is asked for (FINDREF-026).
#[derive(Debug)]
pub(crate) struct CSharpReferenceSearch {
    /// The language host.
    host: LanguageHostClient,
    /// What the host answers. Dropping it cancels the search.
    answers: PendingAnswers,
    /// The edits since the search began, or `None` once it is over.
    edits: Option<EditsSinceSearch>,
    /// Whether the host was not told yet that the last batch was taken.
    has_untaken_batch: bool,
    /// The numbers of the definitions told so far.
    definitions: HashSet<u32>,
    /// How many places the host has told that made sense.
    place_count: usize,
    /// The names of the projects told so far, which their places share.
    projects: HashSet<Arc<str>>,
    /// The files told so far, whose places share the path.
    paths: HashSet<Arc<Path>>,
}

impl CSharpReferenceSearch {
    /// Creates the search that `host` answers with `answers`, in the texts from before `edits`.
    pub(crate) fn new(host: LanguageHostClient, answers: PendingAnswers, edits: EditsSinceSearch) -> Self {
        Self {
            host,
            answers,
            edits: Some(edits),
            has_untaken_batch: false,
            definitions: HashSet::new(),
            place_count: 0,
            projects: HashSet::new(),
            paths: HashSet::new(),
        }
    }

    /// Waits for the next batch with something to tell, or for the end.
    async fn next_step(&mut self) -> Result<ReferenceSearchStep, LanguageServiceError> {
        loop {
            if mem::take(&mut self.has_untaken_batch) {
                self.host.take_references(self.answers.request_id());
            }
            if self.edits.is_none() {
                return Err(LanguageServiceError::Outdated);
            }
            let answer = self.answers.next().await;
            if let Ok(MessageFromHost::ReferencesFoundNotification(batch)) = answer {
                self.has_untaken_batch = true;
                let found = self.accept(batch);
                if found.definitions.is_empty() && found.places.is_empty() {
                    continue;
                }
                return Ok(ReferenceSearchStep::Found(found));
            }
            self.edits = None;
            return match answer {
                Ok(MessageFromHost::FindReferencesResponse(response)) => match response.outcome {
                    FindReferencesOutcome::Completed { symbol, has_more } => {
                        Ok(ReferenceSearchStep::Finished { symbol, has_more: has_more || self.place_count > MAXIMUM_PLACE_COUNT })
                    }
                    FindReferencesOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                    FindReferencesOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
                },
                Ok(other) => Err(LanguageServiceError::Unavailable { reason: format!("the host answered with {other:?}") }),
                Err(error) => Err(LanguageServiceError::Unavailable { reason: error.to_string() }),
            };
        }
    }

    /// Returns what `batch` tells, without what makes no sense and what was changed since.
    fn accept(&mut self, batch: ReferencesFoundNotification) -> FoundReferences {
        let mut edits = HashMap::new();
        let told_count = batch.definitions.len();
        let definitions: Vec<ReferenceDefinition> = batch.definitions.into_iter().filter_map(|told| self.definition_of(told, &mut edits)).collect();
        let (place_count, count_before) = (batch.places.len(), self.place_count);
        let places = batch.places.into_iter().filter_map(|told| self.place_of(told, &mut edits)).collect();
        let sensible_count = self.place_count.min(MAXIMUM_PLACE_COUNT).saturating_sub(count_before);
        let (refused_definitions, refused_places) = (told_count.saturating_sub(definitions.len()), place_count.saturating_sub(sensible_count));
        if refused_definitions > 0 || refused_places > 0 {
            tracing::warn!(refused_definitions, refused_places, "the language host told references that make no sense or are too many");
        }
        FoundReferences { definitions, places }
    }

    /// Returns the definition that the host `told`, or `None` when its number was told already. A place that is not whole or cannot exist does not count.
    fn definition_of(&mut self, told: ProtocolReferenceDefinition, edits: &mut HashMap<Arc<Path>, Vec<DocumentEdit>>) -> Option<ReferenceDefinition> {
        if !self.definitions.insert(told.number) {
            return None;
        }
        let is_place_told = told.path.is_some() || told.line.is_some() || told.column.is_some();
        let place = told.path.zip(told.line).zip(told.column).filter(|((_, line), column)| *line > 0 && *column > 0);
        if is_place_told && place.is_none() {
            tracing::warn!(number = told.number, "the language host told a declaration without a place that can exist");
        }
        let declaration = place.map(|((path, line), column)| {
            let path = shared(&mut self.paths, Path::new(&path));
            let position = self.edits_of(&path, edits).iter().fold(SourcePosition { line, column: Some(column) }, |position, edit| edit.map(position));
            DeclarationPlace { path, line: position.line, column: position.column.unwrap_or(column) }
        });
        Some(ReferenceDefinition { number: told.number, code: parts_of(told.code), kind: kind_of(told.icon), declaration })
    }

    /// Returns the place that the host `told`, or `None` when it makes no sense, comes after the limit, or its name was changed since the search began.
    fn place_of(&mut self, told: ProtocolReferencePlace, edits: &mut HashMap<Arc<Path>, Vec<DocumentEdit>>) -> Option<ReferencePlace> {
        let position = |line: u32, column: u32| SourcePosition { line, column: Some(column) };
        let name = position(told.start_line, told.start_column)..position(told.end_line, told.end_column);
        let is_placed = told.start_line > 0 && told.start_column > 0 && told.end_column > 0 && name.start <= name.end;
        if !is_placed || !self.definitions.contains(&told.definition) {
            return None;
        }
        let code = parts_of(told.code);
        let name_in_code = name_in(&code, told.code_start, told.code_end)?;
        self.place_count = self.place_count.saturating_add(1);
        if self.place_count > MAXIMUM_PLACE_COUNT {
            return None;
        }
        let path = shared(&mut self.paths, Path::new(&told.path));
        let name = self.edits_of(&path, edits).iter().try_fold(name, |name, edit| follow(edit, name))?;
        Some(ReferencePlace {
            definition: told.definition,
            project: shared(&mut self.projects, told.project.as_str()),
            path,
            start_line: name.start.line,
            start_column: name.start.column?,
            end_line: name.end.line,
            end_column: name.end.column?,
            kind: reference_kind_of(told.kind),
            code,
            name_in_code,
        })
    }

    /// Returns the edits of the document at `path` since the search began, which `known` keeps for the other places of a batch.
    fn edits_of<'known>(&self, path: &Arc<Path>, known: &'known mut HashMap<Arc<Path>, Vec<DocumentEdit>>) -> &'known [DocumentEdit] {
        known.entry(Arc::clone(path)).or_insert_with(|| self.edits.as_ref().map_or_else(Vec::new, |edits| edits.of(path)))
    }
}

impl ReferenceSearch for CSharpReferenceSearch {
    fn next(&mut self) -> PendingReferenceSearchStep<'_> {
        Box::pin(self.next_step())
    }
}

/// Returns the value of `known` that equals `value`, which is added when there is none.
fn shared<Value: ?Sized + Eq + Hash>(known: &mut HashSet<Arc<Value>>, value: &Value) -> Arc<Value>
where
    Arc<Value>: for<'value> From<&'value Value>,
{
    if let Some(found) = known.get(value) {
        return Arc::clone(found);
    }
    let added = Arc::from(value);
    known.insert(Arc::clone(&added));
    added
}

/// Returns where the name at `name` is after `edit`, or `None` when the edit changed it. Text that is put directly before or behind the name does not count.
fn follow(edit: &DocumentEdit, name: Range<SourcePosition>) -> Option<Range<SourcePosition>> {
    edit.places_around(&name).try_fold(name.clone(), |followed, place| {
        if place.replaced.start >= followed.end {
            Some(followed)
        } else {
            (place.replaced.end <= followed.start).then(|| place.map(followed.start)..place.map(followed.end))
        }
    })
}

/// Returns the range from `start` to `end`, in UTF-16 code units, of the texts of `code`, joined; `None` when it is inverted, past the end, or cuts a
/// character.
fn name_in(code: &[DescriptionPart], start: u32, end: u32) -> Option<Range<ByteOffset>> {
    let offset_of = |wanted: u32| -> Option<ByteOffset> {
        let wanted = usize::try_from(wanted).ok()?;
        let (mut units, mut bytes) = (0_usize, 0_usize);
        for character in code.iter().flat_map(|part| part.text.chars()) {
            if units >= wanted {
                break;
            }
            units = units.saturating_add(character.len_utf16());
            bytes = bytes.saturating_add(character.len_utf8());
        }
        (units == wanted).then(|| ByteOffset::new(bytes))
    };
    if start > end { None } else { Some(offset_of(start)?..offset_of(end)?) }
}

/// Returns the kind of use that the host's `kind` names.
const fn reference_kind_of(kind: ProtocolReferenceKind) -> ReferenceKind {
    match kind {
        ProtocolReferenceKind::Read => ReferenceKind::Read,
        ProtocolReferenceKind::Write => ReferenceKind::Write,
        ProtocolReferenceKind::ReadWrite => ReferenceKind::ReadWrite,
        ProtocolReferenceKind::Constructor => ReferenceKind::Constructor,
        ProtocolReferenceKind::Name => ReferenceKind::Name,
        ProtocolReferenceKind::Other => ReferenceKind::Other,
    }
}

#[cfg(test)]
#[path = "../tests/unit/csharp_reference_search.rs"]
mod tests;
