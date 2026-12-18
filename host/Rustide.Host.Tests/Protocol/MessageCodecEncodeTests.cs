using System.Text;
using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for <see cref="MessageCodec.EncodeLine"/>. The expected JSON is copied from the wire-format tests of the Rust
/// crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class MessageCodecEncodeTests
{
    private static readonly EvaluatedProject RustExampleProject = new(
        IsWebProject: true,
        IsTestProject: false,
        IsSdkStyle: true,
        PropertiesFolder: "Properties",
        TargetFrameworks: ["net10.0"],
        Items: [new ProjectItem("None", "C:/Sample/appsettings.json", null, null)],
        PackageReferences: [new PackageReference("Sample.Package", null)],
        ProjectReferences: ["C:/Sample.Library/Sample.Library.csproj"],
        FrameworkReferences: ["Microsoft.AspNetCore.App"],
        Analyzers: ["C:/analyzers/Sample.Analyzer.dll"]);

    // The Rust test writes this on four lines with concat!; here it is one line.
    private const string RustExampleProjectJson = """{"isWebProject":true,"isTestProject":false,"isSdkStyle":true,"propertiesFolder":"Properties","targetFrameworks":["net10.0"],"items":[{"itemType":"None","path":"C:/Sample/appsettings.json","link":null,"dependentUpon":null}],"packageReferences":[{"name":"Sample.Package","version":null}],"projectReferences":["C:/Sample.Library/Sample.Library.csproj"],"frameworkReferences":["Microsoft.AspNetCore.App"],"analyzers":["C:/analyzers/Sample.Analyzer.dll"]}""";

    [Fact]
    public void EncodeLine_WhenMessageIsHostReadyNotification_ShouldProduceTheWireFormat()
    {
        // Act
        string line = Encode(new HostReadyNotification(1));

        // Assert
        Assert.Equal("""{"type":"hostReadyNotification","body":{"protocolVersion":1}}""" + "\n", line);
    }

    [Fact]
    public void EncodeLine_WhenEvaluationFailed_ShouldProduceTheWireFormat()
    {
        // Arrange
        ProjectEvaluatedNotification notification = new(4, "C:/Sample/Sample.App.csproj", new ProjectEvaluationOutcome.Failed("the SDK was not found"));

        // Act
        string line = Encode(notification);

        // Assert
        Assert.Equal(
            """{"type":"projectEvaluatedNotification","body":{"requestId":4,"projectPath":"C:/Sample/Sample.App.csproj","outcome":{"kind":"failed","message":"the SDK was not found"}}}"""
            + "\n",
            line);
    }

    [Fact]
    public void EncodeLine_WhenProjectWasEvaluated_ShouldProduceTheWireFormat()
    {
        // Arrange
        ProjectEvaluatedNotification notification = new(4, "C:/Sample/Sample.App.csproj", new ProjectEvaluationOutcome.Evaluated(RustExampleProject));

        // Act
        string line = Encode(notification);

        // Assert
        Assert.Equal(
            """{"type":"projectEvaluatedNotification","body":{"requestId":4,"projectPath":"C:/Sample/Sample.App.csproj","outcome":{"kind":"evaluated","project":"""
            + RustExampleProjectJson + "}}}\n",
            line);
    }

    [Fact]
    public void EncodeLine_WhenItemAndPackageHaveEveryValue_ShouldProduceTheWireFormat()
    {
        // Arrange
        EvaluatedProject project = RustExampleProject with
        {
            Items = [new ProjectItem("Compile", "C:/Sample/Customer.cs", "Models/Customer.cs", "Customer.tt")],
            PackageReferences = [new PackageReference("Sample.Package", "1.2.3")],
        };

        // Act
        string line = Encode(new ProjectEvaluatedNotification(1, "p", new ProjectEvaluationOutcome.Evaluated(project)));

        // Assert
        Assert.Contains("""{"itemType":"Compile","path":"C:/Sample/Customer.cs","link":"Models/Customer.cs","dependentUpon":"Customer.tt"}""", line, StringComparison.Ordinal);
        Assert.Contains("""{"name":"Sample.Package","version":"1.2.3"}""", line, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("completed", """{"requestId":5,"completion":{"kind":"completed"}}""")]
    [InlineData("cancelled", """{"requestId":5,"completion":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":5,"completion":{"kind":"failed","message":"no SDK"}}""")]
    public void EncodeLine_WhenMessageIsEvaluateProjectsResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        EvaluationCompletion completion = kind switch
        {
            "completed" => new EvaluationCompletion.Completed(),
            "cancelled" => new EvaluationCompletion.Cancelled(),
            _ => new EvaluationCompletion.Failed("no SDK"),
        };

        // Act
        string line = Encode(new EvaluateProjectsResponse(5, completion));

        // Assert
        Assert.Equal("""{"type":"evaluateProjectsResponse","body":""" + expectedBody + "}\n", line);
    }

    [Theory]
    [InlineData("completed", """{"requestId":5,"completion":{"kind":"completed"}}""")]
    [InlineData("cancelled", """{"requestId":5,"completion":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":5,"completion":{"kind":"failed","message":"no SDK"}}""")]
    public void EncodeLine_WhenMessageIsOpenWorkspaceResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        EvaluationCompletion completion = kind switch
        {
            "completed" => new EvaluationCompletion.Completed(),
            "cancelled" => new EvaluationCompletion.Cancelled(),
            _ => new EvaluationCompletion.Failed("no SDK"),
        };

        // Act
        string line = Encode(new OpenWorkspaceResponse(5, completion));

        // Assert
        Assert.Equal("""{"type":"openWorkspaceResponse","body":""" + expectedBody + "}\n", line);
    }

    [Fact]
    public void EncodeLine_WhenRangesWereClassified_ShouldProduceTheWireFormat()
    {
        // Arrange
        ClassifyResponse response = new(
            6,
            new ClassifyOutcome.Classified([new ClassifiedRange(0, 5, "keyword"), new ClassifiedRange(6, 5, "type.class")]));

        // Act
        string line = Encode(response);

        // Assert
        Assert.Equal(
            """{"type":"classifyResponse","body":{"requestId":6,"outcome":{"kind":"classified","ranges":[{"start":0,"length":5,"classification":"keyword"},{"start":6,"length":5,"classification":"type.class"}]}}}"""
            + "\n",
            line);
    }

    [Theory]
    [InlineData("no ranges", """{"requestId":6,"outcome":{"kind":"classified","ranges":[]}}""")]
    [InlineData("cancelled", """{"requestId":6,"outcome":{"kind":"cancelled"}}""")]
    [InlineData("failed", """{"requestId":6,"outcome":{"kind":"failed","message":"the range ends after the text"}}""")]
    public void EncodeLine_WhenMessageIsClassifyResponse_ShouldProduceTheWireFormat(string kind, string expectedBody)
    {
        // Arrange
        ClassifyOutcome outcome = kind switch
        {
            "no ranges" => new ClassifyOutcome.Classified([]),
            "cancelled" => new ClassifyOutcome.Cancelled(),
            _ => new ClassifyOutcome.Failed("the range ends after the text"),
        };

        // Act
        string line = Encode(new ClassifyResponse(6, outcome));

        // Assert
        Assert.Equal("""{"type":"classifyResponse","body":""" + expectedBody + "}\n", line);
    }

    [Fact]
    public void EncodeLine_WhenRangeValuesAreAtTheirLargest_ShouldWriteThemInFull()
    {
        // Arrange
        ClassifyResponse response = new(ulong.MaxValue, new ClassifyOutcome.Classified([new ClassifiedRange(uint.MaxValue, uint.MaxValue, "regex.character-class")]));

        // Act
        string line = Encode(response);

        // Assert
        Assert.Equal(
            """{"type":"classifyResponse","body":{"requestId":18446744073709551615,"outcome":{"kind":"classified","ranges":[{"start":4294967295,"length":4294967295,"classification":"regex.character-class"}]}}}"""
            + "\n",
            line);
    }

    [Fact]
    public void EncodeLine_WhenTextHasLineBreaksAndNonAsciiCharacters_ShouldProduceOneLineOfUtf8()
    {
        // Arrange
        EvaluateProjectsResponse response = new(ulong.MaxValue, new EvaluationCompletion.Failed("line one\nline two é𝄞 <&>"));

        // Act
        string line = Encode(response);

        // Assert
        Assert.Equal(1, line.Count(character => character == '\n'));
        Assert.EndsWith("\n", line, StringComparison.Ordinal);
        Assert.Contains(@"line one\nline two é", line, StringComparison.Ordinal);
        Assert.Contains("<&>", line, StringComparison.Ordinal);
        Assert.Contains("18446744073709551615", line, StringComparison.Ordinal);
    }

    [Fact]
    public void EncodeLine_WhenMessageIsNotOfTheProtocol_ShouldThrowArgumentException()
    {
        // Act
        void Act() => MessageCodec.EncodeLine(new UnknownMessage());

        // Assert
        Assert.Throws<ArgumentException>(Act);
    }

    [Fact]
    public void EncodeLine_WhenOutputIsReadBack_ShouldReturnTheSameMessages()
    {
        // Arrange
        EvaluatedProject project = RustExampleProject with
        {
            IsWebProject = false,
            PropertiesFolder = null,
            TargetFrameworks = ["net8.0", "net10.0"],
            Items = [new ProjectItem("Compile", "é/𝄞.cs", "a", "b")],
            PackageReferences = [new PackageReference("a", "[1.0,2.0)")],
        };
        IMessageFromHost[] messages =
        [
            new HostReadyNotification(uint.MaxValue),
            new ProjectEvaluatedNotification(ulong.MaxValue, "C:/Sample/Sample.App.csproj", new ProjectEvaluationOutcome.Failed("line one\nline two")),
            new ProjectEvaluatedNotification(1, "é𝄞", new ProjectEvaluationOutcome.Evaluated(project)),
            new EvaluateProjectsResponse(8, new EvaluationCompletion.Cancelled()),
            new EvaluateProjectsResponse(1, new EvaluationCompletion.Failed("é𝄞")),
            new OpenWorkspaceResponse(ulong.MaxValue, new EvaluationCompletion.Completed()),
            new OpenWorkspaceResponse(2, new EvaluationCompletion.Failed("line one\nline two é𝄞")),
            new ClassifyResponse(3, new ClassifyOutcome.Classified([new ClassifiedRange(0, 1, "string.escape"), new ClassifiedRange(1, 2, "regex.anchor")])),
            new ClassifyResponse(4, new ClassifyOutcome.Cancelled()),
            new ClassifyResponse(5, new ClassifyOutcome.Failed("é𝄞 \" <&>")),
        ];

        foreach (IMessageFromHost message in messages)
        {
            string line = Encode(message);

            // Act
            IMessageFromHost readBack = ReadBack(line);

            // Assert
            Assert.Equal(line, Encode(readBack));
        }
    }

    private static string Encode(IMessageFromHost message) => Encoding.UTF8.GetString(MessageCodec.EncodeLine(message));

    private static IMessageFromHost ReadBack(string line)
    {
        (string type, System.Text.Json.Nodes.JsonNode body) = HostOutput.ParseEnvelope(line);
        IMessageFromHost? message = type switch
        {
            "hostReadyNotification" => body.Deserialize(ProtocolJsonContext.Default.HostReadyNotification),
            "projectEvaluatedNotification" => body.Deserialize(ProtocolJsonContext.Default.ProjectEvaluatedNotification),
            "evaluateProjectsResponse" => body.Deserialize(ProtocolJsonContext.Default.EvaluateProjectsResponse),
            "openWorkspaceResponse" => body.Deserialize(ProtocolJsonContext.Default.OpenWorkspaceResponse),
            "classifyResponse" => body.Deserialize(ProtocolJsonContext.Default.ClassifyResponse),
            _ => null,
        };
        Assert.NotNull(message);
        return message;
    }

    private sealed class UnknownMessage : IMessageFromHost;
}
