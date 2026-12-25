using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for the two flags of a request for colors, which say whether regular expressions and JSON are colored (SYNTAX-091 and
/// SYNTAX-092), in the words of the protocol.
/// </summary>
public sealed class HostSessionColoringSettingsTests
{
    // Every string but the first two is colored on its own account: by the comment above it, by what takes it, or by its look.
    private const string Text = """"
        class Use
        {
            string plain = "x\"y\"";
            string plainVerbatim = @"xyz";
            // lang=regex
            string pattern = @"^a\d$";
            object given = new System.Text.RegularExpressions.Regex("^b$");
            // lang=json
            string data = "{\"c\": [1]}";
            string looks = "{\"d\": null}";
        }

        namespace System.Text.RegularExpressions
        {
            class Regex { public Regex(string pattern) { } }
        }
        """";

    /// <summary>Covers SYNTAX-091 and SYNTAX-092: each flag switches its own strings, in any combination.</summary>
    [Theory]
    [InlineData(true, true)]
    [InlineData(true, false)]
    [InlineData(false, true)]
    [InlineData(false, false)]
    public async Task RunAsync_WhenAskedWithFlags_ShouldColorOnlyWhatTheyAllow(bool colorizeRegularExpressions, bool colorizeJson)
    {
        // Act
        IReadOnlyList<ColoredPiece> pieces = await ColorsAsync(colorizeRegularExpressions, colorizeJson);

        // Assert
        string[] regexPieces = [.. pieces.Where(piece => piece.Classification.StartsWith("regex.", StringComparison.Ordinal)).Select(piece => piece.Text)];
        string[] jsonNames = [.. pieces.Where(piece => piece.Classification == "json.property-name").Select(piece => piece.Text)];
        Assert.Equal(colorizeRegularExpressions ? ["^", "\\d", "$", "^", "$"] : [], regexPieces);
        Assert.Equal(colorizeJson ? ["\\\"c\\\"", "\\\"d\\\""] : [], jsonNames);
        Assert.Equal(colorizeJson, pieces.Any(piece => piece is { Text: "null", Classification: "keyword" }));
        Assert.Equal(colorizeJson, pieces.Any(piece => piece is { Text: "1", Classification: "number" }));
    }

    /// <summary>Covers SYNTAX-022 and SYNTAX-091: with both flags off, every string has the colors of a string that is nothing else, its escapes too.</summary>
    [Fact]
    public async Task RunAsync_WhenBothFlagsAreOff_ShouldColorTheStringsLikeAnyOther()
    {
        // Act
        IReadOnlyList<ColoredPiece> pieces = await ColorsAsync(false, false);

        // Assert
        string ordinary = ClassificationOf(pieces, "x");
        string verbatim = ClassificationOf(pieces, "xyz");
        string escape = pieces.First(piece => piece.Text == "\\\"").Classification;
        Assert.Equal(verbatim, ClassificationOf(pieces, "^a\\d$"));
        Assert.Equal(ordinary, ClassificationOf(pieces, "^b$"));
        Assert.Equal(ordinary, ClassificationOf(pieces, ": [1]}"));
        Assert.Equal(ordinary, ClassificationOf(pieces, ": null}"));
        Assert.NotEqual(ordinary, escape);
        Assert.Equal(6, pieces.Count(piece => piece.Text == "\\\"" && piece.Classification == escape));
    }

    // Returns the classification of the one piece that holds `text`.
    private static string ClassificationOf(IReadOnlyList<ColoredPiece> pieces, string text)
    {
        ColoredPiece? holder = pieces.FirstOrDefault(piece => piece.Text.Trim('@', '"') == text);
        Assert.True(holder is not null, $"no piece is `{text}`: {string.Join(", ", pieces)}");
        return holder.Classification;
    }

    // Asks for the colors of all of Text in a session of its own.
    private static async Task<IReadOnlyList<ColoredPiece>> ColorsAsync(bool colorizeRegularExpressions, bool colorizeJson)
    {
        string request = JsonSerializer.Serialize(new
        {
            type = "classifyRequest",
            body = new { requestId = 3UL, path = SampleCode.LoosePath, version = 1UL, start = 0u, end = (uint)Text.Length, colorizeRegularExpressions, colorizeJson },
        });
        HostOutput output = new();
        string input = UnnecessaryCodeSolution.OpenedLine(SampleCode.LoosePath, 1, Text) + "\n" + request;
        await new HostSession(new StringReader(input), output.Writer, TextWriter.Null).RunAsync();
        Assert.Contains("classifyResponse", output.MessageTypes);
        JsonNode? ranges = HostOutput.ParseEnvelope(output.Lines.Single(line => line.Contains("classifyResponse", StringComparison.Ordinal))).Body["outcome"]?["ranges"];
        Assert.NotNull(ranges);
        return [.. ranges.AsArray().Select(range => new ColoredPiece(
            Text.Substring(range!["start"]!.GetValue<int>(), range["length"]!.GetValue<int>()),
            range["classification"]!.GetValue<string>()))];
    }

    private sealed record ColoredPiece(string Text, string Classification);
}
