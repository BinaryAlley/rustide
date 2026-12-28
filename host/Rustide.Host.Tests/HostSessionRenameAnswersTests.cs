using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for how <see cref="HostSession"/> answers the requests of a rename: once each, only for the text it has, and only up to the limits
/// (RENAME-026 to RENAME-029). What is renamed is not looked at here.
/// </summary>
public sealed class HostSessionRenameAnswersTests(RenameSolution solution) : IClassFixture<RenameSolution>, IAsyncLifetime
{
    private const string Cancelled = """{"kind":"cancelled"}""";
    private const string Code = "class A { int count; int M() => count; }";

    private static readonly uint Position = (uint)Code.IndexOf("count", StringComparison.Ordinal);

    public ValueTask InitializeAsync() => new(solution.CloseAllAsync());

    public ValueTask DisposeAsync() => ValueTask.CompletedTask;

    /// <summary>Covers RENAME-027 and RENAME-029: a version the language host does not have, older or newer, is answered as cancelled.</summary>
    [Theory]
    [InlineData("the version before", -1)]
    [InlineData("a version that is still to come", 1)]
    public async Task RunAsync_WhenTheVersionForARenameIsAnother_ShouldAnswerCancelled(string testCase, int difference)
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, Code);
        ulong asked = difference < 0 ? version - 1 : version + 1;

        // Act
        JsonNode places = await solution.AskForPlacesAsync(solution.UsePath, asked, Position);
        JsonNode edits = await solution.AskForEditsAsync(solution.UsePath, asked, Position, "Zucchini");

        // Assert
        Assert.True(places.ToJsonString() == Cancelled, $"{testCase}: {places.ToJsonString()}");
        Assert.True(edits.ToJsonString() == Cancelled, $"{testCase}: {edits.ToJsonString()}");
    }

    /// <summary>Covers RENAME-027 and RENAME-029: a document that is not open, or no longer, is answered as cancelled.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentForARenameIsNotOpen_ShouldAnswerCancelled()
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, Code);
        await solution.CloseAsync(solution.UsePath);
        string missing = Path.ChangeExtension(solution.UsePath, ".missing.cs");

        // Act
        JsonNode[] outcomes =
        [
            await solution.AskForPlacesAsync(solution.UsePath, version, Position),
            await solution.AskForEditsAsync(solution.UsePath, version, Position, "Zucchini"),
            await solution.AskForPlacesAsync(missing, 1, 0),
            await solution.AskForEditsAsync(missing, 1, 0, "Zucchini"),
        ];

        // Assert
        Assert.All(outcomes, outcome => Assert.Equal(Cancelled, outcome.ToJsonString()));
    }

    /// <summary>
    /// Covers RENAME-027 and RENAME-029: a position outside the text or inside a character is answered as failed with a reason, and the host
    /// goes on. The text has 8 code units, of which those at 3 and 4 are one character.
    /// </summary>
    [Theory]
    [InlineData("behind the end", 9)]
    [InlineData("the largest position", uint.MaxValue)]
    [InlineData("inside a character", 4)]
    public async Task RunAsync_WhenThePositionForARenameIsWrong_ShouldAnswerFailedAndGoOn(string testCase, uint position)
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, "// 𝄞 a\n");

        // Act
        JsonNode places = await solution.AskForPlacesAsync(solution.UsePath, version, position);
        JsonNode edits = await solution.AskForEditsAsync(solution.UsePath, version, position, "Zucchini");
        JsonNode next = await solution.AskForPlacesAsync(solution.UsePath, version, 8);

        // Assert
        foreach (JsonNode outcome in new[] { places, edits })
        {
            Assert.True(RenameSolution.KindOf(outcome) == "failed", $"{testCase}: {outcome.ToJsonString()}");
            Assert.Equal(["kind", "message"], outcome.AsObject().Select(property => property.Key));
            Assert.False(string.IsNullOrWhiteSpace(outcome["message"]?.GetValue<string>()), testCase);
        }
        Assert.Equal("notRenamable", RenameSolution.KindOf(next));
    }

    /// <summary>Covers RENAME-027 and RENAME-029: more places than a rename may have are not told in part.</summary>
    [Fact]
    public async Task RunAsync_WhenThereAreTooManyPlaces_ShouldAnswerTooMany()
    {
        // Arrange
        string uses = string.Concat(Enumerable.Repeat("a++;", 100));
        string code = "class Use\n{\n    int a;\n" + string.Concat(Enumerable.Range(0, 1_000).Select(index => $"    void M{index}() {{ {uses} }}\n")) + "}\n";
        uint position = (uint)code.IndexOf("a;", StringComparison.Ordinal);
        ulong version = await solution.OpenAsync(solution.UsePath, code);

        // Act
        JsonNode places = await solution.AskForPlacesAsync(solution.UsePath, version, position);
        JsonNode edits = await solution.AskForEditsAsync(solution.UsePath, version, position, "b");

        // Assert
        Assert.Equal("""{"kind":"tooMany"}""", places.ToJsonString());
        Assert.Equal("""{"kind":"tooMany"}""", edits.ToJsonString());
    }

    /// <summary>Covers RENAME-026 to RENAME-029: a cancelled request is answered too, exactly once, and as cancelled unless it was already done.</summary>
    [Fact]
    public async Task RunAsync_WhenRequestsOfARenameAreCancelled_ShouldAnswerEachOnce()
    {
        // Arrange
        string[] lines =
        [
            DiagnosticsSolution.OpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            RenameSolution.PlacesLine(5, SampleCode.LoosePath, 1, 6),
            RenameSolution.EditsLine(6, SampleCode.LoosePath, 1, 6, "Zucchini"),
            """{"type":"cancelRequestNotification","body":{"requestId":5}}""",
            """{"type":"cancelRequestNotification","body":{"requestId":6}}""",
            """{"type":"cancelRequestNotification","body":{"requestId":5}}""",
            """{"type":"cancelRequestNotification","body":{"requestId":6}}""",
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "renamePlacesResponse", "renameResponse"], output.MessageTypes.Order(StringComparer.Ordinal));
        Dictionary<ulong, string?> endings = output.Lines.Select(HostOutput.ParseEnvelope).Where(message => message.Type != "hostReadyNotification")
            .ToDictionary(message => message.Body["requestId"]!.GetValue<ulong>(), message => RenameSolution.KindOf(message.Body["outcome"]!));
        Assert.Equal([5UL, 6UL], endings.Keys.Order());
        Assert.Contains(endings[5], new[] { "cancelled", "found" });
        Assert.Contains(endings[6], new[] { "cancelled", "renamed" });
    }

    /// <summary>
    /// Covers RENAME-026 to RENAME-029: requests that nobody cancelled are each answered once too, also when a newer one of the same document
    /// is there already, since only the frontend cancels.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenSeveralRequestsOfARenameComeTogether_ShouldAnswerEachOnce()
    {
        // Arrange
        ulong[] placesRequests = [2, 4, 6];
        ulong[] editsRequests = [3, 5, 7];
        string[] lines =
        [
            DiagnosticsSolution.OpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            .. placesRequests.Zip(editsRequests).SelectMany(pair => new[]
            {
                RenameSolution.PlacesLine(pair.First, SampleCode.LoosePath, 1, 6),
                RenameSolution.EditsLine(pair.Second, SampleCode.LoosePath, 1, 6, $"Zucchini{pair.Second}"),
            }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(placesRequests, AnsweredBy(output, "renamePlacesResponse"));
        Assert.Equal(editsRequests, AnsweredBy(output, "renameResponse"));
    }

    // Returns the numbers of the requests that messages of a type answer, in order.
    private static IEnumerable<ulong> AnsweredBy(HostOutput output, string messageType) => output.Lines.Select(HostOutput.ParseEnvelope)
        .Where(message => message.Type == messageType)
        .Select(message => message.Body["requestId"]!.GetValue<ulong>())
        .Order();
}
