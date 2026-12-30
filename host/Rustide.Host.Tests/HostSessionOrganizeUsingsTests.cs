using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>Tests for how <see cref="HostSession"/> answers a request to organize using directives in a loaded solution (USINGS-040 to USINGS-042).</summary>
public sealed class HostSessionOrganizeUsingsTests(FormattingSolution solution) : IClassFixture<FormattingSolution>
{
    private const string Text = "using System.Text;\nusing Models;\nusing System;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Shelf? Stored { get; }\n}\n";

    /// <summary>Covers USINGS-010 and USINGS-041: the text of the open document counts, not the one of the file.</summary>
    [Fact]
    public async Task RunAsync_WhenADocumentOfAProjectIsOrganized_ShouldRemoveWhatItDoesNotNeed()
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, Text);

        // Act
        JsonNode outcome = await AskAsync(solution.UsePath, version, "removeAndSort");

        // Assert
        Assert.Equal(["kind", "edits", "removedCount", "leftUndone"], outcome.AsObject().Select(property => property.Key));
        Assert.Equal(2, outcome["removedCount"]?.GetValue<int>());
        Assert.Empty(outcome["leftUndone"]!.AsArray());
        string edited = Text;
        foreach (JsonNode? edit in outcome["edits"]!.AsArray().Reverse())
        {
            edited = edited[..edit!["start"]!.GetValue<int>()] + edit["text"]!.GetValue<string>() + edited[edit["end"]!.GetValue<int>()..];
        }
        Assert.Equal(Text.Replace("using System.Text;\n", "", StringComparison.Ordinal).Replace("using System;\n", "", StringComparison.Ordinal), edited);
    }

    /// <summary>Covers USINGS-012: a file that no loaded project has is only sorted.</summary>
    [Fact]
    public async Task RunAsync_WhenADocumentIsInNoProject_ShouldSayIt()
    {
        // Arrange
        string path = solution.PathOf("Alone.cs");
        ulong version = await solution.OpenAsync(path, Text);

        // Act
        JsonNode outcome = await AskAsync(path, version, "removeAndSort");

        // Assert
        Assert.Equal("""["noProject"]""", outcome["leftUndone"]?.ToJsonString());
        Assert.NotEmpty(outcome["edits"]!.AsArray());
    }

    /// <summary>Covers USINGS-041: another version, and a document that is not open.</summary>
    [Fact]
    public async Task RunAsync_WhenTheHostDoesNotHaveTheText_ShouldAnswerCancelled()
    {
        // Arrange
        string path = solution.PathOf("Versions.cs");
        ulong version = await solution.OpenAsync(path, Text);

        // Act
        JsonNode[] outcomes = [await AskAsync(path, version + 1_000, "sort"), await AskAsync(solution.PathOf("Closed.cs"), version, "sort")];

        // Assert
        Assert.All(outcomes, outcome => Assert.Equal("""{"kind":"cancelled"}""", outcome.ToJsonString()));
    }

    /// <summary>Covers USINGS-029 and USINGS-041.</summary>
    [Fact]
    public async Task RunAsync_WhenADirectiveIsBroken_ShouldAnswerFailed()
    {
        // Arrange
        string path = solution.PathOf("Broken.cs");
        ulong version = await solution.OpenAsync(path, "using B\nusing A;\n");

        // Act
        JsonNode outcome = await AskAsync(path, version, "sort");

        // Assert
        Assert.Equal("failed", outcome["kind"]?.GetValue<string>());
        Assert.False(string.IsNullOrWhiteSpace(outcome["message"]?.GetValue<string>()));
    }

    private async Task<JsonNode> AskAsync(string path, ulong version, string action)
    {
        ulong requestId = solution.NextNumber();
        await solution.Host.SendAsync(JsonSerializer.Serialize(new
        {
            type = "organizeUsingsRequest",
            body = new { requestId, path, version, action, systemFirst = true, separateGroups = false },
        }));
        JsonNode body = await solution.Host.ReceiveUntilAsync("organizeUsingsResponse");
        Assert.Equal(requestId, body["requestId"]?.GetValue<ulong>());
        return body["outcome"]!;
    }
}
