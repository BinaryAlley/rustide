using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests of a <see cref="HostSession"/> that is told of files that were changed on disk, in the words of the protocol
/// (DIAG-015, DIAG-044).
/// </summary>
public sealed class HostSessionChangedFilesTests
{
    private const string UseOfShelf = "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Shelf Stored { get; } = new();\n}\n";

    /// <summary>Covers DIAG-015 and SYNTAX-083: what is asked after the message is answered from the new text, and the frontend hears once that earlier answers may be different.</summary>
    [Fact]
    public async Task RunAsync_WhenAFileWasChanged_ShouldAnswerFromTheNewTextAndSayOnceThatMoreIsKnown()
    {
        // Arrange
        using SampleSolution solution = new();
        await using HostConversation host = new();
        await host.SendAsync(DiagnosticsSolution.OpenedLine(solution.UseDocumentPath, 1, UseOfShelf));
        await host.SendAsync(Line("openWorkspaceRequest", new { requestId = 1, solutionPath = solution.SolutionPath }));
        await host.ReceiveAllAsync("languageKnowledgeChangedNotification", "openWorkspaceResponse");
        await host.SendAsync(DiagnosticsSolution.RequestLine(2, solution.UseDocumentPath, 1));
        (IReadOnlyList<string> before, _) = await ReceiveAnswerAsync(host);
        string shelfPath = solution.PathOf("Models/Shelf.cs");
        await File.WriteAllTextAsync(shelfPath, "namespace Models;\n\npublic class Crate;\n", TestContext.Current.CancellationToken);

        // Act
        await host.SendAsync(ChangedLine(shelfPath));
        await host.SendAsync(DiagnosticsSolution.RequestLine(3, solution.UseDocumentPath, 1));
        (IReadOnlyList<string> after, int toldCount) = await ReceiveAnswerAsync(host);

        // Assert
        Assert.Empty(before);
        Assert.Equal(["CS0246"], after);
        if (toldCount == 0)
        {
            await host.ReceiveUntilAsync("languageKnowledgeChangedNotification");
            toldCount = 1;
        }
        await host.SendAsync(DiagnosticsSolution.RequestLine(4, solution.UseDocumentPath, 1));
        (_, int toldLaterCount) = await ReceiveAnswerAsync(host);
        Assert.Equal(1, toldCount + toldLaterCount);
    }

    /// <summary>Covers DIAG-044: a message that breaks the rules is ignored as a whole, the diagnostic output says so, and the session goes on.</summary>
    [Fact]
    public async Task RunAsync_WhenAMessageAboutChangedFilesIsInvalid_ShouldIgnoreItAndGoOn()
    {
        // Arrange
        string[] invalid =
        [
            ChangedLine([.. Enumerable.Range(0, 1_001).Select(number => $"C:/File{number}.cs")]),
            """{"type":"sourceFilesChangedNotification","body":{"paths":["C:/a.cs",null]}}""",
            """{"type":"sourceFilesChangedNotification","body":{"paths":[],"extra":1}}""",
            """{"type":"sourceFilesChangedNotification","body":{}}""",
        ];
        string[] valid =
        [
            ChangedLine(),
            ChangedLine("", "a.cs", "\0", new string('a', 100_000), "C:/a.cs", "C:/a.cs"),
            ChangedLine([.. Enumerable.Range(0, 1_000).Select(number => $"C:/File{number}.cs")]),
        ];

        // Act
        (IReadOnlyList<string> messageTypes, string complaints) = await RunAsync(invalid);
        (IReadOnlyList<string> typesOfValid, string complaintsAboutValid) = await RunAsync(valid);

        // Assert
        Assert.Equal(["hostReadyNotification", "diagnosticsResponse"], messageTypes);
        Assert.Equal(["hostReadyNotification", "diagnosticsResponse"], typesOfValid);
        Assert.Equal(invalid.Length, complaints.Split('\n').Count(line => line.StartsWith("Ignored a line", StringComparison.Ordinal)));
        Assert.Equal("", complaintsAboutValid);
    }

    /// <summary>Runs a session that gets <paramref name="lines"/> and then a request, and returns the types of what it wrote, and its diagnostic output.</summary>
    private static async Task<(IReadOnlyList<string> MessageTypes, string Complaints)> RunAsync(string[] lines)
    {
        HostOutput output = new();
        using StringWriter complaints = new();
        string input = string.Join("\n", [.. lines, DiagnosticsSolution.RequestLine(1, SampleCode.LoosePath, 1)]);
        await new HostSession(new StringReader(input), output.Writer, complaints).RunAsync();
        return ([.. output.MessageTypes], complaints.ToString());
    }

    /// <summary>Waits for the answer to the last request, and returns the ids of the errors, and how often the host said before that it knows more.</summary>
    private static async Task<(IReadOnlyList<string> Ids, int ToldCount)> ReceiveAnswerAsync(HostConversation host)
    {
        int toldCount = 0;
        while (true)
        {
            (string type, JsonNode body) = await host.ReceiveNextAsync();
            if (type == "languageKnowledgeChangedNotification")
            {
                toldCount++;
            }
            if (type == "diagnosticsResponse")
            {
                JsonNode? outcome = body["outcome"];
                Assert.NotNull(outcome);
                return ([.. DiagnosticsSolution.DiagnosticsOf(outcome).Where(each => each.Severity == "error").Select(each => each.Id)], toldCount);
            }
        }
    }

    private static string ChangedLine(params string[] paths) => Line("sourceFilesChangedNotification", new { paths });

    private static string Line(string type, object body) => JsonSerializer.Serialize(new { type, body });
}
