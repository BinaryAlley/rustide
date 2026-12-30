using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running language host with a loaded solution, which is asked in the words of the protocol which methods use a member (REFHINT-033).
/// Besides <c>Models</c> and <c>App</c> it has <c>Many</c>, a project with two target frameworks. <c>Shared/Token.cs</c> is a file of both
/// <c>App</c> and <c>Many</c>. Deleted on dispose.
/// </summary>
public sealed class CallersSolution : IAsyncLifetime
{
    /// <summary>The type of the answer.</summary>
    internal const string ResponseType = "findCallersResponse";

    /// <summary>The outcome of a request that was cancelled, or whose text the host does not have.</summary>
    internal const string Cancelled = """{"kind":"cancelled"}""";

    private static readonly string TargetFramework = $"net{Environment.Version.Major}.0";

    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["Sample.slnx"] = """
            <Solution>
              <Project Path="Models/Models.csproj" />
              <Project Path="App/App.csproj" />
              <Project Path="Many/Many.csproj" />
            </Solution>
            """,
        ["App/App.csproj"] = $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFramework>{TargetFramework}</TargetFramework></PropertyGroup>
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
              </PropertyGroup>
              <ItemGroup><Compile Include="..\Shared\Token.cs" /></ItemGroup>
            </Project>
            """,
        ["Shared/Token.cs"] = "",
    });

    private ulong _lastNumber;
    private bool _isRequestKnown;

    /// <summary>The conversation with the language host.</summary>
    internal HostConversation Host { get; } = new();

    /// <summary>The path of <c>App/Use.cs</c>, a document of the <c>App</c> project.</summary>
    internal string UsePath => _solution.UseDocumentPath;

    /// <summary>The path of <c>App/App.csproj</c>.</summary>
    internal string AppProject => PathOf("App/App.csproj");

    public async ValueTask InitializeAsync()
    {
        // A host that does not know the request says nothing, and a test would wait for the answer. A session whose input ends at once tells it.
        HostOutput output = new();
        await new HostSession(new StringReader(RequestLine(1, UsePath, 1, 0)), output.Writer, TextWriter.Null).RunAsync();
        _isRequestKnown = output.MessageTypes.Contains(ResponseType);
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

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, and returns its version.</summary>
    internal async Task<ulong> OpenAsync(string path, string text)
    {
        // Without the request there is no loaded solution, and nothing to wait for.
        Assert.True(_isRequestKnown, "the language host does not answer a findCallersRequest");
        ulong version = NextNumber();
        await Host.SendAsync(DiagnosticsSolution.OpenedLine(path, version, text)).ConfigureAwait(false);
        return version;
    }

    /// <summary>Asks for the methods of <paramref name="projectPaths"/> that use what is declared at <paramref name="position"/>, and returns the outcome.</summary>
    internal async Task<JsonNode> AskAsync(string path, ulong version, long position, params string[] projectPaths)
    {
        ulong requestId = NextNumber();
        await Host.SendAsync(RequestLine(requestId, path, version, position, projectPaths)).ConfigureAwait(false);
        (ulong answered, JsonNode outcome) = await ReceiveAnswerAsync().ConfigureAwait(false);
        Assert.Equal(requestId, answered);
        return outcome;
    }

    /// <summary>
    /// Opens <paramref name="text"/> at <paramref name="path"/> and returns the methods of <paramref name="projectPaths"/> that use
    /// <paramref name="name"/>, which <paramref name="declaration"/> declares there, each as its project, type and name, in alphabetical order.
    /// </summary>
    internal async Task<string[]> FindAsync(string path, string text, string declaration, string name, params string[] projectPaths)
    {
        ulong version = await OpenAsync(path, text).ConfigureAwait(false);
        return CallersOf(await AskAsync(path, version, ClassifiedText.OffsetOf(text, declaration, name), projectPaths).ConfigureAwait(false));
    }

    /// <summary>Waits for the next answer, and returns the number of its request and its outcome.</summary>
    internal async Task<(ulong RequestId, JsonNode Outcome)> ReceiveAnswerAsync()
    {
        JsonNode body = await Host.ReceiveUntilAsync(ResponseType).ConfigureAwait(false);
        Assert.Equal(["requestId", "outcome"], body.AsObject().Select(property => property.Key));
        return (body["requestId"]!.GetValue<ulong>(), body["outcome"]!);
    }

    /// <summary>Returns the methods of a completed outcome, each as its project, type and name, in alphabetical order. Fails when it has anything but them.</summary>
    internal static string[] CallersOf(JsonNode outcome)
    {
        Assert.True(outcome["kind"]?.GetValue<string>() == "completed", $"got {outcome.ToJsonString()}");
        Assert.Equal(["kind", "callers"], outcome.AsObject().Select(property => property.Key));
        return [.. outcome["callers"]!.AsArray().Select(NameOf).Order(StringComparer.Ordinal)];
    }

    /// <summary>Returns the line that asks for the methods that use a member.</summary>
    internal static string RequestLine(ulong requestId, string path, ulong version, long position, params string[] projectPaths) =>
        JsonSerializer.Serialize(new { type = "findCallersRequest", body = new { requestId, path, version, position, projectPaths } });

    /// <summary>Returns the line that cancels a request.</summary>
    internal static string CancellationLine(ulong requestId) =>
        JsonSerializer.Serialize(new { type = "cancelRequestNotification", body = new { requestId } });

    private static string NameOf(JsonNode? caller)
    {
        Assert.NotNull(caller);
        Assert.Equal(["projectPath", "typeName", "methodName"], caller.AsObject().Select(property => property.Key));
        string projectPath = caller["projectPath"]!.GetValue<string>();
        Assert.True(Path.IsPathFullyQualified(projectPath), projectPath);
        return $"{Path.GetFileNameWithoutExtension(projectPath)}:{caller["typeName"]!.GetValue<string>()}.{caller["methodName"]!.GetValue<string>()}";
    }
}
