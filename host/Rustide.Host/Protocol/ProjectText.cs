using System.Text;

namespace Rustide.Host.Protocol;

/// <summary>The length of a text as the messages about projects count it: in Unicode code points, not in UTF-16 units (NEWPROJ-088).</summary>
internal static class ProjectText
{
    private const string Ellipsis = "…";

    /// <summary>Returns how many characters <paramref name="text"/> has.</summary>
    public static int Length(string text)
    {
        int length = 0;
        foreach (Rune _ in text.EnumerateRunes())
        {
            length++;
        }
        return length;
    }

    /// <summary>Returns <paramref name="text"/>, cut and ended with "…" when it has more than <paramref name="limit"/> characters.</summary>
    /// <param name="text">The text to cut.</param>
    /// <param name="limit">How many characters the result has at most, at least 1.</param>
    public static string Cut(string text, int limit)
    {
        if (text.Length <= limit || Length(text) <= limit)
        {
            return text;
        }
        int end = 0;
        foreach (Rune character in text.EnumerateRunes().Take(limit - 1))
        {
            end += character.Utf16SequenceLength;
        }
        return string.Concat(text.AsSpan(0, end), Ellipsis);
    }
}
