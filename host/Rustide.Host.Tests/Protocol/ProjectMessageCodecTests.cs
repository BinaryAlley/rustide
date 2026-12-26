using System.Text;
using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for the lines of the messages that list the kinds of projects and create one (NEWPROJ-081 to NEWPROJ-085 and
/// NEWPROJ-088 in specs/shell/new-project.md). The Rust side has the same lines in its own tests.
/// </summary>
public sealed class ProjectMessageCodecTests
{
    private const string ListLine =
        """{"type":"listProjectKindsRequest","body":{"requestId":3,"folder":"C:/Café/Water","cacheFolder":"C:/Local/kinds","userSettingsFolder":"C:/Home/.templateengine"}}""";

    private const string CreateLine =
        """{"type":"createProjectRequest","body":{"requestId":3,"cacheFolder":"C:/Local/kinds","userSettingsFolder":"C:/Home/.templateengine","group":"River.Console","language":"C#","framework":"net11.0","projectName":"""
        + "\"River.Gate\","
        + "\"projectFolder\":\"C:/Café/Water/River.Gate\",\"options\":"
        + """[{"name":"NativeAot","value":"true"}],"solution":{"name":"Water","folder":"C:/Café/Water"}}}""";

    private static CreateProjectRequest Creation => new(
        3, "C:/Local/kinds", "C:/Home/.templateengine", "River.Console", "C#", "net11.0", "River.Gate", "C:/Café/Water/River.Gate", [new("NativeAot", "true")], new("Water", "C:/Café/Water"));

    /// <summary>Covers NEWPROJ-081.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenLineIsListProjectKindsRequest_ShouldReturnTheRequest()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(ListLine);
        IMessageToHost withoutUser = MessageCodec.DecodeMessageToHost(ListLine.Replace("\"C:/Home/.templateengine\"", "null", StringComparison.Ordinal));

        // Assert
        Assert.Equal(new ListProjectKindsRequest(3, "C:/Café/Water", "C:/Local/kinds", "C:/Home/.templateengine"), message);
        Assert.Equal(new ListProjectKindsRequest(3, "C:/Café/Water", "C:/Local/kinds", null), withoutUser);
    }

    /// <summary>Covers NEWPROJ-083.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenLineIsCreateProjectRequest_ShouldReturnTheRequest()
    {
        // Act
        CreateProjectRequest request = Assert.IsType<CreateProjectRequest>(MessageCodec.DecodeMessageToHost(CreateLine));

        // Assert: a list is only equal to itself, so the options are compared apart.
        Assert.Equal(Creation.Options, request.Options);
        Assert.Equal(Creation with { Options = request.Options }, request);
    }

    /// <summary>Covers NEWPROJ-083: the least that a request says.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenACreateProjectRequestLeavesEverythingOpen_ShouldReturnNulls()
    {
        // Act
        CreateProjectRequest request = Assert.IsType<CreateProjectRequest>(MessageCodec.DecodeMessageToHost(
            """{"type":"createProjectRequest","body":{"requestId":3,"cacheFolder":"a","userSettingsFolder":null,"group":"g","language":null,"framework":null,"projectName":"n","projectFolder":"f","options":[],"solution":null}}"""));

        // Assert
        Assert.Equal((null, null, null, null), (request.UserSettingsFolder, request.Language, request.Framework, request.Solution));
        Assert.Empty(request.Options);
    }

    /// <summary>Covers NEWPROJ-081 and NEWPROJ-083: what the tables do not list is no request, so that nothing is created by a guess.</summary>
    [Theory]
    [InlineData("a list with an unknown field", ListLine, "\"requestId\":3", "\"requestId\":3,\"extra\":1")]
    [InlineData("a list without its request id", ListLine, "\"requestId\":3,", "")]
    [InlineData("a list with a negative request id", ListLine, "\"requestId\":3", "\"requestId\":-3")]
    [InlineData("a list without its folder", ListLine, "\"folder\":\"C:/Café/Water\",", "")]
    [InlineData("a list with no folder for its cache", ListLine, "\"C:/Local/kinds\"", "null")]
    [InlineData("a list that does not say whether there are settings", ListLine, ",\"userSettingsFolder\":\"C:/Home/.templateengine\"", "")]
    [InlineData("a list with two folders", ListLine, "\"folder\":", "\"folder\":\"a\",\"folder\":")]
    [InlineData("a creation with an unknown field", CreateLine, "\"requestId\":3", "\"requestId\":3,\"force\":true")]
    [InlineData("a creation without its kind", CreateLine, "\"group\":\"River.Console\",", "")]
    [InlineData("a creation that does not say whether there is a language", CreateLine, "\"language\":\"C#\",", "")]
    [InlineData("a creation that does not say whether there is a framework", CreateLine, "\"framework\":\"net11.0\",", "")]
    [InlineData("a creation without a name", CreateLine, "\"River.Gate\",\"projectFolder\"", "null,\"projectFolder\"")]
    [InlineData("a creation without a folder", CreateLine, "\"projectFolder\":\"C:/Café/Water/River.Gate\",", "")]
    [InlineData("a creation without options", CreateLine, "[{\"name\":\"NativeAot\",\"value\":\"true\"}]", "null")]
    [InlineData("a creation whose options are an object", CreateLine, "[{\"name\":\"NativeAot\",\"value\":\"true\"}]", "{\"NativeAot\":\"true\"}")]
    [InlineData("an option without a value", CreateLine, ",\"value\":\"true\"", "")]
    [InlineData("an option whose value is no text", CreateLine, "\"value\":\"true\"", "\"value\":true")]
    [InlineData("an option with an unknown field", CreateLine, "\"value\":\"true\"", "\"value\":\"true\",\"extra\":1")]
    [InlineData("a solution without a folder", CreateLine, ",\"folder\":\"C:/Café/Water\"", "")]
    [InlineData("a solution that is a path", CreateLine, "{\"name\":\"Water\",\"folder\":\"C:/Café/Water\"}", "\"C:/Café/Water\"")]
    [InlineData("a creation that does not say whether there is a solution", CreateLine, ",\"solution\":{\"name\":\"Water\",\"folder\":\"C:/Café/Water\"}", "")]
    public void DecodeMessageToHost_WhenARequestAboutProjectsIsMalformed_ShouldThrow(string flaw, string wellFormed, string from, string to)
    {
        // Arrange
        string line = wellFormed.Replace(from, to, StringComparison.Ordinal);
        Assert.True(line != wellFormed, $"{flaw}: the line does not hold what the case changes");

        // Act
        Exception? thrown = Record.Exception(() => MessageCodec.DecodeMessageToHost(line));

        // Assert
        Assert.True(thrown is InvalidMessageException, $"{flaw}: {thrown?.GetType().Name ?? "the line was read"}");
    }

    /// <summary>Covers NEWPROJ-083 and NEWPROJ-088: the JSON reader lets a <c>null</c> in a list pass, and does not know that an option comes once.</summary>
    [Theory]
    [InlineData("""[null]""")]
    [InlineData("""[{"name":"NativeAot","value":"true"},null]""")]
    [InlineData("""[{"name":"NativeAot","value":"true"},{"name":"NativeAot","value":"false"}]""")]
    [InlineData("""[{"name":"NativeAot","value":"true"},{"name":"NativeAot","value":"true"}]""")]
    public void DecodeMessageToHost_WhenTheOptionsHoldANullOrNameOneTwice_ShouldThrow(string options)
    {
        // Arrange
        string line = CreateLine.Replace("""[{"name":"NativeAot","value":"true"}]""", options, StringComparison.Ordinal);

        // Act and assert
        Assert.Throws<InvalidMessageException>(() => MessageCodec.DecodeMessageToHost(line));
    }

    /// <summary>Covers NEWPROJ-088: what is exactly as large as the limit is read. Every character takes two UTF-16 units, which do not count.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenARequestAboutProjectsIsAtALimit_ShouldReturnIt()
    {
        // Arrange
        Dictionary<string, int> limits = LimitsOfRequests();

        foreach ((string field, int limit) in limits)
        {
            string line = LineWithSize(field, limit);

            // Act
            Exception? thrown = Record.Exception(() => MessageCodec.DecodeMessageToHost(line));

            // Assert
            Assert.True(thrown is null, $"{field}: {thrown?.Message}");
        }
    }

    /// <summary>Covers NEWPROJ-088: what is larger by one is no request.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenARequestAboutProjectsIsPastALimit_ShouldThrow()
    {
        // Arrange
        List<string> read = [];

        foreach ((string field, int limit) in LimitsOfRequests())
        {
            string line = LineWithSize(field, limit + 1);

            // Act
            Exception? thrown = Record.Exception(() => MessageCodec.DecodeMessageToHost(line));

            // Assert
            if (thrown is not InvalidMessageException)
            {
                read.Add(field);
            }
        }
        Assert.True(read.Count == 0, $"read although they are past their limit: {string.Join(", ", read)}");
    }

    /// <summary>Covers NEWPROJ-082: the line that the Rust side reads.</summary>
    [Fact]
    public void EncodeLine_WhenKindsAreListed_ShouldWriteEveryField()
    {
        // Arrange
        ProjectKindOption system = new(
            "System", "Container system", "Where it runs", new ProjectKindOptionType.Choice([new("linux", "Linux", "A small one"), new("windows", "Windows", null)]), "linux", true,
            new(["Container", "Framework"], [["true", "net11.0"]]));
        OfferedProjectKind kind = new(
            "River.Console", "C#", ["console", "konsole"], "Console App", "Talks in text é𝄞", ["Common", "Console"], "ConsoleApp1",
            [new([new("net11.0", ".NET 11.0")], [system]), new([], [])]);
        ListProjectKindsResponse response = new(3, new ListProjectKindsOutcome.Listed("11.0.101", [kind], 2));

        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(response));

        // Assert
        Assert.Equal(
            """
            {"type":"listProjectKindsResponse","body":{"requestId":3,"outcome":{"kind":"listed","sdkVersion":"11.0.101","kinds":[{"group":"River.Console","language":"C#",
            "shortNames":["console","konsole"],"name":"Console App","description":"Talks in text é𝄞","labels":["Common","Console"],"suggestedName":"ConsoleApp1",
            "editions":[{"frameworks":[{"value":"net11.0","name":".NET 11.0"}],"options":[{"name":"System","displayName":"Container system","description":"Where it runs",
            "type":{"kind":"choice","choices":[{"value":"linux","displayName":"Linux","description":"A small one"},{"value":"windows","displayName":"Windows","description":null}]},
            "defaultValue":"linux","isRequired":true,"usableWith":{"optionNames":["Container","Framework"],"valueCombinations":[["true","net11.0"]]}}]},
            {"frameworks":[],"options":[]}]}],"leftOutKindCount":2}}}
            """.ReplaceLineEndings("") + "\n",
            line);
    }

    /// <summary>Covers NEWPROJ-082: the types without other fields, and an option that says as little as it can.</summary>
    [Fact]
    public void EncodeLine_WhenAnOptionIsNoChoice_ShouldWriteTheNameOfItsType()
    {
        // Arrange
        (ProjectKindOptionType Type, string Expected)[] cases = [(new ProjectKindOptionType.YesNo(), "yesNo"), (new ProjectKindOptionType.Text(), "text"), (new ProjectKindOptionType.Number(), "number")];

        foreach ((ProjectKindOptionType type, string expected) in cases)
        {
            // Act
            string json = JsonSerializer.Serialize(new ProjectKindOption("a", "b", null, type, null, false, null), HostOutput.TypeInfoOf<ProjectKindOption>());

            // Assert
            Assert.Equal($$$"""{"name":"a","displayName":"b","description":null,"type":{"kind":"{{{expected}}}"},"defaultValue":null,"isRequired":false,"usableWith":null}""", json);
        }
    }

    /// <summary>Covers NEWPROJ-082: the other ways in which listing ends.</summary>
    [Fact]
    public void EncodeLine_WhenNoKindsAreListed_ShouldWriteWhy()
    {
        // Arrange
        (ListProjectKindsOutcome Outcome, string Expected)[] cases =
        [
            (new ListProjectKindsOutcome.NoSdk("99.0.100", "C:/global.json"), """{"kind":"noSdk","requestedVersion":"99.0.100","globalJsonPath":"C:/global.json"}"""),
            (new ListProjectKindsOutcome.NoSdk(null, null), """{"kind":"noSdk","requestedVersion":null,"globalJsonPath":null}"""),
            (new ListProjectKindsOutcome.SdkBroughtAlong("C:/global.json"), """{"kind":"sdkBroughtAlong","globalJsonPath":"C:/global.json"}"""),
            (new ListProjectKindsOutcome.Cancelled(), """{"kind":"cancelled"}"""),
            (new ListProjectKindsOutcome.Failed("no kinds"), """{"kind":"failed","message":"no kinds"}"""),
        ];

        foreach ((ListProjectKindsOutcome outcome, string expected) in cases)
        {
            // Act
            string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new ListProjectKindsResponse(3, outcome)));

            // Assert
            Assert.Equal($$$"""{"type":"listProjectKindsResponse","body":{"requestId":3,"outcome":{{{expected}}}}}""" + "\n", line);
        }
    }

    /// <summary>Covers NEWPROJ-084.</summary>
    [Fact]
    public void EncodeLine_WhenACreationIsPlanned_ShouldWriteTheFilesAndTheFolders()
    {
        // Act
        string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new ProjectCreationPlannedNotification(3, ["C:/Café/a.csproj"], ["C:/Café"])));

        // Assert
        Assert.Equal("""{"type":"projectCreationPlannedNotification","body":{"requestId":3,"files":["C:/Café/a.csproj"],"folders":["C:/Café"]}}""" + "\n", line);
    }

    /// <summary>Covers NEWPROJ-060 and NEWPROJ-085: every way in which a creation ends, and every reason to refuse one.</summary>
    [Fact]
    public void EncodeLine_WhenACreationEnds_ShouldWriteHow()
    {
        // Arrange
        (CreateProjectOutcome Outcome, string Expected)[] cases =
        [
            (new CreateProjectOutcome.Created(["C:/a.csproj"], "C:/a.slnx", "C:/a.cs", [new("Runs a script", "Run it yourself"), new(null, null)]),
                """{"kind":"created","projectPaths":["C:/a.csproj"],"solutionPath":"C:/a.slnx","fileToOpen":"C:/a.cs","leftOutSteps":"""
                + """[{"description":"Runs a script","instructions":"Run it yourself"},{"description":null,"instructions":null}]}"""),
            (new CreateProjectOutcome.Created(["C:/a.csproj"], null, null, []), """{"kind":"created","projectPaths":["C:/a.csproj"],"solutionPath":null,"fileToOpen":null,"leftOutSteps":[]}"""),
            (new CreateProjectOutcome.Cancelled(), """{"kind":"cancelled"}"""),
            (new CreateProjectOutcome.Failed("the disk is full"), """{"kind":"failed","message":"the disk is full"}"""),
            Refusal(new CreationRefusal.NoSdk("99.0.100", "C:/global.json"), """{"kind":"noSdk","requestedVersion":"99.0.100","globalJsonPath":"C:/global.json"}"""),
            Refusal(new CreationRefusal.SdkBroughtAlong("C:/global.json"), """{"kind":"sdkBroughtAlong","globalJsonPath":"C:/global.json"}"""),
            Refusal(new CreationRefusal.NotOffered(MissingOffer.Kind, "a", "11.0.101", "C:/global.json"),
                """{"kind":"notOffered","missing":"kind","name":"a","sdkVersion":"11.0.101","globalJsonPath":"C:/global.json"}"""),
            Refusal(new CreationRefusal.NotOffered(MissingOffer.Framework, "a", "11.0.101", null), """{"kind":"notOffered","missing":"framework","name":"a","sdkVersion":"11.0.101","globalJsonPath":null}"""),
            Refusal(new CreationRefusal.NotOffered(MissingOffer.Option, "a", "11.0.101", null), """{"kind":"notOffered","missing":"option","name":"a","sdkVersion":"11.0.101","globalJsonPath":null}"""),
            Refusal(new CreationRefusal.InvalidOptionValue("a"), """{"kind":"invalidOptionValue","name":"a"}"""),
            Refusal(new CreationRefusal.MissingOption("a"), """{"kind":"missingOption","name":"a"}"""),
            Refusal(new CreationRefusal.InvalidName("a?"), """{"kind":"invalidName","name":"a?"}"""),
            Refusal(new CreationRefusal.InvalidFolder("a"), """{"kind":"invalidFolder","path":"a"}"""),
            Refusal(new CreationRefusal.OutsideFolder("C:/a"), """{"kind":"outsideFolder","path":"C:/a"}"""),
            Refusal(new CreationRefusal.AlreadyExists("C:/a"), """{"kind":"alreadyExists","path":"C:/a"}"""),
            Refusal(new CreationRefusal.TooManyFiles(), """{"kind":"tooManyFiles"}"""),
            Refusal(new CreationRefusal.NoProject(), """{"kind":"noProject"}"""),
        ];

        foreach ((CreateProjectOutcome outcome, string expected) in cases)
        {
            // Act
            string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(new CreateProjectResponse(3, outcome)));

            // Assert
            Assert.Equal($$$"""{"type":"createProjectResponse","body":{"requestId":3,"outcome":{{{expected}}}}}""" + "\n", line);
        }
    }

    private static (CreateProjectOutcome Outcome, string Expected) Refusal(CreationRefusal reason, string expected) =>
        (new CreateProjectOutcome.Refused(reason), $$$"""{"kind":"refused","reason":{{{expected}}}}""");

    private static Dictionary<string, int> LimitsOfRequests() => new()
    {
        ["the folder of a list"] = ProjectMessageLimits.PathLength,
        ["the cache folder of a list"] = ProjectMessageLimits.PathLength,
        ["the settings folder of a list"] = ProjectMessageLimits.PathLength,
        ["the cache folder"] = ProjectMessageLimits.PathLength,
        ["the settings folder"] = ProjectMessageLimits.PathLength,
        ["the group"] = ProjectMessageLimits.NameLength,
        ["the language"] = ProjectMessageLimits.NameLength,
        ["the framework"] = ProjectMessageLimits.NameLength,
        ["the project's name"] = ProjectMessageLimits.NameLength,
        ["the project's folder"] = ProjectMessageLimits.PathLength,
        ["the options"] = ProjectMessageLimits.ChosenOptionCount,
        ["the name of an option"] = ProjectMessageLimits.NameLength,
        ["the value of an option"] = ProjectMessageLimits.TextLength,
        ["the solution's name"] = ProjectMessageLimits.NameLength,
        ["the solution's folder"] = ProjectMessageLimits.PathLength,
    };

    // Returns the line of a request in which `field` has the size `size`.
    private static string LineWithSize(string field, int size)
    {
        string text = string.Concat(Enumerable.Repeat("𝄞", size));
        ListProjectKindsRequest list = new(3, "C:/Water", "C:/Local", "C:/Home");
        return field switch
        {
            "the folder of a list" => LineOf(list with { Folder = text }),
            "the cache folder of a list" => LineOf(list with { CacheFolder = text }),
            "the settings folder of a list" => LineOf(list with { UserSettingsFolder = text }),
            "the cache folder" => LineOf(Creation with { CacheFolder = text }),
            "the settings folder" => LineOf(Creation with { UserSettingsFolder = text }),
            "the group" => LineOf(Creation with { Group = text }),
            "the language" => LineOf(Creation with { Language = text }),
            "the framework" => LineOf(Creation with { Framework = text }),
            "the project's name" => LineOf(Creation with { ProjectName = text }),
            "the project's folder" => LineOf(Creation with { ProjectFolder = text }),
            "the options" => LineOf(Creation with { Options = [.. Enumerable.Range(0, size).Select(number => new ChosenProjectOption($"Option{number}", "a"))] }),
            "the name of an option" => LineOf(Creation with { Options = [new(text, "a")] }),
            "the value of an option" => LineOf(Creation with { Options = [new("a", text)] }),
            "the solution's name" => LineOf(Creation with { Solution = new(text, "C:/Water") }),
            "the solution's folder" => LineOf(Creation with { Solution = new("Water", text) }),
            _ => throw new ArgumentException($"no request has {field}", nameof(field)),
        };
    }

    private static string LineOf(ListProjectKindsRequest request) => ProjectsProgram.LineOf(request);

    private static string LineOf(CreateProjectRequest request) => ProjectsProgram.LineOf(request);
}
