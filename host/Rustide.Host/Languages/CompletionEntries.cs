using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Classification;
using Microsoft.CodeAnalysis.Completion;
using Microsoft.CodeAnalysis.Tags;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>Turns Roslyn's completion items and descriptions into the protocol's entries and description parts.</summary>
internal static class CompletionEntries
{
    // Roslyn's text tags of a description, as the classification type names the coloring map already knows.
    private static readonly Dictionary<string, string> ClassificationOfTag = new(StringComparer.Ordinal)
    {
        [TextTags.Keyword] = ClassificationTypeNames.Keyword,
        [TextTags.Class] = ClassificationTypeNames.ClassName,
        [TextTags.Record] = ClassificationTypeNames.RecordClassName,
        [TextTags.Struct] = ClassificationTypeNames.StructName,
        [TextTags.RecordStruct] = ClassificationTypeNames.RecordStructName,
        [TextTags.Interface] = ClassificationTypeNames.InterfaceName,
        [TextTags.Enum] = ClassificationTypeNames.EnumName,
        [TextTags.Delegate] = ClassificationTypeNames.DelegateName,
        [TextTags.TypeParameter] = ClassificationTypeNames.TypeParameterName,
        [TextTags.Module] = ClassificationTypeNames.ModuleName,
        [TextTags.Method] = ClassificationTypeNames.MethodName,
        [TextTags.ExtensionMethod] = ClassificationTypeNames.ExtensionMethodName,
        [TextTags.Property] = ClassificationTypeNames.PropertyName,
        [TextTags.Field] = ClassificationTypeNames.FieldName,
        [TextTags.Event] = ClassificationTypeNames.EventName,
        [TextTags.Local] = ClassificationTypeNames.LocalName,
        [TextTags.Parameter] = ClassificationTypeNames.ParameterName,
        [TextTags.RangeVariable] = ClassificationTypeNames.LocalName,
        [TextTags.EnumMember] = ClassificationTypeNames.EnumMemberName,
        [TextTags.Constant] = ClassificationTypeNames.ConstantName,
        [TextTags.Namespace] = ClassificationTypeNames.NamespaceName,
        [TextTags.Label] = ClassificationTypeNames.LabelName,
        [TextTags.Punctuation] = ClassificationTypeNames.Punctuation,
        [TextTags.Operator] = ClassificationTypeNames.Operator,
        [TextTags.NumericLiteral] = ClassificationTypeNames.NumericLiteral,
        [TextTags.StringLiteral] = ClassificationTypeNames.StringLiteral,
    };

    /// <summary>Returns the protocol entry for <paramref name="item"/>, identified as <paramref name="id"/>.</summary>
    /// <param name="item">Roslyn's item.</param>
    /// <param name="id">The entry's identifier.</param>
    /// <returns>The entry.</returns>
    public static CompletionEntry EntryOf(CompletionItem item, uint id)
    {
        string kind = KindOf(item.Tags);
        bool isTypeLike = kind is "class" or "structure" or "interface" or "enum" or "delegate" or "extensionMethod";
        bool isUnimported = item.IsComplexTextEdit && isTypeLike && !string.IsNullOrEmpty(item.InlineDescription);
        string? insertionText = item.IsComplexTextEdit || kind == "snippet"
            ? null
            : item.Properties.TryGetValue("InsertionText", out string? insertion) ? insertion : item.DisplayText;
        return new CompletionEntry(
            id,
            item.DisplayTextPrefix + item.DisplayText,
            item.DisplayTextSuffix,
            item.InlineDescription,
            item.FilterText,
            item.SortText,
            kind,
            AccessibilityOf(item.Tags),
            isUnimported,
            item.Rules.MatchPriority == MatchPriority.Preselect,
            insertionText);
    }

    /// <summary>Returns the description parts of Roslyn's <paramref name="description"/>.</summary>
    /// <param name="description">Roslyn's description.</param>
    /// <returns>The parts, with shared classification names on the code.</returns>
    public static IReadOnlyList<DescriptionPart> PartsOf(CompletionDescription description) => PartsOf(description.TaggedParts);

    /// <summary>Returns the description parts of Roslyn's <paramref name="text"/>.</summary>
    /// <param name="text">The pieces of the text with their tags.</param>
    /// <returns>The parts, with shared classification names on the code.</returns>
    public static IReadOnlyList<DescriptionPart> PartsOf(IEnumerable<TaggedText> text) =>
        text
            // The start of a container has the indentation of its text, such as that of the returned value.
            .Where(part => part.Tag is not ("ContainerEnd" or "CodeBlockStart" or "CodeBlockEnd"))
            .Select(part => part.Tag == TextTags.LineBreak
                ? new DescriptionPart("\n", null)
                : new DescriptionPart(part.Text, ClassificationOfTag.GetValueOrDefault(part.Tag) is { } roslyn ? SharedClassifications.FromRoslyn(roslyn) : null))
            .Where(part => part.Text.Length > 0)
            .ToList();

    /// <summary>Returns the kind name that Roslyn's <paramref name="tags"/> stand for: that of the first tag that names one.</summary>
    /// <param name="tags">The tags of an item or a symbol.</param>
    /// <returns>One of <see cref="CompletionEntryKinds"/>.</returns>
    public static string KindOf(IEnumerable<string> tags)
    {
        List<string> tagList = tags.ToList();
        if (tagList.Contains(WellKnownTags.ExtensionMethod))
        {
            return "extensionMethod";
        }
        foreach (string tag in tagList)
        {
            string? kind = tag switch
            {
                WellKnownTags.Namespace => "namespace",
                WellKnownTags.Class or WellKnownTags.Module or "Record" or "RecordClass" => "class",
                WellKnownTags.Structure or "RecordStruct" => "structure",
                WellKnownTags.Interface => "interface",
                WellKnownTags.Enum => "enum",
                WellKnownTags.Delegate => "delegate",
                WellKnownTags.Constant => "constant",
                WellKnownTags.Field => "field",
                WellKnownTags.Event => "event",
                WellKnownTags.Property => "property",
                WellKnownTags.Method => "method",
                WellKnownTags.Local or WellKnownTags.Parameter or WellKnownTags.RangeVariable => "localOrParameter",
                WellKnownTags.Keyword or WellKnownTags.Intrinsic => "keyword",
                WellKnownTags.Snippet => "snippet",
                WellKnownTags.EnumMember => "enumMember",
                _ => null,
            };
            if (kind is not null)
            {
                return kind;
            }
        }
        return "other";
    }

    /// <summary>Returns the accessibility that Roslyn's <paramref name="tags"/> stand for, as in <see cref="CompletionEntry"/>.</summary>
    /// <param name="tags">The tags of an item or a symbol.</param>
    /// <returns>The accessibility; <c>public</c> when no tag names another.</returns>
    public static string AccessibilityOf(IEnumerable<string> tags)
    {
        foreach (string tag in tags)
        {
            switch (tag)
            {
                case WellKnownTags.Private:
                    return "private";
                case WellKnownTags.Protected:
                    return "protected";
                case WellKnownTags.Internal:
                    return "internal";
            }
        }
        return "public";
    }
}
