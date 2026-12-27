using System.Text;
using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads a request for the quick actions of a place and writes its answer (QUICKACT-022 and
/// QUICKACT-023). The JSON is that of <c>quick_actions.rs</c> in the tests of the Rust crate <c>rustide-host-protocol</c>.
/// </summary>
public sealed class MessageCodecQuickActionsTests
{
    private const string Request = """{"type":"quickActionsRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4,"start":3,"end":9}}""";

    private const string EveryKindBody =
        """{"requestId":7,"outcome":{"kind":"listed","list":5,"actions":["""
        + """{"action":0,"title":"Add a type","group":0,"kind":"error","diagnostic":{"id":"CS0246","message":"no such type","start":3,"end":8},"fixAllScopes":[],"children":["""
        + """{"action":1,"title":"Here","group":0,"kind":"error","diagnostic":{"id":"CS0246","message":"no such type","start":3,"end":8},"fixAllScopes":[],"children":["""
        + """{"action":2,"title":"As a class","group":1,"kind":"error","diagnostic":{"id":"CS0246","message":"no such type","start":3,"end":8},"fixAllScopes":[],"children":[]}]}]},"""
        + """{"action":3,"title":"Remove 'late'","group":1,"kind":"warning","diagnostic":{"id":"CS0219","message":"never used","start":20,"end":20},"fixAllScopes":"""
        + """["document","project","solution","containingMember","containingType"],"children":[]},"""
        + """{"action":4,"title":"é𝄞","group":2,"kind":"refactoring","diagnostic":null,"fixAllScopes":[],"children":[]},"""
        + """{"action":5,"title":"Remove what is not needed","group":3,"kind":"suggestion","diagnostic":{"id":"CS8019","message":"not needed","start":0,"end":4294967295},"fixAllScopes":"""
        + """["solution"],"children":[]}]}}""";

    /// <summary>Covers QUICKACT-022: a selection, the place of a caret, and places that make no sense, which the host answers.</summary>
    [Theory]
    [InlineData("a selection", Request, 7UL, "C:/Sample/Shelf.cs", 4UL, 3U, 9U)]
    [InlineData("a caret", """{"type":"quickActionsRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4,"start":0,"end":0}}""", 7UL, "C:/Sample/Shelf.cs", 4UL, 0U, 0U)]
    [InlineData("an end before the start", """{"type":"quickActionsRequest","body":{"requestId":7,"path":"p","version":4,"start":9,"end":3}}""", 7UL, "p", 4UL, 9U, 3U)]
    [InlineData("the largest values in another order", """{"type":"quickActionsRequest","body":{"end":4294967295,"start":4294967295,"version":18446744073709551615,"path":"é𝄞","requestId":18446744073709551615}}""", ulong.MaxValue, "é𝄞", ulong.MaxValue, uint.MaxValue, uint.MaxValue)]
    public void DecodeMessageToHost_WhenLineIsQuickActionsRequest_ShouldReturnTheRequest(string values, string line, ulong requestId, string path, ulong version, uint start, uint end)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(new QuickActionsRequest(requestId, path, version, start, end).Equals(message), $"{values}: got {message}");
    }

    /// <summary>Covers QUICKACT-022.</summary>
    [Theory]
    [InlineData("without its number", "\"requestId\":7,", "")]
    [InlineData("without its path", "\"path\":\"C:/Sample/Shelf.cs\",", "")]
    [InlineData("with a null path", "\"C:/Sample/Shelf.cs\"", "null")]
    [InlineData("without its version", "\"version\":4,", "")]
    [InlineData("with a negative version", "\"version\":4", "\"version\":-4")]
    [InlineData("with a version past 64 bits", "\"version\":4", "\"version\":18446744073709551616")]
    [InlineData("with a version that is text", "\"version\":4", "\"version\":\"4\"")]
    [InlineData("without its start", "\"start\":3,", "")]
    [InlineData("without its end", ",\"end\":9", "")]
    [InlineData("with a null end", "\"end\":9", "\"end\":null")]
    [InlineData("with a negative start", "\"start\":3", "\"start\":-3")]
    [InlineData("with a start past 32 bits", "\"start\":3", "\"start\":4294967296")]
    [InlineData("with an end past 32 bits", "\"end\":9", "\"end\":4294967296")]
    [InlineData("with a start that is not whole", "\"start\":3", "\"start\":3.5")]
    [InlineData("with a line, which the host finds itself", "\"end\":9", "\"end\":9,\"line\":1")]
    [InlineData("with its start twice", "\"start\":3", "\"start\":3,\"start\":4")]
    [InlineData("with a type in other letters", "quickActionsRequest", "QuickActionsRequest")]
    [InlineData("that is the answer", "quickActionsRequest", "quickActionsResponse")]
    public void DecodeMessageToHost_WhenAQuickActionsRequestIsMalformed_ShouldThrowInvalidMessage(string request, string from, string to)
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

    /// <summary>Covers QUICKACT-023: every ending, every kind and scope, children in three levels, and a missing diagnostic as null.</summary>
    [Theory]
    [InlineData("every kind", EveryKindBody)]
    [InlineData("nothing", """{"requestId":7,"outcome":{"kind":"listed","list":18446744073709551615,"actions":[]}}""")]
    [InlineData("cancelled", """{"requestId":7,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}""")]
    public void EncodeLine_WhenMessageIsQuickActionsResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        QuickActionDiagnostic missingType = new("CS0246", "no such type", 3, 8);
        QuickAction asAClass = new(2, "As a class", 1, QuickActionKind.Error, missingType, [], []);
        QuickAction here = new(1, "Here", 0, QuickActionKind.Error, missingType, [], [asAClass]);
        QuickActionsOutcome outcome = kind switch
        {
            "every kind" => new QuickActionsOutcome.Listed(
                5,
                [
                    new QuickAction(0, "Add a type", 0, QuickActionKind.Error, missingType, [], [here]),
                    new QuickAction(
                        3,
                        "Remove 'late'",
                        1,
                        QuickActionKind.Warning,
                        new QuickActionDiagnostic("CS0219", "never used", 20, 20),
                        [FixAllScope.Document, FixAllScope.Project, FixAllScope.Solution, FixAllScope.ContainingMember, FixAllScope.ContainingType],
                        []),
                    new QuickAction(4, "é𝄞", 2, QuickActionKind.Refactoring, null, [], []),
                    new QuickAction(
                        5,
                        "Remove what is not needed",
                        3,
                        QuickActionKind.Suggestion,
                        new QuickActionDiagnostic("CS8019", "not needed", 0, uint.MaxValue),
                        [FixAllScope.Solution],
                        []),
                ]),
            "nothing" => new QuickActionsOutcome.Listed(ulong.MaxValue, []),
            "cancelled" => new QuickActionsOutcome.Cancelled(),
            _ => new QuickActionsOutcome.Failed("é𝄞"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new QuickActionsResponse(7, outcome)));

        // Assert
        Assert.Equal("""{"type":"quickActionsResponse","body":""" + expectedBody + "}\n", line);
        QuickActionsResponse? readBack = JsonSerializer.Deserialize(expectedBody, HostOutput.TypeInfoOf<QuickActionsResponse>());
        Assert.Equal(7UL, readBack?.RequestId);
        Assert.IsType(outcome.GetType(), readBack?.Outcome);
    }
}
