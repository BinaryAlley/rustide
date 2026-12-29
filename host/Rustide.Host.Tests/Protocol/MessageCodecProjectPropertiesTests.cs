using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for how <see cref="MessageCodec"/> reads a request for the properties of a project and writes its answer (PROJPROP-021, PROJPROP-022). The JSON is that
/// of <c>project_properties_request.rs</c> and <c>project_properties_response.rs</c> in the tests of the Rust crate <c>rustide-host-protocol</c>.
/// </summary>
public sealed class MessageCodecProjectPropertiesTests
{
    private static readonly ConfigurationPair Pair = new("Debug", "AnyCPU");

    /// <summary>Covers PROJPROP-021.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenLineIsProjectPropertiesRequest_ShouldReturnTheRequest()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(Line("""[{"configuration":"Debug","platform":"AnyCPU"}]""", """["Nullable","OutputType"]"""));

        // Assert
        ProjectPropertiesRequest request = Assert.IsType<ProjectPropertiesRequest>(message);
        Assert.Equal((7UL, "C:/River/River.slnx", "C:/River/River.Gate.csproj"), (request.RequestId, request.SolutionPath, request.ProjectPath));
        Assert.Equal([Pair], request.Pairs);
        Assert.Equal(["Nullable", "OutputType"], request.Names);
    }

    /// <summary>Covers PROJPROP-021: a request that breaks a rule is refused.</summary>
    [Theory]
    [InlineData("no pair", "[]", "[]")]
    [InlineData("a null pair", "[null]", "[]")]
    [InlineData("a null name", """[{"configuration":"Debug","platform":"AnyCPU"}]""", "[null]")]
    [InlineData("a pair without a platform", """[{"configuration":"Debug"}]""", "[]")]
    [InlineData("an unknown field in a pair", """[{"configuration":"Debug","platform":"AnyCPU","extra":1}]""", "[]")]
    public void DecodeMessageToHost_WhenAProjectPropertiesRequestIsNotValid_ShouldThrow(string name, string pairs, string names)
    {
        // Act
        Exception? exception = Record.Exception(() => MessageCodec.DecodeMessageToHost(Line(pairs, names)));

        // Assert
        Assert.True(exception is InvalidMessageException, $"{name}: {exception}");
    }

    /// <summary>Covers PROJPROP-021: the most pairs and names are allowed, and one more is refused.</summary>
    [Theory]
    [InlineData(ProjectPropertiesRequest.MaximumPairCount, ProjectPropertiesRequest.MaximumNameCount, true)]
    [InlineData(ProjectPropertiesRequest.MaximumPairCount + 1, 1, false)]
    [InlineData(1, ProjectPropertiesRequest.MaximumNameCount + 1, false)]
    public void DecodeMessageToHost_WhenAProjectPropertiesRequestIsLong_ShouldRefuseWhatIsPastTheLimits(int pairCount, int nameCount, bool isValid)
    {
        // Arrange
        string pairs = $"[{string.Join(',', Enumerable.Repeat("""{"configuration":"Debug","platform":"AnyCPU"}""", pairCount))}]";
        string names = $"[{string.Join(',', Enumerable.Repeat("\"Nullable\"", nameCount))}]";

        // Act
        Exception? exception = Record.Exception(() => MessageCodec.DecodeMessageToHost(Line(pairs, names)));

        // Assert
        Assert.Equal(isValid, exception is null);
    }

    /// <summary>Covers PROJPROP-022 and PROJPROP-043: the value, how it is written and where go over as they are, and so do the global usings.</summary>
    [Fact]
    public void EncodeLine_WhenMessageIsProjectPropertiesResponse_ShouldWriteTheWireFormat()
    {
        // Arrange
        EvaluatedProperty[] properties = [new("AssemblyName", "River.Gate", "$(MSBuildProjectName)", "C:/sdk/Common.targets"), new("Configuration", "Debug", "Debug", null)];
        EvaluatedUsing[] usings =
        [
            new("System.Math", null, IsStatic: true, "C:/sdk/Sdk.props"),
            new("River.Depth", "Depth", IsStatic: false, "C:/River/River.Gate.csproj"),
        ];
        ProjectPropertiesResponse response = new(7, new ProjectPropertiesOutcome.Evaluated([new EvaluatedConfiguration(Pair, properties)], ["River.Gate.Program"], usings));

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(response));

        // Assert
        const string Expected = """{"type":"projectPropertiesResponse","body":{"requestId":7,"outcome":{"kind":"evaluated","configurations":[{"pair":{"configuration":"Debug","platform":"AnyCPU"},"properties":["""
            + """{"name":"AssemblyName","value":"River.Gate","written":"$(MSBuildProjectName)","sourcePath":"C:/sdk/Common.targets"},"""
            + """{"name":"Configuration","value":"Debug","written":"Debug","sourcePath":null}]}],"startupObjects":["River.Gate.Program"]"""
            + ""","globalUsings":[{"name":"System.Math","alias":null,"isStatic":true,"sourcePath":"C:/sdk/Sdk.props"},"""
            + """{"name":"River.Depth","alias":"Depth","isStatic":false,"sourcePath":"C:/River/River.Gate.csproj"}]}}}""" + "\n";
        Assert.Equal(Expected, line);
    }

    /// <summary>Covers PROJPROP-021: the other two ends of a request.</summary>
    [Fact]
    public void EncodeLine_WhenAProjectPropertiesRequestHasNoResult_ShouldWriteItsKind()
    {
        // Act
        string cancelled = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new ProjectPropertiesResponse(7, new ProjectPropertiesOutcome.Cancelled())));
        string failed = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new ProjectPropertiesResponse(7, new ProjectPropertiesOutcome.Failed("no SDK"))));

        // Assert
        Assert.Contains("""{"kind":"cancelled"}""", cancelled, StringComparison.Ordinal);
        Assert.Contains("""{"kind":"failed","message":"no SDK"}""", failed, StringComparison.Ordinal);
    }

    private static string Line(string pairs, string names) =>
        """{"type":"projectPropertiesRequest","body":{"requestId":7,"solutionPath":"C:/River/River.slnx","projectPath":"C:/River/River.Gate.csproj",""" + $"\"pairs\":{pairs},\"names\":{names}}}}}";
}
