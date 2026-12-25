using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Classification;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>Colors code by its meaning, as the editor shows it: with Roslyn's classifier, and with the parts of the languages in its strings.</summary>
internal static class CodeClassification
{
    /// <summary>Classifies the code in <paramref name="span"/> of <paramref name="document"/>.</summary>
    /// <param name="document">The document.</param>
    /// <param name="span">The range, inside the document's text.</param>
    /// <param name="colorizeRegularExpressions">Whether the parts of regular expressions are classified (SYNTAX-091).</param>
    /// <param name="colorizeJson">Whether the parts of JSON in strings are classified (SYNTAX-091).</param>
    /// <param name="cancellationToken">Cancels the classification.</param>
    /// <returns>The classified ranges, in order, not overlapping and inside the range, with shared classification names.</returns>
    public static async Task<IReadOnlyList<ClassifiedRange>> ClassifyAsync(
        Document document,
        TextSpan span,
        bool colorizeRegularExpressions,
        bool colorizeJson,
        CancellationToken cancellationToken)
    {
        IEnumerable<ClassifiedSpan> classified = await Classifier.GetClassifiedSpansAsync(document, span, cancellationToken).ConfigureAwait(false);
        IEnumerable<(TextSpan Span, string Classification)> shared = classified
            .Select(item => (item.TextSpan, Classification: SharedClassifications.FromRoslyn(item.ClassificationType)))
            .Where(item => item.Classification is not null)
            .Select(item => (item.TextSpan, item.Classification!));
        SyntaxNode? root = await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false);
        SourceText text = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
        SemanticModel? model = await document.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false);
        IEnumerable<(TextSpan Span, string Classification)> embedded = root is null
            ? []
            : EmbeddedLanguages.Classify(root, text, span, model, colorizeRegularExpressions, colorizeJson, cancellationToken);
        return Flatten(shared, embedded, span);
    }
    /// <summary>
    /// Returns the classified spans as ranges, in order and not overlapping, inside <paramref name="span"/>: where spans
    /// nest (an escape inside a string), the innermost wins, and the parts of <paramref name="embedded"/> languages win
    /// over the string they are written in, its escapes included (SYNTAX-071).
    /// </summary>
    private static List<ClassifiedRange> Flatten(
        IEnumerable<(TextSpan Span, string Classification)> classified,
        IEnumerable<(TextSpan Span, string Classification)> embedded,
        TextSpan span)
    {
        string?[] names = new string?[span.Length];
        foreach ((TextSpan itemSpan, string name) in classified.OrderByDescending(item => item.Span.Length).Concat(embedded))
        {
            int itemStart = Math.Max(itemSpan.Start, span.Start) - span.Start;
            int itemEnd = Math.Min(itemSpan.End, span.End) - span.Start;
            for (int index = itemStart; index < itemEnd; index++)
            {
                names[index] = name;
            }
        }
        List<ClassifiedRange> ranges = [];
        int runStart = 0;
        for (int index = 1; index <= names.Length; index++)
        {
            if (index < names.Length && names[index] == names[runStart])
            {
                continue;
            }
            if (names[runStart] is { } runName)
            {
                ranges.Add(new ClassifiedRange((uint)(span.Start + runStart), (uint)(index - runStart), runName));
            }
            runStart = index;
        }
        return ranges;
    }
}
