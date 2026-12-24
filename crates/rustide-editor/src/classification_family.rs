//! The [`ClassificationFamily`] type.

use rustide_syntax::Classification;

/// What sort of thing a classification is about, which decides whether the syntax pass or the semantic pass is believed after an edit (SYNTAX-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassificationFamily {
    /// A name of something, such as a type or a local variable; also every kind that a language adds and that is none of the others.
    Name,
    /// A keyword.
    Keyword,
    /// An operator or a punctuation mark.
    Sign,
    /// A link.
    Link,
    /// A comment, or a part of one.
    Comment,
    /// A string, or a part of one, such as an escape or a piece of a regular expression.
    String,
    /// A number.
    Number,
    /// A preprocessor directive, or a part of one.
    Preprocessor,
    /// Code that is not compiled.
    Inactive,
}

impl ClassificationFamily {
    /// Returns the family of `classification`.
    pub(crate) fn of(classification: Classification) -> Self {
        match classification.name().split('.').next().unwrap_or_default() {
            "keyword" => Self::Keyword,
            "operator" | "punctuation" => Self::Sign,
            "link" => Self::Link,
            "comment" => Self::Comment,
            "string" | "regex" | "json" => Self::String,
            "number" => Self::Number,
            "preprocessor" => Self::Preprocessor,
            "inactive" => Self::Inactive,
            _ => Self::Name,
        }
    }

    /// Returns whether the syntax pass finds everything of this family by itself, so that what it does not find any more is gone.
    pub(crate) const fn is_known_to_syntax(self) -> bool {
        match self {
            Self::Comment | Self::String | Self::Number | Self::Preprocessor | Self::Inactive => true,
            Self::Name | Self::Keyword | Self::Sign | Self::Link => false,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/classification_family.rs"]
mod tests;
