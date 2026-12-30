using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads requests to organize using directives and writes their answers at the limits of the
/// protocol (USINGS-040 to USINGS-042). The JSON is that of the tests of the Rust crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class MessageCodecUsingsLimitsTests
{
    private const string WellFormed =
        """{"type":"organizeUsingsRequest","body":{"requestId":7,"path":"C:/Sample/é𝄞.cs","version":18446744073709551615,"action":"removeAndSort","systemFirst":true,"separateGroups":false}}""";

    /// <summary>Covers USINGS-040: each action with each choice.</summary>
    [Theory]
    [InlineData("removeAndSort", true, false)]
    [InlineData("removeAndSort", false, true)]
    [InlineData("sort", true, true)]
    [InlineData("sort", false, false)]
    public void DecodeMessageToHost_WhenLineAsksToOrganizeUsings_ShouldKeepEveryValue(string action, bool systemFirst, bool separateGroups)
    {
        // Arrange
        string line = WellFormed
            .Replace("removeAndSort", action, StringComparison.Ordinal)
            .Replace("\"systemFirst\":true", systemFirst ? "\"systemFirst\":true" : "\"systemFirst\":false", StringComparison.Ordinal)
            .Replace("\"separateGroups\":false", separateGroups ? "\"separateGroups\":true" : "\"separateGroups\":false", StringComparison.Ordinal);

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.Equal(new OrganizeUsingsRequest(7, "C:/Sample/é𝄞.cs", ulong.MaxValue, action, systemFirst, separateGroups), message);
    }

    /// <summary>
    /// Covers USINGS-040: a request that leaves something out, has a wrong type or says more than the protocol defines is no message. An action that the
    /// protocol does not define is not among them, because the specification does not say where the host refuses it: see the tests of the session.
    /// </summary>
    [Theory]
    [InlineData("without its number", "\"requestId\":7,", "")]
    [InlineData("with a negative number", "\"requestId\":7", "\"requestId\":-7")]
    [InlineData("with a number past 64 bits", "\"requestId\":7", "\"requestId\":18446744073709551616")]
    [InlineData("without its path", "\"path\":\"C:/Sample/é𝄞.cs\",", "")]
    [InlineData("with a null path", "\"C:/Sample/é𝄞.cs\"", "null")]
    [InlineData("without its version", "\"version\":18446744073709551615,", "")]
    [InlineData("with a version that is text", "18446744073709551615", "\"4\"")]
    [InlineData("without its action", "\"action\":\"removeAndSort\",", "")]
    [InlineData("with a null action", "\"removeAndSort\"", "null")]
    [InlineData("with an action that is a number", "\"removeAndSort\"", "1")]
    [InlineData("that says nothing about System", "\"systemFirst\":true,", "")]
    [InlineData("with a number for System", "\"systemFirst\":true", "\"systemFirst\":1")]
    [InlineData("with a null for System", "\"systemFirst\":true", "\"systemFirst\":null")]
    [InlineData("that says nothing about groups", ",\"separateGroups\":false", "")]
    [InlineData("with a text for groups", "\"separateGroups\":false", "\"separateGroups\":\"false\"")]
    [InlineData("with a field the protocol does not define", "\"requestId\":7", "\"requestId\":7,\"scope\":{\"kind\":\"document\"}")]
    [InlineData("that is the answer", "organizeUsingsRequest", "organizeUsingsResponse")]
    [InlineData("that is cut off", ",\"separateGroups\":false}}", ",\"separ")]
    public void DecodeMessageToHost_WhenARequestToOrganizeUsingsIsMalformed_ShouldThrowInvalidMessage(string request, string from, string to)
    {
        // Arrange
        string line = WellFormed.Replace(from, to, StringComparison.Ordinal);
        MessageCodec.DecodeMessageToHost(WellFormed);

        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(line != WellFormed, $"{request}: the line does not hold what the case changes");
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), request);
    }

    /// <summary>Covers USINGS-041 and USINGS-042: every ending, with the largest numbers and every name.</summary>
    [Theory]
    [InlineData("organized", """{"kind":"organized","edits":[{"start":3,"end":5,"text":"using A;\r\n"},{"start":9,"end":4294967295,"text":""}],"removedCount":4294967295,"leftUndone":["noProject","missingReferences","errors","otherProjects","preprocessorDirectives"]}""")]
    [InlineData("nothing", """{"kind":"organized","edits":[],"removedCount":0,"leftUndone":[]}""")]
    [InlineData("cancelled", """{"kind":"cancelled"}""")]
    [InlineData("failed", """{"kind":"failed","message":"é𝄞"}""")]
    public void EncodeLine_WhenMessageAnswersHowUsingsWereOrganized_ShouldProduceTheWireFormat(string kind, string expectedOutcome)
    {
        // Arrange
        string[] everyName =
        [
            UsingsLeftUndone.NoProject,
            UsingsLeftUndone.MissingReferences,
            UsingsLeftUndone.Errors,
            UsingsLeftUndone.OtherProjects,
            UsingsLeftUndone.PreprocessorDirectives,
        ];
        OrganizeUsingsOutcome outcome = kind switch
        {
            "organized" => new OrganizeUsingsOutcome.Organized(
                [new DocumentChange(3, 5, "using A;\r\n"), new DocumentChange(9, uint.MaxValue, "")], uint.MaxValue, everyName),
            "nothing" => new OrganizeUsingsOutcome.Organized([], 0, []),
            "cancelled" => new OrganizeUsingsOutcome.Cancelled(),
            _ => new OrganizeUsingsOutcome.Failed("é𝄞"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new OrganizeUsingsResponse(ulong.MaxValue, outcome)));

        // Assert
        Assert.Equal("""{"type":"organizeUsingsResponse","body":{"requestId":18446744073709551615,"outcome":""" + expectedOutcome + "}}\n", line);
    }
}
