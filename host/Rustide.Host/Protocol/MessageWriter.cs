namespace Rustide.Host.Protocol;

/// <summary>Writes messages to the frontend, one whole line at a time, from any thread.</summary>
/// <param name="output">The stream the frontend reads: the host's standard output.</param>
internal sealed class MessageWriter(Stream output)
{
    private readonly Lock _writeLock = new();

    /// <summary>Writes <paramref name="message"/> as one line and flushes it, so the frontend sees it at once.</summary>
    /// <param name="message">The message to write.</param>
    public void Write(IMessageFromHost message)
    {
        byte[] line = MessageCodec.EncodeLine(message);
        lock (_writeLock)
        {
            output.Write(line);
            output.Flush();
        }
    }
}
