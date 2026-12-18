using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>Finds pieces of a text, and reads the classification the host gave each piece.</summary>
internal static class ClassifiedText
{
    /// <summary>
    /// Returns where <paramref name="piece"/> starts, in UTF-16 code units, inside <paramref name="context"/>, which must
    /// occur exactly once in <paramref name="text"/>.
    /// </summary>
    public static int OffsetOf(string text, string context, string piece)
    {
        int contextStart = text.IndexOf(context, StringComparison.Ordinal);
        Assert.True(contextStart >= 0, $"`{context}` is not in the text");
        Assert.True(contextStart == text.LastIndexOf(context, StringComparison.Ordinal), $"`{context}` is in the text more than once");
        int pieceStart = context.IndexOf(piece, StringComparison.Ordinal);
        Assert.True(pieceStart >= 0, $"`{piece}` is not in `{context}`");
        return contextStart + pieceStart;
    }

    /// <summary>Returns the ranges of a classified outcome, failing when the outcome is not classified.</summary>
    public static IReadOnlyList<ClassifiedRange> RangesOf(ClassifyOutcome outcome) => Assert.IsType<ClassifyOutcome.Classified>(outcome).Ranges;

    /// <summary>
    /// Returns the classification of the text from <paramref name="start"/> for <paramref name="length"/> code units:
    /// <see langword="null"/> when no range touches it, otherwise the one classification of the ranges that cover it
    /// whole. Fails when the piece is only partly covered, or covered by ranges of different classifications.
    /// </summary>
    public static string? ClassificationAt(IReadOnlyList<ClassifiedRange> ranges, int start, int length)
    {
        long end = start + length;
        ClassifiedRange[] touching = [.. ranges.Where(range => range.Start < end && range.Start + range.Length > start)];
        if (touching.Length == 0)
        {
            return null;
        }
        Assert.All(touching, range => Assert.Equal(touching[0].Classification, range.Classification));
        long covered = start;
        foreach (ClassifiedRange range in touching.OrderBy(range => range.Start))
        {
            Assert.True(range.Start <= covered, $"the text at {covered} is not classified, but the text after it is");
            covered = Math.Max(covered, range.Start + (long)range.Length);
        }
        Assert.True(covered >= end, $"the text from {covered} to {end} is not classified, but the text before it is");
        return touching[0].Classification;
    }

    /// <summary>Returns the classification of <paramref name="piece"/> inside <paramref name="context"/>.</summary>
    public static string? ClassificationOf(IReadOnlyList<ClassifiedRange> ranges, string text, string context, string piece) =>
        ClassificationAt(ranges, OffsetOf(text, context, piece), piece.Length);

    /// <summary>
    /// Checks the shape every classified outcome must have: ranges in order, not overlapping, inside the range
    /// from <paramref name="start"/> to <paramref name="end"/>, and named with shared classification names.
    /// </summary>
    public static void AssertWellFormed(IReadOnlyList<ClassifiedRange> ranges, uint start, uint end)
    {
        long previousEnd = start;
        foreach (ClassifiedRange range in ranges)
        {
            Assert.True(range.Start >= previousEnd, $"the range at {range.Start} starts before {previousEnd}, the end of the range before it or of the asked range");
            previousEnd = range.Start + (long)range.Length;
            Assert.True(previousEnd <= end, $"the range at {range.Start} ends at {previousEnd}, after the asked end {end}");
            Assert.Contains(range.Classification, SharedClassificationNames.All);
        }
    }
}
