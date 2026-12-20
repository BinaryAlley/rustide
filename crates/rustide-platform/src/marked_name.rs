//! Names that say something about a file and still show whose they are.

use std::{
    ffi::{OsStr, OsString},
    path::Path,
};

/// How much shorter a name that is too long gets at once.
const SHORTENING: usize = 8;

/// How many bytes an ending can have that a name keeps when it gets shorter. A longer one is no ending that says what a file is.
const LONGEST_ENDING: usize = 32;

/// Returns `name` with `mark` before its ending. When that does not fit, the part before the mark gets shorter, so that the name still says what the file is.
pub(crate) fn marked_name(name: &OsStr, mark: &str, fits: impl Fn(&str) -> bool) -> OsString {
    let shown = name.to_string_lossy();
    let extension = Path::new(&*shown).extension().map(|text| format!(".{}", text.to_string_lossy()));
    let ending = extension.filter(|text| text.len() <= LONGEST_ENDING).unwrap_or_default();
    let mut beginning: String = shown.strip_suffix(&ending).unwrap_or(&shown).to_owned();
    while !fits(&format!("{beginning}{mark}{ending}")) && !beginning.is_empty() {
        let kept = beginning.chars().count().saturating_sub(SHORTENING);
        beginning = beginning.chars().take(kept).collect();
    }
    format!("{beginning}{mark}{ending}").into()
}
