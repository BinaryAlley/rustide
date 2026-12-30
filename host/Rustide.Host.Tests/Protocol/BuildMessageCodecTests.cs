using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for <see cref="MessageCodec"/> with the messages of a build. The JSON is that of the wire-format tests of the Rust
/// crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class BuildMessageCodecTests
{
    private static readonly BuildProject Core = new(1, "C:/Shop/Shop.Core/Shop.Core.csproj", "Debug", "AnyCPU");

    private static readonly BuildProject Web = new(2, "C:/Web.csproj", null, null);

    [Theory]
    [InlineData("null", "null", null, null, "run", "build", "null", null)]
    [InlineData("\"Release\"", "\"Any CPU\"", "Release", "Any CPU", "leaveOut", "rebuild", "[\"C:/a.csproj\",\"C:/b.csproj\"]", "C:/a.csproj|C:/b.csproj")]
    [InlineData("null", "null", null, null, "leaveOut", "clean", "null", null)]
    [InlineData("null", "null", null, null, "run", "pack", "[\"C:/a.csproj\"]", "C:/a.csproj")]
    [InlineData("null", "null", null, null, "only", "build", "null", null)]
    public void DecodeMessageToHost_WhenLineIsBuildSolutionRequest_ShouldReturnTheRequest(string configurationJson, string platformJson, string? configuration, string? platform, string restore, string task, string pathsJson, string? paths)
    {
        // Arrange
        string line = $$$"""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":{{{configurationJson}}},"platform":{{{platformJson}}},"maximumParallelProjectCount":4294967295,"maximumPendingBatchCount":1,"restore":"{{{restore}}}","task":"{{{task}}}","projectPaths":{{{pathsJson}}}}}""";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        BuildSolutionRequest request = Assert.IsType<BuildSolutionRequest>(message);
        Assert.Equal(paths?.Split('|'), request.ProjectPaths);
        Assert.Equal(new BuildSolutionRequest(3, "C:/Shop/Shop.slnx", configuration, platform, uint.MaxValue, 1, restore, task, null), request with { ProjectPaths = null });
    }

    /// <summary>SECTX-048: both requests can name the projects that are unloaded.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenProjectsAreUnloaded_ShouldNameThem()
    {
        // Act
        IMessageToHost build = MessageCodec.DecodeMessageToHost("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":null,"unloadedProjectPaths":["C:/a.csproj"]}}""");
        IMessageToHost load = MessageCodec.DecodeMessageToHost("""{"type":"openWorkspaceRequest","body":{"requestId":4,"solutionPath":"a","unloadedProjectPaths":["C:/a.csproj"]}}""");

        // Assert
        Assert.Equal(["C:/a.csproj"], Assert.IsType<BuildSolutionRequest>(build).UnloadedProjectPaths);
        Assert.Equal(["C:/a.csproj"], Assert.IsType<OpenWorkspaceRequest>(load).UnloadedProjectPaths);
    }

    /// <summary>SECTX-048: a request that names no unloaded project, in whichever way, means that there is none.</summary>
    [Theory]
    [InlineData("")]
    [InlineData(",\"unloadedProjectPaths\":null")]
    [InlineData(",\"unloadedProjectPaths\":[]")]
    public void DecodeMessageToHost_WhenNoProjectIsUnloaded_ShouldNameNone(string field)
    {
        // Act
        IMessageToHost build = MessageCodec.DecodeMessageToHost(BuildLineWith(field));
        IMessageToHost load = MessageCodec.DecodeMessageToHost(LoadLineWith(field));

        // Assert
        Assert.Empty(Assert.IsType<BuildSolutionRequest>(build).UnloadedProjectPaths ?? []);
        Assert.Empty(Assert.IsType<OpenWorkspaceRequest>(load).UnloadedProjectPaths ?? []);
    }

    /// <summary>SECTX-048: the paths arrive as they were sent, also very many, twice the same, and such as no well-behaved frontend sends.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenUnloadedPathsAreManyOrHostile_ShouldKeepEachAsItIs()
    {
        // Arrange
        string[] hostile = ["C:/a.csproj", "C:/a.csproj", "relative.csproj", "C:/Shop/../../b.csproj", "\\\\server\\share\\c.csproj", "a\0b\r\n\"\\\u2028\u202E.csproj", "é𝄞.csproj", new string('a', 1_000_000)];
        string[] paths = [.. hostile, .. Enumerable.Range(0, 20_000).Select(index => $"C:/Shop/Project{index}/Project{index}.csproj")];
        string field = $",\"unloadedProjectPaths\":{System.Text.Json.JsonSerializer.Serialize(paths)}";

        // Act
        IMessageToHost build = MessageCodec.DecodeMessageToHost(BuildLineWith(field));
        IMessageToHost load = MessageCodec.DecodeMessageToHost(LoadLineWith(field));

        // Assert
        Assert.Equal(paths, Assert.IsType<BuildSolutionRequest>(build).UnloadedProjectPaths);
        Assert.Equal(paths, Assert.IsType<OpenWorkspaceRequest>(load).UnloadedProjectPaths);
    }

    /// <summary>SECTX-048: anything but a list of texts is refused, also with half a character in a text.</summary>
    [Theory]
    [InlineData("\"C:/a.csproj\"")]
    [InlineData("1")]
    [InlineData("true")]
    [InlineData("{}")]
    [InlineData("[1]")]
    [InlineData("[[\"C:/a.csproj\"]]")]
    [InlineData("[\"C:/a.csproj\",null]")]
    [InlineData("[\"\\ud834.csproj\"]")]
    public void DecodeMessageToHost_WhenUnloadedPathsAreNoListOfTexts_ShouldThrowInvalidMessage(string value)
    {
        // Arrange
        string field = $",\"unloadedProjectPaths\":{value}";

        foreach (string line in (string[])[BuildLineWith(field), LoadLineWith(field)])
        {
            // Act
            void Decode() => MessageCodec.DecodeMessageToHost(line);

            // Assert
            Assert.Throws<InvalidMessageException>(Decode);
        }
    }

    [Fact]
    public void DecodeMessageToHost_WhenLineIsBuildOutputTakenNotification_ShouldReturnTheNotification()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost("""{"type":"buildOutputTakenNotification","body":{"requestId":3,"batchCount":1}}""");

        // Assert
        Assert.Equal(new BuildOutputTakenNotification(3, 1), message);
    }

    [Theory]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":null,"configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":null,"unloadedProjectPaths":[null]}}""")]
    [InlineData("""{"type":"openWorkspaceRequest","body":{"requestId":3,"solutionPath":"a","unloadedProjectPaths":[null]}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":0,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":0,"restore":"run","task":"build","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":-1,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":null,"extra":1}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"task":"build","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":null,"task":"build","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"sometimes","task":"build","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"Run","task":"build","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":null,"projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"publish","projectPaths":null}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"build"}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":[]}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":[null]}}""")]
    [InlineData("""{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":"a"}}""")]
    [InlineData("""{"type":"buildOutputTakenNotification","body":{"requestId":3,"batchCount":0}}""")]
    [InlineData("""{"type":"buildOutputTakenNotification","body":{"requestId":3,"batchCount":4294967296}}""")]
    public void DecodeMessageToHost_WhenABuildMessageDoesNotFit_ShouldThrowInvalidMessage(string line)
    {
        // Act
        void Decode() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.Throws<InvalidMessageException>(Decode);
    }

    [Fact]
    public void EncodeLine_WhenABuildOrAProjectStarted_ShouldProduceTheWireFormat()
    {
        // Act
        string build = Encode(new BuildStartedNotification(3, "Debug", "Any CPU", 12, "2026-12-18T14:03:27+01:00"));
        string project = Encode(new ProjectBuildStartedNotification(3, Core));

        // Assert
        Assert.Equal("""{"type":"buildStartedNotification","body":{"requestId":3,"configuration":"Debug","platform":"Any CPU","projectCount":12,"startedAt":"2026-12-18T14:03:27+01:00"}}""" + "\n", build);
        Assert.Equal("""{"type":"projectBuildStartedNotification","body":{"requestId":3,"project":{"number":1,"path":"C:/Shop/Shop.Core/Shop.Core.csproj","configuration":"Debug","platform":"AnyCPU"}}}""" + "\n", project);
    }

    [Fact]
    public void EncodeLine_WhenAProjectFinished_ShouldProduceTheWireFormatOfEachOutcome()
    {
        // Arrange
        (ProjectBuildOutcome Outcome, string Json)[] cases =
        [
            (new ProjectBuildOutcome.Succeeded(), """{"kind":"succeeded"}"""),
            (new ProjectBuildOutcome.Failed(), """{"kind":"failed"}"""),
            (new ProjectBuildOutcome.UpToDate(), """{"kind":"upToDate"}"""),
            (new ProjectBuildOutcome.Skipped(new SkipReason.DependencyFailed("C:/Core.csproj")), """{"kind":"skipped","reason":{"kind":"dependencyFailed","projectPath":"C:/Core.csproj"}}"""),
            (new ProjectBuildOutcome.Skipped(new SkipReason.NotInConfiguration()), """{"kind":"skipped","reason":{"kind":"notInConfiguration"}}"""),
        ];

        foreach ((ProjectBuildOutcome outcome, string json) in cases)
        {
            // Act
            string line = Encode(new ProjectBuildFinishedNotification(3, Web, outcome, 1_250, IsCompiled: true));

            // Assert
            Assert.Equal(
                """{"type":"projectBuildFinishedNotification","body":{"requestId":3,"project":{"number":2,"path":"C:/Web.csproj","configuration":null,"platform":null},"outcome":"""
                + json + ""","durationMilliseconds":1250,"isCompiled":true}}""" + "\n",
                line);
        }
    }

    [Fact]
    public void EncodeLine_WhenMessageIsBuildOutputNotification_ShouldProduceTheWireFormat()
    {
        // Arrange
        BuildDiagnostic diagnostic = new("error", "CS0103", "é𝄞", "Csc", "C:/Code.cs", 3, 23, 3, 30, "net11.0", "https://example.com/");
        BuildOutputNotification notification = new(3, 7, [new BuildOutput(null, "restored", null), new BuildOutput(1, "C:/Code.cs(3,23): error CS0103: é𝄞", diagnostic)]);

        // Act
        string line = Encode(notification);

        // Assert
        Assert.Equal(
            """{"type":"buildOutputNotification","body":{"requestId":3,"omittedOutputCount":7,"outputs":[{"projectNumber":null,"text":"restored","diagnostic":null},"""
            + """{"projectNumber":1,"text":"C:/Code.cs(3,23): error CS0103: é𝄞","diagnostic":{"severity":"error","code":"CS0103","text":"é𝄞","tool":"Csc","file":"C:/Code.cs","line":3,"column":23,"endLine":3,"endColumn":30,"""
            + "\"targetFramework\":\"net11.0\",\"helpAddress\":\"https://example.com/\"}}]}}\n",
            line);
    }

    /// <summary>A tool can print anything: the line stays one line of valid UTF-8 JSON.</summary>
    [Fact]
    public void EncodeLine_WhenAnOutputHoldsControlCharactersAndHalfACharacter_ShouldStayOneValidLine()
    {
        // Arrange
        string text = "\0\a\e[31m\r\n\u2028" + '\uD834' + "end";

        // Act
        string line = Encode(new BuildOutputNotification(3, 0, [new BuildOutput(null, text, null)]));

        // Assert
        Assert.Equal(line.Length - 1, line.IndexOf('\n', StringComparison.Ordinal));
        using System.Text.Json.JsonDocument document = System.Text.Json.JsonDocument.Parse(line);
        string? decoded = document.RootElement.GetProperty("body").GetProperty("outputs")[0].GetProperty("text").GetString();
        Assert.Equal("\0\a\e[31m\r\n\u2028\uFFFDend", decoded);
    }

    [Theory]
    [InlineData("succeeded")]
    [InlineData("failed")]
    [InlineData("cancelled")]
    public void EncodeLine_WhenMessageIsBuildSolutionResponse_ShouldProduceTheWireFormat(string outcome)
    {
        // Act
        string line = Encode(new BuildSolutionResponse(3, outcome, 1, 2, 3, 4, 5, 6, 12_400));

        // Assert
        Assert.Equal(
            """{"type":"buildSolutionResponse","body":{"requestId":3,"outcome":""" + $"\"{outcome}\""
            + ""","succeededCount":1,"failedCount":2,"upToDateCount":3,"skippedCount":4,"errorCount":5,"warningCount":6,"durationMilliseconds":12400}}""" + "\n",
            line);
    }

    /// <summary>Returns the line of a request to build, with <paramref name="field"/> after its last field.</summary>
    private static string BuildLineWith(string field) =>
        """{"type":"buildSolutionRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run","task":"build","projectPaths":null""" + field + "}}";

    /// <summary>Returns the line of a request to open the workspace, with <paramref name="field"/> after its last field.</summary>
    private static string LoadLineWith(string field) => """{"type":"openWorkspaceRequest","body":{"requestId":4,"solutionPath":"a","platform":null""" + field + "}}";

    private static string Encode(IMessageFromHost message) => new UTF8Encoding(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true).GetString(MessageCodec.EncodeLine(message));
}
