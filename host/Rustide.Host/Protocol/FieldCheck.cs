namespace Rustide.Host.Protocol;

/// <summary>The rules for fields of requests that the JSON reader does not know and that several kinds of requests share.</summary>
internal static class FieldCheck
{
    /// <summary>Checks that <paramref name="text"/>, if there is one, has at most <paramref name="limit"/> characters.</summary>
    /// <param name="field">The name of the field in the message.</param>
    /// <param name="text">The text.</param>
    /// <param name="limit">The most characters.</param>
    /// <exception cref="InvalidMessageException">Thrown when the text is longer.</exception>
    public static void CheckLength(string field, string? text, int limit)
    {
        // A text never has more characters than UTF-16 units, so most need no counting.
        if (text is not null && text.Length > limit && ProjectText.Length(text) > limit)
        {
            throw new InvalidMessageException($"the field `{field}` is longer than {limit} characters");
        }
    }
}
