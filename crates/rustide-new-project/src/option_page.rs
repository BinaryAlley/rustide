//! The [`OptionPage`] and [`OptionRow`] types.

use std::collections::HashMap;

use rustide_host_protocol::{
    ChosenProjectOption, OfferedProjectKind, ProjectKindEdition, ProjectKindFramework, ProjectKindOption, ProjectKindOptionType, ProjectKindOptionUse,
    ProjectMessageLimits,
};

use crate::{
    kind_name::KindName,
    kind_row::KindRow,
    kind_state::{frameworks, newest_framework},
    remembered_options::RememberedOptions,
};

/// What the conditions of options call the chosen framework (NEWPROJ-082).
const FRAMEWORK: &str = "Framework";

/// What an option for containers has in one of its names (NEWPROJ-109).
const CONTAINER_WORDS: [&str; 2] = ["container", "docker"];

/// How often it is worked out anew which options have an effect. Each time one more option of a chain counts that depend on each other, and longer chains or
/// circles, which no kind should have, must not take long.
const ROUND_COUNT: usize = 8;

/// The third page of the dialog, with the framework and the other options of the kind (NEWPROJ-035 to NEWPROJ-037).
#[derive(Debug, Clone, Default)]
pub(crate) struct OptionPage {
    /// The kind, once one was chosen.
    kind: Option<(KindName, OfferedProjectKind)>,
    /// The value of the framework, when the kind has any.
    framework: Option<String>,
    /// What was chosen, by the name of the option.
    chosen: HashMap<String, String>,
    /// The options that the page shows, in the order of the kind.
    rows: Vec<OptionRow>,
}

/// An option as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OptionRow {
    /// The option, as the .NET SDK offers it.
    pub option: ProjectKindOption,
    /// Its value, if it has one.
    pub value: Option<String>,
    /// Whether it has an effect with the values of the others.
    pub is_usable: bool,
}

impl OptionPage {
    /// Takes over that `row` was chosen on the first page. Another kind begins with what `remembered` has for it (NEWPROJ-038, NEWPROJ-109).
    pub(crate) fn set_kind(&mut self, row: &KindRow, remembered: &RememberedOptions) {
        if self.kind.as_ref().is_none_or(|(name, _)| *name != row.name) {
            self.framework = remembered.framework().map(str::to_owned);
            self.chosen = remembered.of(&row.name).iter().map(|option| (option.name.clone(), option.value.clone())).collect();
        }
        let is_offered = |value: &String| frameworks(&row.kind).iter().any(|framework| framework.value == *value);
        self.framework = self.framework.take().filter(is_offered).or_else(|| newest_framework(&row.kind).map(|framework| framework.value.clone()));
        self.kind = Some((row.name.clone(), row.kind.clone()));
        self.follow_choices();
    }

    /// Returns the frameworks, the oldest first (NEWPROJ-036).
    pub(crate) fn frameworks(&self) -> Vec<&ProjectKindFramework> {
        self.kind.as_ref().map_or_else(Vec::new, |(_, kind)| frameworks(kind))
    }

    /// Returns the value of the chosen framework, when the kind has any.
    pub(crate) fn framework(&self) -> Option<&str> {
        self.framework.as_deref()
    }

    /// Chooses the framework `value`.
    ///
    /// # Errors
    ///
    /// Returns that the kind does not offer it.
    pub(crate) fn set_framework(&mut self, value: &str) -> Result<(), String> {
        if !self.frameworks().iter().any(|framework| framework.value == value) {
            return Err(format!("This kind of project does not offer the framework {value}."));
        }
        self.framework = Some(value.to_owned());
        self.follow_choices();
        Ok(())
    }

    /// Returns the options that the page shows.
    pub(crate) fn rows(&self) -> &[OptionRow] {
        &self.rows
    }

    /// Gives the option called `name` the value `value`.
    ///
    /// # Errors
    ///
    /// Returns that the page has no such option, that it has no effect now, or that it cannot have the value.
    pub(crate) fn set_option(&mut self, name: &str, value: &str) -> Result<(), String> {
        let row = self.rows.iter().find(|row| row.option.name == name).ok_or_else(|| format!("The page has no option called {name}."))?;
        if !row.is_usable {
            return Err(format!("The option {name} has no effect with the other choices."));
        }
        if !can_have(&row.option, value) {
            return Err(format!("The option {name} cannot have this value."));
        }
        self.chosen.insert(name.to_owned(), value.to_owned());
        self.follow_choices();
        Ok(())
    }

    /// Returns whether nothing that the kind demands is missing.
    pub(crate) fn is_right(&self) -> bool {
        self.rows.iter().all(|row| row.problem().is_none())
    }

    /// Returns what the .NET SDK has to be told of the options (NEWPROJ-109).
    pub(crate) fn chosen_options(&self) -> Vec<ChosenProjectOption> {
        let told = |row: &OptionRow| {
            let value = row.value.clone().filter(|value| row.is_usable && !value.trim().is_empty())?;
            let is_needed = row.option.is_required || Some(value.as_str()) != own_value(&row.option);
            is_needed.then(|| ChosenProjectOption { name: row.option.name.clone(), value })
        };
        self.rows.iter().filter_map(told).collect()
    }

    /// Works out the rows for what is chosen now.
    fn follow_choices(&mut self) {
        let options: &[ProjectKindOption] = self.edition().map_or(&[], |edition| &edition.options);
        let framework = self.framework().unwrap_or_default();
        let rows: Vec<OptionRow> =
            options.iter().map(|option| OptionRow { value: self.value_of(option).map(str::to_owned), option: option.clone(), is_usable: true }).collect();
        self.rows = with_effects(rows, framework).into_iter().filter(|row| is_shown(&row.option)).collect();
    }

    /// Returns the edition of the kind that is used for the chosen framework (NEWPROJ-058).
    fn edition(&self) -> Option<&ProjectKindEdition> {
        let (_, kind) = self.kind.as_ref()?;
        let offers = |edition: &&ProjectKindEdition| edition.frameworks.iter().any(|framework| Some(framework.value.as_str()) == self.framework());
        kind.editions.iter().find(offers).or_else(|| kind.editions.first())
    }

    /// Returns the value of `option`: what was chosen, if the option can be that, else its own.
    fn value_of<'page>(&'page self, option: &'page ProjectKindOption) -> Option<&'page str> {
        let chosen = self.chosen.get(&option.name).filter(|value| is_shown(option) && can_have(option, value));
        chosen.map(String::as_str).or_else(|| own_value(option))
    }
}

impl OptionRow {
    /// Returns whether it is a yes or no that is yes.
    pub(crate) fn is_checked(&self) -> bool {
        self.value.as_deref() == Some("true")
    }

    /// Returns what the page shows as its value.
    pub(crate) fn value_text(&self) -> String {
        let value = self.value.as_deref().unwrap_or_default();
        let name = match &self.option.option_type {
            ProjectKindOptionType::Choice { choices } => choices.iter().find(|choice| choice.value == value).map(|choice| choice.display_name.as_str()),
            ProjectKindOptionType::YesNo | ProjectKindOptionType::Text | ProjectKindOptionType::Number => None,
        };
        name.unwrap_or(value).to_owned()
    }

    /// Returns what is wrong with it, as a sentence: the kind demands a value, and there is none.
    pub(crate) fn problem(&self) -> Option<String> {
        let is_missing = self.option.is_required && self.is_usable && self.value.as_deref().is_none_or(|value| value.trim().is_empty());
        is_missing.then(|| "This kind of project needs a value here.".to_owned())
    }
}

/// Returns whether the page shows `option` (NEWPROJ-037, NEWPROJ-109).
pub(crate) fn is_shown(option: &ProjectKindOption) -> bool {
    let is_choosable = match option.option_type {
        ProjectKindOptionType::Choice { .. } | ProjectKindOptionType::YesNo => true,
        ProjectKindOptionType::Text | ProjectKindOptionType::Number => false,
    };
    let is_for_containers = [&option.name, &option.display_name].into_iter().any(|name| {
        let name = name.to_lowercase();
        CONTAINER_WORDS.iter().any(|word| name.contains(word))
    });
    option.is_required || (is_choosable && !is_for_containers)
}

/// Returns the value that `option` has when nobody chooses one.
fn own_value(option: &ProjectKindOption) -> Option<&str> {
    let is_yes_or_no = option.option_type == ProjectKindOptionType::YesNo;
    option.default_value.as_deref().or_else(|| is_yes_or_no.then_some("false"))
}

/// Returns whether `option` can have `value`, as far as that is known here.
fn can_have(option: &ProjectKindOption, value: &str) -> bool {
    match &option.option_type {
        ProjectKindOptionType::Choice { choices } => choices.iter().any(|choice| choice.value == value),
        ProjectKindOptionType::YesNo => ["true", "false"].contains(&value),
        ProjectKindOptionType::Text | ProjectKindOptionType::Number => value.chars().count() <= ProjectMessageLimits::TEXT_LENGTH,
    }
}

/// Returns `rows`, all options of an edition, with whether each has an effect for `framework`. One without an effect counts with its own value for the others,
/// since the .NET SDK is not told what was chosen for it.
fn with_effects(mut rows: Vec<OptionRow>, framework: &str) -> Vec<OptionRow> {
    for _ in 0..ROUND_COUNT {
        let mut values: HashMap<&str, &str> = rows
            .iter()
            .map(|row| (row.option.name.as_str(), if row.is_usable { row.value.as_deref() } else { own_value(&row.option) }.unwrap_or_default()))
            .collect();
        values.insert(FRAMEWORK, framework);
        let usable: Vec<bool> = rows.iter().map(|row| row.option.usable_with.as_ref().is_none_or(|condition| is_met(condition, &values))).collect();
        if rows.iter().map(|row| row.is_usable).eq(usable.iter().copied()) {
            break;
        }
        for (row, is_usable) in rows.iter_mut().zip(usable) {
            row.is_usable = is_usable;
        }
    }
    rows
}

/// Returns whether `values`, by the names of the options, are one of the combinations of `condition`.
fn is_met(condition: &ProjectKindOptionUse, values: &HashMap<&str, &str>) -> bool {
    let actual: Vec<&str> = condition.option_names.iter().map(|name| values.get(name.as_str()).copied().unwrap_or_default()).collect();
    let is_actual = |combination: &Vec<String>| {
        combination.len() == actual.len() && combination.iter().zip(&actual).all(|(wanted, value)| wanted.eq_ignore_ascii_case(value))
    };
    condition.value_combinations.iter().any(is_actual)
}

#[cfg(test)]
#[path = "../tests/unit/option_page.rs"]
mod tests;
