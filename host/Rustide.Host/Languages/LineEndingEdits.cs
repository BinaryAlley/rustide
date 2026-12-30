using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Turns changes that Roslyn makes into edits for the frontend: with the line ends of the document in new lines (FORMAT-009), and never inside a character.
/// </summary>
internal static class LineEndingEdits
{
    /// <summary>Returns the edits that make <paramref name="changes"/> in <paramref name="text"/>.</summary>
    /// <param name="text">The text before the changes.</param>
    /// <param name="changes">The changes, not overlapping.</param>
    /// <returns>The edits, in order, not overlapping, and none that changes nothing.</returns>
    public static IReadOnlyList<DocumentChange> Of(SourceText text, IEnumerable<TextChange> changes)
    {
        string? lineEnding = LineEndingOf(text);
        List<DocumentChange> edits = [];
        foreach ((TextSpan span, string replacement) in Joined(changes))
        {
            (int start, int end) = (span.Start, span.End);
            string renewed = replacement;
            // Roslyn may put the first half of a pair, of a line end or of a character, before the old second half, and the other way round.
            if (start > 0 && renewed.Length > 0 && IsPair(text[start - 1], renewed[0]))
            {
                start--;
                renewed = text[start] + renewed;
            }
            if (end < text.Length && renewed.Length > 0 && IsPair(renewed[^1], text[end]))
            {
                renewed += text[end];
                end++;
            }
            if (start > 0 && start < text.Length && IsPair(text[start - 1], text[start]))
            {
                start--;
                renewed = text[start] + renewed;
            }
            if (end > 0 && end < text.Length && IsPair(text[end - 1], text[end]))
            {
                renewed += text[end];
                end++;
            }
            if (lineEnding is not null)
            {
                renewed = renewed.ReplaceLineEndings(lineEnding);
            }
            string old = text.ToString(TextSpan.FromBounds(start, end));
            int same = SharedEnd(old, renewed);
            (old, renewed) = (old[..^same], renewed[..^same]);
            if (old != renewed)
            {
                edits.Add(new DocumentChange((uint)start, (uint)(end - same), renewed));
            }
        }
        return edits;
    }

    /// <summary>Returns the line end of the first line of <paramref name="text"/>, or <see langword="null"/> when it has only one.</summary>
    /// <param name="text">The text.</param>
    /// <returns>The line end.</returns>
    public static string? LineEndingOf(SourceText text)
    {
        TextLine first = text.Lines[0];
        return first.EndIncludingLineBreak == first.End ? null : text.ToString(TextSpan.FromBounds(first.End, first.EndIncludingLineBreak));
    }

    /// <summary>Returns <paramref name="changes"/> in order, with those that touch each other made one.</summary>
    private static List<(TextSpan Span, string Replacement)> Joined(IEnumerable<TextChange> changes)
    {
        List<(TextSpan Span, string Replacement)> joined = [];
        foreach (TextChange change in changes.OrderBy(change => change.Span.Start).ThenBy(change => change.Span.End))
        {
            string replacement = change.NewText ?? "";
            if (joined.Count > 0 && joined[^1].Span.End == change.Span.Start)
            {
                joined[^1] = (TextSpan.FromBounds(joined[^1].Span.Start, change.Span.End), joined[^1].Replacement + replacement);
            }
            else
            {
                joined.Add((change.Span, replacement));
            }
        }
        return joined;
    }

    // The length of what both end with, which does not begin inside a character or a line end.
    private static int SharedEnd(string old, string renewed)
    {
        int length = 0;
        while (length < old.Length && length < renewed.Length && old[^(length + 1)] == renewed[^(length + 1)])
        {
            length++;
        }
        while (length > 0 && (BeginsInsidePair(old, old.Length - length) || BeginsInsidePair(renewed, renewed.Length - length)))
        {
            length--;
        }
        return length;
    }

    private static bool BeginsInsidePair(string text, int position) => position > 0 && IsPair(text[position - 1], text[position]);

    private static bool IsPair(char first, char second) => (first == '\r' && second == '\n') || char.IsSurrogatePair(first, second);
}
