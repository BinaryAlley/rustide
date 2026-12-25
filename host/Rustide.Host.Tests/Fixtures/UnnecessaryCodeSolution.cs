using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running language host with a loaded solution, which is asked for unnecessary code in the words of the protocol
/// (SYNTAX-092). The project <c>App</c> references <c>Models</c>, which declares <c>Models.Shelf</c>. Deleted on dispose.
/// </summary>
public sealed class UnnecessaryCodeSolution : IAsyncLifetime
{
    private readonly SampleSolution _solution = new();
    private ulong _lastNumber;
    private bool _isRequestKnown;

    /// <summary>The conversation with the language host.</summary>
    internal HostConversation Host { get; } = new();

    /// <summary>The path of <c>App/Use.cs</c>, a document of the <c>App</c> project.</summary>
    internal string UsePath => _solution.UseDocumentPath;

    public async ValueTask InitializeAsync()
    {
        // A host that does not know the request says nothing, and a test would wait for the answer. A session whose input ends at once tells it.
        HostOutput output = new();
        await new HostSession(new StringReader(RequestLine(1, UsePath, 1)), output.Writer, TextWriter.Null).RunAsync();
        _isRequestKnown = output.MessageTypes.Contains("unnecessaryCodeResponse");
        await Host.SendAsync(JsonSerializer.Serialize(new { type = "openWorkspaceRequest", body = new { requestId = NextNumber(), solutionPath = _solution.SolutionPath } }));
        await Host.ReceiveAllAsync("languageKnowledgeChangedNotification", "openWorkspaceResponse");
    }

    public async ValueTask DisposeAsync()
    {
        await Host.DisposeAsync();
        _solution.Dispose();
    }

    /// <summary>Returns a number that was not used before, for a request or for a version.</summary>
    internal ulong NextNumber() => Interlocked.Increment(ref _lastNumber);

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, and returns its version.</summary>
    internal async Task<ulong> OpenAsync(string path, string text)
    {
        ulong version = NextNumber();
        await Host.SendAsync(OpenedLine(path, version, text)).ConfigureAwait(false);
        return version;
    }

    /// <summary>Asks for the unnecessary code of the document at <paramref name="path"/>, and returns the outcome.</summary>
    internal async Task<JsonNode> AskAsync(string path, ulong version)
    {
        Assert.True(_isRequestKnown, "the language host does not answer an unnecessaryCodeRequest");
        ulong requestId = NextNumber();
        await Host.SendAsync(RequestLine(requestId, path, version)).ConfigureAwait(false);
        JsonNode body = await Host.ReceiveUntilAsync("unnecessaryCodeResponse").ConfigureAwait(false);
        Assert.Equal(requestId, body["requestId"]?.GetValue<ulong>());
        JsonNode? outcome = body["outcome"];
        Assert.NotNull(outcome);
        return outcome;
    }

    /// <summary>Opens <paramref name="text"/> as <c>App/Use.cs</c>, and returns its unnecessary pieces.</summary>
    internal async Task<IReadOnlyList<UnnecessaryPiece>> FindInAsync(string text) =>
        PiecesOf(await AskAsync(UsePath, await OpenAsync(UsePath, text).ConfigureAwait(false)).ConfigureAwait(false));

    /// <summary>Returns the pieces of <paramref name="outcome"/>, failing when it is not a completed one.</summary>
    internal static IReadOnlyList<UnnecessaryPiece> PiecesOf(JsonNode outcome)
    {
        Assert.True(outcome["kind"]?.GetValue<string>() == "completed", $"the outcome is {outcome.ToJsonString()}");
        JsonNode? ranges = outcome["ranges"];
        Assert.NotNull(ranges);
        return [.. ranges.AsArray().Select(PieceOf)];
    }

    /// <summary>Returns the line that asks for the unnecessary code of a document.</summary>
    internal static string RequestLine(ulong requestId, string path, ulong version) =>
        JsonSerializer.Serialize(new { type = "unnecessaryCodeRequest", body = new { requestId, path, version } });

    /// <summary>Returns the line that opens a document.</summary>
    internal static string OpenedLine(string path, ulong version, string text) =>
        JsonSerializer.Serialize(new { type = "documentOpenedNotification", body = new { path, version, text } });

    private static UnnecessaryPiece PieceOf(JsonNode? range)
    {
        Assert.NotNull(range);
        Assert.Equal(["start", "length", "kind"], range.AsObject().Select(property => property.Key));
        return new UnnecessaryPiece(range["start"]!.GetValue<uint>(), range["length"]!.GetValue<uint>(), range["kind"]!.GetValue<string>());
    }
}
