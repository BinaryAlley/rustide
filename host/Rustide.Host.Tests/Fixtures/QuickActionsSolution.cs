using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running language host with a loaded solution, which is asked for quick actions and for what they change in the words of the
/// protocol (QUICKACT-022 to QUICKACT-025). Deleted on dispose.
/// </summary>
public sealed class QuickActionsSolution : IAsyncLifetime
{
    /// <summary>Code with one mistake that has an action: a type that is missing.</summary>
    internal const string Code = "namespace App;\n\ninternal sealed class Use\n{\n    private Missing gone;\n}\n";

    /// <summary>A place in the missing type of <see cref="Code"/>.</summary>
    internal static readonly uint MistakePlace = (uint)Code.IndexOf("Missing", StringComparison.Ordinal) + 2;

    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["App/Other.cs"] = "namespace App;\n\ninternal sealed class Other;\n",
    });

    private ulong _lastNumber;
    private bool _areRequestsKnown;

    /// <summary>The conversation with the language host.</summary>
    internal HostConversation Host { get; } = new();

    /// <summary>The path of <c>App/Use.cs</c>, a document of the <c>App</c> project.</summary>
    internal string UsePath => _solution.UseDocumentPath;

    /// <summary>The path of <c>App/Other.cs</c>, another document of the <c>App</c> project.</summary>
    internal string OtherPath => _solution.PathOf("App/Other.cs");

    public async ValueTask InitializeAsync()
    {
        // A host that does not know the requests says nothing, and a test would wait for the answer. A session whose input ends at once tells it.
        HostOutput output = new();
        string lines = ActionsLine(1, UsePath, 1, 0, 0) + "\n" + ChangesLine(2, UsePath, 1, 1, 0);
        await new HostSession(new StringReader(lines), output.Writer, TextWriter.Null).RunAsync();
        _areRequestsKnown = output.MessageTypes.Contains("quickActionsResponse") && output.MessageTypes.Contains("quickActionChangesResponse");
        if (_areRequestsKnown)
        {
            await Host.SendAsync(JsonSerializer.Serialize(new { type = "openWorkspaceRequest", body = new { requestId = NextNumber(), solutionPath = _solution.SolutionPath } }));
            await Host.ReceiveAllAsync("languageKnowledgeChangedNotification", "openWorkspaceResponse");
        }
    }

    public async ValueTask DisposeAsync()
    {
        await Host.DisposeAsync();
        _solution.Dispose();
    }

    /// <summary>Returns a number that was not used before, for a request or for a version.</summary>
    internal ulong NextNumber() => Interlocked.Increment(ref _lastNumber);

    /// <summary>Fails at once, instead of waiting for an answer that never comes, when the host does not know the requests.</summary>
    internal void AssertRequestsAreKnown() =>
        Assert.True(_areRequestsKnown, "the language host does not answer a quickActionsRequest and a quickActionChangesRequest");

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, and returns its version.</summary>
    internal async Task<ulong> OpenAsync(string path, string text)
    {
        ulong version = NextNumber();
        await Host.SendAsync(DiagnosticsSolution.OpenedLine(path, version, text)).ConfigureAwait(false);
        return version;
    }

    /// <summary>Puts a comment at the top of the document at <paramref name="path"/>, and returns its new version.</summary>
    internal async Task<ulong> ChangeAsync(string path)
    {
        ulong version = NextNumber();
        await Host.SendAsync(ChangedLine(path, version)).ConfigureAwait(false);
        return version;
    }

    /// <summary>Closes the document at <paramref name="path"/>.</summary>
    internal Task CloseAsync(string path) => Host.SendAsync(JsonSerializer.Serialize(new { type = "documentClosedNotification", body = new { path } }));

    /// <summary>Asks for the actions of a place, and returns the outcome.</summary>
    internal async Task<JsonNode> AskAsync(string path, ulong version, uint start, uint end)
    {
        AssertRequestsAreKnown();
        ulong requestId = NextNumber();
        await Host.SendAsync(ActionsLine(requestId, path, version, start, end)).ConfigureAwait(false);
        return await ReceiveOutcomeAsync("quickActionsResponse", requestId).ConfigureAwait(false);
    }

    /// <summary>Asks for the actions at the mistake of <see cref="Code"/>, which must be some, and returns the number of the list and of an action that can be applied.</summary>
    internal async Task<(ulong List, uint Action)> ListAsync(string path, ulong version)
    {
        JsonNode outcome = await AskAsync(path, version, MistakePlace, MistakePlace).ConfigureAwait(false);
        JsonNode? applicable = AllActionsOf(outcome).FirstOrDefault(action => action["children"]!.AsArray().Count == 0);
        Assert.True(applicable is not null, $"no action is offered for a missing type: {outcome.ToJsonString()}");
        return (ListOf(outcome), applicable["action"]!.GetValue<uint>());
    }

    /// <summary>Asks what an action changes, and returns the outcome.</summary>
    internal async Task<JsonNode> AskForChangesAsync(string path, ulong version, ulong list, uint action)
    {
        AssertRequestsAreKnown();
        ulong requestId = NextNumber();
        await Host.SendAsync(ChangesLine(requestId, path, version, list, action)).ConfigureAwait(false);
        return await ReceiveOutcomeAsync("quickActionChangesResponse", requestId).ConfigureAwait(false);
    }

    /// <summary>Waits for the next answer of a type, which must be the one to the request <paramref name="requestId"/>, and returns its outcome.</summary>
    internal async Task<JsonNode> ReceiveOutcomeAsync(string messageType, ulong requestId)
    {
        JsonNode body = await Host.ReceiveUntilAsync(messageType).ConfigureAwait(false);
        Assert.Equal(["requestId", "outcome"], body.AsObject().Select(property => property.Key));
        Assert.Equal(requestId, body["requestId"]?.GetValue<ulong>());
        JsonNode? outcome = body["outcome"];
        Assert.NotNull(outcome);
        return outcome;
    }

    /// <summary>Returns the name of how a request ended.</summary>
    internal static string? KindOf(JsonNode outcome) => outcome["kind"]?.GetValue<string>();

    /// <summary>Returns the number of the list in <paramref name="outcome"/>, failing when it is not a listed one with the fields of the protocol.</summary>
    internal static ulong ListOf(JsonNode outcome)
    {
        Assert.True(KindOf(outcome) == "listed", $"the outcome is {outcome.ToJsonString()}");
        Assert.Equal(["kind", "list", "actions"], outcome.AsObject().Select(property => property.Key));
        return outcome["list"]!.GetValue<ulong>();
    }

    /// <summary>Returns the actions of a listed <paramref name="outcome"/> and their children, each before its children.</summary>
    internal static IReadOnlyList<JsonNode> AllActionsOf(JsonNode outcome)
    {
        ListOf(outcome);
        return [.. outcome["actions"]!.AsArray().SelectMany(WithChildren)];
    }

    /// <summary>Returns in how many levels the actions of <paramref name="actions"/> are.</summary>
    internal static int LevelsOf(JsonNode actions) =>
        actions.AsArray().Count == 0 ? 0 : 1 + actions.AsArray().Max(action => LevelsOf(action!["children"]!));

    /// <summary>Returns the line that asks for the actions of a place.</summary>
    internal static string ActionsLine(ulong requestId, string path, ulong version, uint start, uint end) =>
        JsonSerializer.Serialize(new { type = "quickActionsRequest", body = new { requestId, path, version, start, end } });

    /// <summary>Returns the line that asks what an action changes at its one place.</summary>
    internal static string ChangesLine(ulong requestId, string path, ulong version, ulong list, uint action) =>
        JsonSerializer.Serialize(new { type = "quickActionChangesRequest", body = new { requestId, path, version, list, action, fixAll = (string?)null } });

    /// <summary>Returns the line that puts a comment at the top of a document.</summary>
    internal static string ChangedLine(string path, ulong version) => JsonSerializer.Serialize(new
    {
        type = "documentChangedNotification",
        body = new { path, version, changes = new[] { new { start = 0, end = 0, text = "// note\n" } } },
    });

    private static IEnumerable<JsonNode> WithChildren(JsonNode? action)
    {
        Assert.NotNull(action);
        Assert.Equal(["action", "title", "group", "kind", "diagnostic", "fixAllScopes", "children"], action.AsObject().Select(property => property.Key));
        return [action, .. action["children"]!.AsArray().SelectMany(WithChildren)];
    }
}
