//! The [`KindRow`] type.

use rustide_host_protocol::OfferedProjectKind;

use crate::{
    kind_name::KindName,
    option_page::is_shown,
    usual_kind::{UsualKind, language_mark, language_text, picture_of},
};

/// A kind of project as the dialog shows it: one row for each kind and language (NEWPROJ-012, NEWPROJ-058).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KindRow {
    /// The kind, as the .NET SDK offers it.
    pub kind: OfferedProjectKind,
    /// What tells it apart from the others.
    pub name: KindName,
    /// The name of its picture.
    pub picture: &'static str,
    /// The name of the mark over the picture, if there is one for its language.
    pub mark: Option<&'static str>,
    /// What it is: a sentence of ours, else that of its author, else nothing.
    pub description: String,
    /// Where its projects run, as far as that is known.
    pub platforms: &'static [&'static str],
    /// Whether another kind has one of its short names and its language, so that only the group tells them apart (NEWPROJ-117).
    pub has_double: bool,
}

impl KindRow {
    /// Returns the row of `kind`.
    pub(crate) fn new(kind: &OfferedProjectKind) -> Self {
        let usual = UsualKind::of(kind);
        // The author may have broken it into lines, of which the row has only two.
        let of_author = || kind.description.as_deref().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        Self {
            kind: kind.clone(),
            name: KindName::of(kind),
            picture: picture_of(kind),
            mark: kind.language.as_deref().and_then(language_mark),
            description: usual.map_or_else(of_author, |known| known.sentence.to_owned()),
            platforms: usual.map_or(&[], |known| known.platforms),
            has_double: false,
        }
    }

    /// Returns the small labels: the language, the platforms and the types of project.
    pub(crate) fn labels(&self) -> impl Iterator<Item = &str> {
        self.kind.language.as_deref().map(language_text).into_iter().chain(self.platforms.iter().copied()).chain(self.kind.labels.iter().map(String::as_str))
    }

    /// Returns whether there is something to choose for a project of this kind, which the third page asks (NEWPROJ-035).
    pub(crate) fn has_options(&self) -> bool {
        self.kind.editions.iter().any(|edition| !edition.frameworks.is_empty() || edition.options.iter().any(is_shown))
    }

    /// Returns every text of the row that a search looks through, with the language as the .NET SDK calls it too (NEWPROJ-118).
    pub(crate) fn texts(&self) -> Vec<&str> {
        [self.kind.name.as_str(), self.description.as_str()].into_iter().chain(self.kind.language.as_deref()).chain(self.labels()).collect()
    }
}

#[cfg(test)]
#[path = "../tests/unit/kind_row.rs"]
mod tests;
