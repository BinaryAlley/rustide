//! The [`FileTypeFilter`] type.

use std::str::Chars;

use rustide_platform::small_letter;

use crate::{file_types::FileTypes, path_key::PathKey};

/// What many write for every file.
const EVERY_FILE: &str = "*.*";

/// Stands between the names of a path in a pattern, as `/` does.
const SEPARATOR: char = '\\';

/// Decides which files are searched by the patterns that the user wrote into File types (FINDFILES-013, FINDFILES-070).
///
/// The patterns are separated by `;`. In one, `*` is any number of characters, also across folders, and `?` is one. A file is searched if it fits one of them,
/// or there are none, and fits none of those with `!` before them.
#[derive(Debug)]
pub(crate) struct FileTypeFilter {
    /// The patterns of which a file has to fit one, if there are any.
    wanted: Vec<FilePattern>,
    /// The patterns of which a file may fit none.
    unwanted: Vec<FilePattern>,
    /// The folder that is searched, or `None` when there is none, such as for the open documents without a solution.
    base: Option<PathKey>,
}

/// One pattern.
#[derive(Debug)]
struct FilePattern {
    /// What it is compared with.
    scope: PatternScope,
    /// The pattern in small letters, with [`SEPARATOR`] between names.
    text: String,
}

/// What a pattern is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PatternScope {
    /// The name of the file, when no folder is in the pattern.
    Name,
    /// The path from the searched folder on, with a separator in front.
    BelowBase,
    /// The whole path, when the pattern begins with a drive or with the name of a computer.
    WholePath,
}

impl FileTypeFilter {
    /// Creates the filter that `types` describe for a search in the folder with the key `base`.
    pub(crate) fn new(types: &FileTypes, base: Option<PathKey>) -> Self {
        let (mut wanted, mut unwanted) = (Vec::new(), Vec::new());
        for piece in types.text().split(';').map(str::trim) {
            let (patterns, text) = piece.strip_prefix('!').map_or((&mut wanted, piece), |rest| (&mut unwanted, rest.trim_start()));
            if !text.is_empty() {
                patterns.push(FilePattern::new(text));
            }
        }
        Self { wanted, unwanted, base }
    }

    /// Returns whether the file with the key `file` is searched.
    pub(crate) fn is_searched(&self, file: &PathKey) -> bool {
        let names = [PatternScope::Name, PatternScope::BelowBase, PatternScope::WholePath].map(|scope| (scope, self.compared_text(file, scope)));
        let fits = |pattern: &FilePattern| names.iter().any(|(scope, text)| *scope == pattern.scope && pattern.fits(text));
        (self.wanted.is_empty() || self.wanted.iter().any(fits)) && !self.unwanted.iter().any(fits)
    }

    /// Returns whether no file in the folder with the key `folder` or below it is searched, so that nobody has to look what it holds. That is certain when a
    /// pattern leaves out everything that begins with the folder's path.
    pub(crate) fn leaves_out_folder(&self, folder: &PathKey) -> bool {
        self.unwanted.iter().filter(|pattern| pattern.scope != PatternScope::Name && pattern.text.ends_with('*')).any(|pattern| {
            let mut text = self.compared_text(folder, pattern.scope);
            text.push(SEPARATOR);
            pattern.fits(&text)
        })
    }

    /// Returns the text of the path with the key `file` that patterns with `scope` are compared with. Of a file outside the searched folder that is only the
    /// name (FINDFILES-018).
    fn compared_text(&self, file: &PathKey, scope: PatternScope) -> String {
        match scope {
            PatternScope::Name => file.name().to_owned(),
            PatternScope::BelowBase => {
                let folders = self.base.as_ref().and_then(|base| file.folders_below(base)).unwrap_or_default();
                let mut text = String::new();
                for name in folders.into_iter().chain([file.name()]) {
                    text.push(SEPARATOR);
                    text.push_str(name);
                }
                text
            }
            PatternScope::WholePath => file.whole_path(SEPARATOR),
        }
    }
}

impl FilePattern {
    /// Creates the pattern that somebody wrote as `text`. `*.*` at its end means every file, also one without an extension, as elsewhere on Windows.
    fn new(text: &str) -> Self {
        let mut text = text.replace('/', "\\").chars().map(small_letter).collect::<String>();
        if text == EVERY_FILE || text.strip_suffix(EVERY_FILE).is_some_and(|folder| folder.ends_with(SEPARATOR)) {
            text.truncate(text.len().saturating_sub(EVERY_FILE.len()).saturating_add(1));
        }
        let mut signs = text.chars();
        let begins_with_drive = signs.next().is_some_and(|letter| letter.is_ascii_alphabetic()) && signs.next() == Some(':');
        let scope = if begins_with_drive || text.starts_with(r"\\") {
            PatternScope::WholePath
        } else if text.contains(SEPARATOR) {
            PatternScope::BelowBase
        } else {
            PatternScope::Name
        };
        Self { scope, text }
    }

    /// Returns whether the whole of `text`, which is in small letters, fits the pattern. The work grows at most with the product of the two lengths, whatever
    /// the pattern is: when the text does not go on as the pattern does, only the last `*` takes one character more, because an earlier one would gain nothing.
    fn fits(&self, text: &str) -> bool {
        let (mut signs, mut rest) = (self.text.chars(), text.chars());
        let mut last_star: Option<(Chars<'_>, Chars<'_>)> = None;
        loop {
            let (mut next_signs, mut next_rest) = (signs.clone(), rest.clone());
            match (next_signs.next(), next_rest.next()) {
                (Some('*'), _) => {
                    signs = next_signs;
                    last_star = Some((signs.clone(), rest.clone()));
                }
                (None, None) => return true,
                (Some(_), None) => return false,
                (Some(sign), Some(character)) if sign == '?' || sign == character => (signs, rest) = (next_signs, next_rest),
                (Some(_) | None, Some(_)) => {
                    let Some((after_star, taken)) = &mut last_star else { return false };
                    taken.next();
                    (signs, rest) = (after_star.clone(), taken.clone());
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_type_filter.rs"]
mod tests;
