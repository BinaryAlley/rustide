//! The [`PageContent`] type: what the rows of a page show, from the project file and what MSBuild makes of it.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{ConfigurationPair, EvaluatedConfiguration, EvaluatedProperty, EvaluatedUsing};
use rustide_workspace::{BuildEvent, BuildEventEntry, GlobalUsing};

use crate::{
    package_license::{LICENSE_ADDRESS, LICENSE_EXPRESSION, LICENSE_FILE, LicenseKind},
    page_usings::{ShownUsing, UsingOrigin},
    project_file::{ProjectFile, SEVERAL_FRAMEWORKS, is_same_pair, property_names},
    property_change::added_symbols,
    property_row::{FrameworkPart, PropertyRow, RowCondition, RowControl, RowSource, RowVariation},
    property_table::all_rows,
    target_framework::TargetFramework,
};

/// The property with the last version of .NET that the installed SDK can build for.
const LATEST_FRAMEWORK: &str = "NETCoreAppMaximumVersion";

/// By what the value of a row varies (PROJPROP-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Variation {
    /// Whether each configuration has a value.
    pub(crate) by_configuration: bool,
    /// Whether each platform has one.
    pub(crate) by_platform: bool,
}

impl Variation {
    /// Returns whether there is more than one value.
    pub(crate) const fn is_any(self) -> bool {
        self.by_configuration || self.by_platform
    }
}

/// Which of the values of a row is meant: that of a configuration, of a platform, of both or the one for all.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct CellPlace {
    /// The configuration, unless all are meant.
    pub(crate) configuration: Option<String>,
    /// The platform, unless all are meant.
    pub(crate) platform: Option<String>,
}

impl CellPlace {
    /// Returns what stands before the control, if there is more than one.
    pub(crate) fn label(&self) -> Option<String> {
        match (&self.configuration, &self.platform) {
            (None, None) => None,
            (Some(only), None) | (None, Some(only)) => Some(only.clone()),
            (Some(configuration), Some(platform)) => Some(format!("{configuration} | {platform}")),
        }
    }

    /// Returns whether it means `pair`.
    pub(crate) fn covers(&self, pair: &ConfigurationPair) -> bool {
        let is_in = |wanted: &Option<String>, name: &str| wanted.as_ref().is_none_or(|own| own.eq_ignore_ascii_case(name));
        is_in(&self.configuration, &pair.configuration) && is_in(&self.platform, &pair.platform)
    }
}

/// One value of a row, with its control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PropertyCell {
    /// Which value it is.
    pub(crate) place: CellPlace,
    /// The value as it is written.
    pub(crate) written: String,
    /// What it comes to, when that is something else.
    pub(crate) result: Option<String>,
    /// Whether the project file says it itself, which the bar shows (PROJPROP-021).
    pub(crate) is_set: bool,
    /// Where it comes from, when that is another file of the solution or a condition that Rustide does not know (PROJPROP-036).
    pub(crate) origin: Option<String>,
}

impl PropertyCell {
    /// Returns what holds: the result, if it is another one than what is written.
    pub(crate) fn effective(&self) -> &str {
        self.result.as_deref().unwrap_or(&self.written)
    }
}

/// A row as the page shows it now.
#[derive(Debug, Clone)]
pub(crate) struct ShownRow {
    /// The name of its category.
    pub(crate) category: &'static str,
    /// The name of its section.
    pub(crate) section: &'static str,
    /// What describes it.
    pub(crate) row: &'static PropertyRow,
    /// Its values: one, or one for each configuration or platform.
    pub(crate) cells: Vec<PropertyCell>,
    /// By what they vary.
    pub(crate) variation: Variation,
    /// Whether they can vary by platform, which takes more than one (PROJPROP-024).
    pub(crate) can_vary_by_platform: bool,
    /// Why it can be changed only in the file, if so.
    pub(crate) lock: Option<String>,
    /// What the user should know about the value.
    pub(crate) note: Option<String>,
}

impl ShownRow {
    /// Returns whether the project file says a value of the row that can be taken out.
    pub(crate) fn can_be_reset(&self) -> bool {
        self.lock.is_none() && self.cells.iter().any(|cell| cell.is_set)
    }

    /// Returns whether its value can vary.
    pub(crate) fn can_vary(&self) -> bool {
        self.lock.is_none() && self.row.variation != RowVariation::Never
    }

    /// Returns the value `place` of the row.
    pub(crate) fn cell(&self, place: &CellPlace) -> Option<&PropertyCell> {
        self.cells.iter().find(|cell| cell.place == *place)
    }
}

/// What a page knows about its project.
#[derive(Debug, Clone)]
pub(crate) struct PageContent {
    /// The project file.
    file: ProjectFile,
    /// The path of the project file.
    path: PathBuf,
    /// The folder of the solution, whose files are named when a value comes from them.
    solution_folder: PathBuf,
    /// What MSBuild makes of it, for each pair.
    evaluated: Vec<EvaluatedConfiguration>,
    /// Whether that was made of the file as it is now.
    is_evaluation_current: bool,
    /// The types with a start of a program.
    startup_objects: Vec<String>,
    /// The rows for which the user has chosen how they vary, since that is not in the file before a value is.
    variations: BTreeMap<&'static str, Variation>,
    /// How the package names its license, when the user has chosen another way than the file has. It is not in the file before the license is.
    license_choice: Option<LicenseKind>,
    /// The global usings that MSBuild has.
    evaluated_usings: Vec<EvaluatedUsing>,
}

impl PageContent {
    /// Creates the content for `file`, the project file at `path`, of a solution in `solution_folder`.
    pub(crate) fn new(path: &Path, solution_folder: &Path, file: ProjectFile) -> Self {
        Self {
            file,
            path: path.to_path_buf(),
            solution_folder: solution_folder.to_path_buf(),
            evaluated: Vec::new(),
            is_evaluation_current: false,
            startup_objects: Vec::new(),
            variations: BTreeMap::new(),
            license_choice: None,
            evaluated_usings: Vec::new(),
        }
    }

    /// Returns the project file.
    pub(crate) const fn file(&self) -> &ProjectFile {
        &self.file
    }

    /// Takes the project file as it is now. What MSBuild made of the one before still shows where it is about the same text.
    pub(crate) fn take_file(&mut self, file: ProjectFile) {
        self.is_evaluation_current = self.is_evaluation_current && self.file.properties().text() == file.properties().text();
        let license_before = self.license_in_project();
        self.file = file;
        if self.license_in_project() != license_before {
            self.license_choice = None;
        }
    }

    /// Takes what MSBuild makes of the file, and the types with a start of a program.
    pub(crate) fn take_evaluation(&mut self, evaluated: Vec<EvaluatedConfiguration>, startup_objects: Vec<String>) {
        self.evaluated = evaluated;
        self.startup_objects = startup_objects;
        self.is_evaluation_current = true;
    }

    /// Takes the global usings that MSBuild has.
    pub(crate) fn take_usings(&mut self, usings: Vec<EvaluatedUsing>) {
        self.evaluated_usings = usings;
    }

    /// Returns the global usings: those of the project file in its order, and behind them those that others bring (PROJPROP-043).
    pub(crate) fn usings(&self) -> Vec<ShownUsing> {
        let own = self.file.usings().iter().map(|entry| {
            let origin = if entry.is_plain { UsingOrigin::Own } else { UsingOrigin::OwnByHand };
            ShownUsing { using: entry.using.clone(), origin }
        });
        let others = self.evaluated_usings.iter().filter(|evaluated| !self.is_own_source(Some(&evaluated.source_path))).map(|evaluated| ShownUsing {
            using: GlobalUsing { name: evaluated.name.clone(), alias: evaluated.alias.clone(), is_static: evaluated.is_static },
            origin: UsingOrigin::Imported(self.imported_from(Some(&evaluated.source_path))),
        });
        own.chain(others).collect()
    }

    /// Shows the package as naming its license as `kind`, which is not in the file before the license is (PROJPROP-042).
    pub(crate) fn choose_license(&mut self, kind: LicenseKind) {
        self.license_choice = (kind != self.license_in_project()).then_some(kind);
    }

    /// Returns how the package names its license, as far as the files say it.
    pub(crate) fn license_in_project(&self) -> LicenseKind {
        let has_value = |name: &str| !self.property_cell(name, CellPlace::default()).effective().trim().is_empty();
        if has_value(LICENSE_FILE) {
            LicenseKind::File
        } else if has_value(LICENSE_EXPRESSION) {
            LicenseKind::Expression
        } else {
            LicenseKind::None
        }
    }

    /// Returns the properties that MSBuild is asked for.
    pub(crate) fn asked_names() -> Vec<String> {
        property_names().into_iter().chain([LATEST_FRAMEWORK]).map(str::to_owned).collect()
    }

    /// Lets the values of `row` vary as `variation` says, from now on.
    pub(crate) fn set_variation(&mut self, row: &PropertyRow, variation: Variation) {
        self.variations.insert(row.id, variation);
    }

    /// Returns the entries of the list of `row`, with what is written and what shows.
    pub(crate) fn choices(&self, row: &PropertyRow) -> Vec<(String, String)> {
        match row.control {
            RowControl::List(choices) => choices.iter().map(|choice| (choice.value.to_owned(), choice.label.to_owned())).collect(),
            RowControl::StartupObjects => {
                let found = self.startup_objects.iter().map(|name| (name.clone(), name.clone()));
                [(String::new(), "(Not set)".to_owned())].into_iter().chain(found).collect()
            }
            RowControl::Text | RowControl::SeveralLines | RowControl::Check { .. } | RowControl::Browse(_) | RowControl::Symbols | RowControl::Usings => {
                Vec::new()
            }
        }
    }

    /// Returns the rows that the page has now, in order (PROJPROP-025).
    pub(crate) fn rows(&self) -> Vec<ShownRow> {
        let shown = all_rows().filter(|(.., row)| self.holds(row.shown_when));
        shown.map(|(category, section, row)| self.shown_row(category.name, section.name, row)).collect()
    }

    /// Returns the place of `row` that `configuration` and `platform` name, with the pairs that it covers, or `None` for them when it is the one for all.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that there is no such place.
    pub(crate) fn place(
        &self,
        row: &PropertyRow,
        configuration: Option<&str>,
        platform: Option<&str>,
    ) -> Result<(CellPlace, Option<Vec<ConfigurationPair>>), String> {
        if configuration.is_none() && platform.is_none() {
            return Ok((CellPlace::default(), None));
        }
        if row.variation == RowVariation::Never {
            return Err(format!("\"{}\" has one value for all configurations.", row.name));
        }
        let known = |wanted: Option<&str>, names: &[String], what: &str| match wanted {
            None => Ok(None),
            Some(name) => {
                names.iter().find(|own| own.eq_ignore_ascii_case(name)).cloned().map(Some).ok_or_else(|| format!("The project has no {what} \"{name}\"."))
            }
        };
        let place = CellPlace {
            configuration: known(configuration, self.file.configurations(), "configuration")?,
            platform: known(platform, self.file.platforms(), "platform")?,
        };
        let pairs = self.file.pairs().into_iter().filter(|pair| place.covers(pair)).collect();
        Ok((place, Some(pairs)))
    }

    /// Returns what a row comes to in the first configuration, for a condition or a change that begins with it.
    pub(crate) fn present_value(&self, row: &PropertyRow) -> String {
        let place = CellPlace::default();
        match row.source {
            RowSource::Framework(_) => self.property_cell("TargetFramework", place).effective().to_owned(),
            RowSource::Property(name) => self.property_cell(name, place).effective().to_owned(),
            RowSource::Event(_) | RowSource::License | RowSource::Usings => String::new(),
        }
    }

    /// Returns whether `condition` holds in the first configuration.
    fn holds(&self, condition: RowCondition) -> bool {
        let value = |name: &str| self.property_cell(name, CellPlace::default());
        match condition {
            RowCondition::Always => true,
            RowCondition::Program => ["exe", "winexe"].iter().any(|kind| value("OutputType").effective().eq_ignore_ascii_case(kind)),
            RowCondition::WindowsChosen => {
                TargetFramework::parse(value("TargetFramework").effective()).part(FrameworkPart::System).eq_ignore_ascii_case("windows")
                    && self.several_frameworks().is_none()
            }
            RowCondition::Checked(name) => value(name).effective().trim().eq_ignore_ascii_case("true"),
            RowCondition::License(kind) => self.license_choice.unwrap_or_else(|| self.license_in_project()) == kind,
        }
    }

    /// Returns `row` as it shows now.
    fn shown_row(&self, category: &'static str, section: &'static str, row: &'static PropertyRow) -> ShownRow {
        let variation = self.variation(row);
        let mut shown =
            ShownRow { category, section, row, cells: Vec::new(), variation, can_vary_by_platform: self.file.platforms().len() > 1, lock: None, note: None };
        match row.source {
            RowSource::Property(name) => shown.cells = self.places(variation).into_iter().map(|place| self.row_cell(row, name, place)).collect(),
            RowSource::Framework(part) => self.fill_framework(&mut shown, part),
            RowSource::Event(event) => self.fill_event(&mut shown, event),
            RowSource::License => self.fill_license(&mut shown),
            RowSource::Usings => {
                shown.cells = vec![PropertyCell { place: CellPlace::default(), written: String::new(), result: None, is_set: false, origin: None }];
            }
        }
        shown
    }

    /// Returns the places of the values of a row that varies as `variation` says.
    fn places(&self, variation: Variation) -> Vec<CellPlace> {
        let names = |varies: bool, known: &[String]| if varies { known.iter().cloned().map(Some).collect() } else { vec![None] };
        let platforms: Vec<Option<String>> = names(variation.by_platform, self.file.platforms());
        let configurations = names(variation.by_configuration, self.file.configurations());
        let of_configuration = |configuration: Option<String>| {
            platforms.iter().map(move |platform| CellPlace { configuration: configuration.clone(), platform: platform.clone() })
        };
        configurations.into_iter().flat_map(of_configuration).collect()
    }

    /// Returns how `row` varies: as the user chose on the page, as the file has it, or as it usually does (PROJPROP-024, PROJPROP-033).
    fn variation(&self, row: &PropertyRow) -> Variation {
        let (RowSource::Property(name), true) = (row.source, row.variation != RowVariation::Never) else { return Variation::default() };
        let pairs = self.file.pairs();
        let is_varying_in_file = pairs.iter().any(|pair| self.file.has_own_entry(name, pair));
        // One value for all would hide what the file says for each.
        if let Some(chosen) = self.variations.get(row.id).filter(|chosen| chosen.is_any() || !is_varying_in_file) {
            return *chosen;
        }
        if !is_varying_in_file {
            let is_said_once = !self.file.entries(name).is_empty();
            return Variation { by_configuration: row.variation == RowVariation::ByConfiguration && !is_said_once, by_platform: false };
        }
        let differs = |is_beside: fn(&ConfigurationPair, &ConfigurationPair) -> bool| {
            pairs.iter().any(|first| pairs.iter().any(|second| is_beside(first, second) && self.file.value(name, first) != self.file.value(name, second)))
        };
        let by_platform = differs(|first, second| first.configuration == second.configuration);
        let by_configuration = differs(|first, second| first.platform == second.platform);
        Variation { by_configuration: by_configuration || !by_platform, by_platform }
    }

    /// Returns the value `place` of `row`, which is the property `name`.
    fn row_cell(&self, row: &PropertyRow, name: &str, place: CellPlace) -> PropertyCell {
        let mut cell = self.property_cell(name, place);
        match row.control {
            RowControl::Symbols => {
                // What .NET and the configuration define is no text to change, so it shows only in the result.
                let all = cell.effective().to_owned();
                cell.written = if cell.is_set || cell.origin.is_some() { added_symbols(&cell.written) } else { String::new() };
                cell.result = Some(all).filter(|text| !text.is_empty() && !text.contains("$("));
            }
            RowControl::Check { .. } | RowControl::List(_) | RowControl::StartupObjects => {
                let is_same = cell.result.as_ref().is_some_and(|result| result.trim().eq_ignore_ascii_case(cell.written.trim()));
                if is_same {
                    cell.result = None;
                }
            }
            RowControl::Text | RowControl::SeveralLines | RowControl::Browse(_) | RowControl::Usings => {}
        }
        cell
    }

    /// Returns the value `place` of the property `name`: that of the project file, or else the one that MSBuild has (PROJPROP-021, PROJPROP-022).
    fn property_cell(&self, name: &str, place: CellPlace) -> PropertyCell {
        let pair = self.file.pairs().into_iter().find(|pair| place.covers(pair));
        let own = pair.as_ref().and_then(|own_pair| self.file.value(name, own_pair));
        let evaluated = pair.as_ref().and_then(|own_pair| self.evaluated_property(name, own_pair));
        let condition = self.file.other_condition(name);
        let is_in_file = own.is_some() || condition.is_some();
        // An entry with a condition that only MSBuild can tell counts when MSBuild took it.
        let taken = evaluated.filter(|property| condition.is_some() && self.is_own_source(property.source_path.as_deref()));
        let written = match (taken, own, evaluated) {
            (Some(property), ..) | (None, None, Some(property)) => property.written.clone(),
            (None, Some(value), _) => value.to_owned(),
            (None, None, None) => String::new(),
        };
        let result = evaluated.filter(|property| self.is_evaluation_current || property.written == written).map(|property| property.value.clone());
        let origin = match condition {
            Some(text) if taken.is_some() || own.is_none() => Some(format!("Set in {} when {text}", file_name(&self.path))),
            Some(_) | None => evaluated.filter(|_| own.is_none()).and_then(|property| self.imported_from(property.source_path.as_deref())),
        };
        PropertyCell { place, result: result.filter(|value| *value != written), written, is_set: is_in_file, origin }
    }

    /// Returns what MSBuild has for the property `name` in `pair`.
    fn evaluated_property(&self, name: &str, pair: &ConfigurationPair) -> Option<&EvaluatedProperty> {
        let configuration = self.evaluated.iter().find(|evaluated| is_same_pair(&evaluated.pair, pair))?;
        configuration.properties.iter().find(|property| property.name.eq_ignore_ascii_case(name))
    }

    /// Returns whether something that the file at `source_path` says comes from the project file itself.
    fn is_own_source(&self, source_path: Option<&str>) -> bool {
        source_path.is_some_and(|source| rustide_platform::is_same_path(Path::new(source), &self.path))
    }

    /// Returns where something that the file at `source_path` says comes from, when that is another file which belongs to the solution and not to .NET
    /// (PROJPROP-036).
    fn imported_from(&self, source_path: Option<&str>) -> Option<String> {
        let source = Path::new(source_path?);
        let is_named_for_folders = file_name(source).to_ascii_lowercase().starts_with("directory.");
        let is_of_solution = source.starts_with(&self.solution_folder) && !source.components().any(|part| part.as_os_str().eq_ignore_ascii_case("obj"));
        (!self.is_own_source(source_path) && (is_named_for_folders || is_of_solution)).then(|| format!("From {}", file_name(source)))
    }

    /// Returns the frameworks of a project with several, as they are written.
    fn several_frameworks(&self) -> Option<String> {
        let cell = self.property_cell(SEVERAL_FRAMEWORKS, CellPlace::default());
        Some(cell.written).filter(|written| !written.trim().is_empty())
    }

    /// Fills in `part` of the target framework.
    fn fill_framework(&self, shown: &mut ShownRow, part: FrameworkPart) {
        let mut cell = self.property_cell("TargetFramework", CellPlace::default());
        if let Some(several) = self.several_frameworks() {
            let is_own = !self.file.entries(SEVERAL_FRAMEWORKS).is_empty();
            cell = PropertyCell { written: if part == FrameworkPart::Version { several } else { String::new() }, result: None, is_set: is_own, ..cell };
            shown.lock = Some(format!("The project is built for several frameworks, which are changed in {}.", file_name(&self.path)));
            shown.cells = vec![cell];
            return;
        }
        let framework = TargetFramework::parse(cell.effective());
        let is_expression = cell.written.contains("$(");
        if part != FrameworkPart::Version || !is_expression {
            framework.part(part).clone_into(&mut cell.written);
            cell.result = None;
        }
        // Without a value of its own a part has nothing to take out.
        cell.is_set = cell.is_set && (part == FrameworkPart::Version || !cell.written.is_empty());
        let latest = self.file.pairs().first().and_then(|pair| self.evaluated_property(LATEST_FRAMEWORK, pair)).map(|property| property.value.clone());
        if let Some(known) = latest.filter(|known| part == FrameworkPart::Version && framework.is_later_than(known)) {
            shown.note = Some(format!("The installed .NET SDK builds for .NET up to {known}, so the project needs a later SDK."));
        }
        shown.cells = vec![cell];
    }

    /// Fills in how the package names its license (PROJPROP-042).
    fn fill_license(&self, shown: &mut ShownRow) {
        let in_project = self.license_in_project();
        let kind = self.license_choice.unwrap_or(in_project);
        let has_own = |name: &str| !self.file.entries(name).is_empty();
        let origin = match in_project {
            LicenseKind::None => None,
            LicenseKind::Expression => self.property_cell(LICENSE_EXPRESSION, CellPlace::default()).origin,
            LicenseKind::File => self.property_cell(LICENSE_FILE, CellPlace::default()).origin,
        };
        let is_set = [LICENSE_EXPRESSION, LICENSE_FILE, LICENSE_ADDRESS].into_iter().any(has_own);
        shown.cells = vec![PropertyCell { place: CellPlace::default(), written: kind.value().to_owned(), result: None, is_set, origin }];
        if !self.property_cell(LICENSE_ADDRESS, CellPlace::default()).effective().trim().is_empty() {
            shown.note =
                Some(format!("The project names the address of its license, {LICENSE_ADDRESS}, which NuGet has given up. Another choice replaces it."));
        } else if kind != in_project {
            shown.note = Some("The project file changes once the license is named below.".to_owned());
        }
    }

    /// Fills in the commands that run at `event`.
    fn fill_event(&self, shown: &mut ShownRow, event: BuildEvent) {
        let (written, is_set) = match self.file.event(event) {
            BuildEventEntry::Missing => (String::new(), false),
            BuildEventEntry::Commands(commands) => (commands.clone(), true),
            BuildEventEntry::Other(commands) => {
                shown.lock = Some(format!("{} does more here than running commands, so it is changed there.", file_name(&self.path)));
                (commands.clone(), true)
            }
        };
        shown.cells = vec![PropertyCell { place: CellPlace::default(), written, result: None, is_set, origin: None }];
    }
}

/// Returns the name of the file at `path`.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/page_content.rs"]
mod tests;
