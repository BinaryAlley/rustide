//! The [`PropertiesPage`] type: what the page of one project shows and does, without drawing it.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    slice,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, Task};
use rustide_host_protocol::{MessageFromHost, ProjectPropertiesOutcome, ProjectPropertiesRequest};
use rustide_platform::{FolderDepth, FolderWatch, FolderWatchEvent, is_same_path};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DocumentEntry, DocumentWell, Evaluations, FileAccess, LanguageHost, OpenSolutionSaves, SolutionService, StatusMessage,
    UndoDirection, contains_ignoring_capitals, follow_changed_files, open_document, restore_packages_after_change,
};
use rustide_workspace::{EvaluationWork, GlobalUsing, TextFile, WorkspaceError};
use serde_json::{Value, json};

use crate::{
    package_license::LicenseKind,
    packed_file::place_in_project,
    page_changes::{PageChanges, PageStep, PageWork, PageWrite, WrittenFile},
    page_content::{CellPlace, PageContent, ShownRow, Variation, file_name},
    page_usings::{PageUsings, ShownUsing, UsingControl},
    project_file::ProjectFile,
    property_change::{PropertyChange, PropertyWork, written_value},
    property_row::{BrowsedKind, FrameworkPart, PropertyRow, RowControl, RowSource, RowVariation},
    property_table::find_row,
    target_framework::TargetFramework,
    using_change::{USINGS_ROW, UsingChange, checked_using},
};

/// How long to wait after a change of a file by another program before it is read, since such a program often writes in several steps.
const SETTLING_TIME: Duration = Duration::from_millis(200);

/// Why nothing can be changed while the page does not know its file.
const NOT_READ: &str = "The project file is still being read.";

/// What the page knows of the project file.
#[derive(Debug)]
enum PageFile {
    /// Nothing yet.
    Reading,
    /// What it holds.
    Ready(Box<PageContent>),
    /// It cannot be read, for this reason.
    Broken(String),
}

/// Why something on the page did not work, shown with its row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PageProblem {
    /// The row.
    pub(crate) row: &'static str,
    /// Why, as a sentence.
    pub(crate) text: String,
}

/// A category or section that the page was asked to scroll to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SectionRequest {
    /// The number of the request, which grows with each.
    pub(crate) number: u64,
    /// The name of the category.
    pub(crate) category: &'static str,
    /// The name of the section.
    pub(crate) section: &'static str,
}

/// The two folders and files that a page is about.
#[derive(Debug, Clone)]
pub(crate) struct PagePlace {
    /// The identifier under which the document well keeps its tab.
    pub(crate) id: PathBuf,
    /// The project file.
    pub(crate) project: PathBuf,
    /// The solution file.
    pub(crate) solution: PathBuf,
}

/// The page of a project: its rows, the search, and the changes, each of which is written at once (PROJPROP-031).
pub(crate) struct PropertiesPage {
    /// What it is about.
    place: PagePlace,
    /// The solution, which hears of each change.
    solution: Entity<SolutionService>,
    /// The open documents, one of which can be the project file.
    documents: Entity<DocumentWell>,
    /// What it knows of the project file.
    file: PageFile,
    /// Its rows, made anew with each change.
    rows: Rc<[ShownRow]>,
    /// The global usings, made anew with each change too.
    usings: Rc<[ShownUsing]>,
    /// What is typed and chosen in their table.
    usings_table: PageUsings,
    /// The text in the search box.
    query: String,
    /// The texts that are typed and not accepted yet (PROJPROP-030).
    typed: BTreeMap<(&'static str, Option<String>), (CellPlace, String)>,
    /// Why the last change was not made.
    problem: Option<PageProblem>,
    /// Why it is not known what MSBuild makes of the file.
    evaluation_problem: Option<String>,
    /// The question to the language host that is under way.
    evaluation: Option<Task<()>>,
    /// The number of the last reading that was begun.
    last_reading: u64,
    /// The changes.
    changes: PageChanges,
    /// The section to scroll to.
    section: Option<SectionRequest>,
    /// Follows what other programs do to the file.
    _watching: Task<()>,
}

impl PropertiesPage {
    /// Creates the page for `place` and begins to read its file, which it follows from then on.
    pub(crate) fn new(place: PagePlace, solution: Entity<SolutionService>, documents: Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let watching = Self::follow_file(place.project.clone(), context);
        let mut page = Self {
            place,
            solution,
            documents,
            file: PageFile::Reading,
            rows: Rc::from([]),
            usings: Rc::from([]),
            usings_table: PageUsings::default(),
            query: String::new(),
            typed: BTreeMap::new(),
            problem: None,
            evaluation_problem: None,
            evaluation: None,
            last_reading: 0,
            changes: PageChanges::default(),
            section: None,
            _watching: watching,
        };
        page.read_again(true, context);
        page
    }

    /// Returns what it is about.
    pub(crate) const fn place(&self) -> &PagePlace {
        &self.place
    }

    /// Returns the name of the project, which its tab shows (PROJPROP-001).
    pub(crate) fn title(&self) -> String {
        self.place.project.file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }

    /// Returns the text in the search box.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Returns the sentence that stands in place of the rows, if one does.
    pub(crate) fn message(&self) -> Option<String> {
        match &self.file {
            PageFile::Reading => Some(NOT_READ.to_owned()),
            PageFile::Broken(reason) => Some(reason.clone()),
            PageFile::Ready(_) => (!self.query.is_empty() && self.shown_rows().next().is_none())
                .then(|| format!("No setting has \"{}\" in its name or its description.", self.query)),
        }
    }

    /// Returns whether the project file cannot be read, so that the page offers to open it.
    pub(crate) const fn is_broken(&self) -> bool {
        matches!(self.file, PageFile::Broken(_))
    }

    /// Returns why the last change was not made.
    pub(crate) const fn problem(&self) -> Option<&PageProblem> {
        self.problem.as_ref()
    }

    /// Returns why it is not known what MSBuild makes of the file.
    pub(crate) fn evaluation_problem(&self) -> Option<&str> {
        self.evaluation_problem.as_deref()
    }

    /// Returns the section that the page was asked to scroll to last.
    pub(crate) const fn section(&self) -> Option<SectionRequest> {
        self.section
    }

    /// Returns whether a change waits or is being written.
    pub(crate) fn is_busy(&self) -> bool {
        self.changes.is_busy()
    }

    /// Returns the rows that show: all, or those that the search finds (PROJPROP-010).
    pub(crate) fn shown_rows(&self) -> impl Iterator<Item = &ShownRow> {
        let needle = self.query.to_lowercase();
        self.rows.iter().filter(move |shown| contains_ignoring_capitals(shown.row.name, &needle) || contains_ignoring_capitals(shown.row.description, &needle))
    }

    /// Returns the entries of the list of `row`.
    pub(crate) fn choices(&self, row: &PropertyRow) -> Vec<(String, String)> {
        match &self.file {
            PageFile::Ready(content) => content.choices(row),
            PageFile::Reading | PageFile::Broken(_) => Vec::new(),
        }
    }

    /// Searches for `text` (PROJPROP-010). An empty one ends the search, and the page is at its beginning again (PROJPROP-011).
    pub(crate) fn search(&mut self, text: &str, context: &mut Context<'_, Self>) {
        if self.query == text {
            return;
        }
        text.clone_into(&mut self.query);
        let first = self.shown_rows().next().map(|shown| (shown.category, shown.section));
        if let Some((category, section)) = first {
            self.request_section(category, section);
        }
        context.notify();
    }

    /// Scrolls to the section called `section` of the category called `category`, or to its first one (PROJPROP-004).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that the page shows no such section now.
    pub(crate) fn show_section(&mut self, category: &str, section: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let is_meant =
            |shown: &&ShownRow| shown.category.eq_ignore_ascii_case(category) && section.is_none_or(|wanted| shown.section.eq_ignore_ascii_case(wanted));
        let found = self.shown_rows().find(is_meant).map(|shown| (shown.category, shown.section));
        let (found_category, found_section) = found.ok_or_else(|| "The page shows no such found_section now.".to_owned())?;
        self.request_section(found_category, found_section);
        context.notify();
        Ok(())
    }

    /// Asks the view to scroll to a section.
    fn request_section(&mut self, category: &'static str, section: &'static str) {
        let number = self.section.map_or(1, |request| request.number.saturating_add(1));
        self.section = Some(SectionRequest { number, category, section });
    }

    /// Returns the row that `name` means, as it shows now, whether the search finds it or not.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that the page has none or does not know its file yet.
    pub(crate) fn row(&self, name: &str) -> Result<&ShownRow, String> {
        if let Some(message) = self.message().filter(|_| !matches!(self.file, PageFile::Ready(_))) {
            return Err(message);
        }
        let row = find_row(name).ok_or_else(|| format!("There is no property \"{name}\"."))?;
        self.rows.iter().find(|shown| shown.row.id == row.id).ok_or_else(|| format!("\"{}\" does not apply to this project now.", row.name))
    }

    /// Returns the row `name` if it can be changed now.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot.
    fn changeable_row(&self, name: &str) -> Result<(&PageContent, &ShownRow), String> {
        let shown = self.row(name)?;
        if let Some(lock) = &shown.lock {
            return Err(lock.clone());
        }
        match &self.file {
            PageFile::Ready(content) => Ok((content, shown)),
            PageFile::Reading | PageFile::Broken(_) => Err(NOT_READ.to_owned()),
        }
    }

    /// Gives the row `name` the value `input`, for the configuration and the platform in `wanted` or for all, and returns the number of the change, or `None`
    /// when the project file says just that already (PROJPROP-030, PROJPROP-033).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why that is not possible.
    pub(crate) fn set(
        &mut self,
        name: &str,
        input: &str,
        wanted: (Option<&str>, Option<&str>),
        context: &mut Context<'_, Self>,
    ) -> Result<Option<u64>, String> {
        let (ready, shown) = self.changeable_row(name)?;
        let row = shown.row;
        let folder = self.place.project.parent().unwrap_or(&self.place.project);
        let input = if matches!(row.control, RowControl::Browse(BrowsedKind::Packed(_))) { place_in_project(folder, input.trim()) } else { input.to_owned() };
        let value = written_value(row, &input, &ready.choices(row))?;
        if row.source == RowSource::License {
            return self.set_license(LicenseKind::of(&value), context);
        }
        let (place, pairs) = ready.place(row, wanted.0, wanted.1)?;
        let present = ready.present_value(row);
        if row.source == RowSource::Framework(FrameworkPart::System) && !value.is_empty() && !TargetFramework::parse(&present).knows_systems() {
            return Err("This version of .NET does not know operating systems. Choose .NET 5.0 or a later one first.".to_owned());
        }
        let is_said = shown.cell(&place).is_some_and(|cell| cell.is_set && cell.origin.is_none() && cell.written == value);
        if is_said && row.control != RowControl::Symbols {
            return Ok(None);
        }
        self.forget_typed(row, &place);
        self.request(PageWork::Change(PropertyChange { row, work: PropertyWork::Set { value, pairs, present } }), context).map(Some)
    }

    /// Lets the package name its license as `kind` says (PROJPROP-042). Only that it names none is written at once; the others wait for the license.
    fn set_license(&mut self, kind: LicenseKind, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let (ready, shown) = self.changeable_row("package-license")?;
        let (row, is_own, in_project) = (shown.row, shown.can_be_reset(), ready.license_in_project());
        if kind == LicenseKind::None && in_project != kind && !is_own {
            return Err("Another file names the license, so it is taken out there.".to_owned());
        }
        self.change_content(|content| content.choose_license(kind), context);
        if kind != LicenseKind::None || !is_own {
            return Ok(None);
        }
        self.request(PageWork::Change(PropertyChange { row, work: PropertyWork::Reset { pairs: None } }), context).map(Some)
    }

    /// Returns the global usings, the own ones first (PROJPROP-043).
    pub(crate) const fn usings(&self) -> &Rc<[ShownUsing]> {
        &self.usings
    }

    /// Returns what is typed and chosen in the table of the global usings.
    pub(crate) const fn usings_table(&self) -> &PageUsings {
        &self.usings_table
    }

    /// Returns what the box `control` of that table shows while nothing is typed there.
    pub(crate) fn using_text(&self, control: UsingControl) -> String {
        let own = control.place().and_then(|place| self.usings.get(place)).map(|shown| &shown.using);
        match control {
            UsingControl::Name(_) => own.map_or_default(|using| using.name.clone()),
            UsingControl::Alias(_) => own.and_then(|using| using.alias.clone()).unwrap_or_default(),
            UsingControl::NewName | UsingControl::NewAlias | UsingControl::NewStatic | UsingControl::ShowImported | UsingControl::Static(_) => String::new(),
        }
    }

    /// Adds a global using to the project file and returns the number of the change (PROJPROP-043).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why that is not possible.
    pub(crate) fn add_using(&mut self, name: &str, alias: &str, is_static: bool, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.changeable_row(USINGS_ROW)?;
        let using = checked_using(name, alias, is_static)?;
        self.check_new_using(&using)?;
        self.request(PageWork::Using(UsingChange::Add(using)), context)
    }

    /// Changes the own global using that `wanted` returns, by its name, its alias and whether it is static, into what `change` makes of these, and returns the
    /// number of the change, or `None` when that is the same.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why that is not possible.
    pub(crate) fn change_using(
        &mut self,
        wanted: impl Fn(&GlobalUsing) -> bool,
        change: impl FnOnce(&GlobalUsing) -> Result<GlobalUsing, String>,
        context: &mut Context<'_, Self>,
    ) -> Result<Option<u64>, String> {
        let before = self.own_using(wanted)?;
        let after = change(&before)?;
        if after == before {
            return Ok(None);
        }
        self.check_new_using(&after)?;
        self.request(PageWork::Using(UsingChange::Replace { before, after }), context).map(Some)
    }

    /// Takes the own global using that `wanted` returns out of the project file, and returns the number of the change.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why that is not possible.
    pub(crate) fn delete_using(&mut self, wanted: impl Fn(&GlobalUsing) -> bool, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let using = self.own_using(wanted)?;
        self.usings_table.forget_own();
        self.request(PageWork::Using(UsingChange::Remove(using)), context)
    }

    /// Returns the own global using that `wanted` returns, if the table can change it.
    fn own_using(&self, wanted: impl Fn(&GlobalUsing) -> bool) -> Result<GlobalUsing, String> {
        self.changeable_row(USINGS_ROW)?;
        let found: Vec<&ShownUsing> = self.usings.iter().filter(|shown| wanted(&shown.using)).collect();
        if let Some(shown) = found.iter().find(|shown| shown.can_change()) {
            return Ok(shown.using.clone());
        }
        Err(match found.first() {
            Some(shown) if shown.is_own() => "This using has a condition or an expression, so it is changed in the project file.",
            Some(_) => "This using comes from another file, so it cannot be changed here.",
            None => "The project has no such global using.",
        }
        .to_owned())
    }

    /// Checks that the project does not have `using` already.
    fn check_new_using(&self, using: &GlobalUsing) -> Result<(), String> {
        let is_there = self.usings.iter().any(|shown| shown.using == *using);
        if is_there { Err(format!("Every file knows \"{}\" already.", using.name)) } else { Ok(()) }
    }

    /// Shows the imported global usings, or hides them.
    pub(crate) fn show_imported_usings(&mut self, is_shown: bool, context: &mut Context<'_, Self>) {
        self.usings_table.shows_imported = is_shown;
        context.notify();
    }

    /// Lets the new global using be static, or not.
    pub(crate) fn toggle_new_static(&mut self, context: &mut Context<'_, Self>) {
        self.usings_table.is_new_static = !self.usings_table.is_new_static;
        context.notify();
    }

    /// Notes that `text` is typed in the box `control` of the table (PROJPROP-030).
    pub(crate) fn note_typed_using(&mut self, control: UsingControl, text: String) {
        let shown = self.using_text(control);
        self.usings_table.note(control, text, &shown);
    }

    /// Forgets what is typed in the box `control` of the table.
    pub(crate) fn forget_typed_using(&mut self, control: UsingControl, context: &mut Context<'_, Self>) {
        self.usings_table.forget(control);
        context.notify();
    }

    /// Adds the global using that is typed. What cannot be is told with the row, and stays typed.
    pub(crate) fn accept_new_using(&mut self, context: &mut Context<'_, Self>) {
        let typed = |control: UsingControl| self.usings_table.typed(control).unwrap_or_default().to_owned();
        let (name, alias, is_static) = (typed(UsingControl::NewName), typed(UsingControl::NewAlias), self.usings_table.is_new_static);
        match self.add_using(&name, &alias, is_static, context) {
            Ok(_) => self.usings_table.forget_new(),
            Err(reason) => self.tell(USINGS_ROW, reason, context),
        }
        context.notify();
    }

    /// Accepts what is typed for the own global using at `place`, if anything is (PROJPROP-030). What cannot be is told with the row, and stays typed.
    pub(crate) fn accept_using(&mut self, place: usize, context: &mut Context<'_, Self>) {
        let boxes = [UsingControl::Name(place), UsingControl::Alias(place)];
        if boxes.iter().all(|control| self.usings_table.typed(*control).is_none()) {
            return;
        }
        let Some(own) = self.usings.get(place).map(|shown| shown.using.clone()) else { return };
        let [name, alias] = boxes.map(|control| self.usings_table.typed(control).map_or_else(|| self.using_text(control), str::to_owned));
        match self.change_using(|using| *using == own, |before| checked_using(&name, &alias, before.is_static), context) {
            Ok(_) => {
                for control in boxes {
                    self.usings_table.forget(control);
                }
            }
            Err(reason) => self.tell(USINGS_ROW, reason, context),
        }
        context.notify();
    }

    /// Takes the entries of the row `name` out of the project file (PROJPROP-034): those for the configuration and the platform in `wanted` alone, or all.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why that is not possible.
    pub(crate) fn reset(&mut self, name: &str, wanted: (Option<&str>, Option<&str>), context: &mut Context<'_, Self>) -> Result<u64, String> {
        let (ready, shown) = self.changeable_row(name)?;
        let row = shown.row;
        let (_, pairs) = ready.place(row, wanted.0, wanted.1)?;
        if !shown.can_be_reset() {
            return Err(format!("The project file says nothing about \"{}\".", row.name));
        }
        // The version of .NET cannot go without the rest, but a part of it can.
        let work = match row.source {
            RowSource::Framework(FrameworkPart::System | FrameworkPart::SystemVersion) => {
                PropertyWork::Set { value: String::new(), pairs: None, present: ready.present_value(row) }
            }
            RowSource::Framework(FrameworkPart::Version) | RowSource::Property(_) | RowSource::Event(_) | RowSource::License | RowSource::Usings => {
                PropertyWork::Reset { pairs }
            }
        };
        self.typed.retain(|(typed_row, _), _| *typed_row != row.id);
        self.request(PageWork::Change(PropertyChange { row, work }), context)
    }

    /// Lets the row `name` have a value for each configuration, or for each platform when `is_by_platform`. Nothing is written before one is changed
    /// (PROJPROP-024, PROJPROP-033).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot.
    pub(crate) fn vary(&mut self, name: &str, is_by_platform: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (_, shown) = self.changeable_row(name)?;
        let (row, mut variation) = (shown.row, shown.variation);
        if row.variation == RowVariation::Never {
            return Err(format!("\"{}\" has one value for all configurations.", row.name));
        }
        if is_by_platform && !shown.can_vary_by_platform {
            return Err("The project has only one platform.".to_owned());
        }
        if is_by_platform {
            variation.by_platform = true;
        } else {
            variation.by_configuration = true;
        }
        self.change_content(|content| content.set_variation(row, variation), context);
        Ok(())
    }

    /// Gives the row `name` one value for all configurations, that of the first one (PROJPROP-033), and returns the number of the change, if the file has to
    /// change for that.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot.
    pub(crate) fn unify(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let (ready, shown) = self.changeable_row(name)?;
        let row = shown.row;
        let RowSource::Property(property) = row.source else { return Ok(None) };
        let is_in_file = ready.file().pairs().iter().any(|pair| ready.file().has_own_entry(property, pair));
        self.change_content(|page_content| page_content.set_variation(row, Variation::default()), context);
        if !is_in_file {
            return Ok(None);
        }
        self.request(PageWork::Change(PropertyChange { row, work: PropertyWork::Unify }), context).map(Some)
    }

    /// Changes the content with `change` and makes the rows anew.
    fn change_content(&mut self, change: impl FnOnce(&mut PageContent), context: &mut Context<'_, Self>) {
        if let PageFile::Ready(content) = &mut self.file {
            change(content);
            self.rows = content.rows().into();
            let own_count = |usings: &[ShownUsing]| usings.iter().filter(|shown| shown.is_own()).count();
            let count_before = own_count(&self.usings);
            self.usings = content.usings().into();
            // What is typed belongs to a place, which is another one's now.
            if own_count(&self.usings) < count_before {
                self.usings_table.forget_own();
            }
        } else {
            self.rows = Rc::from([]);
            self.usings = Rc::from([]);
        }
        context.notify();
    }

    /// Notes what is typed in the box of `row` for `place`, so that closing the page does not lose it (PROJPROP-030). The value that the box shows anyway is
    /// not typed: it goes on following the file.
    pub(crate) fn note_typed(&mut self, row: &'static PropertyRow, place: CellPlace, text: String) {
        let is_shown_anyway = if row.control == RowControl::Symbols {
            text.is_empty()
        } else {
            self.row(row.id).ok().and_then(|shown| shown.cell(&place)).is_some_and(|cell| cell.written == text)
        };
        if is_shown_anyway {
            self.forget_typed(row, &place);
        } else {
            self.typed.insert((row.id, place.label()), (place, text));
        }
    }

    /// Returns what is typed in the box of `row` for `place` and not accepted yet.
    pub(crate) fn typed(&self, row: &PropertyRow, place: &CellPlace) -> Option<&str> {
        self.typed.iter().find(|((id, _), (known, _))| *id == row.id && known == place).map(|(_, (_, text))| text.as_str())
    }

    /// Forgets what is typed in the box of `row` for `place`: the value before shows again.
    pub(crate) fn forget_typed(&mut self, row: &PropertyRow, place: &CellPlace) {
        self.typed.retain(|(id, _), (known, _)| *id != row.id || known != place);
    }

    /// Accepts every text that is typed.
    pub(crate) fn accept_typed(&mut self, context: &mut Context<'_, Self>) {
        let rows: Vec<(&'static str, CellPlace)> = self.typed.iter().map(|((id, _), (place, _))| (*id, place.clone())).collect();
        for (id, place) in rows {
            self.accept(id, &place, context);
        }
        for place in self.usings_table.typed_places() {
            self.accept_using(place, context);
        }
    }

    /// Accepts what is typed in the box of the row `id` for `place`, if anything is (PROJPROP-030). What cannot be is told with the row, and stays typed.
    pub(crate) fn accept(&mut self, id: &'static str, place: &CellPlace, context: &mut Context<'_, Self>) {
        let Some(row) = find_row(id) else { return };
        let Some(text) = self.typed(row, place).map(str::to_owned) else { return };
        let shown = self.row(id).ok().and_then(|shown| shown.cell(place)).map_or_default(|cell| cell.written.clone());
        // The box for symbols is for one more.
        let is_for_more = row.control == RowControl::Symbols;
        if text == shown || (is_for_more && text.trim().is_empty()) {
            self.forget_typed(row, place);
            context.notify();
            return;
        }
        let text = if is_for_more { format!("{shown};{text}") } else { text };
        match self.set(id, &text, (place.configuration.as_deref(), place.platform.as_deref()), context) {
            Ok(None) => self.forget_typed(row, place),
            Ok(Some(_)) => {}
            Err(reason) => self.tell(id, reason, context),
        }
        context.notify();
    }

    /// Shows `reason` with the row `id` and in the status bar (PROJPROP-036).
    pub(crate) fn tell(&mut self, id: &'static str, reason: String, context: &mut Context<'_, Self>) {
        let files = vec![self.place.project.clone()];
        StatusMessage::set_naming_files(context, reason.clone(), files, "The project file was not changed.");
        self.problem = Some(PageProblem { row: id, text: reason });
        context.notify();
    }

    /// Returns how many steps can be taken in `direction` (PROJPROP-031).
    pub(crate) fn step_count(&self, direction: UndoDirection) -> usize {
        self.changes.free_step_count(direction)
    }

    /// Returns the steps in `direction`, the next one last.
    pub(crate) fn steps(&self, direction: UndoDirection) -> &[PageStep] {
        self.changes.steps(direction)
    }

    /// Returns a number that grows with each change of the steps.
    pub(crate) const fn step_version(&self) -> u64 {
        self.changes.step_version
    }

    /// Takes the last `count` changes back, or makes them again.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why that is not possible.
    pub(crate) fn take_steps(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        for _ in 0..count.min(self.step_count(direction)) {
            self.request(PageWork::Step(direction), context)?;
        }
        Ok(())
    }

    /// Puts `work` behind what waits, for whoever runs the command, and returns its number.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why nothing may be written now.
    fn request(&mut self, work: PageWork, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.check_editor(context)?;
        let number = self.changes.push(work, CommandDispatcher::origin(context));
        // It begins after the command has ended, so that what an agent may do is looked at once more then.
        context
            .spawn(async move |page, task_context| {
                if page.update(task_context, Self::go_on).is_err() {
                    tracing::debug!("a project file was to be changed after its page was gone");
                }
            })
            .detach();
        context.notify();
        Ok(number)
    }

    /// Checks that no editor has unsaved changes of the project file, which would be lost or would undo the change.
    fn check_editor(&self, app: &App) -> Result<(), String> {
        let is_changed = open_document(app, &self.place.project).is_some_and(|entry| entry.is_dirty(app));
        let refusal = || format!("{} has unsaved changes in an editor. Save it there first.", file_name(&self.place.project));
        if is_changed { Err(refusal()) } else { Ok(()) }
    }

    /// Begins the next change that waits, unless one is being written.
    fn go_on(&mut self, context: &mut Context<'_, Self>) {
        while let Some(next) = self.changes.next() {
            let write = match next.work {
                PageWork::Change(change) => Some(PageWrite::Change(change)),
                PageWork::Using(change) => Some(PageWrite::Using(change)),
                PageWork::Step(direction) => self.changes.steps(direction).last().cloned().map(|step| PageWrite::Step(direction, step)),
            };
            let Some(write) = write else {
                self.changes.end(next.number, Some("There is nothing left to take back.".to_owned()));
                continue;
            };
            // The user may have switched the permission off since the command ran (MCPOPTIONS-041).
            let allowed = CommandDispatcher::run_for(context, next.origin, |app| {
                AgentPermissions::check_going_on(app, write.needs()).map(|()| (FileAccess::now(app), OpenSolutionSaves::now(app)))
            });
            match self.check_editor(context).and(allowed) {
                Ok((access, saves)) => {
                    self.changes.is_writing = true;
                    // Rustide waits for the file when it exits, as for those that are saved.
                    let under_way = DocumentEntry::saves(context).begin();
                    let (project, running) = (self.place.project.clone(), write.clone());
                    let writing = context.background_spawn(async move { running.run(&project, &access, &saves) });
                    context
                        .spawn(async move |page, task_context| {
                            let written = writing.await;
                            drop(under_way);
                            let ended = CommandDispatcher::update_for(task_context, next.origin, |app| {
                                page.update(app, |this, update_context| this.take_written(next.number, &write, written, update_context))
                            });
                            let ended = ended.and_then(|()| page.update(task_context, Self::go_on));
                            if ended.is_err() {
                                tracing::debug!("a project file was changed after its page was gone");
                            }
                        })
                        .detach();
                }
                Err(refusal) => {
                    self.changes.end(next.number, Some(refusal.clone()));
                    self.tell(write.row(), refusal, context);
                }
            }
        }
    }

    /// Takes what became of the change `number`, which was `write`, and has Rustide follow the file.
    fn take_written(&mut self, number: u64, write: &PageWrite, written: Result<WrittenFile, String>, context: &mut Context<'_, Self>) {
        self.changes.is_writing = false;
        let written = match written {
            Ok(written) => written,
            Err(reason) => {
                self.changes.end(number, Some(reason.clone()));
                self.tell(write.row(), reason, context);
                return;
            }
        };
        self.changes.note_written(write, &written);
        self.changes.end(number, None);
        self.problem = None;
        let is_changed = written.before != written.after;
        let framework_before = self.framework();
        // A reading that began before has the text before.
        self.last_reading = self.last_reading.saturating_add(1);
        self.take_file(written.file, context);
        if !is_changed {
            return;
        }
        self.evaluate(context);
        let project = self.place.project.clone();
        follow_changed_files(&self.documents, slice::from_ref(&project), context);
        LanguageHost::tell_of_changed_files(context, vec![project.clone()]);
        // The language host loads the project anew by this (PROJPROP-037).
        self.solution.update(context, |solution, solution_context| solution.follow_files([project].into(), solution_context));
        if self.framework() != framework_before {
            // The packages for another framework are other ones.
            restore_packages_after_change(context, |reason, app| StatusMessage::set(app, reason.to_owned()));
        }
    }

    /// Returns what the project file says about its framework.
    fn framework(&self) -> Option<String> {
        let PageFile::Ready(content) = &self.file else { return None };
        let pair = content.file().pairs().into_iter().next()?;
        content.file().value("TargetFramework", &pair).map(str::to_owned)
    }

    /// Takes the project file as it is now.
    fn take_file(&mut self, file: ProjectFile, context: &mut Context<'_, Self>) {
        if let PageFile::Ready(content) = &mut self.file {
            content.take_file(file);
        } else {
            let folder = self.place.solution.parent().unwrap_or(&self.place.solution);
            self.file = PageFile::Ready(Box::new(PageContent::new(&self.place.project, folder, file)));
        }
        self.change_content(|_| {}, context);
    }

    /// Reads the project file in the background and takes it. What MSBuild makes of it is asked when the text is another one, or when `is_more_changed` says
    /// that something else which it is made of has changed (PROJPROP-035).
    pub(crate) fn read_again(&mut self, is_more_changed: bool, context: &mut Context<'_, Self>) {
        self.last_reading = self.last_reading.saturating_add(1);
        let (number, project, detection) = (self.last_reading, self.place.project.clone(), OpenSolutionSaves::now(context).detection());
        let reading = context.background_spawn(async move {
            let text = TextFile::read_as(&project, detection)
                .map_err(|error| format!("{} cannot be read: {}.", file_name(&project), error.reason().trim_end_matches('.')))?;
            ProjectFile::read(&project, &text.text)
        });
        context
            .spawn(async move |page, task_context| {
                let read = reading.await;
                if page.update(task_context, |this, update_context| this.take_reading(number, read, is_more_changed, update_context)).is_err() {
                    tracing::debug!("a project file was read after its page was gone");
                }
            })
            .detach();
    }

    /// Takes what the reading `number` found, unless a later one was begun or the file was written since.
    fn take_reading(&mut self, number: u64, read: Result<ProjectFile, String>, is_more_changed: bool, context: &mut Context<'_, Self>) {
        if number != self.last_reading {
            return;
        }
        match read {
            Ok(file) => {
                let is_same = matches!(&self.file, PageFile::Ready(ready) if ready.file().properties().text() == file.properties().text());
                self.take_file(file, context);
                if !is_same || is_more_changed {
                    self.evaluate(context);
                }
            }
            Err(reason) => {
                self.file = PageFile::Broken(reason);
                self.evaluation = None;
                self.change_content(|_| {}, context);
            }
        }
    }

    /// Asks the language host what MSBuild makes of the file as it is now (PROJPROP-021). A question that is under way is cancelled.
    fn evaluate(&mut self, context: &mut Context<'_, Self>) {
        let PageFile::Ready(ready) = &self.file else { return };
        let mut pairs = ready.file().pairs();
        pairs.truncate(ProjectPropertiesRequest::MAXIMUM_PAIR_COUNT);
        self.evaluation = None;
        let Some(client) = LanguageHost::client(context) else {
            self.evaluation_problem = Some("The language host does not run, so only what the project file says itself is shown.".to_owned());
            return;
        };
        match Evaluations::clear(context, EvaluationWork::Project(self.place.project.clone())) {
            Ok(clearance) => {
                let asked = (pairs, PageContent::asked_names());
                let answer = client.project_properties(&self.place.solution, &self.place.project, asked, clearance);
                self.evaluation = Some(context.spawn(async move |page, task_context| {
                    let answered = answer.await;
                    if page.update(task_context, |this, update_context| this.take_answer(answered, update_context)).is_err() {
                        tracing::debug!("a project was evaluated after its page was gone");
                    }
                }));
            }
            Err(reason) => self.evaluation_problem = Some(reason),
        }
    }

    /// Takes what the language host `answered`.
    fn take_answer(&mut self, answered: Result<MessageFromHost, WorkspaceError>, context: &mut Context<'_, Self>) {
        let outcome = match answered {
            Ok(MessageFromHost::ProjectPropertiesResponse(response)) => response.outcome,
            Ok(other) => {
                tracing::warn!(?other, "the language host answered a question about project properties with something else");
                return;
            }
            Err(error) => ProjectPropertiesOutcome::Failed { message: error.to_string() },
        };
        match outcome {
            ProjectPropertiesOutcome::Evaluated { configurations, startup_objects, global_usings } => {
                self.evaluation_problem = None;
                self.change_content(
                    |content| {
                        content.take_evaluation(configurations, startup_objects);
                        content.take_usings(global_usings);
                    },
                    context,
                );
            }
            ProjectPropertiesOutcome::Cancelled => {}
            ProjectPropertiesOutcome::Failed { message } => {
                let reason = message.trim_end_matches('.');
                self.evaluation_problem = Some(format!("Only what the project file says itself is shown, because it could not be evaluated: {reason}."));
                context.notify();
            }
        }
    }

    /// Takes in that the files at `paths` have changed on the disk.
    pub(crate) fn follow_changes(&mut self, paths: &[PathBuf], context: &mut Context<'_, Self>) {
        let is_own = paths.iter().any(|path| is_same_path(path, &self.place.project));
        let is_more = paths.iter().any(|path| is_imported_file(path));
        if is_own || is_more {
            self.read_again(is_more, context);
        }
    }

    /// Reads the file of `project` again whenever something else has written it, or a file beside it from which it takes values (PROJPROP-035).
    fn follow_file(project: PathBuf, context: &Context<'_, Self>) -> Task<()> {
        context.spawn(async move |page, task_context| {
            let Some(folder) = project.parent().map(Path::to_path_buf) else { return };
            let started = task_context
                .background_spawn(async move {
                    let (mut watch, events) = FolderWatch::start()?;
                    watch.watch(&folder, FolderDepth::FolderOnly).map(|()| (watch, events))
                })
                .await;
            let (_watch, mut events) = match started {
                Ok(watch) => watch,
                Err(error) => {
                    tracing::warn!(%error, "what other programs do to the project file is not followed");
                    return;
                }
            };
            while let Some(event) = events.next().await {
                let changed = match event {
                    FolderWatchEvent::Changed { paths } if !paths.iter().any(|path| is_same_path(path, &project) || is_imported_file(path)) => continue,
                    FolderWatchEvent::Changed { paths } => paths,
                    FolderWatchEvent::ChangesLost => vec![project.clone()],
                };
                task_context.background_executor().timer(SETTLING_TIME).await;
                if page.update(task_context, |this, update_context| this.follow_changes(&changed, update_context)).is_err() {
                    return;
                }
            }
        })
    }

    /// Returns what the page shows, for the state (PROJPROP-050). A value of a row is as it is written, with what it comes to.
    pub(crate) fn state(&self) -> Value {
        json!({
            "path": self.place.id.to_string_lossy(),
            "project": self.place.project.to_string_lossy(),
            "title": self.title(),
            "message": self.message(),
            "isBroken": self.is_broken(),
            "isBusy": self.is_busy(),
            "evaluationProblem": self.evaluation_problem,
            "problem": self.problem.as_ref().map(|problem| json!({ "property": problem.row, "text": problem.text })),
            "search": self.query,
            "section": self.section.map(|section| json!({ "category": section.category, "section": section.section })),
            "changes": self.changes.state(),
            "properties": self.shown_rows().map(|shown| self.row_state(shown)).collect::<Vec<Value>>(),
            "globalUsings": self.usings_table.state(&self.usings),
        })
    }

    /// Returns `shown` for the state.
    fn row_state(&self, shown: &ShownRow) -> Value {
        let choices = self.choices(shown.row);
        let values = shown.cells.iter().map(|cell| {
            json!({
                "configuration": cell.place.configuration,
                "platform": cell.place.platform,
                "written": cell.written,
                "result": cell.result,
                "label": shown_label(shown.row, cell.effective(), &choices),
                "isSetInProject": cell.is_set,
                "origin": cell.origin,
                "typed": self.typed(shown.row, &cell.place),
            })
        });
        json!({
            "property": shown.row.id,
            "name": shown.row.name,
            "category": shown.category,
            "section": shown.section,
            "description": shown.row.description,
            "values": values.collect::<Vec<Value>>(),
            "variesByConfiguration": shown.variation.by_configuration,
            "variesByPlatform": shown.variation.by_platform,
            "canVary": shown.can_vary(),
            "canBeReset": shown.can_be_reset(),
            "choices": choices.iter().map(|(value, label)| json!({ "value": value, "label": label })).collect::<Vec<Value>>(),
            "lock": shown.lock,
            "note": shown.note,
        })
    }
}

/// Returns what the list of `row` shows for `value`: the label of its entry in `choices`, or the value itself when there is none (PROJPROP-044).
pub(crate) fn shown_label(row: &PropertyRow, value: &str, choices: &[(String, String)]) -> String {
    let value = if value.trim().is_empty() { row.when_empty.unwrap_or_default() } else { value.trim() };
    choices.iter().find(|(known, _)| known.eq_ignore_ascii_case(value)).map_or_else(|| value.to_owned(), |(_, label)| label.clone())
}

/// Returns whether the file at `path` is one that projects take values from without naming it.
fn is_imported_file(path: &Path) -> bool {
    let has_extension = |wanted: &str| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case(wanted));
    file_name(path).to_ascii_lowercase().starts_with("directory.") && (has_extension("props") || has_extension("targets"))
}

#[cfg(test)]
#[path = "../tests/unit/properties_page.rs"]
mod tests;
