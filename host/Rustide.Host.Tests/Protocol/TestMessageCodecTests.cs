using System.Text;
using Rustide.Host.Protocol;
// xunit has a type of this name too; here it is the result of the protocol.
using TestResult = Rustide.Host.Protocol.TestResult;

namespace Rustide.Host.Tests.Protocol;

/// <summary>
/// Tests for <see cref="MessageCodec"/> with the messages that find and run tests (TESTEXP-120 to TESTEXP-128). The JSON
/// is that of the wire-format tests of the Rust crate <c>rustide-host-protocol</c>, which defines the protocol.
/// </summary>
public sealed class TestMessageCodecTests
{
    /// <summary>Covers BUILDCONFIG-025: a host for tests announces the version of every host.</summary>
    [Fact]
    public void EncodeLine_WhenTheHostAnnouncesItsProtocolVersion_ShouldWriteVersion24()
    {
        // Act
        string line = Encode(new HostReadyNotification(ProtocolVersion.Current));

        // Assert
        Assert.Equal("""{"type":"hostReadyNotification","body":{"protocolVersion":24}}""" + "\n", line);
    }

    /// <summary>Covers TESTEXP-121.</summary>
    [Theory]
    [InlineData("null", "null", null, null)]
    [InlineData("\"Release\"", "\"Any CPU\"", "Release", "Any CPU")]
    public void DecodeMessageToHost_WhenLineIsDiscoverTestsRequest_ShouldReturnTheRequest(string configurationJson, string platformJson, string? configuration, string? platform)
    {
        // Arrange
        string line = $$$"""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":{{{configurationJson}}},"platform":{{{platformJson}}},"projectPaths":null}}""";

        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(line);

        // Assert
        DiscoverTestsRequest request = Assert.IsType<DiscoverTestsRequest>(message);
        Assert.Equal(3UL, request.RequestId);
        Assert.Equal("C:/Shop/Shop.slnx", request.SolutionPath);
        Assert.Equal(configuration, request.Configuration);
        Assert.Equal(platform, request.Platform);
        Assert.Null(request.ProjectPaths);
    }

    /// <summary>Covers TESTEXP-121: chosen projects arrive in their order, and no project is not the same as every project.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenDiscoverTestsRequestNamesProjects_ShouldReturnThemInOrder()
    {
        // Act
        IMessageToHost chosen = MessageCodec.DecodeMessageToHost(
            """{"type":"discoverTestsRequest","body":{"requestId":18446744073709551615,"solutionPath":"é𝄞","configuration":null,"platform":null,"projectPaths":["C:/Shop/Shop.Tests/Shop.Tests.csproj","C:/Shop/Café.Tests/Café.Tests.csproj"]}}""");
        IMessageToHost none = MessageCodec.DecodeMessageToHost(
            """{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projectPaths":[]}}""");

        // Assert
        DiscoverTestsRequest chosenRequest = Assert.IsType<DiscoverTestsRequest>(chosen);
        Assert.Equal(ulong.MaxValue, chosenRequest.RequestId);
        Assert.Equal("é𝄞", chosenRequest.SolutionPath);
        Assert.Equal(["C:/Shop/Shop.Tests/Shop.Tests.csproj", "C:/Shop/Café.Tests/Café.Tests.csproj"], chosenRequest.ProjectPaths);
        IReadOnlyList<string>? noPaths = Assert.IsType<DiscoverTestsRequest>(none).ProjectPaths;
        Assert.NotNull(noPaths);
        Assert.Empty(noPaths);
    }

    /// <summary>Covers TESTEXP-122.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenLineIsRunTestsRequest_ShouldReturnTheRequestWithEachProject()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(
            """{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":"Release","platform":"Any CPU","projects":["""
            + """{"projectPath":"C:/Shop/Shop.Tests/Shop.Tests.csproj","targetFramework":"net10.0","testIdentifiers":["shop-tests|net10.0|1","shop-tests|net10.0|é𝄞"]},"""
            + """{"projectPath":"C:/Shop/Café.Tests/Café.Tests.csproj","targetFramework":null,"testIdentifiers":null}]}}""");

        // Assert
        RunTestsRequest request = Assert.IsType<RunTestsRequest>(message);
        Assert.Equal(3UL, request.RequestId);
        Assert.Equal("C:/Shop/Shop.slnx", request.SolutionPath);
        Assert.Equal("Release", request.Configuration);
        Assert.Equal("Any CPU", request.Platform);
        Assert.NotNull(request.Projects);
        Assert.Equal(2, request.Projects.Count);
        TestProjectSelection chosenTests = request.Projects[0];
        Assert.Equal("C:/Shop/Shop.Tests/Shop.Tests.csproj", chosenTests.ProjectPath);
        Assert.Equal("net10.0", chosenTests.TargetFramework);
        Assert.Equal(["shop-tests|net10.0|1", "shop-tests|net10.0|é𝄞"], chosenTests.TestIdentifiers);
        TestProjectSelection wholeProject = request.Projects[1];
        Assert.Equal("C:/Shop/Café.Tests/Café.Tests.csproj", wholeProject.ProjectPath);
        Assert.Null(wholeProject.TargetFramework);
        Assert.Null(wholeProject.TestIdentifiers);
    }

    /// <summary>Covers TESTEXP-122: everything, no project and no test of a project are three different requests.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenRunTestsRequestChoosesEverythingOrNothing_ShouldTellNullFromAnEmptyList()
    {
        // Act
        IMessageToHost everything = MessageCodec.DecodeMessageToHost(
            """{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projects":null}}""");
        IMessageToHost noProject = MessageCodec.DecodeMessageToHost(
            """{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projects":[]}}""");
        IMessageToHost noTest = MessageCodec.DecodeMessageToHost(
            """{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projects":[{"projectPath":"a.csproj","targetFramework":null,"testIdentifiers":[]}]}}""");

        // Assert
        RunTestsRequest everythingRequest = Assert.IsType<RunTestsRequest>(everything);
        Assert.Null(everythingRequest.Configuration);
        Assert.Null(everythingRequest.Platform);
        Assert.Null(everythingRequest.Projects);
        IReadOnlyList<TestProjectSelection>? noProjects = Assert.IsType<RunTestsRequest>(noProject).Projects;
        Assert.NotNull(noProjects);
        Assert.Empty(noProjects);
        IReadOnlyList<TestProjectSelection>? oneProject = Assert.IsType<RunTestsRequest>(noTest).Projects;
        Assert.NotNull(oneProject);
        IReadOnlyList<string>? noTests = Assert.Single(oneProject).TestIdentifiers;
        Assert.NotNull(noTests);
        Assert.Empty(noTests);
    }

    /// <summary>
    /// Covers TESTEXP-121 and TESTEXP-122: a field that is missing, also one that may be <c>null</c>, a field that is not
    /// listed, a value of another kind and a <c>null</c> in a list are all refused.
    /// </summary>
    [Theory]
    [InlineData("""{"type":"discoverTestsRequest","body":{"solutionPath":"a","configuration":null,"platform":null,"projectPaths":null}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":-3,"solutionPath":"a","configuration":null,"platform":null,"projectPaths":null}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":"3","solutionPath":"a","configuration":null,"platform":null,"projectPaths":null}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":null,"configuration":null,"platform":null,"projectPaths":null}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"configuration":null,"platform":null,"projectPaths":null}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"a","platform":null,"projectPaths":null}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"projectPaths":null}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projectPaths":null,"extra":1}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":1,"platform":null,"projectPaths":null}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":["x64"],"projectPaths":null}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projectPaths":"a.csproj"}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projectPaths":[1]}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projectPaths":["a.csproj",null]}}""")]
    [InlineData("""{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":null}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"solutionPath":"a","configuration":null,"platform":null,"projects":null}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":null,"configuration":null,"platform":null,"projects":null}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","platform":null,"projects":null}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"projects":null}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":null,"extra":1}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projectPaths":null}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":{}}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":["a.csproj"]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[null]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[{"targetFramework":null,"testIdentifiers":null}]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[{"projectPath":null,"targetFramework":null,"testIdentifiers":null}]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[{"projectPath":"a.csproj","testIdentifiers":null}]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[{"projectPath":"a.csproj","targetFramework":null}]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[{"projectPath":"a.csproj","targetFramework":null,"testIdentifiers":null,"extra":1}]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[{"projectPath":"a.csproj","targetFramework":10,"testIdentifiers":null}]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[{"projectPath":"a.csproj","targetFramework":null,"testIdentifiers":"a"}]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[{"projectPath":"a.csproj","targetFramework":null,"testIdentifiers":[1]}]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[{"projectPath":"a.csproj","targetFramework":null,"testIdentifiers":["a",null]}]}}""")]
    [InlineData("""{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"a","configuration":null,"platform":null,"projects":[{"projectPath":"a.csproj","targetFramework":null,"testIdentifiers":null},null]}}""")]
    public void DecodeMessageToHost_WhenARequestAboutTestsDoesNotFit_ShouldThrowInvalidMessage(string line)
    {
        // Act
        void Decode() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.Throws<InvalidMessageException>(Decode);
    }

    /// <summary>Covers TESTEXP-123 to TESTEXP-128: what the host says about tests is no message to the host.</summary>
    [Theory]
    [InlineData("""{"type":"testsDiscoveredNotification","body":{"requestId":3,"projectPath":"a.csproj","targetFramework":"net10.0","tests":[],"isLast":true}}""")]
    [InlineData("""{"type":"testRunStartedNotification","body":{"requestId":3,"testCount":0}}""")]
    [InlineData("""{"type":"testResultsNotification","body":{"requestId":3,"startedTestIdentifiers":[],"results":[]}}""")]
    [InlineData("""{"type":"testOutputNotification","body":{"requestId":3,"outputs":[]}}""")]
    [InlineData("""{"type":"discoverTestsResponse","body":{"requestId":3,"outcome":"completed","testProjectCount":0,"notBuiltProjectPaths":[],"durationMilliseconds":0}}""")]
    [InlineData("""{"type":"runTestsResponse","body":{"requestId":3,"outcome":"completed","missingTestCount":0,"notBuiltProjectPaths":[],"durationMilliseconds":0}}""")]
    public void DecodeMessageToHost_WhenAMessageAboutTestsIsOneOfTheHost_ShouldThrowInvalidMessage(string line)
    {
        // Act
        void Decode() => MessageCodec.DecodeMessageToHost(line);

        // Assert
        Assert.Throws<InvalidMessageException>(Decode);
    }

    /// <summary>Covers TESTEXP-123.</summary>
    [Fact]
    public void EncodeLine_WhenMessageIsTestsDiscoveredNotification_ShouldProduceTheWireFormat()
    {
        // Arrange
        DiscoveredTest method = new(
            "shop-tests|net10.0|1",
            "Shop.Tests.CartTests.Adds_the_price",
            "Adds_the_price(price: 3)",
            "Shop.Tests",
            "CartTests",
            "Adds_the_price",
            "C:/Shop/Shop.Tests/CartTests.cs",
            12,
            [new TestTrait("Category", "Fast"), new TestTrait("é𝄞", "")]);
        DiscoveredTest loose = new("shop-tests|net10.0|2", "A loose test", "A loose test", null, null, null, null, null, []);

        // Act
        string line = Encode(new TestsDiscoveredNotification(3, "C:/Shop/Shop.Tests/Shop.Tests.csproj", "net10.0", [method, loose], IsLast: true));

        // Assert
        Assert.Equal(
            """{"type":"testsDiscoveredNotification","body":{"requestId":3,"projectPath":"C:/Shop/Shop.Tests/Shop.Tests.csproj","targetFramework":"net10.0","tests":["""
            + """{"identifier":"shop-tests|net10.0|1","fullyQualifiedName":"Shop.Tests.CartTests.Adds_the_price","name":"Adds_the_price(price: 3)","namespaceName":"Shop.Tests","className":"CartTests","methodName":"Adds_the_price","sourcePath":"C:/Shop/Shop.Tests/CartTests.cs","sourceLine":12,"traits":["""
            + """{"name":"Category","value":"Fast"},{"name":"é𝄞","value":""}]},"""
            + """{"identifier":"shop-tests|net10.0|2","fullyQualifiedName":"A loose test","name":"A loose test","namespaceName":null,"className":null,"methodName":null,"sourcePath":null,"sourceLine":null,"traits":[]}],"isLast":true}}""" + "\n",
            line);
    }

    /// <summary>Covers TESTEXP-123: the list of tests may be empty, and a notification that is not the last one says so.</summary>
    [Fact]
    public void EncodeLine_WhenNoTestIsNamed_ShouldWriteAnEmptyList()
    {
        // Act
        string line = Encode(new TestsDiscoveredNotification(3, "C:/Shop/Shop.Tests/Shop.Tests.csproj", "net10.0", [], IsLast: false));

        // Assert
        Assert.Equal(
            """{"type":"testsDiscoveredNotification","body":{"requestId":3,"projectPath":"C:/Shop/Shop.Tests/Shop.Tests.csproj","targetFramework":"net10.0","tests":[],"isLast":false}}""" + "\n",
            line);
    }

    /// <summary>Covers TESTEXP-124: the number of tests that will run, also when it is 0.</summary>
    [Theory]
    [InlineData(1_204U, "1204")]
    [InlineData(0U, "0")]
    [InlineData(uint.MaxValue, "4294967295")]
    public void EncodeLine_WhenMessageIsTestRunStartedNotification_ShouldProduceTheWireFormat(uint testCount, string testCountJson)
    {
        // Act
        string line = Encode(new TestRunStartedNotification(3, testCount));

        // Assert
        Assert.Equal("""{"type":"testRunStartedNotification","body":{"requestId":3,"testCount":""" + testCountJson + "}}\n", line);
    }

    /// <summary>Covers TESTEXP-125.</summary>
    [Fact]
    public void EncodeLine_WhenMessageIsTestResultsNotification_ShouldProduceTheWireFormat()
    {
        // Arrange
        TestResult failed = new(
            "shop-tests|net10.0|1",
            TestOutcome.Failed,
            1_500_000,
            "Expected 3\nbut found 4",
            "   at Shop.Tests.CartTests.Adds_the_price() in C:\\Shop\\Shop.Tests\\CartTests.cs:line 14",
            "é𝄞\t",
            IsTextCut: true);
        TestResult passed = new("shop-tests|net10.0|2", TestOutcome.Passed, 0, null, null, null, IsTextCut: false);

        // Act
        string line = Encode(new TestResultsNotification(3, ["shop-tests|net10.0|3", "shop-tests|net10.0|é𝄞"], [failed, passed]));

        // Assert
        Assert.Equal(
            """{"type":"testResultsNotification","body":{"requestId":3,"startedTestIdentifiers":["shop-tests|net10.0|3","shop-tests|net10.0|é𝄞"],"results":["""
            + """{"testIdentifier":"shop-tests|net10.0|1","outcome":"failed","durationMicroseconds":1500000,"message":"Expected 3\nbut found 4","stackTrace":"   at Shop.Tests.CartTests.Adds_the_price() in C:\\Shop\\Shop.Tests\\CartTests.cs:line 14","standardOutput":"é𝄞\t","isTextCut":true},"""
            + """{"testIdentifier":"shop-tests|net10.0|2","outcome":"passed","durationMicroseconds":0,"message":null,"stackTrace":null,"standardOutput":null,"isTextCut":false}]}}""" + "\n",
            line);
    }

    /// <summary>Covers TESTEXP-125: the four ways a test can end, as the wire names them, and a batch in which nothing began.</summary>
    [Theory]
    [InlineData(TestOutcome.Passed, "passed")]
    [InlineData(TestOutcome.Failed, "failed")]
    [InlineData(TestOutcome.Skipped, "skipped")]
    [InlineData(TestOutcome.ProcessEnded, "processEnded")]
    public void EncodeLine_WhenATestEnded_ShouldProduceTheWireFormatOfEachOutcome(string outcome, string outcomeOnTheWire)
    {
        // Act
        string line = Encode(new TestResultsNotification(3, [], [new TestResult("a", outcome, ulong.MaxValue, null, null, null, IsTextCut: false)]));

        // Assert
        Assert.Equal(
            """{"type":"testResultsNotification","body":{"requestId":3,"startedTestIdentifiers":[],"results":[{"testIdentifier":"a","outcome":""" + $"\"{outcomeOnTheWire}\""
            + ""","durationMicroseconds":18446744073709551615,"message":null,"stackTrace":null,"standardOutput":null,"isTextCut":false}]}}""" + "\n",
            line);
    }

    /// <summary>Covers TESTEXP-126: the outputs in order, each with its severity before its text.</summary>
    [Fact]
    public void EncodeLine_WhenMessageIsTestOutputNotification_ShouldProduceTheWireFormat()
    {
        // Arrange
        TestOutputNotification notification = new(
            3,
            [
                new TestOutput(TestOutputSeverity.Information, "Looking for tests in Shop.Tests"),
                new TestOutput(TestOutputSeverity.Warning, "é𝄞"),
                new TestOutput(TestOutputSeverity.Error, "The run stopped:\r\n\tno test host\a"),
            ]);

        // Act
        string line = Encode(notification);

        // Assert
        Assert.Equal(
            """{"type":"testOutputNotification","body":{"requestId":3,"outputs":[{"severity":"information","text":"Looking for tests in Shop.Tests"},"""
            + """{"severity":"warning","text":"é𝄞"},{"severity":"error","text":"The run stopped:\r\n\tno test host\u0007"}]}}""" + "\n",
            line);
    }

    /// <summary>Covers TESTEXP-126: the three severities, as the wire names them.</summary>
    [Theory]
    [InlineData(TestOutputSeverity.Information, "information")]
    [InlineData(TestOutputSeverity.Warning, "warning")]
    [InlineData(TestOutputSeverity.Error, "error")]
    public void EncodeLine_WhenAnOutputHasASeverity_ShouldProduceTheWireFormatOfEachSeverity(string severity, string severityOnTheWire)
    {
        // Act
        string line = Encode(new TestOutputNotification(3, [new TestOutput(severity, "")]));

        // Assert
        Assert.Equal("""{"type":"testOutputNotification","body":{"requestId":3,"outputs":[{"severity":""" + $"\"{severityOnTheWire}\"" + ""","text":""}]}}""" + "\n", line);
    }

    /// <summary>
    /// Covers TESTEXP-125 and TESTEXP-126: a test and the test platform can print anything, and the line stays one line of
    /// valid UTF-8 JSON that gives the text back.
    /// </summary>
    [Fact]
    public void EncodeLine_WhenTextsHoldControlCharactersAndHalfACharacter_ShouldStayOneValidLine()
    {
        // Arrange
        string text = "\0\a\e[31m\r\n\u2028" + '\uD834' + "end";

        // Act
        string output = Encode(new TestOutputNotification(3, [new TestOutput(TestOutputSeverity.Error, text)]));
        string results = Encode(new TestResultsNotification(3, [text], [new TestResult(text, TestOutcome.Failed, 0, text, text, text, IsTextCut: false)]));

        // Assert
        Assert.Equal(output.Length - 1, output.IndexOf('\n', StringComparison.Ordinal));
        Assert.Equal(results.Length - 1, results.IndexOf('\n', StringComparison.Ordinal));
        using System.Text.Json.JsonDocument outputDocument = System.Text.Json.JsonDocument.Parse(output);
        Assert.Equal("\0\a\e[31m\r\n\u2028\uFFFDend", outputDocument.RootElement.GetProperty("body").GetProperty("outputs")[0].GetProperty("text").GetString());
        using System.Text.Json.JsonDocument resultsDocument = System.Text.Json.JsonDocument.Parse(results);
        System.Text.Json.JsonElement body = resultsDocument.RootElement.GetProperty("body");
        System.Text.Json.JsonElement result = body.GetProperty("results")[0];
        Assert.Equal("\0\a\e[31m\r\n\u2028\uFFFDend", body.GetProperty("startedTestIdentifiers")[0].GetString());
        Assert.Equal("\0\a\e[31m\r\n\u2028\uFFFDend", result.GetProperty("testIdentifier").GetString());
        Assert.Equal("\0\a\e[31m\r\n\u2028\uFFFDend", result.GetProperty("message").GetString());
        Assert.Equal("\0\a\e[31m\r\n\u2028\uFFFDend", result.GetProperty("stackTrace").GetString());
        Assert.Equal("\0\a\e[31m\r\n\u2028\uFFFDend", result.GetProperty("standardOutput").GetString());
    }

    /// <summary>Covers TESTEXP-127.</summary>
    [Theory]
    [InlineData(TestRequestOutcome.Completed, "completed")]
    [InlineData(TestRequestOutcome.Cancelled, "cancelled")]
    [InlineData(TestRequestOutcome.Failed, "failed")]
    public void EncodeLine_WhenMessageIsDiscoverTestsResponse_ShouldProduceTheWireFormatOfEachOutcome(string outcome, string outcomeOnTheWire)
    {
        // Act
        string line = Encode(new DiscoverTestsResponse(3, outcome, 3, ["C:/Shop/Shop.Tests/Shop.Tests.csproj", "C:/Shop/Café.Tests/Café.Tests.csproj"], 12_400));
        string nothingMissing = Encode(new DiscoverTestsResponse(3, outcome, 0, [], 0));

        // Assert
        Assert.Equal(
            """{"type":"discoverTestsResponse","body":{"requestId":3,"outcome":""" + $"\"{outcomeOnTheWire}\""
            + ""","testProjectCount":3,"notBuiltProjectPaths":["C:/Shop/Shop.Tests/Shop.Tests.csproj","C:/Shop/Café.Tests/Café.Tests.csproj"],"durationMilliseconds":12400}}""" + "\n",
            line);
        Assert.Equal(
            """{"type":"discoverTestsResponse","body":{"requestId":3,"outcome":""" + $"\"{outcomeOnTheWire}\""
            + ""","testProjectCount":0,"notBuiltProjectPaths":[],"durationMilliseconds":0}}""" + "\n",
            nothingMissing);
    }

    /// <summary>Covers TESTEXP-128.</summary>
    [Theory]
    [InlineData(TestRequestOutcome.Completed, "completed")]
    [InlineData(TestRequestOutcome.Cancelled, "cancelled")]
    [InlineData(TestRequestOutcome.Failed, "failed")]
    public void EncodeLine_WhenMessageIsRunTestsResponse_ShouldProduceTheWireFormatOfEachOutcome(string outcome, string outcomeOnTheWire)
    {
        // Act
        string line = Encode(new RunTestsResponse(3, outcome, 2, ["C:/Shop/Café.Tests/Café.Tests.csproj"], 12_400));
        string nothingMissing = Encode(new RunTestsResponse(3, outcome, 0, [], 0));

        // Assert
        Assert.Equal(
            """{"type":"runTestsResponse","body":{"requestId":3,"outcome":""" + $"\"{outcomeOnTheWire}\""
            + ""","missingTestCount":2,"notBuiltProjectPaths":["C:/Shop/Café.Tests/Café.Tests.csproj"],"durationMilliseconds":12400}}""" + "\n",
            line);
        Assert.Equal(
            """{"type":"runTestsResponse","body":{"requestId":3,"outcome":""" + $"\"{outcomeOnTheWire}\""
            + ""","missingTestCount":0,"notBuiltProjectPaths":[],"durationMilliseconds":0}}""" + "\n",
            nothingMissing);
    }

    private static string Encode(IMessageFromHost message) => new UTF8Encoding(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true).GetString(MessageCodec.EncodeLine(message));
}
