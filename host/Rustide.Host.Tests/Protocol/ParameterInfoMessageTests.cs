using System.Text;
using System.Text.Json;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>Tests for the messages about the parameters of a call, in <see cref="MessageCodec"/> and <see cref="HostSession"/> (PARAMINFO-014).</summary>
public sealed class ParameterInfoMessageTests
{
    private const string Loose = "class Basket\n{\n    void Add(string label) { }\n    void Fill() { Add(); }\n}\n";

    [Theory]
    [InlineData("typed", """{"type":"parameterInfoRequest","body":{"requestId":6,"path":"C:/a.cs","version":3,"position":10,"typedCharacter":"("}}""", "(")]
    [InlineData("by command", """{"type":"parameterInfoRequest","body":{"typedCharacter":null,"position":10,"version":3,"path":"C:/a.cs","requestId":6}}""", null)]
    public void DecodeMessageToHost_WhenLineIsParameterInfoRequest_ShouldReturnTheRequest(string way, string line, string? typedCharacter)
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.True(new ParameterInfoRequest(6, "C:/a.cs", 3, 10, typedCharacter).Equals(message), $"PARAMINFO-014 {way}: got {message}");
    }

    [Theory]
    [InlineData("no typed character", """{"requestId":6,"path":"C:/a.cs","version":3,"position":10}""")]
    [InlineData("two characters", """{"requestId":6,"path":"C:/a.cs","version":3,"position":10,"typedCharacter":"(("}""")]
    [InlineData("an empty character", """{"requestId":6,"path":"C:/a.cs","version":3,"position":10,"typedCharacter":""}""")]
    [InlineData("no version", """{"requestId":6,"path":"C:/a.cs","position":10,"typedCharacter":null}""")]
    [InlineData("a negative position", """{"requestId":6,"path":"C:/a.cs","version":3,"position":-1,"typedCharacter":null}""")]
    [InlineData("an unknown field", """{"requestId":6,"path":"C:/a.cs","version":3,"position":10,"typedCharacter":null,"extra":1}""")]
    public void DecodeMessageToHost_WhenParameterInfoRequestDoesNotFitTheProtocol_ShouldReject(string flaw, string body)
    {
        // Act
        Exception? exception = Record.Exception(() => MessageCodec.DecodeMessageToHost("""{"type":"parameterInfoRequest","body":""" + body + "}"));

        // Assert
        Assert.True(exception is InvalidMessageException, $"PARAMINFO-014 {flaw}: got {exception}");
    }

    [Theory]
    [InlineData("described", """{"requestId":6,"outcome":{"kind":"described","call":{"start":4,"open":10,"isAttribute":false,"called":0,"overloads":[{"beforeParameters":[{"text":"Add","classification":"method"},{"text":"(","classification":null}],"parameters":[{"name":"label","parts":[{"text":"string label","classification":null}],"takesRest":true,"documentation":[{"text":"A name.","classification":null}]}],"afterParameters":[{"text":")","classification":null}],"documentation":[]}]}}}""")]
    [InlineData("nothing", """{"requestId":6,"outcome":{"kind":"described","call":null}}""")]
    [InlineData("cancelled", """{"requestId":6,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":6,"outcome":{"kind":"failed","message":"no compilation"}}""")]
    public void EncodeLine_WhenMessageIsParameterInfoResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        DescribedParameter parameter = new("label", [new DescriptionPart("string label", null)], true, [new DescriptionPart("A name.", null)]);
        DescribedOverload overload = new([new DescriptionPart("Add", "method"), new DescriptionPart("(", null)], [parameter], [new DescriptionPart(")", null)], []);
        ParameterInfoOutcome outcome = kind switch
        {
            "described" => new ParameterInfoOutcome.Described(new DescribedCall(4, 10, false, 0, [overload])),
            "nothing" => new ParameterInfoOutcome.Described(null),
            "cancelled" => new ParameterInfoOutcome.Cancelled(),
            _ => new ParameterInfoOutcome.Failed("no compilation"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new ParameterInfoResponse(6, outcome)));

        // Assert
        Assert.Equal("""{"type":"parameterInfoResponse","body":""" + expectedBody + "}\n", line);
    }

    /// <summary>Covers PARAMINFO-012 and PARAMINFO-014: each answer belongs to the version asked about, though the document changes right after.</summary>
    [Fact]
    public async Task RunAsync_WhenCallsAreAskedAbout_ShouldAnswerEachRequestWithItsOutcome()
    {
        // Arrange
        uint inside = (uint)Loose.IndexOf("Add();", StringComparison.Ordinal) + 4;
        string[] lines =
        [
            JsonSerializer.Serialize(new { type = "documentOpenedNotification", body = new { path = SampleCode.LoosePath, version = 1UL, text = Loose } }),
            RequestLine(70, 1, inside),
            RequestLine(71, 1, 1),
            RequestLine(72, 2, inside),
            RequestLine(73, 1, 10_000),
            JsonSerializer.Serialize(new
            {
                type = "documentChangedNotification",
                body = new { path = SampleCode.LoosePath, version = 2UL, changes = new[] { new { start = 0U, end = 0U, text = "class More;\n" } } },
            }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        ParameterInfoResponse[] responses = [.. output.ParameterInfoResponses.OrderBy(response => response.RequestId)];
        Assert.Equal([70UL, 71UL, 72UL, 73UL], responses.Select(response => response.RequestId));
        DescribedCall? call = Assert.IsType<ParameterInfoOutcome.Described>(responses[0].Outcome).Call;
        Assert.NotNull(call);
        Assert.Equal((inside - 4, inside - 1), (call.Start, call.Open));
        Assert.Null(Assert.IsType<ParameterInfoOutcome.Described>(responses[1].Outcome).Call);
        Assert.IsType<ParameterInfoOutcome.Cancelled>(responses[2].Outcome);
        Assert.IsType<ParameterInfoOutcome.Failed>(responses[3].Outcome);
    }

    private static string RequestLine(ulong requestId, ulong version, uint position) =>
        JsonSerializer.Serialize(new { type = "parameterInfoRequest", body = new { requestId, path = SampleCode.LoosePath, version, position, typedCharacter = (string?)null } });
}
