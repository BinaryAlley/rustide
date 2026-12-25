using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>Describes the places of one document that use a symbol: how they use it, and their line of code in colored parts (FINDREF-025).</summary>
internal static class ReferenceLines
{
    /// <summary>The most code units of a line that are told.</summary>
    public const int MaximumCodeLength = 1_000;

    // Lines that are this near to each other are colored together, which costs less than coloring each alone.
    private const int NearbyLength = 500;

    /// <summary>Describes <paramref name="found"/>, all of which are in <paramref name="document"/>.</summary>
    /// <param name="document">The document.</param>
    /// <param name="found">The places, in the order of the text.</param>
    /// <param name="projectName">The name of the document's project.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>For each place the definition it belongs to and the place itself, whose number of the definition is still 0.</returns>
    public static async Task<IReadOnlyList<(ISymbol Definition, ReferencePlace Place)>> DescribeAsync(
        Document document,
        IReadOnlyList<FoundReference> found,
        string projectName,
        CancellationToken cancellationToken)
    {
        SourceText text = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
        SyntaxNode root = await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) ?? throw new InvalidOperationException("the document has no syntax tree");
        SemanticModel model = await document.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false) ?? throw new InvalidOperationException("the document has no semantic model");
        TextSpan[] codeSpans = [.. found.Select(reference => CodeSpanOf(text, reference.Name))];
        IReadOnlyList<ClassifiedRange> ranges = await ClassifyAsync(document, codeSpans, cancellationToken).ConfigureAwait(false);

        List<(ISymbol, ReferencePlace)> described = new(found.Count);
        int firstRange = 0;
        for (int index = 0; index < found.Count; index++)
        {
            TextSpan name = found[index].Name;
            TextSpan code = codeSpans[index];
            while (firstRange < ranges.Count && ranges[firstRange].Start + ranges[firstRange].Length <= code.Start)
            {
                firstRange++;
            }
            (ISymbol definition, string kind) = ReferenceUses.UseOf(found[index].Symbol, ReferenceUses.TokenAt(root, name.Start), model, cancellationToken);
            LinePositionSpan lines = text.Lines.GetLinePositionSpan(name);
            described.Add((definition, new ReferencePlace(
                Definition: 0,
                projectName,
                document.FilePath ?? document.Name,
                (uint)lines.Start.Line + 1,
                (uint)lines.Start.Character + 1,
                (uint)lines.End.Line + 1,
                (uint)lines.End.Character + 1,
                kind,
                PartsOf(text, code, ranges, firstRange),
                (uint)(name.Start - code.Start),
                (uint)(Math.Min(name.End, code.End) - code.Start))));
        }
        return described;
    }

    /// <summary>
    /// Returns the part of the line of <paramref name="name"/> that is told: the line without the white space at its beginning, or
    /// of a long one the part around the name, which never begins or ends inside a character.
    /// </summary>
    private static TextSpan CodeSpanOf(SourceText text, TextSpan name)
    {
        TextLine line = text.Lines.GetLineFromPosition(name.Start);
        int start = line.Start;
        while (start < name.Start && char.IsWhiteSpace(text[start]))
        {
            start++;
        }
        int end = line.End;
        if (end - start > MaximumCodeLength)
        {
            int before = (MaximumCodeLength - Math.Min(name.Length, MaximumCodeLength)) / 2;
            start = Math.Clamp(name.Start - before, start, end - MaximumCodeLength);
            end = start + MaximumCodeLength;
            start += IsInsideCharacter(text, start) ? 1 : 0;
            end -= IsInsideCharacter(text, end) ? 1 : 0;
        }
        return TextSpan.FromBounds(start, end);
    }

    /// <summary>Returns whether <paramref name="position"/> is between the two code units of one character.</summary>
    /// <param name="text">The text.</param>
    /// <param name="position">A position in it.</param>
    /// <returns>Whether it is.</returns>
    public static bool IsInsideCharacter(SourceText text, int position) =>
        position > 0 && position < text.Length && char.IsLowSurrogate(text[position]) && char.IsHighSurrogate(text[position - 1]);

    /// <summary>Classifies the code in <paramref name="spans"/>, which are in the order of the text and may overlap.</summary>
    private static async Task<IReadOnlyList<ClassifiedRange>> ClassifyAsync(Document document, IReadOnlyList<TextSpan> spans, CancellationToken cancellationToken)
    {
        List<TextSpan> joined = [];
        foreach (TextSpan span in spans)
        {
            if (joined.Count > 0 && span.Start <= joined[^1].End + NearbyLength)
            {
                joined[^1] = TextSpan.FromBounds(joined[^1].Start, Math.Max(joined[^1].End, span.End));
            }
            else
            {
                joined.Add(span);
            }
        }
        List<ClassifiedRange> ranges = [];
        foreach (TextSpan span in joined)
        {
            ranges.AddRange(await CodeClassification
                .ClassifyAsync(document, span, colorizeRegularExpressions: true, colorizeJson: true, cancellationToken)
                .ConfigureAwait(false));
        }
        return ranges;
    }

    /// <summary>Returns the text in <paramref name="code"/> in parts, colored by <paramref name="ranges"/> from <paramref name="firstRange"/> on.</summary>
    private static List<DescriptionPart> PartsOf(SourceText text, TextSpan code, IReadOnlyList<ClassifiedRange> ranges, int firstRange)
    {
        List<DescriptionPart> parts = [];
        int position = code.Start;
        for (int index = firstRange; index < ranges.Count && ranges[index].Start < code.End; index++)
        {
            int start = Math.Max((int)ranges[index].Start, code.Start);
            int end = Math.Min((int)(ranges[index].Start + ranges[index].Length), code.End);
            if (start > position)
            {
                parts.Add(new DescriptionPart(text.ToString(TextSpan.FromBounds(position, start)), null));
            }
            parts.Add(new DescriptionPart(text.ToString(TextSpan.FromBounds(start, end)), ranges[index].Classification));
            position = end;
        }
        if (position < code.End)
        {
            parts.Add(new DescriptionPart(text.ToString(TextSpan.FromBounds(position, code.End)), null));
        }
        return parts;
    }
}
