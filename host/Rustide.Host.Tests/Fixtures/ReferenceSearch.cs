using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// What a language host has told of one search for references. Each message is checked as it comes for what the protocol says
/// of every one (FINDREF-025 to FINDREF-027): its fields, that a definition is told once and before its places, that numbers
/// count from 0, how much a batch holds, and that the code of a place is its line with the name marked in it.
/// </summary>
internal sealed class ReferenceSearch
{
    /// <summary>The type of a batch.</summary>
    public const string BatchType = "referencesFoundNotification";

    /// <summary>The type of the answer.</summary>
    public const string ResponseType = "findReferencesResponse";

    /// <summary>The most places of a batch.</summary>
    public const int MaximumBatchPlaceCount = 200;

    /// <summary>The most code units of a line that is told whole.</summary>
    public const int MaximumCodeLength = 1_000;

    private static readonly string[] Icons =
    [
        "namespace", "class", "structure", "interface", "enum", "delegate", "constant", "field", "event", "property", "method",
        "extensionMethod", "localOrParameter", "keyword", "snippet", "enumMember", "other",
    ];

    private readonly Dictionary<string, string> _texts;
    private readonly Dictionary<string, string[]> _lines = [];

    /// <summary>Starts to follow the search <paramref name="requestId"/>. A file that is not in <paramref name="openTexts"/> is read from disk.</summary>
    public ReferenceSearch(ulong requestId, IReadOnlyDictionary<string, string> openTexts)
    {
        RequestId = requestId;
        _texts = new Dictionary<string, string>(openTexts);
    }

    public ulong RequestId { get; }

    /// <summary>The definitions, in the order in which they were told.</summary>
    public List<FoundDefinition> Definitions { get; } = [];

    /// <summary>The places, in the order in which they were told.</summary>
    public List<FoundPlace> Places { get; } = [];

    /// <summary>How many batches came.</summary>
    public int BatchCount { get; private set; }

    /// <summary>How the search ended, or <see langword="null"/> until then.</summary>
    public JsonNode? Outcome { get; private set; }

    /// <summary>The short name of the symbol, failing when the search was not completed.</summary>
    public string Symbol => Completed()["symbol"]!.GetValue<string>();

    /// <summary>Whether there are more places than were told, failing when the search was not completed.</summary>
    public bool HasMore => Completed()["hasMore"]!.GetValue<bool>();

    /// <summary>Takes in the message of the type <paramref name="type"/> with the body <paramref name="body"/>.</summary>
    public void Add(string type, JsonNode body)
    {
        Assert.Equal(RequestId, body["requestId"]?.GetValue<ulong>());
        if (type == ResponseType)
        {
            AssertFields(["requestId", "outcome"], body);
            Outcome = body["outcome"];
            Assert.NotNull(Outcome);
            return;
        }

        AssertFields(["requestId", "definitions", "places"], body);
        BatchCount++;
        foreach (JsonNode? definition in body["definitions"]!.AsArray())
        {
            Definitions.Add(DefinitionOf(definition!));
            Assert.Equal((uint)Definitions.Count - 1, Definitions[^1].Number);
        }
        JsonArray places = body["places"]!.AsArray();
        Assert.True(places.Count <= MaximumBatchPlaceCount, $"a batch has {places.Count} places");
        Places.AddRange(places.Select(place => PlaceOf(place!)));
    }

    /// <summary>Returns the definition that <paramref name="place"/> belongs to.</summary>
    public FoundDefinition DefinitionOf(FoundPlace place) => Definitions[(int)place.Definition];

    /// <summary>Returns the places in the file at <paramref name="path"/>, one on each line in the order of the text, for comparing and for reading a failure.</summary>
    public string DescribePlacesIn(string path) => Describe(Places.Where(place => place.Path == path).Select(place => new MarkedPlace(place.Line, place.StartColumn, place.EndColumn, place.Kind)));

    /// <summary>Returns <paramref name="places"/>, one on each line in the order of the text.</summary>
    public static string Describe(IEnumerable<MarkedPlace> places) =>
        string.Join("\n", places.OrderBy(place => place.Line).ThenBy(place => place.StartColumn).Select(place => $"{place.Line}:{place.StartColumn}-{place.EndColumn} {place.Kind}"));

    private static void AssertFields(string[] expected, JsonNode node) => Assert.Equal(expected, node.AsObject().Select(property => property.Key));

    private JsonNode Completed()
    {
        Assert.NotNull(Outcome);
        Assert.True(Outcome["kind"]?.GetValue<string>() == "completed", $"the outcome is {Outcome.ToJsonString()}");
        AssertFields(["kind", "symbol", "hasMore"], Outcome);
        return Outcome;
    }

    private static FoundDefinition DefinitionOf(JsonNode node)
    {
        AssertFields(["number", "code", "icon", "path", "line", "column"], node);
        FoundDefinition definition = new(
            node["number"]!.GetValue<uint>(),
            PartsOf(node["code"]!),
            node["icon"]!.GetValue<string>(),
            node["path"]?.GetValue<string>(),
            node["line"]?.GetValue<uint>(),
            node["column"]?.GetValue<uint>());
        Assert.Contains(definition.Icon, Icons);
        Assert.False(string.IsNullOrWhiteSpace(definition.Code), "a definition has no code");
        bool isInSource = definition.Path is not null;
        Assert.True(isInSource == definition.Line is not null && isInSource == definition.Column is not null, $"{definition} has a part of a place");
        return definition;
    }

    private FoundPlace PlaceOf(JsonNode node)
    {
        AssertFields(["definition", "project", "path", "startLine", "startColumn", "endLine", "endColumn", "kind", "code", "codeStart", "codeEnd"], node);
        FoundPlace place = new(
            node["definition"]!.GetValue<uint>(),
            node["project"]!.GetValue<string>(),
            node["path"]!.GetValue<string>(),
            node["startLine"]!.GetValue<uint>(),
            node["startColumn"]!.GetValue<uint>(),
            node["endColumn"]!.GetValue<uint>(),
            node["kind"]!.GetValue<string>(),
            PartsOf(node["code"]!),
            node["codeStart"]!.GetValue<uint>(),
            node["codeEnd"]!.GetValue<uint>());
        Assert.True(place.Definition < Definitions.Count, $"the definition of {place} was not told");
        Assert.Contains(place.Kind, new[] { "read", "write", "readWrite", "constructor", "name", "other" });
        Assert.Equal(place.Line, node["endLine"]!.GetValue<uint>());

        string line = LineOf(place.Path, place.Line);
        string name = line[((int)place.StartColumn - 1)..((int)place.EndColumn - 1)];
        string trimmed = line.TrimStart();
        string code = place.Code;
        if (trimmed.Length <= MaximumCodeLength)
        {
            Assert.Equal(trimmed, code);
            Assert.Equal((int)place.StartColumn - 1 - (line.Length - trimmed.Length), (int)place.CodeStart);
        }
        else
        {
            Assert.Equal(MaximumCodeLength, code.Length);
            Assert.Contains(code, line, StringComparison.Ordinal);
        }
        Assert.True(place.CodeStart < place.CodeEnd && place.CodeEnd <= code.Length, $"the mark of {place} is outside its code");
        Assert.Equal(name, code[(int)place.CodeStart..(int)place.CodeEnd]);
        return place;
    }

    private static IReadOnlyList<FoundPart> PartsOf(JsonNode parts) =>
    [
        .. parts.AsArray().Select(part =>
        {
            AssertFields(["text", "classification"], part!);
            return new FoundPart(part!["text"]!.GetValue<string>(), part["classification"]?.GetValue<string>());
        }),
    ];

    private string LineOf(string path, uint line)
    {
        if (!_lines.TryGetValue(path, out string[]? lines))
        {
            string text = _texts.TryGetValue(path, out string? open) ? open : File.ReadAllText(path);
            lines = text.Split(["\r\n", "\n"], StringSplitOptions.None);
            _lines[path] = lines;
        }
        return lines[(int)line - 1];
    }
}

/// <summary>A part of a line of code, as it is on the wire.</summary>
/// <param name="Text">Its text.</param>
/// <param name="Classification">The shared name of its color, or <see langword="null"/>.</param>
internal sealed record FoundPart(string Text, string? Classification);

/// <summary>A definition of a search for references, as it is on the wire.</summary>
internal sealed record FoundDefinition(uint Number, IReadOnlyList<FoundPart> Parts, string Icon, string? Path, uint? Line, uint? Column)
{
    /// <summary>Its code, as a person reads it.</summary>
    public string Code => string.Concat(Parts.Select(part => part.Text));
}

/// <summary>A place of a search for references, as it is on the wire. It begins and ends on the same line.</summary>
internal sealed record FoundPlace(
    uint Definition,
    string Project,
    string Path,
    uint Line,
    uint StartColumn,
    uint EndColumn,
    string Kind,
    IReadOnlyList<FoundPart> Parts,
    uint CodeStart,
    uint CodeEnd)
{
    /// <summary>Its line of code, as a person reads it.</summary>
    public string Code => string.Concat(Parts.Select(part => part.Text));
}
