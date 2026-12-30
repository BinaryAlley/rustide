using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>Tests for the messages that ask for the callers of a member (REFHINT-033).</summary>
public sealed class CallersMessageCodecTests
{
    [Fact]
    public void DecodeMessageToHost_WhenLineIsFindCallersRequest_ShouldReturnTheRequest()
    {
        // Arrange
        const string line =
            """{"type":"findCallersRequest","body":{"requestId":7,"path":"C:/a.cs","version":2,"position":6,"projectPaths":["C:/T.csproj"]}}""";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        FindCallersRequest request = Assert.IsType<FindCallersRequest>(message);
        Assert.Equal((7UL, "C:/a.cs", 2UL, 6U), (request.RequestId, request.Path, request.Version, request.Position));
        Assert.Equal(["C:/T.csproj"], request.ProjectPaths);
    }

    [Theory]
    [InlineData("completed", """{"requestId":6,"outcome":{"kind":"completed","callers":[{"projectPath":"C:/T.csproj","typeName":"Shop.Tests","methodName":"Runs"}]}}""")]
    [InlineData("cancelled", """{"requestId":6,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":6,"outcome":{"kind":"failed","message":"no"}}""")]
    public void EncodeLine_WhenMessageIsFindCallersResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        FindCallersOutcome outcome = kind switch
        {
            "completed" => new FindCallersOutcome.Completed([new CallingMethod("C:/T.csproj", "Shop.Tests", "Runs")]),
            "cancelled" => new FindCallersOutcome.Cancelled(),
            _ => new FindCallersOutcome.Failed("no"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new FindCallersResponse(6, outcome)));

        // Assert
        Assert.Equal("""{"type":"findCallersResponse","body":""" + expectedBody + "}\n", line);
    }
}
