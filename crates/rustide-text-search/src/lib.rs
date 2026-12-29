//! What a search in a text looks for: the text or regular expression, its options, the check of what a person wrote, and the pattern that finds it. With it
//! comes the search in the text of an open document, [`SnapshotSearch`], what takes the place of a match, [`ReplacementText`], and
//! reading the text of a file that is not open, [`FileText`].

mod expression_check;
mod file_text;
mod found_matches;
mod replacement_text;
mod search_option;
mod searched_parts;
mod snapshot_search;
mod text_pattern;
mod text_query;

pub use file_text::FileText;
pub use found_matches::{FoundMatches, MAXIMUM_MATCH_COUNT};
pub use replacement_text::{MAXIMUM_REPLACED_LENGTH, PatternReplacement, ReplacementText};
pub use search_option::SearchOption;
pub use searched_parts::SearchedParts;
pub use snapshot_search::SnapshotSearch;
pub use text_pattern::{MAXIMUM_TEXT_LENGTH, TextPattern};
pub use text_query::{TextQuery, quoted};
