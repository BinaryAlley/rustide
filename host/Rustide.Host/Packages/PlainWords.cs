using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>
/// Makes texts of NuGet and names of sources such that they can leave the host (NUGET-044, NUGET-061, NUGET-068): what an address holds besides the
/// server may be a key, an account or a password.
/// </summary>
internal static class PlainWords
{
    private const string SchemeEnd = "://";

    /// <summary>
    /// Returns <paramref name="text"/> with every address in it shortened to its scheme, its host and its port. An address goes on to the next space, quotation
    /// mark or angle bracket. Those of files stay.
    /// </summary>
    public static string ShortenAddresses(string text)
    {
        StringBuilder shortened = new();
        int copied = 0;
        while (text.IndexOf(SchemeEnd, copied, StringComparison.Ordinal) is var mark and >= 0)
        {
            int scheme = mark;
            while (scheme > copied && (char.IsAsciiLetterOrDigit(text[scheme - 1]) || text[scheme - 1] is '+' or '.' or '-'))
            {
                scheme--;
            }
            int start = mark + SchemeEnd.Length;
            int end = start;
            while (end < text.Length && !char.IsWhiteSpace(text[end]) && text[end] is not ('"' or '<' or '>'))
            {
                end++;
            }
            shortened.Append(text, copied, start - copied);
            shortened.Append(text[scheme..mark].Equals(Uri.UriSchemeFile, StringComparison.OrdinalIgnoreCase) ? text[start..end] : ServerOf(text[start..end]));
            copied = end;
        }
        return shortened.Append(text, copied, text.Length - copied).ToString();
    }

    /// <summary>Returns what is wrong in the words of <paramref name="exception"/> and of those that caused it, with shortened addresses and within the limit of a message.</summary>
    public static string Describe(Exception exception) => Limit(ShortenAddresses(Join(exception)));

    /// <summary>Returns the words of <paramref name="exception"/> and of those that caused it, as they are.</summary>
    public static string Join(Exception exception)
    {
        List<string> messages = [];
        for (Exception? cause = exception; cause is not null; cause = cause.InnerException)
        {
            // Many say what their cause says too.
            if (!string.IsNullOrWhiteSpace(cause.Message) && !messages.Exists(message => message.Contains(cause.Message, StringComparison.Ordinal)))
            {
                messages.Add(cause.Message.Trim());
            }
        }
        return string.Join(' ', messages);
    }

    /// <summary>Returns <paramref name="message"/> within the limit of a message, and never an empty one.</summary>
    public static string Limit(string message) =>
        string.IsNullOrWhiteSpace(message) ? "NuGet gave no reason." : ProjectText.Cut(message, PackageMessageLimits.DescriptionLength);

    /// <summary>
    /// Returns whether <paramref name="character"/> ends a line, controls a terminal or turns the direction of a text, so that a name with it would look like
    /// another one.
    /// </summary>
    public static bool IsHarmful(char character) =>
        char.IsControl(character) || character is '\u061C' or '\u200E' or '\u200F' or '\u2028' or '\u2029' or (>= '\u202A' and <= '\u202E') or (>= '\u2066' and <= '\u2069');

    // The account ends with the last `@` before the path. What stood behind the address, such as the point of a sentence, is lost with the path or belongs to it.
    private static string ServerOf(string address)
    {
        int end = address.AsSpan().IndexOfAny("/\\?#") is var path and >= 0 ? path : address.Length;
        string server = address[..end];
        return server[(server.LastIndexOf('@') + 1)..];
    }
}
