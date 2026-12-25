using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads and writes the messages that find references (FINDREF-024 to FINDREF-027). The
/// JSON is that of the tests of the Rust crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class MessageCodecFindReferencesTests
{
    private const string RequestLine =
        """{"type":"findReferencesRequest","body":{"requestId":7,"path":"C:/Sample/é𝄞.cs","version":18446744073709551615,"position":4294967295}}""";

    private const string TakenLine = """{"type":"referencesTakenNotification","body":{"requestId":7,"batchCount":4294967295}}""";

    /// <summary>Covers FINDREF-024 and FINDREF-026.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenLineIsAboutFindingReferences_ShouldReturnTheMessage()
    {
        // Act
        IMessageToHost request = MessageCodec.DecodeMessageToHost(RequestLine);
        IMessageToHost taken = MessageCodec.DecodeMessageToHost(TakenLine);

        // Assert
        Assert.Equal(new FindReferencesRequest(7, "C:/Sample/é𝄞.cs", ulong.MaxValue, uint.MaxValue), request);
        Assert.Equal(new ReferencesTakenNotification(7, uint.MaxValue), taken);
    }

    /// <summary>Covers FINDREF-024 and FINDREF-026.</summary>
    [Theory]
    [InlineData("a request without its number", RequestLine, "\"requestId\":7,", "")]
    [InlineData("a request without its path", RequestLine, "\"path\":\"C:/Sample/é𝄞.cs\",", "")]
    [InlineData("a request with a null path", RequestLine, "\"C:/Sample/é𝄞.cs\"", "null")]
    [InlineData("a request without its version", RequestLine, "\"version\":18446744073709551615,", "")]
    [InlineData("a request with a version past 64 bits", RequestLine, "18446744073709551615", "18446744073709551616")]
    [InlineData("a request without its position", RequestLine, ",\"position\":4294967295", "")]
    [InlineData("a request with a negative position", RequestLine, "\"position\":4294967295", "\"position\":-1")]
    [InlineData("a request with a position past 32 bits", RequestLine, "4294967295", "4294967296")]
    [InlineData("a request with a field the protocol does not define", RequestLine, "\"requestId\":7", "\"requestId\":7,\"relation\":\"definition\"")]
    [InlineData("the answer", RequestLine, "findReferencesRequest", "findReferencesResponse")]
    [InlineData("batches of no search", TakenLine, "\"requestId\":7,", "")]
    [InlineData("no number of batches", TakenLine, ",\"batchCount\":4294967295", "")]
    [InlineData("no batch", TakenLine, "4294967295", "0")]
    [InlineData("a negative number of batches", TakenLine, "4294967295", "-1")]
    [InlineData("batches past 32 bits", TakenLine, "4294967295", "4294967296")]
    [InlineData("batches with a field the protocol does not define", TakenLine, "\"requestId\":7", "\"requestId\":7,\"placeCount\":1")]
    public void DecodeMessageToHost_WhenAMessageAboutFindingReferencesIsMalformed_ShouldThrowInvalidMessage(string message, string wellFormed, string from, string to)
    {
        // Arrange
        string line = wellFormed.Replace(from, to, StringComparison.Ordinal);
        MessageCodec.DecodeMessageToHost(wellFormed);

        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(line != wellFormed, $"{message}: the line does not hold what the case changes");
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), message);
    }

    /// <summary>Covers FINDREF-025: a definition in source, one of a library, and a place.</summary>
    [Fact]
    public void EncodeLine_WhenMessageIsReferencesFoundNotification_ShouldProduceTheWireFormat()
    {
        // Arrange
        ReferenceDefinition inSource = new(0, [new DescriptionPart("class", "keyword"), new DescriptionPart(" Shelf", null)], "class", "C:/Sample/Shelf.cs", 3, 14);
        ReferenceDefinition ofLibrary = new(1, [], "method", null, null, null);
        ReferencePlace place = new(0, "Sample", "C:/Sample/Use.cs", 5, 9, 5, 14, "readWrite", [new DescriptionPart("Shelf é𝄞", "type.class")], 0, 5);

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new ReferencesFoundNotification(7, [inSource, ofLibrary], [place])));

        // Assert
        const string Expected =
            """{"type":"referencesFoundNotification","body":{"requestId":7,"definitions":[{"number":0,"code":[{"text":"class","classification":"keyword"},"""
            + """{"text":" Shelf","classification":null}],"icon":"class","path":"C:/Sample/Shelf.cs","line":3,"column":14},"""
            + """{"number":1,"code":[],"icon":"method","path":null,"line":null,"column":null}],"places":[{"definition":0,"project":"Sample","""
            + "\"path\":\"C:/Sample/Use.cs\",\"startLine\":5,\"startColumn\":9,\"endLine\":5,\"endColumn\":14,\"kind\":\"readWrite\",\"code\":["
            + """{"text":"Shelf é𝄞","classification":"type.class"}],"""
            + "\"codeStart\":0,\"codeEnd\":5}]}}\n";
        Assert.Equal(Expected, line);
    }

    /// <summary>Covers FINDREF-027.</summary>
    [Theory]
    [InlineData("completed", """{"kind":"completed","symbol":"é𝄞","hasMore":true}""")]
    [InlineData("no symbol", """{"kind":"completed","symbol":"","hasMore":false}""")]
    [InlineData("cancelled", """{"kind":"cancelled"}""")]
    [InlineData("failed", """{"kind":"failed","message":"é𝄞"}""")]
    public void EncodeLine_WhenMessageIsFindReferencesResponse_ShouldProduceTheWireFormat(string kind, string expectedOutcome)
    {
        // Arrange
        FindReferencesOutcome outcome = kind switch
        {
            "completed" => new FindReferencesOutcome.Completed("é𝄞", true),
            "no symbol" => new FindReferencesOutcome.Completed("", false),
            "cancelled" => new FindReferencesOutcome.Cancelled(),
            _ => new FindReferencesOutcome.Failed("é𝄞"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new FindReferencesResponse(7, outcome)));

        // Assert
        Assert.Equal("""{"type":"findReferencesResponse","body":{"requestId":7,"outcome":""" + expectedOutcome + "}}\n", line);
    }
}
