using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.QuickInfo;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>Describes the symbol at a position with what Roslyn knows about it (SYMINFO-041).</summary>
internal static class SymbolDescriptions
{
    /// <summary>Returns what is known about the name that <paramref name="position"/> is in or directly behind.</summary>
    /// <param name="document">The document.</param>
    /// <param name="position">The position, inside the document's text.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>The description, or <see langword="null"/> where there is nothing to describe.</returns>
    public static async Task<SymbolDescription?> DescribeAsync(Document document, int position, CancellationToken cancellationToken)
    {
        if (QuickInfoService.GetService(document) is not { } service
            || await service.GetQuickInfoAsync(document, position, cancellationToken).ConfigureAwait(false) is not { } item)
        {
            return null;
        }
        List<DescriptionSection> sections = item.Sections.Select(SectionOf).OfType<DescriptionSection>().ToList();
        if (sections.Count == 0)
        {
            return null;
        }
        string? kind = item.Tags.IsDefaultOrEmpty ? null : CompletionEntries.KindOf(item.Tags);
        bool hasAccessibility = kind is not (null or "localOrParameter" or "namespace" or "keyword" or "other");
        string? accessibility = hasAccessibility ? CompletionEntries.AccessibilityOf(item.Tags) : null;
        return new SymbolDescription((uint)item.Span.Start, (uint)item.Span.End, kind, accessibility, sections);
    }

    /// <summary>Returns the section for Roslyn's <paramref name="section"/>, or <see langword="null"/> when it has no text.</summary>
    private static DescriptionSection? SectionOf(QuickInfoSection section)
    {
        List<DescriptionPart> parts = CompletionEntries.PartsOf(section.TaggedParts).ToList();
        int start = parts.FindIndex(part => !IsLineBreak(part));
        if (start < 0 || parts.TrueForAll(part => string.IsNullOrWhiteSpace(part.Text)))
        {
            return null;
        }
        int end = parts.FindLastIndex(part => !IsLineBreak(part)) + 1;
        string kind = section.Kind switch
        {
            QuickInfoSectionKinds.Description => DescriptionSectionKind.Signature,
            QuickInfoSectionKinds.DocumentationComments => DescriptionSectionKind.Documentation,
            QuickInfoSectionKinds.RemarksDocumentationComments => DescriptionSectionKind.Remarks,
            _ => DescriptionSectionKind.More,
        };
        return new DescriptionSection(kind, parts.GetRange(start, end - start));
    }

    private static bool IsLineBreak(DescriptionPart part) => part.Text.Trim('\r', '\n').Length == 0;
}
