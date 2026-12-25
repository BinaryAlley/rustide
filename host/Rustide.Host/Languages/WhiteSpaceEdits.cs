using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>Splits a change that formats code into the smallest edits of white space (FORMAT-005, FORMAT-022).</summary>
internal static class WhiteSpaceEdits
{
    /// <summary>
    /// Returns the edits that turn <paramref name="before"/> into <paramref name="after"/>. White space is spaces, tabs, carriage returns
    /// and line feeds.
    /// </summary>
    /// <param name="before">The text that is replaced.</param>
    /// <param name="start">Where it starts in its document.</param>
    /// <param name="after">The new text.</param>
    /// <returns>The edits, in order and not overlapping; none when anything else than white space would change.</returns>
    public static IReadOnlyList<TextChange> Between(string before, int start, string after)
    {
        List<TextChange> edits = [];
        int old = 0;
        int renewed = 0;
        while (true)
        {
            int oldEnd = EndOfWhiteSpace(before, old);
            int renewedEnd = EndOfWhiteSpace(after, renewed);
            AddEdits(edits, before[old..oldEnd], start + old, after[renewed..renewedEnd]);
            if (oldEnd == before.Length && renewedEnd == after.Length)
            {
                return edits;
            }
            if (oldEnd == before.Length || renewedEnd == after.Length || before[oldEnd] != after[renewedEnd])
            {
                return [];
            }
            old = oldEnd + 1;
            renewed = renewedEnd + 1;
        }
    }

    /// <summary>Returns whether <paramref name="character"/> is white space that formatting may change.</summary>
    /// <param name="character">The character.</param>
    /// <returns>Whether it is.</returns>
    public static bool IsWhiteSpace(char character) => character is ' ' or '\t' or '\r' or '\n';

    /// <summary>
    /// Adds the edits between two runs of white space. With the same number of lines each line has an edit of its own, so that lines that stay
    /// are not edited, and keep the ending they have.
    /// </summary>
    private static void AddEdits(List<TextChange> edits, string before, int start, string after)
    {
        if (before == after)
        {
            return;
        }
        List<TextSpan> oldLines = LinesOf(before);
        List<TextSpan> renewedLines = LinesOf(after);
        if (oldLines.Count != renewedLines.Count)
        {
            AddEdit(edits, before, start, after);
            return;
        }
        foreach ((TextSpan oldLine, TextSpan renewedLine) in oldLines.Zip(renewedLines))
        {
            AddEdit(edits, before[oldLine.Start..oldLine.End], start + oldLine.Start, after[renewedLine.Start..renewedLine.End]);
        }
    }

    /// <summary>Adds the edit from <paramref name="before"/> to <paramref name="after"/> without what both begin and end with.</summary>
    private static void AddEdit(List<TextChange> edits, string before, int start, string after)
    {
        int shorter = Math.Min(before.Length, after.Length);
        int same = 0;
        while (same < shorter && before[same] == after[same])
        {
            same++;
        }
        int sameEnd = 0;
        while (sameEnd < shorter - same && before[^(sameEnd + 1)] == after[^(sameEnd + 1)])
        {
            sameEnd++;
        }
        TextSpan replaced = TextSpan.FromBounds(start + same, start + before.Length - sameEnd);
        string text = after[same..^sameEnd];
        if (replaced.Length > 0 || text.Length > 0)
        {
            edits.Add(new TextChange(replaced, text));
        }
    }

    /// <summary>Returns the lines of a run of white space, without their endings.</summary>
    private static List<TextSpan> LinesOf(string whiteSpace)
    {
        List<TextSpan> lines = [];
        int start = 0;
        for (int index = 0; index < whiteSpace.Length; index++)
        {
            if (whiteSpace[index] is not ('\r' or '\n'))
            {
                continue;
            }
            lines.Add(TextSpan.FromBounds(start, index));
            if (whiteSpace[index] == '\r' && index + 1 < whiteSpace.Length && whiteSpace[index + 1] == '\n')
            {
                index++;
            }
            start = index + 1;
        }
        lines.Add(TextSpan.FromBounds(start, whiteSpace.Length));
        return lines;
    }

    private static int EndOfWhiteSpace(string text, int start)
    {
        while (start < text.Length && IsWhiteSpace(text[start]))
        {
            start++;
        }
        return start;
    }
}
