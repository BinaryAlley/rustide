using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running language host with a loaded solution, which is asked to organize using directives in the words of the protocol (USINGS-040
/// to USINGS-042). Besides <c>Models</c> and <c>App</c>, which treats warnings as errors, it has <c>Many</c>, a project with two target
/// frameworks and the symbol <c>MANY</c>, and <c>Bare</c>, a project without the library that has the basic types.
/// <c>Shared/Token.cs</c> is a file of both <c>App</c> and <c>Many</c>. Deleted on dispose.
/// </summary>
public sealed class UsingsSolution : IAsyncLifetime
{
    /// <summary>The action that only sorts.</summary>
    internal const string Sort = "sort";

    /// <summary>The action that removes and sorts.</summary>
    internal const string RemoveAndSort = "removeAndSort";

    /// <summary>The outcome of a request that was cancelled, or whose document the host does not have.</summary>
    internal const string Cancelled = """{"kind":"cancelled"}""";

    private static readonly string TargetFramework = $"net{Environment.Version.Major}.0";

    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["Sample.slnx"] = """
            <Solution>
              <Project Path="Models/Models.csproj" />
              <Project Path="App/App.csproj" />
              <Project Path="Many/Many.csproj" />
              <Project Path="Bare/Bare.csproj" />
            </Solution>
            """,
        ["App/App.csproj"] = $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>{TargetFramework}</TargetFramework>
                <TreatWarningsAsErrors>true</TreatWarningsAsErrors>
                <Nullable>enable</Nullable>
              </PropertyGroup>
              <ItemGroup>
                <ProjectReference Include="..\Models\Models.csproj" />
                <Compile Include="..\Shared\Token.cs" />
              </ItemGroup>
            </Project>
            """,
        // The second framework needs nothing that does not come with the SDK, so restoring needs no download.
        ["Many/Many.csproj"] = $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFrameworks>{TargetFramework};{TargetFramework}-windows</TargetFrameworks>
                <EnableWindowsTargeting>true</EnableWindowsTargeting>
                <DisableTransitiveFrameworkReferenceDownloads>true</DisableTransitiveFrameworkReferenceDownloads>
                <Nullable>enable</Nullable>
                <DefineConstants>$(DefineConstants);MANY</DefineConstants>
              </PropertyGroup>
              <ItemGroup>
                <Compile Include="..\Shared\Token.cs" />
              </ItemGroup>
            </Project>
            """,
        ["Bare/Bare.csproj"] = $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>{TargetFramework}</TargetFramework>
                <DisableImplicitFrameworkReferences>true</DisableImplicitFrameworkReferences>
              </PropertyGroup>
            </Project>
            """,
        ["Models/Case.cs"] = "namespace Models.Deep;\n\npublic class Case;\n",
        ["App/Reader.cs"] = "namespace App;\n\ninternal sealed class Reader\n{\n    public StringBuilder? Text { get; set; }\n}\n",
        ["App/Styled/.editorconfig"] = "[*.cs]\ndotnet_sort_system_directives_first = false\ndotnet_separate_import_directive_groups = true\n",
        ["App/Styled/Styled.cs"] = "",
        ["App/Later/.editorconfig"] = "[*.cs]\ndotnet_sort_system_directives_first = true\n",
        ["App/Later/Later.cs"] = "",
        ["Bare/Thing.cs"] = "",
        ["Shared/Token.cs"] = "",
    });

    private ulong _lastNumber;
    private bool _isRequestKnown;

    /// <summary>The conversation with the language host.</summary>
    internal HostConversation Host { get; } = new();

    /// <summary>The path of <c>App/Use.cs</c>, a document of the <c>App</c> project.</summary>
    internal string UsePath => _solution.UseDocumentPath;

    /// <summary>The path of <c>Shared/Token.cs</c>, a document of <c>App</c> and of both frameworks of <c>Many</c>.</summary>
    internal string SharedPath => PathOf("Shared/Token.cs");

    public async ValueTask InitializeAsync()
    {
        // A host that does not know the request says nothing, and a test would wait for the answer. A session whose input ends at once tells it.
        HostOutput output = new();
        await new HostSession(new StringReader(RequestLine(1, UsePath, 1, Sort)), output.Writer, TextWriter.Null).RunAsync();
        _isRequestKnown = output.MessageTypes.Contains("organizeUsingsResponse");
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
    internal void AssertRequestIsKnown() => Assert.True(_isRequestKnown, "the language host does not answer an organizeUsingsRequest");

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, and returns its version.</summary>
    internal async Task<ulong> OpenAsync(string path, string text)
    {
        ulong version = NextNumber();
        await Host.SendAsync(DiagnosticsSolution.OpenedLine(path, version, text)).ConfigureAwait(false);
        return version;
    }

    /// <summary>Asks for the edits of the document at <paramref name="path"/>, and returns the outcome.</summary>
    internal async Task<JsonNode> AskAsync(string path, ulong version, string action, bool systemFirst = true, bool separateGroups = false)
    {
        AssertRequestIsKnown();
        ulong requestId = NextNumber();
        await Host.SendAsync(RequestLine(requestId, path, version, action, systemFirst, separateGroups)).ConfigureAwait(false);
        (ulong answered, JsonNode outcome) = await ReceiveAnswerAsync().ConfigureAwait(false);
        Assert.Equal(requestId, answered);
        return outcome;
    }

    /// <summary>Waits for the next answer, and returns the number of its request and its outcome.</summary>
    internal async Task<(ulong RequestId, JsonNode Outcome)> ReceiveAnswerAsync()
    {
        JsonNode body = await Host.ReceiveUntilAsync("organizeUsingsResponse").ConfigureAwait(false);
        Assert.Equal(["requestId", "outcome"], body.AsObject().Select(property => property.Key));
        return (body["requestId"]!.GetValue<ulong>(), body["outcome"]!);
    }

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, organizes its directives, and returns what came of it.</summary>
    internal async Task<OrganizedText> OrganizeAsync(string path, string text, string action, bool systemFirst = true, bool separateGroups = false) =>
        OrganizedText.Read(text, await AskAsync(path, await OpenAsync(path, text).ConfigureAwait(false), action, systemFirst, separateGroups).ConfigureAwait(false));

    /// <summary>Returns the line that asks to organize the directives of a document.</summary>
    internal static string RequestLine(ulong requestId, string path, ulong version, string action, bool systemFirst = true, bool separateGroups = false) =>
        JsonSerializer.Serialize(new { type = "organizeUsingsRequest", body = new { requestId, path, version, action, systemFirst, separateGroups } });

    /// <summary>Returns the line that cancels a request.</summary>
    internal static string CancellationLine(ulong requestId) =>
        JsonSerializer.Serialize(new { type = "cancelRequestNotification", body = new { requestId } });
}

/// <summary>What an answer makes of a text.</summary>
/// <param name="Text">The text after the edits.</param>
/// <param name="Edits">The edits.</param>
/// <param name="RemovedCount">How many directives the answer says are removed.</param>
/// <param name="LeftUndone">The names of what was left undone, as they came.</param>
internal sealed record OrganizedText(string Text, IReadOnlyList<FormattingEdit> Edits, uint RemovedCount, IReadOnlyList<string> LeftUndone)
{
    private static readonly string[] NothingRemoved = ["noProject", "missingReferences", "errors", "otherProjects"];

    /// <summary>
    /// Reads <paramref name="outcome"/>, an answer for <paramref name="text"/>. Fails when it is not an organized one with the fields of the protocol,
    /// when an edit is one that the frontend refuses (out of order, outside the text or inside a character), and when what is left undone is out of its
    /// order, named twice, or has two reasons for removing nothing (USINGS-041 to USINGS-043).
    /// </summary>
    internal static OrganizedText Read(string text, JsonNode outcome)
    {
        Assert.True(outcome["kind"]?.GetValue<string>() == "organized", $"the outcome is {outcome.ToJsonString()}");
        Assert.Equal(["kind", "edits", "removedCount", "leftUndone"], outcome.AsObject().Select(property => property.Key));
        List<FormattingEdit> edits = [.. outcome["edits"]!.AsArray().Select(EditOf)];
        StringBuilder edited = new();
        int copiedUntil = 0;
        foreach (FormattingEdit edit in edits)
        {
            Assert.True(copiedUntil <= edit.Start && edit.Start <= edit.End && edit.End <= text.Length, $"{edit} is out of order or outside the text");
            Assert.False(IsInsideCharacter(text, (int)edit.Start) || IsInsideCharacter(text, (int)edit.End), $"{edit} is inside a character");
            edited.Append(text, copiedUntil, (int)edit.Start - copiedUntil).Append(edit.Text);
            copiedUntil = (int)edit.End;
        }

        edited.Append(text, copiedUntil, text.Length - copiedUntil);
        string[] leftUndone = [.. outcome["leftUndone"]!.AsArray().Select(name => name!.GetValue<string>())];
        string[] order = [.. NothingRemoved, "preprocessorDirectives"];
        Assert.Equal(order.Where(leftUndone.Contains), leftUndone);
        Assert.True(leftUndone.Count(NothingRemoved.Contains) <= 1, $"there are two reasons: {string.Join(", ", leftUndone)}");
        return new OrganizedText(edited.ToString(), edits, outcome["removedCount"]!.GetValue<uint>(), leftUndone);
    }

    private static FormattingEdit EditOf(JsonNode? edit)
    {
        Assert.NotNull(edit);
        Assert.Equal(["start", "end", "text"], edit.AsObject().Select(property => property.Key));
        return new FormattingEdit(edit["start"]!.GetValue<uint>(), edit["end"]!.GetValue<uint>(), edit["text"]!.GetValue<string>());
    }

    private static bool IsInsideCharacter(string text, int offset) =>
        offset > 0 && offset < text.Length && char.IsHighSurrogate(text[offset - 1]) && char.IsLowSurrogate(text[offset]);
}
