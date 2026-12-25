using System.Text;
using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads a request for unnecessary code and writes its answer (SYNTAX-092). The expected
/// JSON is that of the tests of the Rust crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class MessageCodecUnnecessaryCodeTests
{
    /// <summary>Covers SYNTAX-092.</summary>
    [Theory]
    [InlineData("usual values", """{"type":"unnecessaryCodeRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4}}""", 7UL, "C:/Sample/Shelf.cs", 4UL)]
    [InlineData("the largest values in another order", """{"type":"unnecessaryCodeRequest","body":{"version":18446744073709551615,"path":"é𝄞","requestId":18446744073709551615}}""", ulong.MaxValue, "é𝄞", ulong.MaxValue)]
    public void DecodeMessageToHost_WhenLineIsUnnecessaryCodeRequest_ShouldReturnTheRequest(string values, string line, ulong requestId, string path, ulong version)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(new UnnecessaryCodeRequest(requestId, path, version).Equals(message), $"{values}: got {message}");
    }

    /// <summary>Covers SYNTAX-092.</summary>
    [Theory]
    [InlineData("without its version", """{"type":"unnecessaryCodeRequest","body":{"requestId":7,"path":"p"}}""")]
    [InlineData("without its path", """{"type":"unnecessaryCodeRequest","body":{"requestId":7,"version":4}}""")]
    [InlineData("with a null path", """{"type":"unnecessaryCodeRequest","body":{"requestId":7,"path":null,"version":4}}""")]
    [InlineData("with a negative version", """{"type":"unnecessaryCodeRequest","body":{"requestId":7,"path":"p","version":-4}}""")]
    [InlineData("with a version past 64 bits", """{"type":"unnecessaryCodeRequest","body":{"requestId":7,"path":"p","version":18446744073709551616}}""")]
    [InlineData("with a range", """{"type":"unnecessaryCodeRequest","body":{"requestId":7,"path":"p","version":4,"start":0,"end":1}}""")]
    [InlineData("that is the answer", """{"type":"unnecessaryCodeResponse","body":{"requestId":7,"outcome":{"kind":"cancelled"}}}""")]
    [InlineData("for colors without the flag for JSON", """{"type":"classifyRequest","body":{"requestId":7,"path":"p","version":4,"start":0,"end":1,"colorizeRegularExpressions":true}}""")]
    [InlineData("for colors without the flag for regular expressions", """{"type":"classifyRequest","body":{"requestId":7,"path":"p","version":4,"start":0,"end":1,"colorizeJson":true}}""")]
    [InlineData("for colors with a flag that is a number", """{"type":"classifyRequest","body":{"requestId":7,"path":"p","version":4,"start":0,"end":1,"colorizeRegularExpressions":1,"colorizeJson":true}}""")]
    [InlineData("for colors with a flag that is null", """{"type":"classifyRequest","body":{"requestId":7,"path":"p","version":4,"start":0,"end":1,"colorizeRegularExpressions":true,"colorizeJson":null}}""")]
    public void DecodeMessageToHost_WhenARequestAboutColoringIsMalformed_ShouldThrowInvalidMessage(string request, string line)
    {
        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), request);
    }

    /// <summary>Covers SYNTAX-092.</summary>
    [Theory]
    [InlineData("completed", """{"requestId":7,"outcome":{"kind":"completed","ranges":[{"start":0,"length":13,"kind":"unusedUsing"},{"start":20,"length":4,"kind":"unneededThis"},{"start":30,"length":9,"kind":"unreachableStatement"},{"start":30,"length":5,"kind":"redundantCast"}]}}""")]
    [InlineData("nothing", """{"requestId":7,"outcome":{"kind":"completed","ranges":[]}}""")]
    [InlineData("cancelled", """{"requestId":7,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}""")]
    public void EncodeLine_WhenMessageIsUnnecessaryCodeResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        UnnecessaryCodeOutcome outcome = kind switch
        {
            "completed" => new UnnecessaryCodeOutcome.Completed(
            [
                new UnnecessaryRange(0, 13, UnnecessaryCodeKind.UnusedUsing),
                new UnnecessaryRange(20, 4, UnnecessaryCodeKind.UnneededThis),
                new UnnecessaryRange(30, 9, UnnecessaryCodeKind.UnreachableStatement),
                new UnnecessaryRange(30, 5, UnnecessaryCodeKind.RedundantCast),
            ]),
            "nothing" => new UnnecessaryCodeOutcome.Completed([]),
            "cancelled" => new UnnecessaryCodeOutcome.Cancelled(),
            _ => new UnnecessaryCodeOutcome.Failed("é𝄞"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new UnnecessaryCodeResponse(7, outcome)));

        // Assert
        Assert.Equal("""{"type":"unnecessaryCodeResponse","body":""" + expectedBody + "}\n", line);
        UnnecessaryCodeResponse? readBack = JsonSerializer.Deserialize(expectedBody, HostOutput.TypeInfoOf<UnnecessaryCodeResponse>());
        Assert.Equal(7UL, readBack?.RequestId);
        Assert.IsType(outcome.GetType(), readBack?.Outcome);
    }
}
