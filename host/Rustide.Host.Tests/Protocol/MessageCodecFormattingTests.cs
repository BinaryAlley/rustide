using System.Text;
using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads a request to format a document and writes its answer (FORMAT-019 and
/// FORMAT-020). The expected JSON is that of the tests of the Rust crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class MessageCodecFormattingTests
{
    /// <summary>Covers FORMAT-019: every scope, with a style.</summary>
    [Theory]
    [InlineData("document", """{"kind":"document"}""")]
    [InlineData("range", """{"kind":"range","start":3,"end":9}""")]
    [InlineData("pasted", """{"kind":"pasted","start":0,"end":4294967295}""")]
    [InlineData("typed", """{"kind":"typed","character":"}","end":9}""")]
    [InlineData("Enter", """{"kind":"typed","character":"\n","end":9}""")]
    public void DecodeMessageToHost_WhenLineIsFormatRequest_ShouldReturnTheRequest(string kind, string scope)
    {
        // Arrange
        FormatScope expectedScope = kind switch
        {
            "document" => new FormatScope.Document(),
            "range" => new FormatScope.Range(3, 9),
            "pasted" => new FormatScope.Pasted(0, uint.MaxValue),
            "typed" => new FormatScope.Typed("}", 9),
            _ => new FormatScope.Typed("\n", 9),
        };

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(LineWith(scope));

        // Assert
        FormatRequest expected = new(7, "C:/Sample/é𝄞.cs", ulong.MaxValue, expectedScope, new FormatStyle(4, 8, true, "\r\n"));
        Assert.True(expected.Equals(message), $"{kind}: got {message}");
    }

    /// <summary>Covers FORMAT-021: a character and sizes out of the limits are still a request, which the host can answer.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenAFormatRequestIsOutOfItsLimits_ShouldReturnTheRequest()
    {
        // Arrange
        string line = LineWith("""{"kind":"typed","character":"𝄞","end":0}""", """{"indentSize":0,"tabSize":4294967295,"usesTabs":false,"lineEnding":"\n"}""");

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.Equal(new FormatRequest(7, "C:/Sample/é𝄞.cs", ulong.MaxValue, new FormatScope.Typed("𝄞", 0), new FormatStyle(0, uint.MaxValue, false, "\n")), message);
    }

    /// <summary>Covers FORMAT-019.</summary>
    [Theory]
    [InlineData("without its number", "\"requestId\":7,", "")]
    [InlineData("without its path", "\"path\":\"C:/Sample/é𝄞.cs\",", "")]
    [InlineData("with a null path", "\"C:/Sample/é𝄞.cs\"", "null")]
    [InlineData("without its version", "\"version\":18446744073709551615,", "")]
    [InlineData("with a version past 64 bits", "18446744073709551615", "18446744073709551616")]
    [InlineData("without its scope", "\"scope\":{\"kind\":\"range\",\"start\":3,\"end\":9},", "")]
    [InlineData("with a null scope", """{"kind":"range","start":3,"end":9}""", "null")]
    [InlineData("with a scope the protocol does not define", "\"range\"", "\"line\"")]
    [InlineData("with a scope without its kind", "\"kind\":\"range\",", "")]
    [InlineData("with a selection without its start", "\"start\":3,", "")]
    [InlineData("with a selection without its end", ",\"end\":9", "")]
    [InlineData("with a negative start", "\"start\":3", "\"start\":-3")]
    [InlineData("with a typed character without its place", """{"kind":"range","start":3,"end":9}""", """{"kind":"typed","character":";"}""")]
    [InlineData("with a place without its typed character", """{"kind":"range","start":3,"end":9}""", """{"kind":"typed","end":9}""")]
    [InlineData("with a null typed character", """{"kind":"range","start":3,"end":9}""", """{"kind":"typed","character":null,"end":9}""")]
    [InlineData("without its style", ""","style":{"indentSize":4,"tabSize":8,"usesTabs":true,"lineEnding":"\r\n"}""", "")]
    [InlineData("with a style without its indentation", "\"indentSize\":4,", "")]
    [InlineData("with a negative indentation", "\"indentSize\":4", "\"indentSize\":-4")]
    [InlineData("with a style without the width of tabs", "\"tabSize\":8,", "")]
    [InlineData("with a style that does not say whether it uses tabs", "\"usesTabs\":true,", "")]
    [InlineData("with a style without its line ending", ",\"lineEnding\":\"\\r\\n\"", "")]
    [InlineData("with a null line ending", "\"lineEnding\":\"\\r\\n\"", "\"lineEnding\":null")]
    [InlineData("with a field the protocol does not define", "\"requestId\":7", "\"requestId\":7,\"position\":4")]
    [InlineData("that is the answer", "formatRequest", "formatResponse")]
    public void DecodeMessageToHost_WhenAFormatRequestIsMalformed_ShouldThrowInvalidMessage(string request, string from, string to)
    {
        // Arrange
        string wellFormed = LineWith("""{"kind":"range","start":3,"end":9}""");
        string line = wellFormed.Replace(from, to, StringComparison.Ordinal);
        MessageCodec.DecodeMessageToHost(wellFormed);

        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(line != wellFormed, $"{request}: the line does not hold what the case changes");
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), request);
    }

    /// <summary>Covers FORMAT-020.</summary>
    [Theory]
    [InlineData("formatted", """{"requestId":7,"outcome":{"kind":"formatted","edits":[{"start":3,"end":5,"text":"\n    "},{"start":9,"end":4294967295,"text":""}]}}""")]
    [InlineData("nothing", """{"requestId":7,"outcome":{"kind":"formatted","edits":[]}}""")]
    [InlineData("cancelled", """{"requestId":7,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}""")]
    public void EncodeLine_WhenMessageIsFormatResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        FormatOutcome outcome = kind switch
        {
            "formatted" => new FormatOutcome.Formatted([new DocumentChange(3, 5, "\n    "), new DocumentChange(9, uint.MaxValue, "")]),
            "nothing" => new FormatOutcome.Formatted([]),
            "cancelled" => new FormatOutcome.Cancelled(),
            _ => new FormatOutcome.Failed("é𝄞"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new FormatResponse(7, outcome)));

        // Assert
        Assert.Equal("""{"type":"formatResponse","body":""" + expectedBody + "}\n", line);
        FormatResponse? readBack = JsonSerializer.Deserialize(expectedBody, HostOutput.TypeInfoOf<FormatResponse>());
        Assert.Equal(7UL, readBack?.RequestId);
        Assert.IsType(outcome.GetType(), readBack?.Outcome);
    }

    // Returns the line of a request with the scope `scope`.
    private static string LineWith(string scope, string style = """{"indentSize":4,"tabSize":8,"usesTabs":true,"lineEnding":"\r\n"}""") =>
        """{"type":"formatRequest","body":{"requestId":7,"path":"C:/Sample/é𝄞.cs","version":18446744073709551615,"scope":""" + scope + ""","style":""" + style + "}}";
}
