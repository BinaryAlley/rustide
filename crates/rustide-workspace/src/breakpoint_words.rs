//! What the user can call a group of breakpoints and a label: [`group_name`], [`breakpoint_labels`] and [`with_label`] (BREAKPOINT-067, BREAKPOINT-069).

/// How many letters a name or a label has at most.
const LONGEST: usize = 100;

/// How many labels a breakpoint has at most.
const MOST_LABELS: usize = 20;

/// Returns `text` as the name of a group, without the spaces around it, or `None` when it cannot be one: it is empty, too long or not one line.
pub fn group_name(text: &str) -> Option<&str> {
    let name = text.trim();
    let is_usable = !name.is_empty() && name.chars().count() <= LONGEST && !name.chars().any(is_unusable);
    is_usable.then_some(name)
}

/// Returns the labels in `text`, which has a comma between two, each once whatever its capitals. What is empty between two commas is no label.
///
/// # Errors
///
/// Returns what is wrong, in a sentence: a label is too long or not one line, or there are too many.
pub fn breakpoint_labels(text: &str) -> Result<Vec<String>, String> {
    let mut labels = Vec::new();
    for part in text.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let label = group_name(part).ok_or_else(|| format!("A label has to be a single line of at most {LONGEST} characters."))?;
        if !has_label(&labels, label) {
            labels.push(label.to_owned());
        }
        if labels.len() > MOST_LABELS {
            return Err(format!("A breakpoint can have at most {MOST_LABELS} labels."));
        }
    }
    Ok(labels)
}

/// Returns whether `label` is one of `labels`, whatever its capitals.
pub fn has_label(labels: &[String], label: &str) -> bool {
    let wanted = label.to_lowercase();
    labels.iter().any(|known| known.to_lowercase() == wanted)
}

/// Adds `label` to `labels` when it can be a label, is not among them and there is room for it.
pub fn add_label(labels: &mut Vec<String>, label: &str) {
    if let Some(usable) = group_name(label).filter(|usable| !usable.contains(',') && labels.len() < MOST_LABELS && !has_label(labels, usable)) {
        labels.push(usable.to_owned());
    }
}

/// Returns whether `character` cannot be in a name: it breaks the line, controls something, or changes the direction of the writing around it.
const fn is_unusable(character: char) -> bool {
    character.is_control() || matches!(character, '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_words.rs"]
mod tests;
