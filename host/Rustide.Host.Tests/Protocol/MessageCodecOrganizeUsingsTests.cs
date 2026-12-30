using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads a request to organize using directives and writes its answer (USINGS-040 to USINGS-042). The expected
/// JSON is that of the tests of the Rust crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class MessageCodecOrganizeUsingsTests
{
    private const string RequestLine =
        """{"type":"organizeUsingsRequest","body":{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"action":"sort","systemFirst":true,"separateGroups":false}}""";

    /// <summary>Covers USINGS-040: an action the protocol does not define is read too, and answered as one that failed.</summary>
    [Theory]
    [InlineData("sort")]
    [InlineData("removeAndSort")]
    [InlineData("Sort")]
    public void DecodeMessageToHost_WhenLineIsOrganizeUsingsRequest_ShouldReturnTheRequest(string action)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(RequestLine.Replace("\"sort\"", $"\"{action}\"", StringComparison.Ordinal));

        // Assert
        Assert.Equal(new OrganizeUsingsRequest(9, "C:/Sample/Shelf.cs", 4, action, SystemFirst: true, SeparateGroups: false), message);
    }

    /// <summary>Covers USINGS-040.</summary>
    [Theory]
    [InlineData("without its action", "\"action\":\"sort\",", "")]
    [InlineData("with a null action", "\"sort\"", "null")]
    [InlineData("without a setting", "\"systemFirst\":true,", "")]
    [InlineData("with a setting that is a number", "\"separateGroups\":false", "\"separateGroups\":0")]
    [InlineData("with a field the protocol does not define", "\"version\":4", "\"version\":4,\"scope\":1")]
    public void DecodeMessageToHost_WhenAnOrganizeUsingsRequestIsMalformed_ShouldThrowInvalidMessage(string request, string from, string to)
    {
        // Arrange
        string line = RequestLine.Replace(from, to, StringComparison.Ordinal);

        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(line != RequestLine, $"{request}: the line does not hold what the case changes");
        Assert.Throws<InvalidMessageException>(Act);
    }

    /// <summary>Covers USINGS-041.</summary>
    [Theory]
    [InlineData("organized", """{"kind":"organized","edits":[{"start":0,"end":14,"text":"using System;\n"}],"removedCount":2,"leftUndone":["errors","preprocessorDirectives"]}""")]
    [InlineData("cancelled", """{"kind":"cancelled"}""")]
    [InlineData("failed", """{"kind":"failed","message":"a directive is broken"}""")]
    public void EncodeLine_WhenMessageIsOrganizeUsingsResponse_ShouldProduceTheWireFormat(string kind, string expected)
    {
        // Arrange
        OrganizeUsingsOutcome outcome = kind switch
        {
            "organized" => new OrganizeUsingsOutcome.Organized([new DocumentChange(0, 14, "using System;\n")], 2, [UsingsLeftUndone.Errors, UsingsLeftUndone.PreprocessorDirectives]),
            "cancelled" => new OrganizeUsingsOutcome.Cancelled(),
            _ => new OrganizeUsingsOutcome.Failed("a directive is broken"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new OrganizeUsingsResponse(9, outcome)));

        // Assert
        Assert.Equal("""{"type":"organizeUsingsResponse","body":{"requestId":9,"outcome":""" + expected + "}}\n", line);
    }
}
