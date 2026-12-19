//! What a search in a text looks for: the text or regular expression, its options, the check of what a person wrote, and the pattern that finds it.

mod expression_check;
mod search_option;
mod text_pattern;
mod text_query;

pub use search_option::SearchOption;
pub use text_pattern::{MAXIMUM_TEXT_LENGTH, TextPattern};
pub use text_query::TextQuery;
