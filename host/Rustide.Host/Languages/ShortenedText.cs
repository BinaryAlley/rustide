namespace Rustide.Host.Languages;

/// <summary>Cuts texts that are longer than a message of the protocol allows.</summary>
internal static class ShortenedText
{
    /// <summary>Returns <paramref name="text"/>, cut when it is longer than <paramref name="maximumLength"/>, but not inside a character.</summary>
    /// <param name="text">The text.</param>
    /// <param name="maximumLength">The largest length in UTF-16 code units, with the character that says that the text was cut; at least 2.</param>
    /// <returns>The text or its beginning.</returns>
    public static string Of(string text, int maximumLength)
    {
        if (text.Length <= maximumLength)
        {
            return text;
        }
        int end = maximumLength - 1;
        if (char.IsSurrogatePair(text, end - 1))
        {
            end--;
        }
        return string.Concat(text.AsSpan(0, end), "\u2026");
    }
}
