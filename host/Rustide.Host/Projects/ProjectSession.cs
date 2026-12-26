using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>
/// One run of the host in its mode for projects (NEWPROJ-080). It is not implemented yet: it announces itself, takes one
/// line without answering it, says so on the diagnostics, and ends.
/// </summary>
/// <param name="input">The frontend's messages, one per line.</param>
/// <param name="output">Where messages to the frontend go.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
internal sealed class ProjectSession(TextReader input, MessageWriter output, TextWriter diagnostics)
{
    /// <summary>Sends the ready notification and ends after the first line of the input, or when there is none.</summary>
    /// <returns>A task that ends with the session.</returns>
    public async Task RunAsync()
    {
        output.Write(new HostReadyNotification(ProtocolVersion.Current));
        if (await input.ReadLineAsync().ConfigureAwait(false) is not null)
        {
            await diagnostics.WriteLineAsync("Neither listing kinds of projects nor creating one is implemented yet.").ConfigureAwait(false);
        }
    }
}
