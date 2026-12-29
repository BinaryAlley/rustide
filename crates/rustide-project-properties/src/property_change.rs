//! The [`PropertyChange`] type: what a change of a row does to the project file (PROJPROP-032 to PROJPROP-034).

use rustide_host_protocol::ConfigurationPair;
use rustide_workspace::ProjectProperties;

use crate::{
    package_license::{LICENSE_EXPRESSION, LICENSE_PROPERTIES, excluded_properties},
    packed_file::follow_packed_files,
    project_file::ProjectFile,
    property_row::{BrowsedKind, PropertyRow, RowControl, RowSource},
    target_framework::TargetFramework,
};

/// How a row for symbols begins in the project file: with those that .NET and the configuration define.
const OTHER_SYMBOLS: &str = "$(DefineConstants)";

/// The most characters that a value may have. An entry of a project file is never longer, and it has to be read again at every load.
const MAXIMUM_LENGTH: usize = 32_768;

/// Why the row with the global usings has no value.
const USINGS_REFUSAL: &str = "The global usings are added, changed and deleted one by one.";

/// One change of the project file.
#[derive(Debug, Clone)]
pub(crate) struct PropertyChange {
    /// The row that changes.
    pub(crate) row: &'static PropertyRow,
    /// What happens to it.
    pub(crate) work: PropertyWork,
}

/// What happens to a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PropertyWork {
    /// It gets a value.
    Set {
        /// The value, as [`written_value`] returns it.
        value: String,
        /// The pairs for which it holds, or `None` for one value for all.
        pairs: Option<Vec<ConfigurationPair>>,
        /// What the row comes to now, for a file that does not say it itself.
        present: String,
    },
    /// Its entries go: those for these pairs alone, or all.
    Reset {
        /// The pairs, or `None` for all entries.
        pairs: Option<Vec<ConfigurationPair>>,
    },
    /// It gets the value of the first configuration for all.
    Unify,
}

impl PropertyChange {
    /// Returns `file` with the change made.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it cannot be made.
    pub(crate) fn apply(&self, file: &ProjectFile) -> Result<ProjectProperties, String> {
        let properties = file.properties();
        match (&self.work, self.row.source) {
            (PropertyWork::Set { value, .. }, RowSource::Event(event)) => properties.with_event(event, value).map_err(|error| error.to_string()),
            (PropertyWork::Reset { .. } | PropertyWork::Unify, RowSource::Event(event)) => properties.with_event(event, "").map_err(|error| error.to_string()),
            (PropertyWork::Set { value, pairs, .. }, RowSource::Property(name)) => {
                let changed = self.with_value(file, name, (value, pairs.as_deref()));
                let is_named = !value.is_empty();
                let alone = excluded_properties(name).filter(|_| is_named).fold(changed, |rest, other| rest.without(other));
                Ok(follow_packed_files(properties, alone))
            }
            (PropertyWork::Set { value, present, .. }, RowSource::Framework(part)) => {
                // What stands in the file counts more than what the page knew, because something else may have changed it since.
                let written = file.pairs().first().and_then(|pair| file.value("TargetFramework", pair)).filter(|own| !own.contains("$("));
                let changed = TargetFramework::parse(written.unwrap_or(present)).with_part(part, value);
                Ok(properties.with_value("TargetFramework", &changed.value()))
            }
            (PropertyWork::Reset { pairs }, RowSource::Property(name)) => Ok(follow_packed_files(properties, without(properties, name, pairs.as_deref()))),
            (PropertyWork::Reset { .. }, RowSource::Framework(_)) => Ok(properties.without("TargetFramework")),
            (PropertyWork::Unify, RowSource::Property(name)) => {
                let first = file.pairs().first().and_then(|pair| file.value(name, pair)).map(str::to_owned);
                Ok(first.map_or_else(|| properties.without(name), |value| properties.with_value(name, &value)))
            }
            // The other ways to name a license wait for the row below the list, so only its end comes here.
            (PropertyWork::Set { .. } | PropertyWork::Reset { .. }, RowSource::License) => {
                let without_license = LICENSE_PROPERTIES.iter().fold(properties.clone(), |rest, name| rest.without(name));
                Ok(follow_packed_files(properties, without_license))
            }
            (PropertyWork::Unify, RowSource::Framework(_) | RowSource::License) => Ok(properties.clone()),
            (PropertyWork::Set { .. } | PropertyWork::Reset { .. } | PropertyWork::Unify, RowSource::Usings) => Err(USINGS_REFUSAL.to_owned()),
        }
    }

    /// Returns `file` with `value` for the property `name` in `pairs`, or for all.
    fn with_value(&self, file: &ProjectFile, name: &str, (value, pairs): (&str, Option<&[ConfigurationPair]>)) -> ProjectProperties {
        let properties = file.properties();
        let takes_out = match self.row.control {
            RowControl::List(_) | RowControl::StartupObjects | RowControl::Symbols | RowControl::Browse(BrowsedKind::Packed(_)) => value.is_empty(),
            // An empty license is none, and NuGet refuses it.
            RowControl::Text if name == LICENSE_EXPRESSION => value.is_empty(),
            RowControl::Text
            | RowControl::SeveralLines
            | RowControl::Check { .. }
            | RowControl::Browse(BrowsedKind::File | BrowsedKind::Folder)
            | RowControl::Usings => false,
        };
        if takes_out {
            return without(properties, name, pairs);
        }
        let Some(pairs) = pairs else { return properties.with_value(name, value) };
        pairs.iter().fold(properties.clone(), |changed, pair| changed.with_pair_value(name, value, pair))
    }
}

/// Returns `properties` without the entries for `name`: those for `pairs` alone, or all.
fn without(properties: &ProjectProperties, name: &str, pairs: Option<&[ConfigurationPair]>) -> ProjectProperties {
    let Some(pairs) = pairs else { return properties.without(name) };
    pairs.iter().fold(properties.clone(), |changed, pair| changed.without_pair_value(name, pair))
}

/// Returns what is written for `row` when the user or an agent gives it `input`, which can also be the label of one of `choices`, the entries of its list.
///
/// # Errors
///
/// Returns, as a sentence, why the row cannot have this value.
pub(crate) fn written_value(row: &PropertyRow, input: &str, choices: &[(String, String)]) -> Result<String, String> {
    if input.chars().count() > MAXIMUM_LENGTH {
        return Err(format!("\"{}\" can have at most {MAXIMUM_LENGTH} characters.", row.name));
    }
    let may_break = row.control == RowControl::SeveralLines;
    if input.chars().any(|letter| letter.is_control() && !(may_break && matches!(letter, '\r' | '\n' | '\t'))) {
        return Err(format!("\"{}\" cannot have line breaks or control characters.", row.name));
    }
    match row.control {
        RowControl::List(_) | RowControl::StartupObjects => {
            let is_meant = |(value, label): &&(String, String)| value.eq_ignore_ascii_case(input) || label.eq_ignore_ascii_case(input);
            choices.iter().find(is_meant).map(|(value, _)| value.clone()).ok_or_else(|| {
                let known: Vec<&str> = choices.iter().map(|(value, label)| if value.is_empty() { label.as_str() } else { value.as_str() }).collect();
                format!("\"{}\" cannot be \"{input}\". It can be one of these: {}.", row.name, known.join(", "))
            })
        }
        RowControl::Check { on, off } => {
            let known = [(on, on), (off, off), ("true", on), ("false", off)];
            let found = known.into_iter().find(|(word, _)| word.eq_ignore_ascii_case(input.trim()));
            found.map(|(_, value)| value.to_owned()).ok_or_else(|| format!("\"{}\" can only be true or false.", row.name))
        }
        RowControl::Symbols => symbols_value(row, input),
        RowControl::Text | RowControl::Browse(_) => Ok(input.trim().to_owned()),
        RowControl::SeveralLines => Ok(input.to_owned()),
        RowControl::Usings => Err(USINGS_REFUSAL.to_owned()),
    }
}

/// Returns the symbols that `written`, the value in the project file, adds to those that the project has anyway.
pub(crate) fn added_symbols(written: &str) -> String {
    let own = written.split([';', ',', ' ']).map(str::trim).filter(|symbol| !symbol.is_empty() && !symbol.eq_ignore_ascii_case(OTHER_SYMBOLS));
    own.collect::<Vec<&str>>().join(";")
}

/// Returns what is written for the symbols in `input`, which is nothing when there are none.
fn symbols_value(row: &PropertyRow, input: &str) -> Result<String, String> {
    let added = added_symbols(input);
    let is_name = |symbol: &str| {
        let is_expression = symbol.starts_with("$(") && symbol.ends_with(')');
        let begins_well = symbol.starts_with(|letter: char| letter.is_alphabetic() || letter == '_');
        is_expression || (begins_well && symbol.chars().all(|letter| letter.is_alphanumeric() || letter == '_'))
    };
    if added.is_empty() {
        return Ok(added);
    }
    match added.split(';').find(|symbol| !is_name(symbol)) {
        Some(wrong) => Err(format!("\"{}\" cannot have \"{wrong}\", which is not a name.", row.name)),
        None => Ok(format!("{OTHER_SYMBOLS};{added}")),
    }
}

#[cfg(test)]
#[path = "../tests/unit/property_change.rs"]
mod tests;
