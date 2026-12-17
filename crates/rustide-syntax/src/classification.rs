//! The [`Classification`] type.

use std::fmt;

/// What a piece of text is, such as a keyword, a class name or a string: the name a language service gives it and a
/// theme colors.
///
/// A classification is a dotted name, from the general to the particular: `type.class` is a kind of `type`. A theme
/// colors a classification by its full name when it knows it, and otherwise by its nearest ancestor that it knows
/// ([`Classification::parent`]), so a language can add its own kinds (`macro.attribute`) and still be colored by
/// every theme, and a theme can color a whole family (`type`) at once. The names that every language and theme share
/// are associated constants of this type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Classification(&'static str);

impl Classification {
    /// A comment.
    pub const COMMENT: Self = Self("comment");
    /// A documentation comment's marker, markup and text.
    pub const COMMENT_DOCUMENTATION: Self = Self("comment.documentation");
    /// A documentation comment's attribute name, quotes and plain value.
    pub const COMMENT_DOCUMENTATION_ATTRIBUTE: Self = Self("comment.documentation.attribute");
    /// The content of a documentation comment's CDATA section.
    pub const COMMENT_DOCUMENTATION_CDATA: Self = Self("comment.documentation.cdata");
    /// A constant name.
    pub const CONSTANT: Self = Self("constant");
    /// An enum member name.
    pub const ENUM_MEMBER: Self = Self("enum-member");
    /// An event name.
    pub const EVENT: Self = Self("event");
    /// A field name.
    pub const FIELD: Self = Self("field");
    /// Code that conditional compilation leaves out.
    pub const INACTIVE: Self = Self("inactive");
    /// A JSON property name with its quotes.
    pub const JSON_PROPERTY_NAME: Self = Self("json.property-name");
    /// A keyword.
    pub const KEYWORD: Self = Self("keyword");
    /// A keyword that branches, loops, jumps or handles exceptions.
    pub const KEYWORD_CONTROL: Self = Self("keyword.control");
    /// A label name.
    pub const LABEL: Self = Self("label");
    /// A web address inside a comment or string.
    pub const LINK: Self = Self("link");
    /// A method or local function name.
    pub const METHOD: Self = Self("method");
    /// An extension method name.
    pub const METHOD_EXTENSION: Self = Self("method.extension");
    /// A namespace name.
    pub const NAMESPACE: Self = Self("namespace");
    /// A numeric literal.
    pub const NUMBER: Self = Self("number");
    /// An operator.
    pub const OPERATOR: Self = Self("operator");
    /// An operator that calls a user-defined operator.
    pub const OPERATOR_OVERLOADED: Self = Self("operator.overloaded");
    /// A preprocessor directive's marker, name and keyword arguments.
    pub const PREPROCESSOR_KEYWORD: Self = Self("preprocessor.keyword");
    /// The rest of a preprocessor directive's line: a symbol, a region's name or a message.
    pub const PREPROCESSOR_TEXT: Self = Self("preprocessor.text");
    /// A property name.
    pub const PROPERTY: Self = Self("property");
    /// Punctuation: separators, brackets and braces.
    pub const PUNCTUATION: Self = Self("punctuation");
    /// A regular expression anchor or quantifier.
    pub const REGEX_ANCHOR: Self = Self("regex.anchor");
    /// A regular expression character class or escape.
    pub const REGEX_CHARACTER_CLASS: Self = Self("regex.character-class");
    /// A regular expression group's parentheses and name.
    pub const REGEX_GROUP: Self = Self("regex.group");
    /// A string or character literal.
    pub const STRING: Self = Self("string");
    /// An escape inside a string or character literal.
    pub const STRING_ESCAPE: Self = Self("string.escape");
    /// A verbatim string literal.
    pub const STRING_VERBATIM: Self = Self("string.verbatim");
    /// A tuple element name.
    pub const TUPLE_ELEMENT: Self = Self("tuple-element");
    /// A type name of no more particular kind.
    pub const TYPE: Self = Self("type");
    /// A class name.
    pub const TYPE_CLASS: Self = Self("type.class");
    /// A delegate name.
    pub const TYPE_DELEGATE: Self = Self("type.delegate");
    /// An enum name.
    pub const TYPE_ENUM: Self = Self("type.enum");
    /// An interface name.
    pub const TYPE_INTERFACE: Self = Self("type.interface");
    /// A type parameter name.
    pub const TYPE_PARAMETER: Self = Self("type.parameter");
    /// A record class name.
    pub const TYPE_RECORD: Self = Self("type.record");
    /// A record struct name.
    pub const TYPE_RECORD_STRUCT: Self = Self("type.record-struct");
    /// A struct name.
    pub const TYPE_STRUCT: Self = Self("type.struct");
    /// A local variable name.
    pub const VARIABLE_LOCAL: Self = Self("variable.local");
    /// A parameter name.
    pub const VARIABLE_PARAMETER: Self = Self("variable.parameter");
    /// A query range variable name.
    pub const VARIABLE_RANGE: Self = Self("variable.range");
    /// Every classification above, which languages and themes share.
    pub const WELL_KNOWN: [Self; 43] = [
        Self::KEYWORD,
        Self::KEYWORD_CONTROL,
        Self::OPERATOR,
        Self::OPERATOR_OVERLOADED,
        Self::PUNCTUATION,
        Self::NUMBER,
        Self::STRING,
        Self::STRING_VERBATIM,
        Self::STRING_ESCAPE,
        Self::COMMENT,
        Self::COMMENT_DOCUMENTATION,
        Self::COMMENT_DOCUMENTATION_ATTRIBUTE,
        Self::COMMENT_DOCUMENTATION_CDATA,
        Self::PREPROCESSOR_KEYWORD,
        Self::PREPROCESSOR_TEXT,
        Self::INACTIVE,
        Self::TYPE,
        Self::TYPE_CLASS,
        Self::TYPE_RECORD,
        Self::TYPE_DELEGATE,
        Self::TYPE_STRUCT,
        Self::TYPE_RECORD_STRUCT,
        Self::TYPE_INTERFACE,
        Self::TYPE_ENUM,
        Self::TYPE_PARAMETER,
        Self::NAMESPACE,
        Self::METHOD,
        Self::METHOD_EXTENSION,
        Self::VARIABLE_LOCAL,
        Self::VARIABLE_PARAMETER,
        Self::VARIABLE_RANGE,
        Self::FIELD,
        Self::PROPERTY,
        Self::EVENT,
        Self::CONSTANT,
        Self::ENUM_MEMBER,
        Self::LABEL,
        Self::TUPLE_ELEMENT,
        Self::LINK,
        Self::REGEX_ANCHOR,
        Self::REGEX_CHARACTER_CLASS,
        Self::REGEX_GROUP,
        Self::JSON_PROPERTY_NAME,
    ];

    /// Creates the classification named `name`: dot-separated parts, from the general to the particular.
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    /// Returns the classification's full name.
    pub const fn name(self) -> &'static str {
        self.0
    }

    /// Returns the classification this one is a kind of: its name without the last part, or `None` for a name of one
    /// part.
    pub fn parent(self) -> Option<Self> {
        self.0.rsplit_once('.').map(|(parent, _)| Self(parent))
    }
}

impl fmt::Display for Classification {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/classification.rs"]
mod tests;
