using System.Text;
using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads a request for what a quick action changes and writes its answer (QUICKACT-025). The
/// JSON is that of <c>quick_action_changes.rs</c> in the tests of the Rust crate <c>rustide-host-protocol</c>.
/// </summary>
public sealed class MessageCodecQuickActionChangesTests
{
    private const string Request =
        """{"type":"quickActionChangesRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4,"list":5,"action":1,"fixAll":null}}""";

    private const string ChangesBody =
        """{"requestId":7,"outcome":{"kind":"changes","files":["""
        + """{"path":"C:/Sample/Shelf.cs","version":4,"textHash":null,"edits":[{"start":3,"end":5,"text":"\n    "},{"start":9,"end":4294967295,"text":""}]},"""
        + """{"path":"C:/Sample/é𝄞.cs","version":null,"textHash":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","edits":[{"start":0,"end":0,"text":"é𝄞"}]}],"warnings":"""
        + """["May change what the code means."],"newName":{"path":"C:/Sample/Shelf.cs","position":12}}}""";

    /// <summary>Covers QUICKACT-025: one place, and every scope.</summary>
    [Theory]
    [InlineData("null", null)]
    [InlineData("\"document\"", "document")]
    [InlineData("\"project\"", "project")]
    [InlineData("\"solution\"", "solution")]
    [InlineData("\"containingMember\"", "containingMember")]
    [InlineData("\"containingType\"", "containingType")]
    public void DecodeMessageToHost_WhenLineIsQuickActionChangesRequest_ShouldReturnTheRequest(string written, string? fixAll)
    {
        // Arrange
        string line = Request.Replace("\"fixAll\":null", $"\"fixAll\":{written}", StringComparison.Ordinal);

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.Equal(new QuickActionChangesRequest(7, "C:/Sample/Shelf.cs", 4, 5, 1, fixAll), message);
    }

    /// <summary>Covers QUICKACT-025.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenAQuickActionChangesRequestHasTheLargestValues_ShouldReturnTheRequest()
    {
        // Arrange
        const string Line = """{"type":"quickActionChangesRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615,"list":"""
            + """18446744073709551615,"action":4294967295,"fixAll":"solution"}}""";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(Line);

        // Assert
        Assert.Equal(new QuickActionChangesRequest(ulong.MaxValue, "é𝄞", ulong.MaxValue, ulong.MaxValue, uint.MaxValue, FixAllScope.Solution), message);
    }

    /// <summary>Covers QUICKACT-025.</summary>
    [Theory]
    [InlineData("without its number", "\"requestId\":7,", "")]
    [InlineData("without its path", "\"path\":\"C:/Sample/Shelf.cs\",", "")]
    [InlineData("with a null path", "\"C:/Sample/Shelf.cs\"", "null")]
    [InlineData("without its version", "\"version\":4,", "")]
    [InlineData("with a negative version", "\"version\":4", "\"version\":-4")]
    [InlineData("without its list", "\"list\":5,", "")]
    [InlineData("with a null list", "\"list\":5", "\"list\":null")]
    [InlineData("with a negative list", "\"list\":5", "\"list\":-5")]
    [InlineData("with a list past 64 bits", "\"list\":5", "\"list\":18446744073709551616")]
    [InlineData("without its action", "\"action\":1,", "")]
    [InlineData("with a negative action", "\"action\":1", "\"action\":-1")]
    [InlineData("with an action past 32 bits", "\"action\":1", "\"action\":4294967296")]
    [InlineData("with a title as its action", "\"action\":1", "\"action\":\"Add a type\"")]
    [InlineData("that says nothing about other places", ",\"fixAll\":null", "")]
    [InlineData("with a scope the protocol does not define", "\"fixAll\":null", "\"fixAll\":\"file\"")]
    [InlineData("with a scope in other letters", "\"fixAll\":null", "\"fixAll\":\"Document\"")]
    [InlineData("with an empty scope", "\"fixAll\":null", "\"fixAll\":\"\"")]
    [InlineData("with a scope that is a flag", "\"fixAll\":null", "\"fixAll\":true")]
    [InlineData("with several scopes", "\"fixAll\":null", "\"fixAll\":[\"document\"]")]
    [InlineData("with a field the protocol does not define", "\"action\":1", "\"action\":1,\"title\":\"Add a type\"")]
    [InlineData("with a type in other letters", "quickActionChangesRequest", "QuickActionChangesRequest")]
    [InlineData("that is the answer", "quickActionChangesRequest", "quickActionChangesResponse")]
    public void DecodeMessageToHost_WhenAQuickActionChangesRequestIsMalformed_ShouldThrowInvalidMessage(string request, string from, string to)
    {
        // Arrange
        string line = Request.Replace(from, to, StringComparison.Ordinal);
        MessageCodec.DecodeMessageToHost(Request);

        // Act
        void Act() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(line != Request, $"{request}: the line does not hold what the case changes");
        InvalidMessageException exception = Assert.Throws<InvalidMessageException>(Act);
        Assert.False(string.IsNullOrWhiteSpace(exception.Message), request);
    }

    /// <summary>
    /// Covers QUICKACT-025, RENAME-029 and RENAME-030: every ending and reason, and a missing version, hash or new name as null. An edit
    /// is the <see cref="DocumentChange"/> that other messages have too.
    /// </summary>
    [Theory]
    [InlineData("changes", ChangesBody)]
    [InlineData("changes with nothing else", """{"requestId":7,"outcome":{"kind":"changes","files":[],"warnings":[],"newName":null}}""")]
    [InlineData("nothing", """{"requestId":7,"outcome":{"kind":"nothing"}}""")]
    [InlineData("files", """{"requestId":7,"outcome":{"kind":"notPossible","reason":"files"}}""")]
    [InlineData("a project", """{"requestId":7,"outcome":{"kind":"notPossible","reason":"project"}}""")]
    [InlineData("something else", """{"requestId":7,"outcome":{"kind":"notPossible","reason":"other"}}""")]
    [InlineData("too many", """{"requestId":7,"outcome":{"kind":"notPossible","reason":"tooMany"}}""")]
    [InlineData("expired", """{"requestId":7,"outcome":{"kind":"expired"}}""")]
    [InlineData("cancelled", """{"requestId":7,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}""")]
    public void EncodeLine_WhenMessageIsQuickActionChangesResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        QuickActionChangesOutcome outcome = kind switch
        {
            "changes" => new QuickActionChangesOutcome.Changes(
                [
                    new FileEdits("C:/Sample/Shelf.cs", 4, null, [new DocumentChange(3, 5, "\n    "), new DocumentChange(9, uint.MaxValue, "")]),
                    new FileEdits("C:/Sample/é𝄞.cs", null, "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08", [new DocumentChange(0, 0, "é𝄞")]),
                ],
                ["May change what the code means."],
                new NewNamePlace("C:/Sample/Shelf.cs", 12)),
            "changes with nothing else" => new QuickActionChangesOutcome.Changes([], [], null),
            "nothing" => new QuickActionChangesOutcome.Nothing(),
            "files" => new QuickActionChangesOutcome.NotPossible(QuickActionObstacle.Files),
            "a project" => new QuickActionChangesOutcome.NotPossible(QuickActionObstacle.Project),
            "something else" => new QuickActionChangesOutcome.NotPossible(QuickActionObstacle.Other),
            "too many" => new QuickActionChangesOutcome.NotPossible(QuickActionObstacle.TooMany),
            "expired" => new QuickActionChangesOutcome.Expired(),
            "cancelled" => new QuickActionChangesOutcome.Cancelled(),
            _ => new QuickActionChangesOutcome.Failed("é𝄞"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new QuickActionChangesResponse(7, outcome)));

        // Assert
        Assert.Equal("""{"type":"quickActionChangesResponse","body":""" + expectedBody + "}\n", line);
        QuickActionChangesResponse? readBack = JsonSerializer.Deserialize(expectedBody, HostOutput.TypeInfoOf<QuickActionChangesResponse>());
        Assert.Equal(7UL, readBack?.RequestId);
        Assert.IsType(outcome.GetType(), readBack?.Outcome);
    }
}
