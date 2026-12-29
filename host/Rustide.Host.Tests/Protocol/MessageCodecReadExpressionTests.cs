using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads a request to read an expression and writes its answer (EXPREAD-010 to EXPREAD-014). The JSON is
/// that of <c>read_expression.rs</c> in the tests of the Rust crate <c>rustide-host-protocol</c>.
/// </summary>
public sealed class MessageCodecReadExpressionTests
{
    private const string Request =
        """{"type":"readExpressionRequest","body":{"requestId":7,"path":"C:/Sample/Basket.cs","version":4,"line":12,"column":8,"""
        + "\"expression\":\"total\",\"value\":\"5\"}}";

    private const string ReadableBody =
        """{"requestId":7,"outcome":{"kind":"readable","symbol":"calculation","type":"int?","hasEffects":true,"canBeSet":false,"plan":"""
        + """{"kind":"choose","condition":{"kind":"isNull","step":{"kind":"ask","parts":[{"text":"numbers"}],"mayBeException":false}},"whenTrue":"""
        + """{"kind":"constant","value":"null","type":null},"whenFalse":"""
        + """{"kind":"ask","parts":[{"text":"basket.Add("},{"step":{"kind":"length","step":{"kind":"ask","parts":[{"text":"numbers"}],"""
        + "\"mayBeException\":false}}},{\"text\":\")\"}],\"mayBeException\":true}}}}";

    /// <summary>Covers EXPREAD-010: a file that is open or not, and a value or none.</summary>
    [Theory]
    [InlineData(4UL, "5", "\"version\":4", "\"value\":\"5\"")]
    [InlineData(null, "5", "\"version\":null", "\"value\":\"5\"")]
    [InlineData(4UL, null, "\"version\":4", "\"value\":null")]
    [InlineData(4UL, "", "\"version\":4", "\"value\":\"\"")]
    public void DecodeMessageToHost_WhenLineIsReadExpressionRequest_ShouldReturnTheRequest(ulong? version, string? value, string writtenVersion, string writtenValue)
    {
        // Arrange
        string line = Request.Replace("\"version\":4", writtenVersion, StringComparison.Ordinal).Replace("\"value\":\"5\"", writtenValue, StringComparison.Ordinal);

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.Equal(new ReadExpressionRequest(7, "C:/Sample/Basket.cs", version, 12, 8, "total", value), message);
    }

    /// <summary>Covers EXPREAD-010: the largest numbers and the longest expression, whose characters have two units each.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenAReadExpressionRequestHasTheLargestValues_ShouldReturnTheRequest()
    {
        // Arrange
        string expression = string.Concat(Enumerable.Repeat("𝄞", 2_048));
        string line = """{"type":"readExpressionRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615,"""
            + $"\"line\":4294967295,\"column\":4294967295,\"expression\":\"{expression}\",\"value\":\"\\u0000\\n\"}}}}";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.Equal(new ReadExpressionRequest(ulong.MaxValue, "é𝄞", ulong.MaxValue, uint.MaxValue, uint.MaxValue, expression, "\0\n"), message);
    }

    /// <summary>Covers EXPREAD-010.</summary>
    [Theory]
    [InlineData("without its number", "\"requestId\":7,", "")]
    [InlineData("without its path", "\"path\":\"C:/Sample/Basket.cs\",", "")]
    [InlineData("with a null path", "\"C:/Sample/Basket.cs\"", "null")]
    [InlineData("that says nothing about the version", "\"version\":4,", "")]
    [InlineData("with a negative version", "\"version\":4", "\"version\":-4")]
    [InlineData("with a version past 64 bits", "\"version\":4", "\"version\":18446744073709551616")]
    [InlineData("without its line", "\"line\":12,", "")]
    [InlineData("with a null line", "\"line\":12", "\"line\":null")]
    [InlineData("with a negative line", "\"line\":12", "\"line\":-1")]
    [InlineData("with a line past 32 bits", "\"line\":12", "\"line\":4294967296")]
    [InlineData("without its column", "\"column\":8,", "")]
    [InlineData("with a negative column", "\"column\":8", "\"column\":-8")]
    [InlineData("with a column that is not whole", "\"column\":8", "\"column\":8.5")]
    [InlineData("with a column past 32 bits", "\"column\":8", "\"column\":4294967296")]
    [InlineData("without its expression", "\"expression\":\"total\",", "")]
    [InlineData("with a null expression", "\"expression\":\"total\"", "\"expression\":null")]
    [InlineData("with an expression that is half a character", "\"expression\":\"total\"", "\"expression\":\"\\uD834\"")]
    [InlineData("that says nothing about the value", ",\"value\":\"5\"", "")]
    [InlineData("with a value that is a number", "\"value\":\"5\"", "\"value\":5")]
    [InlineData("with a value that is half a character", "\"value\":\"5\"", "\"value\":\"\\uD834\"")]
    [InlineData("with a field the protocol does not define", "\"column\":8", "\"column\":8,\"frameId\":3")]
    [InlineData("with a type in other letters", "readExpressionRequest", "ReadExpressionRequest")]
    [InlineData("that is the answer", "readExpressionRequest", "readExpressionResponse")]
    public void DecodeMessageToHost_WhenAReadExpressionRequestIsMalformed_ShouldThrowInvalidMessage(string request, string from, string to)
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

    /// <summary>Covers EXPREAD-011 and EXPREAD-013: a plan with a step of every kind below the root, a setting, and every other ending.</summary>
    [Theory]
    [InlineData("plan", ReadableBody)]
    [InlineData("setting", """{"requestId":7,"outcome":{"kind":"readable","symbol":"variable","type":"int","hasEffects":false,"canBeSet":true,"plan":{"kind":"set","target":"total","value":{"kind":"constant","value":"5","type":"int"}}}}""")]
    [InlineData("not evaluable", """{"requestId":7,"outcome":{"kind":"notEvaluable","symbol":"method","type":"bool","hasEffects":true,"canBeSet":false,"construct":"lambda"}}""")]
    [InlineData("wrong", """{"requestId":7,"outcome":{"kind":"wrong","message":"The name 'é𝄞' does not exist in the current context","code":"CS0103","start":2,"end":5,"isInValue":false}}""")]
    [InlineData("unknown place", """{"requestId":7,"outcome":{"kind":"unknownPlace"}}""")]
    [InlineData("cancelled", """{"requestId":7,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}""")]
    public void EncodeLine_WhenMessageIsReadExpressionResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        EvaluationStep numbers = new EvaluationStep.Ask([EvaluationPart.OfText("numbers")], false);
        ReadExpressionOutcome outcome = kind switch
        {
            "plan" => new ReadExpressionOutcome.Readable(
                ExpressionSymbol.Calculation,
                "int?",
                true,
                false,
                new EvaluationStep.Choose(
                    new EvaluationStep.IsNull(numbers),
                    new EvaluationStep.Constant("null", null),
                    new EvaluationStep.Ask(
                        [EvaluationPart.OfText("basket.Add("), EvaluationPart.OfStep(new EvaluationStep.Length(numbers)), EvaluationPart.OfText(")")],
                        true))),
            "setting" => new ReadExpressionOutcome.Readable(
                ExpressionSymbol.Variable,
                "int",
                false,
                true,
                new EvaluationStep.Set("total", new EvaluationStep.Constant("5", "int"))),
            "not evaluable" => new ReadExpressionOutcome.NotEvaluable(ExpressionSymbol.Method, "bool", true, false, ExpressionConstruct.Lambda),
            "wrong" => new ReadExpressionOutcome.Wrong("The name 'é𝄞' does not exist in the current context", "CS0103", 2, 5, false),
            "unknown place" => new ReadExpressionOutcome.UnknownPlace(),
            "cancelled" => new ReadExpressionOutcome.Cancelled(),
            _ => new ReadExpressionOutcome.Failed("é𝄞"),
        };

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new ReadExpressionResponse(7, outcome)));

        // Assert
        Assert.Equal("""{"type":"readExpressionResponse","body":""" + expectedBody + "}\n", line);
    }

    /// <summary>Covers EXPREAD-012 and EXPREAD-014: the names of the symbols and of what cannot be done.</summary>
    [Fact]
    public void EncodeLine_WhenAReadExpressionResponseNamesSymbolsAndConstructs_ShouldUseTheNamesOfTheProtocol()
    {
        // Arrange
        string[] symbols =
        [
            ExpressionSymbol.Variable, ExpressionSymbol.Property, ExpressionSymbol.Field, ExpressionSymbol.Method, ExpressionSymbol.Type, ExpressionSymbol.Calculation,
        ];
        string[] constructs =
        [
            ExpressionConstruct.Lambda, ExpressionConstruct.Query, ExpressionConstruct.Creation, ExpressionConstruct.Await, ExpressionConstruct.Pattern,
            ExpressionConstruct.TypeTest, ExpressionConstruct.Conversion, ExpressionConstruct.Argument, ExpressionConstruct.ParameterArray,
            ExpressionConstruct.ReferenceComparison, ExpressionConstruct.HiddenMember, ExpressionConstruct.Range, ExpressionConstruct.Assignment,
            ExpressionConstruct.Declaration, ExpressionConstruct.Other,
        ];

        // Act
        string[] writtenSymbols = [.. symbols.Select(symbol => OutcomeOf(new ReadExpressionOutcome.NotEvaluable(symbol, null, false, false, ExpressionConstruct.Other), "symbol"))];
        string[] writtenConstructs = [.. constructs.Select(construct => OutcomeOf(new ReadExpressionOutcome.NotEvaluable(ExpressionSymbol.Variable, null, false, false, construct), "construct"))];

        // Assert
        Assert.Equal(["variable", "property", "field", "method", "type", "calculation"], writtenSymbols);
        Assert.Equal(
            [
                "lambda", "query", "creation", "await", "pattern", "typeTest", "conversion", "argument", "parameterArray", "referenceComparison", "hiddenMember",
                "range", "assignment", "declaration", "other",
            ],
            writtenConstructs);
    }

    /// <summary>Covers EXPREAD-013: the deepest plan can be written, although it has more levels of JSON than a writer takes by itself.</summary>
    [Fact]
    public void EncodeLine_WhenAPlanIsAsDeepAsItMayBe_ShouldWriteAllOfIt()
    {
        // Arrange
        EvaluationStep plan = new EvaluationStep.Ask([EvaluationPart.OfText("total")], false);
        for (int depth = 1; depth < 100; depth++)
        {
            plan = new EvaluationStep.Ask([EvaluationPart.OfStep(plan)], false);
        }

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(
            new ReadExpressionResponse(7, new ReadExpressionOutcome.Readable(ExpressionSymbol.Calculation, "int", false, false, plan))));

        // Assert
        JsonNode? step = JsonNode.Parse(line, documentOptions: new JsonDocumentOptions { MaxDepth = 1_000 })?["body"]?["outcome"]?["plan"];
        int count = 0;
        for (; step is not null; step = step["parts"]?[0]?["step"])
        {
            Assert.Equal("ask", step["kind"]?.GetValue<string>());
            count++;
        }
        Assert.Equal(100, count);
    }

    // Writes an answer, and returns a field of its outcome.
    private static string OutcomeOf(ReadExpressionOutcome outcome, string field)
    {
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new ReadExpressionResponse(7, outcome)));
        return JsonNode.Parse(line)?["body"]?["outcome"]?[field]?.GetValue<string>() ?? "";
    }
}
