using System.Text;
using System.Text.Json.Nodes;
using Rustide.Host.Protocol;
using Rustide.Host.Testing;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for the messages about collectors at the limits of the protocol and out of turn: TESTEXP-100 of specs/test/test-explorer.md. The JSON is that of
/// the tests of the Rust crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class CollectorMessageLimitsTests
{
    private const string WellFormed =
        """{"type":"useTestCollectorsNotification","body":{"requestId":3,"collectors":[{"name":"Counter","inProcessTypeName":"Counting.InProcess","""
        + "\"assemblyPath\":\"C:/tools/counting.dll\",\"dotnetFrameworkAssemblyPath\":null,\"settings\":[{\"name\":\"Format\",\"value\":\"json\"}],"
        + "\"filesFolder\":\"C:/files\",\"keptFolder\":\"C:/kept\",\"keptAssemblyNames\":[\"Shop.Core\"]}]}}";

    private const string RunRequest =
        """{"type":"runTestsRequest","body":{"requestId":4,"solutionPath":"C:/this-solution-does-not-exist/Shop.slnx","configuration":null,"platform":null,"projects":null}}""";

    /// <summary>TESTEXP-100: a message without one of its fields, or with a value that the field cannot have, is refused.</summary>
    [Theory]
    [InlineData("", "requestId")]
    [InlineData("", "collectors")]
    [InlineData("collector", "name")]
    [InlineData("collector", "inProcessTypeName")]
    [InlineData("collector", "assemblyPath")]
    [InlineData("collector", "settings")]
    [InlineData("collector", "filesFolder")]
    [InlineData("collector", "keptFolder")]
    [InlineData("collector", "keptAssemblyNames")]
    [InlineData("setting", "name")]
    [InlineData("setting", "value")]
    public void DecodeMessageToHost_WhenAFieldIsMissingOrHasAWrongType_ShouldRefuseTheMessage(string owner, string field)
    {
        // Arrange
        MessageCodec.DecodeMessageToHost(WellFormed);
        List<string> lines = [Changed(owner, fields => fields.Remove(field)), Changed(owner, fields => fields[field] = null)];
        foreach (string value in (string[])["true", "1.5", "{\"a\":1}", "[1.5]", "[null]"])
        {
            lines.Add(Changed(owner, fields => fields[field] = JsonNode.Parse(value)));
        }

        foreach (string line in lines)
        {
            // Act
            Exception? exception = Record.Exception(() => MessageCodec.DecodeMessageToHost(line));

            // Assert
            Assert.True(exception is InvalidMessageException, $"{line}: {exception?.GetType().Name ?? "read"}");
        }
    }

    /// <summary>TESTEXP-100: a field that the protocol does not define is refused wherever it stands.</summary>
    [Theory]
    [InlineData("")]
    [InlineData("collector")]
    [InlineData("setting")]
    public void DecodeMessageToHost_WhenThereIsAnUnknownField_ShouldRefuseTheMessage(string owner)
    {
        // Arrange
        string line = Changed(owner, fields => fields["extra"] = 1);

        // Act and assert
        Assert.Throws<InvalidMessageException>(() => MessageCodec.DecodeMessageToHost(line));
    }

    /// <summary>TESTEXP-100: a number, a name of a setting and a name of an assembly that cannot be one are refused.</summary>
    [Theory]
    [InlineData("\"requestId\":3", "\"requestId\":-3")]
    [InlineData("\"requestId\":3", "\"requestId\":18446744073709551616")]
    [InlineData("\"requestId\":3", "\"requestId\":\"3\"")]
    [InlineData("\"Format\"", "\"a:b\"")]
    [InlineData("\"Format\"", "\"1a\"")]
    [InlineData("\"Format\"", "\"a><b\"")]
    [InlineData("\"Format\"", "\"a\\u0000\"")]
    [InlineData("\"Shop.Core\"", "\"../Shop.Core\"")]
    [InlineData("\"Shop.Core\"", "\"/Shop.Core\"")]
    [InlineData("\"Shop.Core\"", "\"Shop.Core/\"")]
    [InlineData("\"Shop.Core\"", "\"C:/bin/Shop.Core\"")]
    [InlineData("\"collectors\":[", "\"collectors\":[null,")]
    public void DecodeMessageToHost_WhenAValueCannotBeUsed_ShouldRefuseTheMessage(string valid, string invalid)
    {
        // Arrange
        string line = WellFormed.Replace(valid, invalid, StringComparison.Ordinal);

        // Act and assert
        Assert.NotEqual(WellFormed, line);
        Assert.Throws<InvalidMessageException>(() => MessageCodec.DecodeMessageToHost(line));
    }

    /// <summary>TESTEXP-100: a line that is cut off anywhere is no message.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenTheLineIsCutOff_ShouldRefuseTheMessage()
    {
        for (int length = 0; length < WellFormed.Length; length++)
        {
            // Act
            Exception? exception = Record.Exception(() => MessageCodec.DecodeMessageToHost(WellFormed[..length]));

            // Assert
            Assert.True(exception is InvalidMessageException, $"{length}: {exception?.GetType().Name ?? "read"}");
        }
    }

    /// <summary>TESTEXP-100: long lists and texts are read whole.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenListsAndTextsAreLong_ShouldKeepAllOfThem()
    {
        // Arrange
        string text = new('a', 1_048_576);
        string line = Changed("collector", fields =>
        {
            fields["settings"] = new JsonArray(new JsonObject { ["name"] = "Include", ["value"] = text });
            fields["keptAssemblyNames"] = new JsonArray([.. Enumerable.Range(0, 5_000).Select(number => (JsonNode)$"Shop.Core{number}")]);
        });

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        TestCollector collector = Assert.Single(Assert.IsType<UseTestCollectorsNotification>(message).Collectors);
        Assert.Equal(text, Assert.Single(collector.Settings).Value);
        Assert.Equal(5_000, collector.KeptAssemblyNames.Distinct().Count());
    }

    /// <summary>TESTEXP-100: whatever a collector says, it stays one line that has the same text again when it is read.</summary>
    [Fact]
    public void EncodeLine_WhenTheTextsHaveOddCharacters_ShouldWriteOneLineWithTheSameTexts()
    {
        // Arrange
        string odd = "\0\r\n\u2028\u202E\"\\ \U0001D11E" + new string('a', 1_048_576);
        TestsCollectedNotification message = new(ulong.MaxValue, odd, odd, "", [odd, ""], [new TestOutput(TestOutputSeverity.Error, odd)]);

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(message));

        // Assert
        Assert.Equal(line.Length - 1, line.IndexOf('\n', StringComparison.Ordinal));
        (string type, JsonNode body) = HostOutput.ParseEnvelope(line);
        Assert.Equal("testsCollectedNotification", type);
        Assert.Equal(ulong.MaxValue, body["requestId"]!.GetValue<ulong>());
        Assert.Equal(odd, body["collectorName"]!.GetValue<string>());
        Assert.Equal([odd, ""], body["filePaths"]!.AsArray().Select(path => path!.GetValue<string>()));
        Assert.Equal(odd, body["messages"]![0]!["text"]!.GetValue<string>());
    }

    /// <summary>TESTEXP-100: collectors without their run, for another run, after a run has begun or after it was cancelled do nothing at all.</summary>
    [Theory]
    [InlineData("alone", false, false)]
    [InlineData("for another run", true, false)]
    [InlineData("after a run has begun", true, true)]
    public async Task RunAsync_WhenCollectorsComeOutOfTurn_ShouldCollectNothing(string turn, bool hasRun, bool isRunFirst)
    {
        // Arrange
        using CollectedBuild build = new();
        string joining = Changed("collector", fields =>
        {
            fields["filesFolder"] = build.FilesFolder;
            fields["keptFolder"] = build.KeptFolder;
        });
        // The number of the run is that of the collectors only where they come too late.
        string run = isRunFirst ? RunRequest.Replace("\"requestId\":4", "\"requestId\":3", StringComparison.Ordinal) : RunRequest;
        string[] lines = (hasRun, isRunFirst) switch
        {
            (false, _) => [joining, """{"type":"cancelRequestNotification","body":{"requestId":3}}""", joining],
            (true, false) => [joining, run],
            (true, true) => [run, joining],
        };
        HostOutput output = new();

        // Act
        await new TestSession(new StringReader(string.Join('\n', lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal("hostReadyNotification", output.MessageTypes[0]);
        Assert.False(output.MessageTypes.Contains("testsCollectedNotification"), turn);
        Assert.False(Directory.Exists(build.FilesFolder) || Directory.Exists(build.KeptFolder), turn);
        Assert.Equal(CollectedBuild.Original, File.ReadAllBytes(build.AssemblyPath));
    }

    /// <summary>Returns <see cref="WellFormed"/> after <paramref name="change"/> has changed the body, the collector or the setting in it.</summary>
    private static string Changed(string owner, Action<JsonObject> change)
    {
        JsonNode line = JsonNode.Parse(WellFormed)!;
        JsonNode body = line["body"]!;
        JsonNode changed = owner switch
        {
            "collector" => body["collectors"]![0]!,
            "setting" => body["collectors"]![0]!["settings"]![0]!,
            _ => body,
        };
        change(changed.AsObject());
        return line.ToJsonString();
    }
}
