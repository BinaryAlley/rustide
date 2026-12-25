using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running language host with a loaded solution, which is asked to format documents in the words of the protocol (FORMAT-019
/// to FORMAT-021). An <c>.editorconfig</c> gives <c>App/Styled.cs</c> a style of its own. Deleted on dispose.
/// </summary>
public sealed class FormattingSolution : IAsyncLifetime
{
    /// <summary>The scope of the whole document.</summary>
    internal const string WholeDocument = """{"kind":"document"}""";

    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["App/.editorconfig"] = "[Styled.cs]\ncsharp_space_after_keywords_in_control_flow_statements = false\n",
        ["App/Styled.cs"] = "",
    });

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
        await new HostSession(new StringReader(RequestLine(1, UsePath, 1, WholeDocument)), output.Writer, TextWriter.Null).RunAsync();
        _isRequestKnown = output.MessageTypes.Contains("formatResponse");
        if (_isRequestKnown)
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

    /// <summary>Returns the path of a file of the solution.</summary>
    internal string PathOf(string relativePath) => _solution.PathOf(relativePath);

    /// <summary>Returns a number that was not used before, for a request or for a version.</summary>
    internal ulong NextNumber() => Interlocked.Increment(ref _lastNumber);

    /// <summary>Fails at once, instead of waiting for an answer that never comes, when the host does not know the request.</summary>
    internal void AssertRequestIsKnown() => Assert.True(_isRequestKnown, "the language host does not answer a formatRequest");

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, and returns its version.</summary>
    internal async Task<ulong> OpenAsync(string path, string text)
    {
        ulong version = NextNumber();
        await Host.SendAsync(DiagnosticsSolution.OpenedLine(path, version, text)).ConfigureAwait(false);
        return version;
    }

    /// <summary>Asks to format the document at <paramref name="path"/>, and returns the outcome.</summary>
    internal async Task<JsonNode> AskAsync(string path, ulong version, string scope, string? style = null)
    {
        AssertRequestIsKnown();
        ulong requestId = NextNumber();
        await Host.SendAsync(RequestLine(requestId, path, version, scope, style)).ConfigureAwait(false);
        return await ReceiveOutcomeAsync(requestId).ConfigureAwait(false);
    }

    /// <summary>Waits for the next answer, which must be the one to the request <paramref name="requestId"/>, and returns its outcome.</summary>
    internal async Task<JsonNode> ReceiveOutcomeAsync(ulong requestId)
    {
        JsonNode body = await Host.ReceiveUntilAsync("formatResponse").ConfigureAwait(false);
        Assert.Equal(["requestId", "outcome"], body.AsObject().Select(property => property.Key));
        Assert.Equal(requestId, body["requestId"]?.GetValue<ulong>());
        JsonNode? outcome = body["outcome"];
        Assert.NotNull(outcome);
        return outcome;
    }

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, formats it, and returns the edits.</summary>
    internal async Task<IReadOnlyList<FormattingEdit>> FormatAsync(string path, string text, string scope, string? style = null) =>
        EditsOf(text, await AskAsync(path, await OpenAsync(path, text).ConfigureAwait(false), scope, style).ConfigureAwait(false));

    /// <summary>
    /// Returns the edits of <paramref name="outcome"/>. Fails when it is not a formatted one, or when an edit is one that the
    /// frontend refuses: out of order, outside <paramref name="text"/>, inside a character, or of something else than white space.
    /// </summary>
    internal static IReadOnlyList<FormattingEdit> EditsOf(string text, JsonNode outcome)
    {
        Assert.True(outcome["kind"]?.GetValue<string>() == "formatted", $"the outcome is {outcome.ToJsonString()}");
        Assert.Equal(["kind", "edits"], outcome.AsObject().Select(property => property.Key));
        List<FormattingEdit> edits = [.. outcome["edits"]!.AsArray().Select(EditOf)];
        uint copiedUntil = 0;
        foreach (FormattingEdit edit in edits)
        {
            Assert.True(copiedUntil <= edit.Start && edit.Start <= edit.End && edit.End <= text.Length, $"{edit} is out of order or outside the text");
            Assert.False(IsInsideCharacter(text, edit.Start) || IsInsideCharacter(text, edit.End), $"{edit} is inside a character");
            string replaced = text[(int)edit.Start..(int)edit.End];
            Assert.True(CodeOf(replaced) == CodeOf(edit.Text), $"{edit} changes the code `{replaced}`");
            copiedUntil = edit.End;
        }
        return edits;
    }

    /// <summary>Returns <paramref name="text"/> after <paramref name="edits"/>, which are in order.</summary>
    internal static string Apply(string text, IReadOnlyList<FormattingEdit> edits)
    {
        StringBuilder edited = new();
        int copiedUntil = 0;
        foreach (FormattingEdit edit in edits)
        {
            edited.Append(text, copiedUntil, (int)edit.Start - copiedUntil).Append(edit.Text);
            copiedUntil = (int)edit.End;
        }
        return edited.Append(text, copiedUntil, text.Length - copiedUntil).ToString();
    }

    /// <summary>Returns the scope of a selection or of a pasted text.</summary>
    internal static string Range(string kind, int start, int end) => JsonSerializer.Serialize(new { kind, start, end });

    /// <summary>Returns the scope of a typed character, with the offset behind it.</summary>
    internal static string Typed(string character, int end) => JsonSerializer.Serialize(new { kind = "typed", character, end });

    /// <summary>Returns a style, by default the one that the editor has without a choice of the user, with line feeds.</summary>
    internal static string Style(uint indentSize = 4, uint tabSize = 4, bool usesTabs = false, string lineEnding = "\n") =>
        JsonSerializer.Serialize(new { indentSize, tabSize, usesTabs, lineEnding });

    /// <summary>Returns the line that asks to format a document.</summary>
    internal static string RequestLine(ulong requestId, string path, ulong version, string scope, string? style = null) => JsonSerializer.Serialize(new
    {
        type = "formatRequest",
        body = new { requestId, path, version, scope = JsonNode.Parse(scope), style = JsonNode.Parse(style ?? Style()) },
    });

    private static FormattingEdit EditOf(JsonNode? edit)
    {
        Assert.NotNull(edit);
        Assert.Equal(["start", "end", "text"], edit.AsObject().Select(property => property.Key));
        return new FormattingEdit(edit["start"]!.GetValue<uint>(), edit["end"]!.GetValue<uint>(), edit["text"]!.GetValue<string>());
    }

    private static bool IsInsideCharacter(string text, uint offset) =>
        offset > 0 && offset < text.Length && char.IsHighSurrogate(text[(int)offset - 1]) && char.IsLowSurrogate(text[(int)offset]);

    // Returns `text` without what formatting may change (FORMAT-022).
    private static string CodeOf(string text) => string.Concat(text.Where(character => character is not (' ' or '\t' or '\r' or '\n')));
}

/// <summary>An edit of a formatted document, as it is on the wire.</summary>
/// <param name="Start">Where the replaced text starts, in UTF-16 code units.</param>
/// <param name="End">Where it ends, in UTF-16 code units.</param>
/// <param name="Text">What takes its place.</param>
internal sealed record FormattingEdit(uint Start, uint End, string Text);
