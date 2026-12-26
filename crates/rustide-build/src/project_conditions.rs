//! The names of configurations and platforms in the conditions of project files (BUILDCONFIG-055).

use std::ops::Range;

use rustide_workspace::ConfigurationRenames;

/// The property with the configuration that a project is built in.
const CONFIGURATION_PROPERTY: &str = "Configuration";

/// The property with the platform that a project is built for.
const PLATFORM_PROPERTY: &str = "Platform";

/// The characters that MSBuild reads as more than themselves in a condition, each with how it is written there to mean itself.
const SPECIAL_CHARACTERS: [(&str, &str); 4] = [("%", "%25"), ("$", "%24"), ("@", "%40"), ("'", "%27")];

/// What renamings mean for one condition.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ConditionRenames {
    /// Where an old name is compared with, in bytes of the condition, with the new name, in their order.
    pub replaced: Vec<(Range<usize>, String)>,
    /// The old names that a part of the condition may still mean which Rustide does not change.
    pub unclear: Vec<String>,
}

impl ConditionRenames {
    /// Finds what `renames` mean for `condition`: in every comparison of the configuration, the platform or several values joined by `|` with a text, the old
    /// name is replaced.
    pub(crate) fn of(condition: &str, renames: &ConfigurationRenames) -> Self {
        let tokens = tokens_of(condition);
        let mut found = Self::default();
        let mut understood = vec![false; tokens.len()];
        for (index, three) in tokens.windows(3).enumerate() {
            let [left, sign, right] = three else { continue };
            if !sign.is_equality(condition) || !left.is_value || !right.is_value {
                continue;
            }
            let of_left = compared_names(condition, left, right, renames);
            if let Some(replaced) = of_left.or_else(|| compared_names(condition, right, left, renames)) {
                found.replaced.extend(replaced);
                understood.iter_mut().skip(index).take(3).for_each(|is_understood| *is_understood = true);
            }
        }
        if [CONFIGURATION_PROPERTY, PLATFORM_PROPERTY].iter().any(|property| mentions(condition, property)) {
            let others: Vec<&str> =
                tokens.iter().zip(&understood).filter(|(_, is_understood)| !**is_understood).map(|(token, _)| token.of(condition)).collect();
            let old = renames.configurations.renamed().chain(renames.platforms.renamed()).map(|(old, _)| old);
            found.unclear = old.filter(|old| others.iter().any(|other| has_word(other, old))).map(str::to_owned).collect();
        }
        found
    }

    /// Returns `condition`, which this was found for, with the new names.
    pub(crate) fn applied_to(&self, condition: &str) -> String {
        let mut result = String::new();
        let mut copied = 0;
        for (place, new) in &self.replaced {
            result.push_str(condition.get(copied..place.start).unwrap_or_default());
            result.push_str(new);
            copied = place.end;
        }
        result.push_str(condition.get(copied..).unwrap_or_default());
        result
    }
}

/// A part of a condition.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ConditionToken {
    /// Where it is, without quotes.
    place: Range<usize>,
    /// Whether it is a value, between quotes or not, and no sign.
    is_value: bool,
}

impl ConditionToken {
    /// Returns what is written there in `condition`.
    fn of<'condition>(&self, condition: &'condition str) -> &'condition str {
        condition.get(self.place.clone()).unwrap_or_default()
    }

    /// Returns whether it is the sign in `condition` that says that two values are the same, or not the same.
    fn is_equality(&self, condition: &str) -> bool {
        !self.is_value && matches!(self.of(condition), "==" | "!=")
    }
}

/// Returns the parts of `condition`. A quote without an end takes everything behind it.
fn tokens_of(condition: &str) -> Vec<ConditionToken> {
    let mut tokens = Vec::new();
    let mut position = 0;
    while let Some(rest) = condition.get(position..).filter(|rest| !rest.is_empty()) {
        let blank = rest.len().saturating_sub(rest.trim_start().len());
        if blank > 0 {
            position = position.saturating_add(blank);
            continue;
        }
        if rest.starts_with('\'') {
            let start = position.saturating_add(1);
            let end = end_of_value(condition, start, |character| character == '\'');
            tokens.push(ConditionToken { place: start..end, is_value: end < condition.len() });
            position = end.saturating_add(1);
            continue;
        }
        let sign = ["==", "!=", "<=", ">=", "<", ">", "!", "(", ")", ",", "="].into_iter().find(|sign| rest.starts_with(sign));
        let end = match sign {
            Some(sign) => position.saturating_add(sign.len()),
            None => end_of_value(condition, position, |character| character.is_whitespace() || "'=!<>(),".contains(character)),
        };
        tokens.push(ConditionToken { place: position..end, is_value: sign.is_none() });
        position = end;
    }
    tokens
}

/// Returns where the value ends that begins at the byte `start` of `condition`: before the first character that `is_end` takes, except inside the brackets of a
/// property or a function.
fn end_of_value(condition: &str, start: usize, is_end: impl Fn(char) -> bool) -> usize {
    let mut depth = 0_usize;
    let mut previous = ' ';
    for (index, character) in condition.char_indices().skip_while(|(index, _)| *index < start) {
        match character {
            '(' if depth > 0 || "$@%".contains(previous) => depth = depth.saturating_add(1),
            ')' if depth > 0 => depth = depth.saturating_sub(1),
            _ if depth == 0 && is_end(character) => return index,
            _ => {}
        }
        previous = character;
    }
    condition.len()
}

/// Returns where `text` has an old name of `renames` in the place where `value` has the configuration or the platform, each with the new name. Both are parts
/// of `condition`. Returns `None` when `value` has neither of them, `text` is not made of the same parts, or a new name would need quotes that are not there.
fn compared_names(condition: &str, value: &ConditionToken, text: &ConditionToken, renames: &ConfigurationRenames) -> Option<Vec<(Range<usize>, String)>> {
    let properties: Vec<&str> = value.of(condition).split('|').map(str::trim).collect();
    let names: Vec<&str> = text.of(condition).split('|').collect();
    let is = |part: &str, property: &str| part.eq_ignore_ascii_case(&format!("$({property})"));
    let is_known = |part: &str| is(part, CONFIGURATION_PROPERTY) || is(part, PLATFORM_PROPERTY);
    let is_function = |part: &str| !is_known(part) && (mentions(part, CONFIGURATION_PROPERTY) || mentions(part, PLATFORM_PROPERTY));
    if properties.len() != names.len() || !properties.iter().any(|part| is_known(part)) || properties.iter().any(|part| is_function(part)) {
        return None;
    }
    let is_quoted = condition.get(..text.place.start).is_some_and(|before| before.ends_with('\''));
    let mut replaced = Vec::new();
    let mut start = text.place.start;
    for (property, name) in properties.into_iter().zip(names) {
        let trimmed = name.trim();
        let new = if is(property, CONFIGURATION_PROPERTY) {
            renames.configurations.new_name(&meant_by(trimmed))
        } else if is(property, PLATFORM_PROPERTY) {
            renames.platforms.new_name(&meant_by(trimmed))
        } else {
            None
        };
        if let Some(new) = new {
            if !is_quoted && !new.chars().all(is_in_word) {
                return None;
            }
            let name_start = start.saturating_add(name.len().saturating_sub(name.trim_start().len()));
            replaced.push((name_start..name_start.saturating_add(trimmed.len()), written_as(new)));
        }
        start = start.saturating_add(name.len()).saturating_add(1);
    }
    Some(replaced)
}

/// Returns the name that `written` in a condition means.
fn meant_by(written: &str) -> String {
    SPECIAL_CHARACTERS.iter().rev().fold(written.to_owned(), |name, (character, code)| name.replace(code, character))
}

/// Returns how `name` is written between the quotes of a condition.
fn written_as(name: &str) -> String {
    SPECIAL_CHARACTERS.iter().fold(name.to_owned(), |written, (character, code)| written.replace(character, code))
}

/// Returns whether `text` uses the property `property`, alone or in a function.
fn mentions(text: &str, property: &str) -> bool {
    let (text, wanted) = (text.to_ascii_lowercase(), format!("$({}", property.to_ascii_lowercase()));
    text.match_indices(&wanted).any(|(index, found)| !text.get(index.saturating_add(found.len())..).is_some_and(|rest| rest.starts_with(is_in_word)))
}

/// Returns whether `text` has `word`, whatever its letter case, and not as a part of a longer one.
fn has_word(text: &str, word: &str) -> bool {
    let (text, word) = (text.to_ascii_lowercase(), word.to_ascii_lowercase());
    text.match_indices(&word).any(|(index, found)| {
        let is_begun = text.get(..index).is_some_and(|before| before.ends_with(is_in_word));
        let goes_on = text.get(index.saturating_add(found.len())..).is_some_and(|rest| rest.starts_with(is_in_word));
        !is_begun && !goes_on
    })
}

/// Returns whether `character` can be in the middle of a word.
fn is_in_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

#[cfg(test)]
#[path = "../tests/unit/project_conditions.rs"]
mod tests;
