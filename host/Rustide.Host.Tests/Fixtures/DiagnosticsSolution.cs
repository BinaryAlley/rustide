using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running language host with a loaded solution, which is asked for the diagnostics of a document in the words of the
/// protocol (DIAG-040 to DIAG-042). The project <c>App</c> references <c>Models</c>, which declares <c>Models.Shelf</c>, and
/// declares <c>App.Twice</c> itself. Each other project decides something about its diagnostics. Deleted on dispose.
/// </summary>
public sealed class DiagnosticsSolution : IAsyncLifetime
{
    private static readonly string TargetFramework = $"net{Environment.Version.Major}.0";

    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["Sample.slnx"] = """
            <Solution>
              <Project Path="Models/Models.csproj" />
              <Project Path="App/App.csproj" />
              <Project Path="Strict/Strict.csproj" />
              <Project Path="Bare/Bare.csproj" />
              <Project Path="First/First.csproj" />
              <Project Path="Second/Second.csproj" />
            </Solution>
            """,
        ["App/Twice.cs"] = "namespace App;\n\ninternal sealed class Twice;\n",
        ["App/.editorconfig"] = """
            [Rated.cs]
            dotnet_diagnostic.CS0162.severity = error
            dotnet_diagnostic.CS0168.severity = suggestion
            dotnet_diagnostic.CS0219.severity = silent
            dotnet_diagnostic.CS0618.severity = none
            """,
        ["App/Rated.cs"] = "",
        ["Strict/Strict.csproj"] = Project("<TreatWarningsAsErrors>true</TreatWarningsAsErrors><NoWarn>CS0219</NoWarn>", ""),
        ["Strict/Use.cs"] = "",
        ["Bare/Bare.csproj"] = Project("<DisableImplicitFrameworkReferences>true</DisableImplicitFrameworkReferences>", ""),
        ["Bare/Use.cs"] = "",
        ["First/First.csproj"] = Project("<DefineConstants>$(DefineConstants);FIRST</DefineConstants>", ""),
        ["First/Shared.cs"] = "",
        ["Second/Second.csproj"] = Project("<DefineConstants>$(DefineConstants);SECOND</DefineConstants>", "<Compile Include=\"..\\First\\Shared.cs\" Link=\"Shared.cs\" />"),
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
        await new HostSession(new StringReader(RequestLine(1, UsePath, 1)), output.Writer, TextWriter.Null).RunAsync();
        _isRequestKnown = output.MessageTypes.Contains("diagnosticsResponse");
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
    internal void AssertRequestIsKnown() => Assert.True(_isRequestKnown, "the language host does not answer a diagnosticsRequest");

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, and returns its version.</summary>
    internal async Task<ulong> OpenAsync(string path, string text)
    {
        ulong version = NextNumber();
        await Host.SendAsync(OpenedLine(path, version, text)).ConfigureAwait(false);
        return version;
    }

    /// <summary>Asks for the diagnostics of the document at <paramref name="path"/>, and returns the outcome.</summary>
    internal async Task<JsonNode> AskAsync(string path, ulong version)
    {
        AssertRequestIsKnown();
        ulong requestId = NextNumber();
        await Host.SendAsync(RequestLine(requestId, path, version)).ConfigureAwait(false);
        JsonNode body = await Host.ReceiveUntilAsync("diagnosticsResponse").ConfigureAwait(false);
        Assert.Equal(requestId, body["requestId"]?.GetValue<ulong>());
        JsonNode? outcome = body["outcome"];
        Assert.NotNull(outcome);
        return outcome;
    }

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, and returns the outcome of asking for its diagnostics.</summary>
    internal async Task<JsonNode> FindInAsync(string path, string text) =>
        await AskAsync(path, await OpenAsync(path, text).ConfigureAwait(false)).ConfigureAwait(false);

    /// <summary>Returns the diagnostics of <paramref name="outcome"/>, failing when it is not a completed one with the fields of the protocol.</summary>
    internal static IReadOnlyList<FoundDiagnostic> DiagnosticsOf(JsonNode outcome)
    {
        Assert.True(outcome["kind"]?.GetValue<string>() == "completed", $"the outcome is {outcome.ToJsonString()}");
        Assert.Equal(["kind", "diagnostics", "omittedCount", "isSyntaxOnly"], outcome.AsObject().Select(property => property.Key));
        return [.. outcome["diagnostics"]!.AsArray().Select(DiagnosticOf)];
    }

    /// <summary>Returns the line that asks for the diagnostics of a document.</summary>
    internal static string RequestLine(ulong requestId, string path, ulong version) =>
        JsonSerializer.Serialize(new { type = "diagnosticsRequest", body = new { requestId, path, version } });

    /// <summary>Returns the line that opens a document.</summary>
    internal static string OpenedLine(string path, ulong version, string text) =>
        JsonSerializer.Serialize(new { type = "documentOpenedNotification", body = new { path, version, text } });

    private static FoundDiagnostic DiagnosticOf(JsonNode? diagnostic)
    {
        Assert.NotNull(diagnostic);
        Assert.Equal(["start", "length", "id", "severity", "message", "helpAddress"], diagnostic.AsObject().Select(property => property.Key));
        return new FoundDiagnostic(
            diagnostic["start"]!.GetValue<uint>(),
            diagnostic["length"]!.GetValue<uint>(),
            diagnostic["id"]!.GetValue<string>(),
            diagnostic["severity"]!.GetValue<string>(),
            diagnostic["message"]!.GetValue<string>(),
            diagnostic["helpAddress"]?.GetValue<string>());
    }

    private static string Project(string properties, string items) => $"""
        <Project Sdk="Microsoft.NET.Sdk">
          <PropertyGroup><TargetFramework>{TargetFramework}</TargetFramework>{properties}</PropertyGroup>
          <ItemGroup>{items}</ItemGroup>
        </Project>
        """;
}

/// <summary>An error, a warning or a message, as it is on the wire.</summary>
/// <param name="Start">Where it starts, in UTF-16 code units.</param>
/// <param name="Length">Its length, in UTF-16 code units.</param>
/// <param name="Id">Its id.</param>
/// <param name="Severity">The name of its severity in the protocol.</param>
/// <param name="Message">What the compiler says.</param>
/// <param name="HelpAddress">The address of its help, if it has one.</param>
internal sealed record FoundDiagnostic(uint Start, uint Length, string Id, string Severity, string Message, string? HelpAddress);
