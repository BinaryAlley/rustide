namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The classification names every language and theme share, copied from the associated constants of
/// <c>rustide_syntax::Classification</c> (crates/rustide-syntax/src/classification.rs), which defines them.
/// </summary>
internal static class SharedClassificationNames
{
    /// <summary>Every shared classification name.</summary>
    public static readonly IReadOnlySet<string> All = new HashSet<string>(StringComparer.Ordinal)
    {
        "comment",
        "comment.documentation",
        "comment.documentation.attribute",
        "comment.documentation.cdata",
        "constant",
        "enum-member",
        "event",
        "field",
        "inactive",
        "json.property-name",
        "keyword",
        "keyword.control",
        "label",
        "link",
        "method",
        "method.extension",
        "namespace",
        "number",
        "operator",
        "operator.overloaded",
        "preprocessor.keyword",
        "preprocessor.text",
        "property",
        "punctuation",
        "regex.anchor",
        "regex.character-class",
        "regex.group",
        "string",
        "string.escape",
        "string.verbatim",
        "tuple-element",
        "type",
        "type.class",
        "type.delegate",
        "type.enum",
        "type.interface",
        "type.parameter",
        "type.record",
        "type.record-struct",
        "type.struct",
        "variable.local",
        "variable.parameter",
        "variable.range",
    };
}
