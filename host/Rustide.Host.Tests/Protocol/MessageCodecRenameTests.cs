using System.Text;
using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads a request for the edits of a rename and writes its answer (RENAME-028 to RENAME-030).
/// The JSON is that of <c>rename_edits.rs</c> in the tests of the Rust crate <c>rustide-host-protocol</c>.
/// </summary>
public sealed class MessageCodecRenameTests
{
    private const string Request =
        """{"type":"renameRequest","body":{"requestId":7,"path":"C:/Sample/Basket.cs","version":4,"position":13,"""
        + "\"includeOverloads\":false,\"includeComments\":true,\"includeStrings\":false,\"newName\":\"Hamper\"}}";

    private const string RenamedBody =
        """{"requestId":7,"outcome":{"kind":"renamed","files":["""
        + """{"path":"C:/Sample/Basket.cs","version":4,"textHash":null,"edits":[{"start":13,"end":19,"text":"Hamper"},{"start":30,"end":4294967295,"text":""}]},"""
        + """{"path":"C:/Sample/é𝄞.cs","version":null,"textHash":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","edits":[{"start":0,"end":0,"text":"this."}]}],"""
        + "\"conflicts\":[{\"path\":\"C:/Sample/Hamper.cs\",\"start\":21,\"end\":27}],\"hasMoreConflicts\":true}}";

    /// <summary>Covers RENAME-028: a name that cannot be one, or that is too long, is read too, since the answer says so.</summary>
    [Theory]
    [InlineData("a name", "Hamper", 1)]
    [InlineData("an empty name", "", 1)]
    [InlineData("a name with other characters", "é𝄞", 1)]
    [InlineData("a name of more than 512 units", "a", 513)]
    public void DecodeMessageToHost_WhenLineIsRenameRequest_ShouldReturnTheRequest(string testCase, string name, int count)
    {
        // Arrange
        string newName = string.Concat(Enumerable.Repeat(name, count));
        string line = Request.Replace("Hamper", newName, StringComparison.Ordinal);

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(new RenameRequest(7, "C:/Sample/Basket.cs", 4, 13, false, true, false, newName).Equals(message), testCase);
    }

    /// <summary>Covers RENAME-028.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenARenameRequestHasTheLargestValues_ShouldReturnTheRequest()
    {
        // Arrange
        const string Line = """{"type":"renameRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615,"position":4294967295,"""
            + "\"includeOverloads\":true,\"includeComments\":true,\"includeStrings\":true,\"newName\":\"é𝄞\"}}";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(Line);

        // Assert
        Assert.Equal(new RenameRequest(ulong.MaxValue, "é𝄞", ulong.MaxValue, uint.MaxValue, true, true, true, "é𝄞"), message);
    }

    /// <summary>Covers RENAME-028.</summary>
    [Theory]
    [InlineData("without its number", "\"requestId\":7,", "")]
    [InlineData("without its path", "\"path\":\"C:/Sample/Basket.cs\",", "")]
    [InlineData("without its version", "\"version\":4,", "")]
    [InlineData("with a negative version", "\"version\":4", "\"version\":-4")]
    [InlineData("without its position", "\"position\":13,", "")]
    [InlineData("with a position past 32 bits", "\"position\":13", "\"position\":4294967296")]
    [InlineData("that says nothing about overloads", "\"includeOverloads\":false,", "")]
    [InlineData("that says nothing about comments", "\"includeComments\":true,", "")]
    [InlineData("that says nothing about strings", "\"includeStrings\":false,", "")]
    [InlineData("with strings that are null", "\"includeStrings\":false", "\"includeStrings\":null")]
    [InlineData("without its new name", ",\"newName\":\"Hamper\"", "")]
    [InlineData("with a new name that is null", "\"Hamper\"", "null")]
    [InlineData("with a new name that is a number", "\"Hamper\"", "1")]
    [InlineData("with a field the protocol does not define", "\"newName\":\"Hamper\"", "\"newName\":\"Hamper\",\"renameFile\":true")]
    [InlineData("with a type in other letters", "renameRequest", "RenameRequest")]
    [InlineData("that is the answer", "renameRequest", "renameResponse")]
    public void DecodeMessageToHost_WhenARenameRequestIsMalformed_ShouldThrowInvalidMessage(string request, string from, string to)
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

    /// <summary>Covers RENAME-029 and RENAME-030: every ending. An edit is the <see cref="DocumentChange"/> that other messages have too.</summary>
    [Theory]
    [InlineData("edits and a conflict", RenamedBody)]
    [InlineData("no edits", """{"requestId":7,"outcome":{"kind":"renamed","files":[],"conflicts":[],"hasMoreConflicts":false}}""")]
    [InlineData("a name that cannot be one", """{"requestId":7,"outcome":{"kind":"invalidName"}}""")]
    [InlineData("no name", """{"requestId":7,"outcome":{"kind":"notRenamable","reason":"noName","name":null}}""")]
    [InlineData("a library", """{"requestId":7,"outcome":{"kind":"notRenamable","reason":"library","name":"Trim"}}""")]
    [InlineData("too many", """{"requestId":7,"outcome":{"kind":"tooMany"}}""")]
    [InlineData("cancelled", """{"requestId":7,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}""")]
    public void EncodeLine_WhenMessageIsRenameResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        RenameOutcome outcome = kind switch
        {
            "edits and a conflict" => new RenameOutcome.Renamed(
                [
                    new FileEdits("C:/Sample/Basket.cs", 4, null, [new DocumentChange(13, 19, "Hamper"), new DocumentChange(30, uint.MaxValue, "")]),
                    new FileEdits("C:/Sample/é𝄞.cs", null, "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08", [new DocumentChange(0, 0, "this.")]),
                ],
                [new RenameConflict("C:/Sample/Hamper.cs", 21, 27)],
                true),
            "no edits" => new RenameOutcome.Renamed([], [], false),
            "a name that cannot be one" => new RenameOutcome.InvalidName(),
            "no name" => new RenameOutcome.NotRenamable(RenameObstacle.NoName, null),
            "a library" => new RenameOutcome.NotRenamable(RenameObstacle.Library, "Trim"),
            "too many" => new RenameOutcome.TooMany(),
            "cancelled" => new RenameOutcome.Cancelled(),
            _ => new RenameOutcome.Failed("é𝄞"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new RenameResponse(7, outcome)));

        // Assert
        Assert.Equal("""{"type":"renameResponse","body":""" + expectedBody + "}\n", line);
        RenameResponse? readBack = JsonSerializer.Deserialize(expectedBody, HostOutput.TypeInfoOf<RenameResponse>());
        Assert.Equal(7UL, readBack?.RequestId);
        Assert.IsType(outcome.GetType(), readBack?.Outcome);
    }
}
