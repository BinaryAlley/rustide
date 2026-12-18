using System.Globalization;
using System.Text;
using Microsoft.Build.Framework;

namespace Rustide.Host.WorkerLogging;

/// <summary>
/// Many plain lines as one message of MSBuild. MSBuild sends every message from a worker process to the host by itself, which
/// takes longer than most tools need to print a line.
/// </summary>
internal static class PlainLines
{
    // Marks such a message, as the name of who sent it.
    private const string Sender = "Rustide.PlainLines";

    /// <summary>Joins lines into a message. A line may hold any character, line breaks too.</summary>
    /// <param name="lines">The lines.</param>
    /// <param name="context">What they belong to.</param>
    /// <returns>The message.</returns>
    public static BuildMessageEventArgs Join(IReadOnlyCollection<string> lines, BuildEventContext? context)
    {
        // The lengths go into the help keyword, the only other text a plain message has.
        StringBuilder lengths = new();
        foreach (string line in lines)
        {
            lengths.Append(CultureInfo.InvariantCulture, $"{line.Length},");
        }
        return new BuildMessageEventArgs(string.Concat(lines), lengths.ToString(), Sender, MessageImportance.High) { BuildEventContext = context };
    }

    /// <summary>Takes a message apart again.</summary>
    /// <param name="message">Any message.</param>
    /// <returns>The lines, or <see langword="null"/> when <see cref="Join"/> did not make the message.</returns>
    public static IReadOnlyList<string>? Split(BuildMessageEventArgs message)
    {
        if (message.SenderName != Sender || message.Message is not { } text || message.HelpKeyword is not { } lengths)
        {
            return null;
        }
        List<string> lines = [];
        int start = 0;
        foreach (Range part in lengths.AsSpan().Split(','))
        {
            if (int.TryParse(lengths.AsSpan(part), NumberStyles.None, CultureInfo.InvariantCulture, out int length))
            {
                lines.Add(text.Substring(start, length));
                start += length;
            }
        }
        return lines;
    }
}
