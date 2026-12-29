namespace Rustide.Host.Protocol;

/// <summary>What a run of the host has in common in its modes for building, testing, projects and packages: it announces itself and reads messages until its input ends.</summary>
internal static class MessageLoop
{
    /// <summary>Sends the ready notification and hands every message of the input to <paramref name="handle"/>. A line that is no message is only noted.</summary>
    /// <param name="input">The frontend's messages, one per line.</param>
    /// <param name="output">Where messages to the frontend go.</param>
    /// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
    /// <param name="handle">Takes a message. It must not wait for work, because the next message may cancel it.</param>
    /// <returns>A task that ends with the input.</returns>
    public static async Task RunAsync(TextReader input, MessageWriter output, TextWriter diagnostics, Action<IMessageToHost> handle)
    {
        output.Write(new HostReadyNotification(ProtocolVersion.Current));
        while (await input.ReadLineAsync().ConfigureAwait(false) is { } line)
        {
            IMessageToHost message;
            try
            {
                message = MessageCodec.DecodeMessageToHost(line);
            }
            catch (InvalidMessageException exception)
            {
                await diagnostics.WriteLineAsync($"Ignored a line from the frontend: {exception.Message}").ConfigureAwait(false);
                continue;
            }
            handle(message);
        }
    }
}
