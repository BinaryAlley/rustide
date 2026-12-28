using System.Text;
using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads a request for the places of a rename and writes its answer (RENAME-026, RENAME-027 and
/// RENAME-030). The JSON is that of <c>rename_places.rs</c> in the tests of the Rust crate <c>rustide-host-protocol</c>.
/// </summary>
public sealed class MessageCodecRenamePlacesTests
{
    private const string Request =
        """{"type":"renamePlacesRequest","body":{"requestId":7,"path":"C:/Sample/Basket.cs","version":4,"position":13,"""
        + "\"includeOverloads\":false,\"includeComments\":true,\"includeStrings\":false}}";

    private const string FoundBody =
        """{"requestId":7,"outcome":{"kind":"found","name":"Basket","start":13,"end":19,"overloads":"none","typeFile":"same","files":["""
        + """{"path":"C:/Sample/Basket.cs","version":4,"textHash":null,"places":[{"start":13,"end":19,"kind":"code"},{"start":30,"end":36,"kind":"comment"}]},"""
        + """{"path":"C:/Sample/é𝄞.cs","version":null,"textHash":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","""
        + "\"places\":[{\"start\":0,\"end\":4294967295,\"kind\":\"string\"}]}]}}";

    /// <summary>Covers RENAME-026: each check box has its own value.</summary>
    [Theory]
    [InlineData(true, false, false)]
    [InlineData(false, true, false)]
    [InlineData(false, false, true)]
    public void DecodeMessageToHost_WhenLineIsRenamePlacesRequest_ShouldReturnTheRequest(bool includeOverloads, bool includeComments, bool includeStrings)
    {
        // Arrange
        string line = Request.Replace(
            "\"includeOverloads\":false,\"includeComments\":true,\"includeStrings\":false",
            $"\"includeOverloads\":{Written(includeOverloads)},\"includeComments\":{Written(includeComments)},\"includeStrings\":{Written(includeStrings)}",
            StringComparison.Ordinal);

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.Equal(new RenamePlacesRequest(7, "C:/Sample/Basket.cs", 4, 13, includeOverloads, includeComments, includeStrings), message);
    }

    /// <summary>Covers RENAME-026.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenARenamePlacesRequestHasTheLargestValues_ShouldReturnTheRequest()
    {
        // Arrange
        const string Line = """{"type":"renamePlacesRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615,"""
            + "\"position\":4294967295,\"includeOverloads\":true,\"includeComments\":true,\"includeStrings\":true}}";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(Line);

        // Assert
        Assert.Equal(new RenamePlacesRequest(ulong.MaxValue, "é𝄞", ulong.MaxValue, uint.MaxValue, true, true, true), message);
    }

    /// <summary>Covers RENAME-026.</summary>
    [Theory]
    [InlineData("without its number", "\"requestId\":7,", "")]
    [InlineData("without its path", "\"path\":\"C:/Sample/Basket.cs\",", "")]
    [InlineData("with a null path", "\"C:/Sample/Basket.cs\"", "null")]
    [InlineData("without its version", "\"version\":4,", "")]
    [InlineData("with a null version", "\"version\":4", "\"version\":null")]
    [InlineData("with a negative version", "\"version\":4", "\"version\":-4")]
    [InlineData("with a version past 64 bits", "\"version\":4", "\"version\":18446744073709551616")]
    [InlineData("without its position", "\"position\":13,", "")]
    [InlineData("with a negative position", "\"position\":13", "\"position\":-13")]
    [InlineData("with a position past 32 bits", "\"position\":13", "\"position\":4294967296")]
    [InlineData("with a position that is not whole", "\"position\":13", "\"position\":13.5")]
    [InlineData("that says nothing about overloads", "\"includeOverloads\":false,", "")]
    [InlineData("that says nothing about comments", "\"includeComments\":true,", "")]
    [InlineData("that says nothing about strings", ",\"includeStrings\":false", "")]
    [InlineData("with overloads that are null", "\"includeOverloads\":false", "\"includeOverloads\":null")]
    [InlineData("with comments that are a number", "\"includeComments\":true", "\"includeComments\":1")]
    [InlineData("with strings that are text", "\"includeStrings\":false", "\"includeStrings\":\"false\"")]
    [InlineData("with a new name, which the other request has", "\"position\":13", "\"position\":13,\"newName\":\"Hamper\"")]
    [InlineData("with a field the protocol does not define", "\"position\":13", "\"position\":13,\"renameFile\":true")]
    [InlineData("with a type in other letters", "renamePlacesRequest", "RenamePlacesRequest")]
    [InlineData("that is the answer", "renamePlacesRequest", "renamePlacesResponse")]
    public void DecodeMessageToHost_WhenARenamePlacesRequestIsMalformed_ShouldThrowInvalidMessage(string request, string from, string to)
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

    /// <summary>Covers RENAME-027 and RENAME-030: places in several files, and every other ending. What is missing is written as null.</summary>
    [Theory]
    [InlineData("found", FoundBody)]
    [InlineData("no name", """{"requestId":7,"outcome":{"kind":"notRenamable","reason":"noName","name":null}}""")]
    [InlineData("a library", """{"requestId":7,"outcome":{"kind":"notRenamable","reason":"library","name":"Trim"}}""")]
    [InlineData("too many", """{"requestId":7,"outcome":{"kind":"tooMany"}}""")]
    [InlineData("cancelled", """{"requestId":7,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}""")]
    public void EncodeLine_WhenMessageIsRenamePlacesResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        RenamePlacesOutcome outcome = kind switch
        {
            "found" => new RenamePlacesOutcome.Found(
                "Basket",
                13,
                19,
                RenameOverloads.None,
                RenameTypeFile.Same,
                [
                    new FilePlaces("C:/Sample/Basket.cs", 4, null, [new RenamePlace(13, 19, RenamePlaceKind.Code), new RenamePlace(30, 36, RenamePlaceKind.Comment)]),
                    new FilePlaces(
                        "C:/Sample/é𝄞.cs",
                        null,
                        "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                        [new RenamePlace(0, uint.MaxValue, RenamePlaceKind.String)]),
                ]),
            "no name" => new RenamePlacesOutcome.NotRenamable(RenameObstacle.NoName, null),
            "a library" => new RenamePlacesOutcome.NotRenamable(RenameObstacle.Library, "Trim"),
            "too many" => new RenamePlacesOutcome.TooMany(),
            "cancelled" => new RenamePlacesOutcome.Cancelled(),
            _ => new RenamePlacesOutcome.Failed("é𝄞"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new RenamePlacesResponse(7, outcome)));

        // Assert
        Assert.Equal("""{"type":"renamePlacesResponse","body":""" + expectedBody + "}\n", line);
        RenamePlacesResponse? readBack = JsonSerializer.Deserialize(expectedBody, HostOutput.TypeInfoOf<RenamePlacesResponse>());
        Assert.Equal(7UL, readBack?.RequestId);
        Assert.IsType(outcome.GetType(), readBack?.Outcome);
    }

    /// <summary>Covers RENAME-027: the names of what is told about overloads and about the type's file.</summary>
    [Theory]
    [InlineData("optional", null, "\"overloads\":\"optional\",\"typeFile\":null")]
    [InlineData("always", null, "\"overloads\":\"always\",\"typeFile\":null")]
    [InlineData("none", "different", "\"overloads\":\"none\",\"typeFile\":\"different\"")]
    public void EncodeLine_WhenARenamePlacesResponseTellsAboutOverloadsAndTheFile_ShouldProduceTheWireFormat(string overloads, string? typeFile, string written)
    {
        // Arrange
        string named = overloads switch { "optional" => RenameOverloads.Optional, "always" => RenameOverloads.Always, _ => RenameOverloads.None };
        RenamePlacesOutcome outcome = new RenamePlacesOutcome.Found("Add", 3, 6, named, typeFile is null ? null : RenameTypeFile.Different, []);

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new RenamePlacesResponse(7, outcome)));

        // Assert
        string expectedBody = "{\"requestId\":7,\"outcome\":{\"kind\":\"found\",\"name\":\"Add\",\"start\":3,\"end\":6," + written + ",\"files\":[]}}";
        Assert.Equal("""{"type":"renamePlacesResponse","body":""" + expectedBody + "}\n", line);
    }

    private static string Written(bool value) => value ? "true" : "false";
}
