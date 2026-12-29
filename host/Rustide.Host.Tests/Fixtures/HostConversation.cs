using System.IO.Pipelines;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization.Metadata;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running <see cref="HostSession"/> that a test talks to as the frontend does, one message after the other, so that what
/// it sends can depend on what it has received. Disposing it ends the session.
/// </summary>
internal sealed class HostConversation : IAsyncDisposable
{
    private readonly StreamWriter _toHost;
    private readonly StreamReader _fromHost;
    private readonly Task _session;

    /// <summary>Starts a session.</summary>
    public HostConversation()
    {
        Pipe input = new();
        Pipe output = new();
        _toHost = new StreamWriter(input.Writer.AsStream()) { AutoFlush = true, NewLine = "\n" };
        _fromHost = new StreamReader(output.Reader.AsStream());
        _session = Task.Run(() => new HostSession(new StreamReader(input.Reader.AsStream()), new MessageWriter(output.Writer.AsStream()), TextWriter.Null).RunAsync());
    }

    /// <summary>Sends <paramref name="line"/>, one message without its line feed.</summary>
    public Task SendAsync(string line) => _toHost.WriteLineAsync(line);

    /// <summary>Waits for the next message of the type <paramref name="messageType"/>, skips those before it, and returns its body.</summary>
    public async Task<JsonNode> ReceiveUntilAsync(string messageType)
    {
        while (true)
        {
            (string type, JsonNode body) = await ReceiveNextAsync().ConfigureAwait(false);
            if (type == messageType)
            {
                return body;
            }
        }
    }

    /// <summary>Waits for the next message of the type <paramref name="messageType"/> as <see cref="ReceiveUntilAsync"/> does, and reads its body.</summary>
    public async Task<T> ReceiveAsync<T>(string messageType, JsonTypeInfo<T> typeInfo)
        where T : class
    {
        JsonNode body = await ReceiveUntilAsync(messageType).ConfigureAwait(false);
        T? message = body.Deserialize(typeInfo);
        Assert.NotNull(message);
        return message;
    }

    /// <summary>Waits until a message of each of <paramref name="messageTypes"/> has come, in any order.</summary>
    public async Task ReceiveAllAsync(params string[] messageTypes)
    {
        HashSet<string> missing = [.. messageTypes];
        while (missing.Count > 0)
        {
            missing.Remove((await ReceiveNextAsync().ConfigureAwait(false)).Type);
        }
    }

    /// <summary>Ends the host's input, and waits until the session is over.</summary>
    public async ValueTask DisposeAsync()
    {
        await _toHost.DisposeAsync().ConfigureAwait(false);
        // A test that gave up may have left a long answer half read, and the host waits until it is taken.
        _fromHost.Dispose();
        await _session.ConfigureAwait(false);
    }

    /// <summary>Waits for the next message, whatever its type is. Waiting for one that never comes ends as a failure. No test asserts how long anything takes.</summary>
    public async Task<(string Type, JsonNode Body)> ReceiveNextAsync()
    {
        string? line = await _fromHost.ReadLineAsync(TestContext.Current.CancellationToken).AsTask().WaitAsync(TimeSpan.FromMinutes(1)).ConfigureAwait(false);
        Assert.NotNull(line);
        return HostOutput.ParseEnvelope(line);
    }
}
