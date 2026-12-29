using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads and writes the messages that list declarations (GOTOALL-022). The JSON is that of the tests
/// of the Rust crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class MessageCodecDeclarationsTests
{
    private const string RequestLine = """{"type":"listDeclarationsRequest","body":{"requestId":3,"knownRevision":18446744073709551615}}""";

    private const string TakenLine = """{"type":"declarationsTakenNotification","body":{"requestId":3,"batchCount":4294967295}}""";

    /// <summary>Covers GOTOALL-022.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenLineIsAboutDeclarations_ShouldReturnTheMessage()
    {
        // Act
        IMessageToHost request = MessageCodec.DecodeMessageToHost(RequestLine);
        IMessageToHost whole = MessageCodec.DecodeMessageToHost(RequestLine.Replace("18446744073709551615", "null", StringComparison.Ordinal));
        IMessageToHost taken = MessageCodec.DecodeMessageToHost(TakenLine);

        // Assert
        Assert.Equal(new ListDeclarationsRequest(3, ulong.MaxValue), request);
        Assert.Equal(new ListDeclarationsRequest(3, null), whole);
        Assert.Equal(new DeclarationsTakenNotification(3, uint.MaxValue), taken);
    }

    /// <summary>Covers GOTOALL-022.</summary>
    [Theory]
    [InlineData("a request without its number", RequestLine, "\"requestId\":3,", "")]
    [InlineData("a negative revision", RequestLine, "18446744073709551615", "-1")]
    [InlineData("a request with a field the protocol does not define", RequestLine, "\"requestId\":3", "\"requestId\":3,\"extra\":1")]
    [InlineData("the answer", RequestLine, "listDeclarationsRequest", "listDeclarationsResponse")]
    [InlineData("no number of batches", TakenLine, ",\"batchCount\":4294967295", "")]
    [InlineData("no batch", TakenLine, "4294967295", "0")]
    [InlineData("batches with a field the protocol does not define", TakenLine, "\"requestId\":3", "\"requestId\":3,\"extra\":1")]
    public void DecodeMessageToHost_WhenAMessageAboutDeclarationsIsMalformed_ShouldThrowInvalidMessage(string message, string wellFormed, string from, string to)
    {
        // Arrange
        string line = wellFormed.Replace(from, to, StringComparison.Ordinal);

        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(line != wellFormed, $"{message}: the line does not hold what the case changes");
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), message);
    }

    /// <summary>Covers GOTOALL-022.</summary>
    [Fact]
    public void EncodeLine_WhenMessageIsDeclarationsFoundNotification_ShouldProduceTheWireFormat()
    {
        // Arrange
        DeclaringFile shelf = new("C:/Sample/Shelf.cs", [new Declaration("Add", "(string, int)", "Shelf", "method", 5, 17)]);
        DeclaringFile gone = new("C:/Sample/Gone.cs", []);

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new DeclarationsFoundNotification(3, [shelf, gone])));

        // Assert
        const string Expected =
            """{"type":"declarationsFoundNotification","body":{"requestId":3,"files":[{"path":"C:/Sample/Shelf.cs","declarations":["""
            + """{"name":"Add","signature":"(string, int)","container":"Shelf","icon":"method","line":5,"column":17}]},"""
            + "{\"path\":\"C:/Sample/Gone.cs\",\"declarations\":[]}]}}\n";
        Assert.Equal(Expected, line);
    }

    /// <summary>Covers GOTOALL-022.</summary>
    [Theory]
    [InlineData("completed", """{"kind":"completed","revision":5,"isWhole":true}""")]
    [InlineData("cancelled", """{"kind":"cancelled"}""")]
    [InlineData("failed", """{"kind":"failed","message":"no list"}""")]
    public void EncodeLine_WhenMessageIsListDeclarationsResponse_ShouldProduceTheWireFormat(string kind, string expectedOutcome)
    {
        // Arrange
        ListDeclarationsOutcome outcome = kind switch
        {
            "completed" => new ListDeclarationsOutcome.Completed(5, IsWhole: true),
            "cancelled" => new ListDeclarationsOutcome.Cancelled(),
            _ => new ListDeclarationsOutcome.Failed("no list"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new ListDeclarationsResponse(3, outcome)));

        // Assert
        Assert.Equal("""{"type":"listDeclarationsResponse","body":{"requestId":3,"outcome":""" + expectedOutcome + "}}\n", line);
    }
}
