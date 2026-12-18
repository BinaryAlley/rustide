using Microsoft.CodeAnalysis.Classification;

namespace Rustide.Host.Languages;

/// <summary>
/// Turns Roslyn's classification names into the classification names Rustide shares between its languages and themes
/// (<c>rustide_syntax::Classification</c>), so that no Roslyn name crosses the protocol.
/// </summary>
internal static class SharedClassifications
{
    // Roslyn has no public constants for the JSON names; these are the strings its classifier gives.
    private static readonly Dictionary<string, string> SharedNameByRoslynName = new()
    {
        [ClassificationTypeNames.Comment] = "comment",
        [ClassificationTypeNames.ExcludedCode] = "inactive",
        [ClassificationTypeNames.Keyword] = "keyword",
        [ClassificationTypeNames.ControlKeyword] = "keyword.control",
        [ClassificationTypeNames.NumericLiteral] = "number",
        [ClassificationTypeNames.Operator] = "operator",
        [ClassificationTypeNames.OperatorOverloaded] = "operator.overloaded",
        [ClassificationTypeNames.PreprocessorKeyword] = "preprocessor.keyword",
        [ClassificationTypeNames.PreprocessorText] = "preprocessor.text",
        [ClassificationTypeNames.Punctuation] = "punctuation",
        [ClassificationTypeNames.StringLiteral] = "string",
        [ClassificationTypeNames.VerbatimStringLiteral] = "string.verbatim",
        [ClassificationTypeNames.StringEscapeCharacter] = "string.escape",
        [ClassificationTypeNames.ClassName] = "type.class",
        [ClassificationTypeNames.RecordClassName] = "type.record",
        [ClassificationTypeNames.DelegateName] = "type.delegate",
        [ClassificationTypeNames.EnumName] = "type.enum",
        [ClassificationTypeNames.InterfaceName] = "type.interface",
        [ClassificationTypeNames.ModuleName] = "type",
        [ClassificationTypeNames.StructName] = "type.struct",
        [ClassificationTypeNames.RecordStructName] = "type.record-struct",
        [ClassificationTypeNames.TypeParameterName] = "type.parameter",
        [ClassificationTypeNames.FieldName] = "field",
        [ClassificationTypeNames.EnumMemberName] = "enum-member",
        [ClassificationTypeNames.ConstantName] = "constant",
        [ClassificationTypeNames.LocalName] = "variable.local",
        [ClassificationTypeNames.ParameterName] = "variable.parameter",
        [ClassificationTypeNames.MethodName] = "method",
        [ClassificationTypeNames.ExtensionMethodName] = "method.extension",
        [ClassificationTypeNames.PropertyName] = "property",
        [ClassificationTypeNames.EventName] = "event",
        [ClassificationTypeNames.NamespaceName] = "namespace",
        [ClassificationTypeNames.LabelName] = "label",
        [ClassificationTypeNames.XmlDocCommentAttributeName] = "comment.documentation.attribute",
        [ClassificationTypeNames.XmlDocCommentAttributeQuotes] = "comment.documentation.attribute",
        [ClassificationTypeNames.XmlDocCommentAttributeValue] = "comment.documentation.attribute",
        [ClassificationTypeNames.XmlDocCommentCDataSection] = "comment.documentation.cdata",
        [ClassificationTypeNames.XmlDocCommentComment] = "comment.documentation",
        [ClassificationTypeNames.XmlDocCommentDelimiter] = "comment.documentation",
        [ClassificationTypeNames.XmlDocCommentEntityReference] = "comment.documentation",
        [ClassificationTypeNames.XmlDocCommentName] = "comment.documentation",
        [ClassificationTypeNames.XmlDocCommentProcessingInstruction] = "comment.documentation",
        [ClassificationTypeNames.XmlDocCommentText] = "comment.documentation",
        [ClassificationTypeNames.RegexAnchor] = "regex.anchor",
        [ClassificationTypeNames.RegexQuantifier] = "regex.anchor",
        [ClassificationTypeNames.RegexCharacterClass] = "regex.character-class",
        [ClassificationTypeNames.RegexOtherEscape] = "regex.character-class",
        [ClassificationTypeNames.RegexSelfEscapedCharacter] = "regex.character-class",
        [ClassificationTypeNames.RegexGrouping] = "regex.group",
        [ClassificationTypeNames.RegexAlternation] = "regex.group",
        [ClassificationTypeNames.RegexText] = "string",
        [ClassificationTypeNames.RegexComment] = "comment",
        ["json - property name"] = "json.property-name",
        ["json - keyword"] = "keyword",
        ["json - number"] = "number",
        ["json - string"] = "string",
        ["json - text"] = "string",
        ["json - comment"] = "comment",
        ["json - operator"] = "operator",
        ["json - punctuation"] = "punctuation",
        ["json - array"] = "punctuation",
        ["json - object"] = "punctuation",
    };

    /// <summary>Returns the shared name for the Roslyn classification <paramref name="roslynName"/>.</summary>
    /// <param name="roslynName">One of Roslyn's classification type names.</param>
    /// <returns>The shared name, or <see langword="null"/> for a name that has no color of its own, such as a name that does not resolve.</returns>
    public static string? FromRoslyn(string roslynName) => SharedNameByRoslynName.GetValueOrDefault(roslynName);
}
