//! The [`ExpressionTarget`] type.

use serde_json::{Value, json};

/// What the button says that opens the list of expressions (FINDFILES-016).
pub const EXPRESSIONS_LABEL: &str = "(a)+";

/// The expressions for the search text (FINDFILES-075).
const FOR_TEXT: &[Expression] = &[
    Expression { text: ".", explanation: "any one character" },
    Expression { text: ".*", explanation: "any number of characters, as many as possible" },
    Expression { text: ".*?", explanation: "any number of characters, as few as possible" },
    Expression { text: r"\w+", explanation: "a word" },
    Expression { text: r"\d+", explanation: "a number" },
    Expression { text: r"\s", explanation: "a space, a tab or a line end" },
    Expression { text: "^", explanation: "the beginning of a line" },
    Expression { text: "$", explanation: "the end of a line" },
    Expression { text: r"\b", explanation: "the edge of a word" },
    Expression { text: r"\r?\n", explanation: "a line end" },
    Expression { text: "[abc]", explanation: "one of these characters" },
    Expression { text: "[^abc]", explanation: "any character but these" },
    Expression { text: "a|b", explanation: "the one or the other" },
    Expression { text: "(x)", explanation: "a group, which is $1 in the new text" },
    Expression { text: "(?<name>x)", explanation: "a group with a name, which is ${name} in the new text" },
    Expression { text: r"\", explanation: r"the next character as it is, as in \." },
];

/// What can stand in the new text (FINDFILES-075).
const FOR_NEW_TEXT: &[Expression] = &[
    Expression { text: "$1", explanation: "what the first group found" },
    Expression { text: "${name}", explanation: "what the group with this name found" },
    Expression { text: "$0", explanation: "the whole match" },
    Expression { text: "$$", explanation: "a dollar sign" },
    Expression { text: r"\n", explanation: "a line end" },
    Expression { text: r"\t", explanation: "a tab" },
];

/// The text that an expression is put into. Each has a list of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpressionTarget {
    /// The text that is looked for.
    Text,
    /// The text that takes its place.
    NewText,
}

/// One row of a list of expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Expression {
    /// The text that is put in.
    pub text: &'static str,
    /// What it does, in words.
    pub explanation: &'static str,
}

impl ExpressionTarget {
    /// Both targets.
    pub const ALL: [Self; 2] = [Self::Text, Self::NewText];

    /// Returns the expressions for this text, in the order of their list.
    pub const fn expressions(self) -> &'static [Expression] {
        match self {
            Self::Text => FOR_TEXT,
            Self::NewText => FOR_NEW_TEXT,
        }
    }

    /// Returns the rows of the list as state, for the window or the box that has it open.
    pub fn state(self) -> Value {
        self.expressions().iter().map(|expression| json!({ "text": expression.text, "explanation": expression.explanation })).collect()
    }
}
