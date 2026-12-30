using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads requests for the methods that use a member and writes their answers at the limits of the
/// protocol (REFHINT-033). The JSON is that of the tests of the Rust crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class MessageCodecCallersLimitsTests
{
    private const string WellFormed =
        """{"type":"findCallersRequest","body":{"requestId":18446744073709551615,"path":"C:/Sample/é𝄞.cs","version":18446744073709551615,"position":4294967295,"projectPaths":["C:/Sample/Tests.csproj",""]}}""";

    private const string Projects = """["C:/Sample/Tests.csproj",""]""";

    /// <summary>Covers REFHINT-033: the largest numbers, other characters and any number of projects are kept.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenARequestForCallersIsAtItsLargest_ShouldKeepEveryValue()
    {
        // Arrange
        string many = $"[{string.Join(',', Enumerable.Repeat("\"C:/Sample/Tests.csproj\"", 10_000))}]";
        (string Line, string[] Projects)[] cases =
        [
            (WellFormed, ["C:/Sample/Tests.csproj", ""]),
            (WellFormed.Replace(Projects, "[]", StringComparison.Ordinal), []),
            (WellFormed.Replace(Projects, many, StringComparison.Ordinal), [.. Enumerable.Repeat("C:/Sample/Tests.csproj", 10_000)]),
        ];

        foreach ((string line, string[] projects) in cases)
        {
            // Act
            IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

            // Assert
            FindCallersRequest request = Assert.IsType<FindCallersRequest>(message);
            Assert.Equal((ulong.MaxValue, "C:/Sample/é𝄞.cs", ulong.MaxValue, uint.MaxValue), (request.RequestId, request.Path, request.Version, request.Position));
            Assert.Equal(projects, request.ProjectPaths);
        }
    }

    /// <summary>Covers REFHINT-033: a request that leaves something out, has a wrong type or says more than the protocol defines is no message.</summary>
    [Theory]
    [InlineData("without its number", "\"requestId\":18446744073709551615,", "")]
    [InlineData("with a negative number", "\"requestId\":18446744073709551615", "\"requestId\":-7")]
    [InlineData("with a number past 64 bits", "\"requestId\":18446744073709551615", "\"requestId\":18446744073709551616")]
    [InlineData("without its path", "\"path\":\"C:/Sample/é𝄞.cs\",", "")]
    [InlineData("with a null path", "\"C:/Sample/é𝄞.cs\"", "null")]
    [InlineData("without its version", "\"version\":18446744073709551615,", "")]
    [InlineData("with a version that is text", "\"version\":18446744073709551615", "\"version\":\"4\"")]
    [InlineData("without its position", "\"position\":4294967295,", "")]
    [InlineData("with a negative position", "4294967295", "-1")]
    [InlineData("with a position past 32 bits", "4294967295", "4294967296")]
    [InlineData("with a position that is not whole", "4294967295", "1.5")]
    [InlineData("without its projects", ",\"projectPaths\":[\"C:/Sample/Tests.csproj\",\"\"]", "")]
    [InlineData("with null projects", Projects, "null")]
    [InlineData("with one project in place of a list", Projects, "\"C:/Sample/Tests.csproj\"")]
    [InlineData("with a project that is null", Projects, "[null]")]
    [InlineData("with a project that is a number", Projects, "[1]")]
    [InlineData("with the limit of counting", "\"position\":4294967295", "\"position\":4294967295,\"limit\":99")]
    [InlineData("that is the answer", "findCallersRequest", "findCallersResponse")]
    [InlineData("that is cut off", "\"\"]}}", "\"")]
    public void DecodeMessageToHost_WhenARequestForCallersIsMalformed_ShouldThrowInvalidMessage(string request, string from, string to)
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

    /// <summary>Covers REFHINT-033: an answer without methods, with the same one for two projects and with other characters.</summary>
    [Fact]
    public void EncodeLine_WhenMessageAnswersWhichMethodsUseAMember_ShouldProduceTheWireFormat()
    {
        // Arrange
        (FindCallersOutcome Outcome, string Expected)[] cases =
        [
            (new FindCallersOutcome.Completed([]), """{"kind":"completed","callers":[]}"""),
            (
                new FindCallersOutcome.Completed([new CallingMethod("C:/A.csproj", "é𝄞.Inner", "Runs"), new CallingMethod("C:/B.csproj", "é𝄞.Inner", "Runs")]),
                """{"kind":"completed","callers":[{"projectPath":"C:/A.csproj","typeName":"é𝄞.Inner","methodName":"Runs"},{"projectPath":"C:/B.csproj","typeName":"é𝄞.Inner","methodName":"Runs"}]}"""),
            (new FindCallersOutcome.Failed("é𝄞\n"), """{"kind":"failed","message":"é𝄞\n"}"""),
        ];

        foreach ((FindCallersOutcome outcome, string expected) in cases)
        {
            // Act
            string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new FindCallersResponse(ulong.MaxValue, outcome)));

            // Assert
            Assert.Equal("""{"type":"findCallersResponse","body":{"requestId":18446744073709551615,"outcome":""" + expected + "}}\n", line);
        }
    }
}
