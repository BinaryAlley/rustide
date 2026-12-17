//! C#'s keywords (SYNTAX-010, SYNTAX-011): the one list the highlight query's keyword patterns are made from and the
//! words recovered from text the grammar could not parse are checked against.

use rustide_syntax::Classification;

/// The keywords that branch, loop, jump or handle exceptions (SYNTAX-011).
const CONTROL_KEYWORDS: [&str; 19] = [
    "if", "else", "switch", "case", "for", "foreach", "while", "do", "break", "continue", "goto", "return", "try", "catch", "finally", "throw", "yield",
    "await", "when",
];

/// Every other keyword of the grammar, contextual ones included, except the names of preprocessor directives
/// (SYNTAX-010).
const KEYWORDS: [&str; 98] = [
    "Cdecl",
    "Fastcall",
    "Stdcall",
    "Thiscall",
    "__makeref",
    "__reftype",
    "__refvalue",
    "abstract",
    "add",
    "alias",
    "allows",
    "and",
    "as",
    "ascending",
    "assembly",
    "async",
    "base",
    "by",
    "checked",
    "class",
    "closed",
    "const",
    "default",
    "delegate",
    "descending",
    "enum",
    "equals",
    "event",
    "explicit",
    "extension",
    "extern",
    "false",
    "field",
    "file",
    "fixed",
    "from",
    "get",
    "global",
    "group",
    "implicit",
    "in",
    "init",
    "interface",
    "internal",
    "into",
    "is",
    "join",
    "let",
    "lock",
    "managed",
    "method",
    "module",
    "namespace",
    "new",
    "not",
    "notnull",
    "on",
    "operator",
    "or",
    "orderby",
    "out",
    "override",
    "param",
    "params",
    "partial",
    "private",
    "property",
    "protected",
    "public",
    "readonly",
    "record",
    "ref",
    "remove",
    "required",
    "safe",
    "scoped",
    "sealed",
    "select",
    "set",
    "sizeof",
    "stackalloc",
    "static",
    "struct",
    "this",
    "true",
    "type",
    "typeof",
    "typevar",
    "unchecked",
    "union",
    "unmanaged",
    "unsafe",
    "using",
    "var",
    "virtual",
    "volatile",
    "where",
    "with",
];

/// The built-in type names, which the grammar parses as types rather than keyword tokens and which are keywords too.
const BUILT_IN_TYPES: [&str; 17] =
    ["bool", "byte", "char", "decimal", "double", "float", "int", "long", "nint", "nuint", "object", "sbyte", "short", "string", "uint", "ulong", "ushort"];

/// Returns the highlight query patterns that classify every keyword token, to come after the query's particular
/// patterns.
pub(crate) fn keyword_patterns() -> String {
    let quoted = |words: &[&str]| words.iter().map(|word| format!("\"{word}\"")).collect::<Vec<String>>().join(" ");
    format!("[{}] @keyword.control\n[{}] @keyword\n", quoted(&CONTROL_KEYWORDS), quoted(&KEYWORDS))
}

/// Returns the classification of `word` when it is a keyword.
pub(crate) fn keyword_classification(word: &str) -> Option<Classification> {
    if CONTROL_KEYWORDS.contains(&word) {
        Some(Classification::KEYWORD_CONTROL)
    } else {
        (KEYWORDS.contains(&word) || BUILT_IN_TYPES.contains(&word) || word == "void").then_some(Classification::KEYWORD)
    }
}

#[cfg(test)]
#[path = "../tests/unit/csharp_keywords.rs"]
mod tests;
