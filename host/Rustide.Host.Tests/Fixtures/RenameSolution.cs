using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running language host with a loaded solution, which is asked for the places and the edits of a rename in the words of the protocol
/// (RENAME-026 to RENAME-031). <c>App</c> references <c>Models</c>, whose <c>Basket</c> it uses in files that are not open. <c>First</c> and
/// <c>Second</c> both compile <c>First/Shared.cs</c>, and each has a <c>Basket</c> of its own. Deleted on dispose.
/// </summary>
public sealed class RenameSolution : IAsyncLifetime
{
    /// <summary>The file that declares <c>Models.Basket</c>, with its places marked.</summary>
    internal static readonly MarkedRename Basket = MarkedRename.Parse(
        "namespace Models;\n\npublic class «Basket»\n{\n    public «Basket»()\n    {\n    }\n\n    public int Count { get; set; }\n\n    public «Basket» Next => new «Basket»();\n}\n");

    /// <summary>
    /// A file of <c>App</c> that uses <c>Models.Basket</c>, with a signature, line ends of two characters, and characters of two units. It names
    /// the namespace, because a <c>Basket</c> that a test declares in <c>App</c> or in no namespace comes before the one of <c>using Models;</c>.
    /// </summary>
    internal static readonly MarkedRename Windows = MarkedRename.Parse(
        "using Models;\r\n\r\nnamespace App;\r\n\r\ninternal static class Windows\r\n{\r\n    public const string Sign = \"é𝄞\"; public static Models.«Basket» Make() => new Models.«Basket» { Count = 1 };\r\n}\r\n");

    /// <summary>A file that two projects compile.</summary>
    internal static readonly MarkedRename Shared = MarkedRename.Parse(
        "internal class «Com$mon»\n{\n    public Basket Held;\n    public static «Common» Make() => new «Common»();\n}\n");

    /// <summary>A file of each of the two projects that uses the class of <see cref="Shared"/>.</summary>
    internal static readonly MarkedRename UseOfShared = MarkedRename.Parse("internal class UseOfShared\n{\n    public «Common» Held;\n}\n");

    private static readonly string TargetFramework = $"net{Environment.Version.Major}.0";

    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["Sample.slnx"] = """
            <Solution>
              <Project Path="Models/Models.csproj" />
              <Project Path="App/App.csproj" />
              <Project Path="First/First.csproj" />
              <Project Path="Second/Second.csproj" />
            </Solution>
            """,
        ["Models/Basket.cs"] = Basket.Text,
        ["App/Windows.cs"] = "\uFEFF" + Windows.Text,
        ["App/Other.cs"] = "namespace App;\n\ninternal sealed class Other;\n",
        ["First/First.csproj"] = Project(""),
        ["First/Shared.cs"] = Shared.Text,
        ["First/Basket.cs"] = "internal class Basket;\n",
        ["First/Use.cs"] = UseOfShared.Text,
        ["Second/Second.csproj"] = Project("<Compile Include=\"..\\First\\Shared.cs\" Link=\"Shared.cs\" />"),
        ["Second/Basket.cs"] = "internal class Basket;\n",
        ["Second/Use.cs"] = UseOfShared.Text,
    });

    private readonly HashSet<string> _openPaths = [];
    private ulong _lastNumber;
    private bool _areRequestsKnown;

    /// <summary>The conversation with the language host.</summary>
    internal HostConversation Host { get; } = new();

    /// <summary>The folder of the solution.</summary>
    internal string Folder => _solution.SolutionFolder;

    /// <summary>The path of <c>App/Use.cs</c>, in which the tests write the code they ask about.</summary>
    internal string UsePath => _solution.UseDocumentPath;

    /// <summary>The path of <c>App/Other.cs</c>, another document of the same project.</summary>
    internal string OtherPath => PathOf("App/Other.cs");

    public async ValueTask InitializeAsync()
    {
        // A host that does not know the requests says nothing, and a test would wait for the answer. A session whose input ends at once tells it.
        HostOutput output = new();
        string lines = PlacesLine(1, UsePath, 1, 0) + "\n" + EditsLine(2, UsePath, 1, 0, "Hamper");
        await new HostSession(new StringReader(lines), output.Writer, TextWriter.Null).RunAsync();
        _areRequestsKnown = output.MessageTypes.Contains("renamePlacesResponse") && output.MessageTypes.Contains("renameResponse");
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

    /// <summary>Returns the path of a file of the solution.</summary>
    internal string PathOf(string relativePath) => _solution.PathOf(relativePath);

    /// <summary>Returns a number that was not used before, for a request or for a version.</summary>
    internal ulong NextNumber() => Interlocked.Increment(ref _lastNumber);

    /// <summary>Fails at once, instead of waiting for an answer that never comes, when the host does not know the requests.</summary>
    internal void AssertRequestsAreKnown() => Assert.True(_areRequestsKnown, "the language host does not answer a renamePlacesRequest and a renameRequest");

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, and returns its version.</summary>
    internal async Task<ulong> OpenAsync(string path, string text)
    {
        ulong version = NextNumber();
        _openPaths.Add(path);
        await Host.SendAsync(DiagnosticsSolution.OpenedLine(path, version, text)).ConfigureAwait(false);
        return version;
    }

    /// <summary>Closes the document at <paramref name="path"/> without saving it.</summary>
    internal async Task CloseAsync(string path)
    {
        _openPaths.Remove(path);
        await Host.SendAsync(JsonSerializer.Serialize(new { type = "documentClosedNotification", body = new { path } })).ConfigureAwait(false);
    }

    /// <summary>Closes every open document, so that a test starts with the solution as it is on disk.</summary>
    internal async Task CloseAllAsync()
    {
        foreach (string path in _openPaths.ToArray())
        {
            await CloseAsync(path).ConfigureAwait(false);
        }
    }

    /// <summary>Writes a file as another program does, and tells the host.</summary>
    internal async Task WriteAsync(string path, string text, Encoding encoding)
    {
        await File.WriteAllTextAsync(path, text, encoding, TestContext.Current.CancellationToken).ConfigureAwait(false);
        await Host.SendAsync(JsonSerializer.Serialize(new { type = "sourceFilesChangedNotification", body = new { paths = new[] { path } } })).ConfigureAwait(false);
    }

    /// <summary>Asks what a rename at a place would change, and returns the outcome.</summary>
    internal async Task<JsonNode> AskForPlacesAsync(string path, ulong version, uint position, bool overloads = false, bool comments = false, bool strings = false)
    {
        AssertRequestsAreKnown();
        ulong requestId = NextNumber();
        await Host.SendAsync(PlacesLine(requestId, path, version, position, overloads, comments, strings)).ConfigureAwait(false);
        return await ReceiveOutcomeAsync("renamePlacesResponse", requestId).ConfigureAwait(false);
    }

    /// <summary>Asks for the edits of a rename, and returns the outcome.</summary>
    internal async Task<JsonNode> AskForEditsAsync(string path, ulong version, uint position, string newName, bool overloads = false, bool comments = false, bool strings = false)
    {
        AssertRequestsAreKnown();
        ulong requestId = NextNumber();
        await Host.SendAsync(EditsLine(requestId, path, version, position, newName, overloads, comments, strings)).ConfigureAwait(false);
        return await ReceiveOutcomeAsync("renameResponse", requestId).ConfigureAwait(false);
    }

    /// <summary>Returns the name of how a request ended.</summary>
    internal static string? KindOf(JsonNode outcome) => outcome["kind"]?.GetValue<string>();

    /// <summary>Returns the files with places in <paramref name="outcome"/> by their paths, failing when it is not a found one with the fields and the order of the protocol.</summary>
    internal static IReadOnlyDictionary<string, JsonNode> FoundFilesOf(JsonNode outcome)
    {
        Assert.True(KindOf(outcome) == "found", $"the outcome is {outcome.ToJsonString()}");
        Assert.Equal(["kind", "name", "start", "end", "overloads", "typeFile", "files"], outcome.AsObject().Select(property => property.Key));
        return FilesOf(outcome, "places");
    }

    /// <summary>Returns the files with edits in <paramref name="outcome"/> by their paths, failing when it is not a renamed one with the fields and the order of the protocol.</summary>
    internal static IReadOnlyDictionary<string, JsonNode> RenamedFilesOf(JsonNode outcome)
    {
        Assert.True(KindOf(outcome) == "renamed", $"the outcome is {outcome.ToJsonString()}");
        Assert.Equal(["kind", "files", "conflicts", "hasMoreConflicts"], outcome.AsObject().Select(property => property.Key));
        return FilesOf(outcome, "edits");
    }

    /// <summary>Returns the places of a file of a found outcome.</summary>
    internal static IReadOnlyList<RenamedPlace> PlacesOf(JsonNode file) =>
        [.. file["places"]!.AsArray().Select(place => new RenamedPlace(place!["start"]!.GetValue<uint>(), place["end"]!.GetValue<uint>(), place["kind"]!.GetValue<string>()))];

    /// <summary>Returns the conflicts of a renamed outcome: the path and the place of each.</summary>
    internal static IReadOnlyList<(string Path, RenamedPlace Place)> ConflictsOf(JsonNode outcome)
    {
        RenamedFilesOf(outcome);
        List<(string Path, RenamedPlace Place)> conflicts = [];
        foreach (JsonNode? conflict in outcome["conflicts"]!.AsArray())
        {
            Assert.Equal(["path", "start", "end"], conflict!.AsObject().Select(property => property.Key));
            conflicts.Add((conflict["path"]!.GetValue<string>(), new RenamedPlace(conflict["start"]!.GetValue<uint>(), conflict["end"]!.GetValue<uint>(), "code")));
        }
        return conflicts;
    }

    /// <summary>Fails unless <paramref name="file"/> says that it is about version <paramref name="version"/> of an open document.</summary>
    internal static void AssertIsOpen(JsonNode file, ulong version)
    {
        Assert.Equal(version, file["version"]?.GetValue<ulong>());
        Assert.Null(file["textHash"]);
    }

    /// <summary>Fails unless <paramref name="file"/> says that it is about <paramref name="text"/> in a file that is not open.</summary>
    internal static void AssertIsClosed(JsonNode file, string text)
    {
        Assert.Null(file["version"]);
        Assert.Equal(Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(text))), file["textHash"]?.GetValue<string>());
    }

    /// <summary>
    /// Fails unless the places of a file are those marked in <paramref name="code"/>, and its edits are one for each of them, inside it, and
    /// make <paramref name="expected"/> of the text (RENAME-027, RENAME-029 and RENAME-031).
    /// </summary>
    internal static void AssertRenames(string testCase, MarkedRename code, JsonNode found, JsonNode renamed, string expected)
    {
        IReadOnlyList<RenamedPlace> places = PlacesOf(found);
        string described = code.Describe(places);
        Assert.True(described == code.Describe(code.Places), $"{testCase}: the places are\n{described}");
        string made = OfferedActions.Apply(code.Text, renamed["edits"]!);
        Assert.True(made == expected, $"{testCase}: the text is\n{made}");
        JsonArray edits = renamed["edits"]!.AsArray();
        Assert.True(edits.Count == places.Count, $"{testCase}: {places.Count} places, and the edits {edits.ToJsonString()}");
        Assert.All(edits.Zip(places), pair => Assert.True(
            pair.Second.Start <= pair.First!["start"]!.GetValue<uint>() && pair.First["end"]!.GetValue<uint>() <= pair.Second.End,
            $"{testCase}: {pair.First.ToJsonString()} is not in {pair.Second}"));
    }

    /// <summary>Returns the line that asks for the places of a rename.</summary>
    internal static string PlacesLine(ulong requestId, string path, ulong version, uint position, bool overloads = false, bool comments = false, bool strings = false) =>
        JsonSerializer.Serialize(new
        {
            type = "renamePlacesRequest",
            body = new { requestId, path, version, position, includeOverloads = overloads, includeComments = comments, includeStrings = strings },
        });

    /// <summary>Returns the line that asks for the edits of a rename.</summary>
    internal static string EditsLine(ulong requestId, string path, ulong version, uint position, string newName, bool overloads = false, bool comments = false, bool strings = false) =>
        JsonSerializer.Serialize(new
        {
            type = "renameRequest",
            body = new { requestId, path, version, position, includeOverloads = overloads, includeComments = comments, includeStrings = strings, newName },
        });

    // Waits for the next answer of a type, which must be the one to the request, and returns its outcome.
    private async Task<JsonNode> ReceiveOutcomeAsync(string messageType, ulong requestId)
    {
        JsonNode body = await Host.ReceiveUntilAsync(messageType).ConfigureAwait(false);
        Assert.Equal(["requestId", "outcome"], body.AsObject().Select(property => property.Key));
        Assert.Equal(requestId, body["requestId"]?.GetValue<ulong>());
        JsonNode? outcome = body["outcome"];
        Assert.NotNull(outcome);
        return outcome;
    }

    private static Dictionary<string, JsonNode> FilesOf(JsonNode outcome, string content)
    {
        Dictionary<string, JsonNode> files = [];
        foreach (JsonNode? file in outcome["files"]!.AsArray())
        {
            Assert.Equal(["path", "version", "textHash", content], file!.AsObject().Select(property => property.Key));
            Assert.True(files.TryAdd(file["path"]!.GetValue<string>(), file), $"{file["path"]} comes twice");
            JsonArray items = file[content]!.AsArray();
            Assert.NotEmpty(items);
            uint position = 0;
            foreach (JsonNode? item in items)
            {
                Assert.Equal(["start", "end", content == "places" ? "kind" : "text"], item!.AsObject().Select(property => property.Key));
                Assert.True(position <= item["start"]!.GetValue<uint>() && item["start"]!.GetValue<uint>() <= item["end"]!.GetValue<uint>(), $"out of order: {items.ToJsonString()}");
                position = item["end"]!.GetValue<uint>();
            }
        }
        return files;
    }

    private static string Project(string items) => $"""
        <Project Sdk="Microsoft.NET.Sdk">
          <PropertyGroup><TargetFramework>{TargetFramework}</TargetFramework></PropertyGroup>
          <ItemGroup>{items}</ItemGroup>
        </Project>
        """;
}
