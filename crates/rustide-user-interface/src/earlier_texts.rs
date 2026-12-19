//! The [`EarlierTexts`] type.

use rustide_text_search::MAXIMUM_TEXT_LENGTH;

/// How many earlier texts are kept (FINDFILES-003).
const MAXIMUM_COUNT: usize = 20;

/// The texts that were used last in a box, such as those that were searched for, the latest first, each once. None is empty.
///
/// People can edit the file that keeps them, so what cannot be such a list, or is too much, is left out when it is read.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(from = "Vec<String>")]
pub struct EarlierTexts(Vec<String>);

impl EarlierTexts {
    /// Creates a list without texts.
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// Returns the latest text, or `None` when nothing was searched for yet.
    pub(crate) fn latest(&self) -> Option<&str> {
        self.0.first().map(String::as_str)
    }

    /// Returns the texts, the latest first.
    pub fn texts(&self) -> &[String] {
        &self.0
    }

    /// Returns the list after `text` was used.
    #[must_use]
    pub fn with_latest(&self, text: &str) -> Self {
        Self::from_iter([text.to_owned()].iter().chain(&self.0))
    }
}

impl<'text> FromIterator<&'text String> for EarlierTexts {
    fn from_iter<Texts: IntoIterator<Item = &'text String>>(texts: Texts) -> Self {
        let mut kept: Vec<String> = Vec::new();
        for text in texts {
            if kept.len() == MAXIMUM_COUNT {
                break;
            }
            let is_searchable = !text.is_empty() && text.chars().nth(MAXIMUM_TEXT_LENGTH).is_none();
            if is_searchable && !kept.contains(text) {
                kept.push(text.clone());
            }
        }
        Self(kept)
    }
}

impl From<Vec<String>> for EarlierTexts {
    fn from(texts: Vec<String>) -> Self {
        Self::from_iter(&texts)
    }
}

#[cfg(test)]
#[path = "../tests/unit/earlier_texts.rs"]
mod tests;
