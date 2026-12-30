using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>Tests for the messages about collectors that take part in a run of tests: TESTEXP-100 of specs/test/test-explorer.md.</summary>
public sealed class CollectorMessageCodecTests
{
    private const string Line =
        """{"type":"useTestCollectorsNotification","body":{"requestId":3,"collectors":[{"name":"Counter","inProcessTypeName":"Counting.InProcess","""
        + "\"assemblyPath\":\"C:/tools/counting.dll\",\"dotnetFrameworkAssemblyPath\":null,\"settings\":[{\"name\":\"Format\",\"value\":\"json\"}],"
        + "\"filesFolder\":\"C:/files\",\"keptFolder\":\"C:/kept\",\"keptAssemblyNames\":[\"Shop.Core\"]}]}}";

    [Fact]
    public void DecodeMessageToHost_WhenLineIsUseTestCollectorsNotification_ShouldReturnEachCollector()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(Line);

        // Assert
        UseTestCollectorsNotification notification = Assert.IsType<UseTestCollectorsNotification>(message);
        Assert.Equal(3UL, notification.RequestId);
        TestCollector collector = Assert.Single(notification.Collectors);
        Assert.Equal(("Counter", "Counting.InProcess", "C:/tools/counting.dll"), (collector.Name, collector.InProcessTypeName, collector.AssemblyPath));
        Assert.Null(collector.DotnetFrameworkAssemblyPath);
        Assert.Equal([new TestCollectorSetting("Format", "json")], collector.Settings);
        Assert.Equal(("C:/files", "C:/kept"), (collector.FilesFolder, collector.KeptFolder));
        Assert.Equal(["Shop.Core"], collector.KeptAssemblyNames);
    }

    /// <summary>TESTEXP-100: a setting can only be an element, and a name of an assembly cannot lead out of the folder of the built files.</summary>
    [Theory]
    [InlineData("\"Format\"", "\"For mat\"")]
    [InlineData("\"Format\"", "\"\"")]
    [InlineData("\"Shop.Core\"", "\"folder/Shop.Core\"")]
    [InlineData("\"Shop.Core\"", "\"\"")]
    [InlineData("\"Shop.Core\"", "null")]
    [InlineData("{\"name\":\"Format\",\"value\":\"json\"}", "null")]
    [InlineData("\"requestId\":3", "\"requestId\":3,\"extra\":1")]
    public void DecodeMessageToHost_WhenAFieldCannotBeUsed_ShouldRefuseTheMessage(string valid, string invalid)
    {
        // Arrange
        string line = Line.Replace(valid, invalid, StringComparison.Ordinal);

        // Act and assert
        Assert.NotEqual(Line, line);
        Assert.Throws<InvalidMessageException>(() => MessageCodec.DecodeMessageToHost(line));
    }

    [Fact]
    public void EncodeLine_WhenGivenTestsCollectedNotification_ShouldProduceTheWireFormat()
    {
        // Arrange
        TestsCollectedNotification message = new(3, "Counter", "C:/Shop/Shop.Tests.csproj", "net11.0", ["C:/files/0-0-counts.json"], [new TestOutput(TestOutputSeverity.Warning, "no symbols")]);

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(message));

        // Assert
        Assert.Equal(
            "{\"type\":\"testsCollectedNotification\",\"body\":{\"requestId\":3,\"collectorName\":\"Counter\",\"projectPath\":\"C:/Shop/Shop.Tests.csproj\",\"targetFramework\":\"net11.0\","
            + "\"filePaths\":[\"C:/files/0-0-counts.json\"],\"messages\":[{\"severity\":\"warning\",\"text\":\"no symbols\"}]}}",
            line.TrimEnd('\n'));
    }
}
