using System.Text;
using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads a request for the diagnostics of a document and writes its answer (DIAG-040 to
/// DIAG-042). The expected JSON is that of the tests of the Rust crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class MessageCodecDiagnosticsTests
{
    /// <summary>Covers DIAG-040.</summary>
    [Theory]
    [InlineData("usual values", """{"type":"diagnosticsRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4}}""", 7UL, "C:/Sample/Shelf.cs", 4UL)]
    [InlineData("the largest values in another order", """{"type":"diagnosticsRequest","body":{"version":18446744073709551615,"path":"é𝄞","requestId":18446744073709551615}}""", ulong.MaxValue, "é𝄞", ulong.MaxValue)]
    public void DecodeMessageToHost_WhenLineIsDiagnosticsRequest_ShouldReturnTheRequest(string values, string line, ulong requestId, string path, ulong version)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(new DiagnosticsRequest(requestId, path, version).Equals(message), $"{values}: got {message}");
    }

    /// <summary>Covers DIAG-040.</summary>
    [Theory]
    [InlineData("without its number", """{"type":"diagnosticsRequest","body":{"path":"p","version":4}}""")]
    [InlineData("without its version", """{"type":"diagnosticsRequest","body":{"requestId":7,"path":"p"}}""")]
    [InlineData("without its path", """{"type":"diagnosticsRequest","body":{"requestId":7,"version":4}}""")]
    [InlineData("with a null path", """{"type":"diagnosticsRequest","body":{"requestId":7,"path":null,"version":4}}""")]
    [InlineData("with a negative version", """{"type":"diagnosticsRequest","body":{"requestId":7,"path":"p","version":-4}}""")]
    [InlineData("with a version past 64 bits", """{"type":"diagnosticsRequest","body":{"requestId":7,"path":"p","version":18446744073709551616}}""")]
    [InlineData("with a range", """{"type":"diagnosticsRequest","body":{"requestId":7,"path":"p","version":4,"start":0,"end":1}}""")]
    [InlineData("that is the answer", """{"type":"diagnosticsResponse","body":{"requestId":7,"outcome":{"kind":"cancelled"}}}""")]
    public void DecodeMessageToHost_WhenADiagnosticsRequestIsMalformed_ShouldThrowInvalidMessage(string request, string line)
    {
        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), request);
    }

    /// <summary>Covers DIAG-041: a missing address is written as null, not left out.</summary>
    [Theory]
    [InlineData("completed", """{"requestId":7,"outcome":{"kind":"completed","diagnostics":[{"start":0,"length":13,"id":"CS0103","severity":"error","message":"a","helpAddress":"https://example.com"},{"start":20,"length":0,"id":"CS0168","severity":"warning","message":"b","helpAddress":null},{"start":30,"length":1,"id":"CS0219","severity":"message","message":"c","helpAddress":null}],"omittedCount":3,"isSyntaxOnly":true}}""")]
    [InlineData("nothing", """{"requestId":7,"outcome":{"kind":"completed","diagnostics":[],"omittedCount":0,"isSyntaxOnly":false}}""")]
    [InlineData("cancelled", """{"requestId":7,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}""")]
    public void EncodeLine_WhenMessageIsDiagnosticsResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        DiagnosticsOutcome outcome = kind switch
        {
            "completed" => new DiagnosticsOutcome.Completed(
                [
                    new CodeDiagnostic(0, 13, "CS0103", CodeDiagnosticSeverity.Error, "a", "https://example.com"),
                    new CodeDiagnostic(20, 0, "CS0168", CodeDiagnosticSeverity.Warning, "b", null),
                    new CodeDiagnostic(30, 1, "CS0219", CodeDiagnosticSeverity.Message, "c", null),
                ],
                3,
                true),
            "nothing" => new DiagnosticsOutcome.Completed([], 0, false),
            "cancelled" => new DiagnosticsOutcome.Cancelled(),
            _ => new DiagnosticsOutcome.Failed("é𝄞"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new DiagnosticsResponse(7, outcome)));

        // Assert
        Assert.Equal("""{"type":"diagnosticsResponse","body":""" + expectedBody + "}\n", line);
        DiagnosticsResponse? readBack = JsonSerializer.Deserialize(expectedBody, HostOutput.TypeInfoOf<DiagnosticsResponse>());
        Assert.Equal(7UL, readBack?.RequestId);
        Assert.IsType(outcome.GetType(), readBack?.Outcome);
    }
}
