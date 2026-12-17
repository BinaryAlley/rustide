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
            _ => null,
        };
        Assert.NotNull(message);
        return message;
    }

    private sealed class UnknownMessage : IMessageFromHost;
}
