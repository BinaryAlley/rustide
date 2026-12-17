using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for <see cref="MessageCodec.DecodeMessageToHost"/>. The well-formed lines are those the Rust crate
/// <c>rustide-host-protocol</c> writes in its wire-format tests.
/// </summary>
public sealed class MessageCodecDecodeTests
{
    [Fact]
    public void DecodeMessageToHost_WhenLineIsEvaluateProjectsRequest_ShouldReturnTheRequest()
    {
        // Arrange
        const string Line = """{"type":"evaluateProjectsRequest","body":{"requestId":3,"solutionFolder":"C:/Solutions/Sample","projectPaths":["C:/Solutions/Sample/Sample.App/Sample.App.csproj"]}}""";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(Line);

        // Assert
        EvaluateProjectsRequest request = Assert.IsType<EvaluateProjectsRequest>(message);
        Assert.Equal(3UL, request.RequestId);
        Assert.Equal("C:/Solutions/Sample", request.SolutionFolder);
        Assert.Equal(["C:/Solutions/Sample/Sample.App/Sample.App.csproj"], request.ProjectPaths);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsCancelRequestNotification_ShouldReturnTheNotification()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost("""{"type":"cancelRequestNotification","body":{"requestId":2}}""");

        // Assert
        Assert.Equal(new CancelRequestNotification(2), message);
    }

    [Theory]
    [InlineData("\n")]
    [InlineData("\r\n")]
    [InlineData("")]
    public void DecodeMessageToHost_WhenLineEndsWithLineBreaks_ShouldIgnoreThem(string ending)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost("""{"type":"cancelRequestNotification","body":{"requestId":2}}""" + ending);

        // Assert
        Assert.Equal(new CancelRequestNotification(2), message);
    }

    [Fact]
    public void DecodeMessageToHost_WhenFieldsComeInAnotherOrder_ShouldReturnTheMessage()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(
            """{"body":{"projectPaths":["é𝄞"],"solutionFolder":"C:/","requestId":18446744073709551615},"type":"evaluateProjectsRequest"}""");

        // Assert
        EvaluateProjectsRequest request = Assert.IsType<EvaluateProjectsRequest>(message);
        Assert.Equal(ulong.MaxValue, request.RequestId);
        Assert.Equal(["é𝄞"], request.ProjectPaths);
    }

    [Theory]
    [InlineData("on the envelope", """{"type":"cancelRequestNotification","body":{"requestId":2},"extra":1}""")]
    [InlineData("on a cancellation", """{"type":"cancelRequestNotification","body":{"requestId":9,"extra":1}}""")]
    [InlineData("on a request", """{"type":"evaluateProjectsRequest","body":{"requestId":3,"solutionFolder":"C:/","projectPaths":[],"extra":1}}""")]
    public void DecodeMessageToHost_WhenLineHasAnUnknownField_ShouldThrowNamingTheField(string place, string line)
    {
        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.True(exception.Message.Contains("extra", StringComparison.Ordinal), $"{place}: {exception.Message}");
    }

    [Theory]
    [InlineData("empty", "")]
    [InlineData("not JSON", "not json")]
    [InlineData("empty object", "{}")]
    [InlineData("null", "null")]
    [InlineData("array", "[]")]
    [InlineData("number", "42")]
    [InlineData("missing type", """{"body":{"requestId":2}}""")]
    [InlineData("missing body", """{"type":"cancelRequestNotification"}""")]
    [InlineData("type not a string", """{"type":1,"body":{"requestId":2}}""")]
    [InlineData("unknown type", """{"type":"extraNotification","body":{"requestId":2}}""")]
    [InlineData("message from the host", """{"type":"hostReadyNotification","body":{"protocolVersion":1}}""")]
    [InlineData("null body", """{"type":"cancelRequestNotification","body":null}""")]
    [InlineData("body not an object", """{"type":"cancelRequestNotification","body":2}""")]
    [InlineData("missing body field", """{"type":"cancelRequestNotification","body":{}}""")]
    [InlineData("null body field", """{"type":"evaluateProjectsRequest","body":{"requestId":1,"solutionFolder":null,"projectPaths":[]}}""")]
    [InlineData("null list element", """{"type":"evaluateProjectsRequest","body":{"requestId":1,"solutionFolder":"a","projectPaths":[null]}}""")]
    [InlineData("duplicate body field", """{"type":"cancelRequestNotification","body":{"requestId":1,"requestId":2}}""")]
    [InlineData("duplicate envelope field", """{"type":"cancelRequestNotification","type":"cancelRequestNotification","body":{"requestId":1}}""")]
    [InlineData("negative number", """{"type":"cancelRequestNotification","body":{"requestId":-1}}""")]
    [InlineData("fractional number", """{"type":"cancelRequestNotification","body":{"requestId":1.5}}""")]
    [InlineData("number too large", """{"type":"cancelRequestNotification","body":{"requestId":18446744073709551616}}""")]
    [InlineData("number as text", """{"type":"cancelRequestNotification","body":{"requestId":"1"}}""")]
    [InlineData("field in another letter case", """{"type":"cancelRequestNotification","body":{"RequestId":1}}""")]
    [InlineData("truncated", """{"type":"cancelRequestNotification","body":{"requ""")]
    [InlineData("NUL character", "\0")]
    [InlineData("byte-order mark", "\uFEFF{}")]
    [InlineData("two messages on one line", """{"type":"cancelRequestNotification","body":{"requestId":1}}{"type":"cancelRequestNotification","body":{"requestId":1}}""")]
    public void DecodeMessageToHost_WhenLineIsNotAMessageToTheHost_ShouldThrowInvalidMessage(string kind, string line)
    {
        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), kind);
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsHuge_ShouldThrowInvalidMessage()
    {
        // Arrange
        string[] lines =
        [
            """{"type":"cancelRequestNotification","body":{"requestId":" """ + new string('a', 1_048_576) + "\"}}",
            new string('[', 1_000) + new string(']', 1_000),
        ];

        foreach (string line in lines)
        {
            // Act
            void Act() => MessageCodec.DecodeMessageToHost(line);

            // Assert
            Assert.Throws<InvalidMessageException>(Act);
        }
    }

    [Fact]
    public void DecodeMessageToHost_WhenRequestIsWrittenAndReadBack_ShouldReturnTheSameValues()
    {
        // Arrange
        string[] solutionFolders = ["", "C:/", "é𝄞", "quote \" and backslash \\ and tab \t"];

        foreach (string solutionFolder in solutionFolders)
        {
            string line = System.Text.Json.JsonSerializer.Serialize(new
            {
                type = "evaluateProjectsRequest",
                body = new { requestId = 7UL, solutionFolder, projectPaths = new[] { solutionFolder, "a.csproj" } },
            });

            // Act
            IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

            // Assert
            EvaluateProjectsRequest request = Assert.IsType<EvaluateProjectsRequest>(message);
            Assert.Equal(solutionFolder, request.SolutionFolder);
            Assert.Equal([solutionFolder, "a.csproj"], request.ProjectPaths);
        }
    }
}
