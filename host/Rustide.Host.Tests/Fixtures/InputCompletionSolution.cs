using System.Text.Json;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running language host with <see cref="SampleSolution"/> loaded, which is asked in the words of the protocol to complete
/// an input as if it stood at a place of a document (IMMEDIATE-030 to IMMEDIATE-033). Deleted on dispose.
/// </summary>
public sealed class InputCompletionSolution : IAsyncLifetime
{
    /// <summary>The trigger of a list that was asked for.</summary>
    internal static readonly object Invoked = new { kind = "invoked" };

    private readonly SampleSolution _solution = new();
    private ulong _lastNumber;

    /// <summary>The conversation with the language host.</summary>
    internal HostConversation Host { get; } = new();

    /// <summary>The path of <c>App/Use.cs</c>, the document that the tests open.</summary>
    internal string UsePath => _solution.UseDocumentPath;

    public async ValueTask InitializeAsync()
    {
        await Host.SendAsync(JsonSerializer.Serialize(new { type = "openWorkspaceRequest", body = new { requestId = NextNumber(), solutionPath = _solution.SolutionPath } }));
        await Host.ReceiveAllAsync("languageKnowledgeChangedNotification", "openWorkspaceResponse");
    }

    public async ValueTask DisposeAsync()
    {
        await Host.DisposeAsync();
        _solution.Dispose();
    }

    /// <summary>Returns the trigger of a list that typing <paramref name="character"/> asks for.</summary>
    internal static object Typed(string character) => new { kind = "typed", character };

    /// <summary>Returns a number that was not used before, for a request or for a version.</summary>
    internal ulong NextNumber() => Interlocked.Increment(ref _lastNumber);

    /// <summary>Opens <paramref name="marked"/> as the document, without the mark of the place.</summary>
    /// <param name="marked">The text, with <see cref="CompletionCode.Caret"/> at the place where the program is paused.</param>
    /// <returns>The version, the text and the place.</returns>
    internal async Task<OpenedText> OpenAsync(string marked)
    {
        (string text, uint place) = CompletionCode.WithoutCaret(marked);
        ulong version = NextNumber();
        await Host.SendAsync(JsonSerializer.Serialize(new { type = "documentOpenedNotification", body = new { path = UsePath, version, text } })).ConfigureAwait(false);
        return new OpenedText(version, text, place);
    }

    /// <summary>Asks for the list of <paramref name="markedInput"/> at the place of <paramref name="opened"/>, and returns the outcome.</summary>
    /// <param name="opened">The document.</param>
    /// <param name="markedInput">The input, with <see cref="CompletionCode.Caret"/> at its caret.</param>
    /// <param name="trigger">What made the frontend ask; the list was asked for when it is left out.</param>
    internal Task<CompletionOutcome> AskAsync(OpenedText opened, string markedInput, object? trigger = null)
    {
        (string text, uint caret) = CompletionCode.WithoutCaret(markedInput);
        return AskAsync(UsePath, opened.Version, opened.Position, new { text, caret }, trigger);
    }

    /// <summary>Asks for a completion list, of a document when <paramref name="input"/> is <see langword="null"/>, and returns the outcome.</summary>
    internal async Task<CompletionOutcome> AskAsync(string path, ulong version, uint position, object? input, object? trigger = null)
    {
        ulong requestId = NextNumber();
        await Host.SendAsync(JsonSerializer.Serialize(new { type = "completionRequest", body = new { requestId, path, version, position, trigger = trigger ?? Invoked, input } }))
            .ConfigureAwait(false);
        CompletionResponse response = await Host.ReceiveAsync("completionResponse", HostOutput.TypeInfoOf<CompletionResponse>()).ConfigureAwait(false);
        Assert.Equal(requestId, response.RequestId);
        return response.Outcome;
    }

    /// <summary>Asks for the description of the entry <paramref name="entryId"/>, and returns the outcome.</summary>
    internal async Task<CompletionDescriptionOutcome> DescribeAsync(uint entryId)
    {
        ulong requestId = NextNumber();
        await Host.SendAsync(JsonSerializer.Serialize(new { type = "completionDescriptionRequest", body = new { requestId, path = UsePath, entryId } })).ConfigureAwait(false);
        CompletionDescriptionResponse response =
            await Host.ReceiveAsync("completionDescriptionResponse", HostOutput.TypeInfoOf<CompletionDescriptionResponse>()).ConfigureAwait(false);
        Assert.Equal(requestId, response.RequestId);
        return response.Outcome;
    }

    /// <summary>Asks for the edits that commit the entry <paramref name="entryId"/>, and returns the outcome.</summary>
    internal async Task<CompletionCommitOutcome> CommitAsync(ulong version, uint entryId)
    {
        ulong requestId = NextNumber();
        await Host.SendAsync(JsonSerializer.Serialize(
            new { type = "completionCommitRequest", body = new { requestId, path = UsePath, version, entryId, commitCharacter = (string?)null } })).ConfigureAwait(false);
        CompletionCommitResponse response = await Host.ReceiveAsync("completionCommitResponse", HostOutput.TypeInfoOf<CompletionCommitResponse>()).ConfigureAwait(false);
        Assert.Equal(requestId, response.RequestId);
        return response.Outcome;
    }
}
