using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running language host with a loaded solution, which is asked for the references of symbols in the words of the protocol
/// (FINDREF-024 to FINDREF-027). <c>App</c> references <c>Core</c>, and <c>Shared/Token.cs</c> belongs to both <c>App</c> and
/// <c>Linked</c>. Every message is checked for what the protocol says of all of them: see <see cref="ReferenceSearch"/>.
/// Deleted on dispose.
/// </summary>
public sealed class FindReferencesSolution : IAsyncLifetime
{
    private static readonly string TargetFramework = $"net{Environment.Version.Major}.0";

    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["Sample.slnx"] = """
            <Solution>
              <Project Path="Core/Core.csproj" />
              <Project Path="App/App.csproj" />
              <Project Path="Linked/Linked.csproj" />
            </Solution>
            """,
        ["Core/Core.csproj"] = Project(""),
        ["App/App.csproj"] = Project("""<ProjectReference Include="..\Core\Core.csproj" /><Compile Include="..\Shared\Token.cs" />"""),
        ["Linked/Linked.csproj"] = Project("""<Compile Include="..\Shared\Token.cs" />"""),
        ["Core/Barrel.cs"] = "namespace Core;\n\npublic class Barrel\n{\n    public Barrel Copy() => this;\n}\n",
        ["App/Market.cs"] = "using Core;\n\nnamespace App;\n\ninternal class Market\n{\n    Barrel _first;\n    void Swap(Barrel left, Barrel right) { }\n}\n",
        ["Core/Jar.cs"] = "namespace Core;\n\npublic class Jar;\n",
        ["App/Pantry.cs"] = "using Core;\n\nnamespace App;\n\ninternal class Pantry\n{\n    Jar _saved;\n}\n",
        ["Shared/Token.cs"] = "namespace Shared;\n\ninternal class Token;\n\ninternal class Holder\n{\n    Token _held;\n}\n",
    });

    private readonly Dictionary<string, string> _texts = [];
    private readonly HashSet<ulong> _finished = [];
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
        await new HostSession(new StringReader(RequestLine(1, UsePath, 1, 0)), output.Writer, TextWriter.Null).RunAsync();
        _isRequestKnown = output.MessageTypes.Contains(ReferenceSearch.ResponseType);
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
        Assert.True(_isRequestKnown, "the language host does not answer a findReferencesRequest");
        ulong version = NextNumber();
        await Host.SendAsync(DiagnosticsSolution.OpenedLine(path, version, text)).ConfigureAwait(false);
        _texts[path] = text;
        return version;
    }

    /// <summary>
    /// Asks for the references of the symbol at <paramref name="position"/>. <paramref name="behind"/> is sent together with the
    /// request, so that the host can read it while it works.
    /// </summary>
    internal async Task<ReferenceSearch> StartAsync(string path, ulong version, long position, string behind = "")
    {
        ReferenceSearch search = new(NextNumber(), _texts);
        await Host.SendAsync(RequestLine(search.RequestId, path, version, position) + behind).ConfigureAwait(false);
        return search;
    }

    /// <summary>Waits for the next batch or the response of <paramref name="search"/>, and returns whether it was a batch. It is not said to be taken.</summary>
    internal async Task<bool> ReceiveAsync(ReferenceSearch search)
    {
        while (true)
        {
            (string type, JsonNode body) = await Host.ReceiveNextAsync().ConfigureAwait(false);
            if (type is not (ReferenceSearch.BatchType or ReferenceSearch.ResponseType))
            {
                continue;
            }
            ulong? requestId = body["requestId"]?.GetValue<ulong>();
            Assert.False(requestId is not null && _finished.Contains(requestId.Value), $"a {type} came behind the response");
            search.Add(type, body);
            if (search.Outcome is not null)
            {
                _finished.Add(search.RequestId);
            }
            return search.Outcome is null;
        }
    }

    /// <summary>Tells the host that <paramref name="batchCount"/> batches of <paramref name="search"/> were taken.</summary>
    internal Task TakeAsync(ReferenceSearch search, uint batchCount) => Host.SendAsync(TakenLine(search.RequestId, batchCount));

    /// <summary>Receives the rest of <paramref name="search"/>, taking each batch as it comes.</summary>
    internal async Task<ReferenceSearch> FinishAsync(ReferenceSearch search)
    {
        while (await ReceiveAsync(search).ConfigureAwait(false))
        {
            await TakeAsync(search, 1).ConfigureAwait(false);
        }
        return search;
    }

    /// <summary>
    /// Asks the host for something else and waits for that answer. Fails when a batch or a response of a search comes before it,
    /// so it is for moments at which the host has nothing to send.
    /// </summary>
    internal async Task AssertNothingComesAsync()
    {
        ulong requestId = NextNumber();
        await Host.SendAsync(FormattingSolution.RequestLine(requestId, PathOf("App/Missing.cs"), 1, FormattingSolution.WholeDocument)).ConfigureAwait(false);
        string type;
        do
        {
            (type, _) = await Host.ReceiveNextAsync().ConfigureAwait(false);
            Assert.False(type is ReferenceSearch.BatchType or ReferenceSearch.ResponseType, $"a {type} came although the host had nothing to send");
        }
        while (type != "formatResponse");
    }

    /// <summary>Opens <paramref name="text"/> at <paramref name="path"/>, and finds the references of the symbol at <paramref name="position"/>.</summary>
    internal async Task<ReferenceSearch> FindAsync(string path, string text, int position)
    {
        ulong version = await OpenAsync(path, text).ConfigureAwait(false);
        return await FinishAsync(await StartAsync(path, version, position).ConfigureAwait(false)).ConfigureAwait(false);
    }

    /// <summary>Opens <paramref name="marked"/> as <c>App/Use.cs</c>, and finds the references of the symbol at its marked position.</summary>
    internal Task<ReferenceSearch> FindAsync(MarkedReferences marked) => FindAsync(UsePath, marked.Text, marked.Position);

    /// <summary>Opens a file as it is on disk, and finds the references of <paramref name="name"/>, which stands in <paramref name="declaration"/> there.</summary>
    internal Task<ReferenceSearch> FindOnDiskAsync(string relativePath, string declaration, string name)
    {
        string text = File.ReadAllText(PathOf(relativePath));
        return FindAsync(PathOf(relativePath), text, ClassifiedText.OffsetOf(text, declaration, name));
    }

    /// <summary>Returns the line that asks for references.</summary>
    internal static string RequestLine(ulong requestId, string path, ulong version, long position) =>
        JsonSerializer.Serialize(new { type = "findReferencesRequest", body = new { requestId, path, version, position } });

    /// <summary>Returns the line that says that batches were taken.</summary>
    internal static string TakenLine(ulong requestId, uint batchCount) =>
        JsonSerializer.Serialize(new { type = "referencesTakenNotification", body = new { requestId, batchCount } });

    /// <summary>Returns the line that cancels a request.</summary>
    internal static string CancellationLine(ulong requestId) =>
        JsonSerializer.Serialize(new { type = "cancelRequestNotification", body = new { requestId } });

    private static string Project(string items) => $"""
        <Project Sdk="Microsoft.NET.Sdk">
          <PropertyGroup><TargetFramework>{TargetFramework}</TargetFramework></PropertyGroup>
          <ItemGroup>{items}</ItemGroup>
        </Project>
        """;
}
