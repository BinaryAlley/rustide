using Microsoft.VisualStudio.TestPlatform.ObjectModel;
using Rustide.Host.Protocol;
using Rustide.Host.Testing;
using Rustide.Host.Tests.Fixtures;
using PlatformOutcome = Microsoft.VisualStudio.TestPlatform.ObjectModel.TestOutcome;
using PlatformResult = Microsoft.VisualStudio.TestPlatform.ObjectModel.TestResult;
using TestResult = Rustide.Host.Protocol.TestResult;

namespace Rustide.Host.Tests.Testing;

/// <summary>
/// Tests for <see cref="TestTargetRun"/>: what the frontend is told while the tests of one test target run and when their
/// run has ended (TESTEXP-125 of specs/test/test-explorer.md), and the one result of a test that reports several in a
/// run (the edge case "A test that reports several results in one run" of that spec).
/// </summary>
public sealed class TestTargetRunTests
{
    private const ulong RequestId = 7;

    private static readonly Uri Executor = new("executor://sample");

    private static readonly TestTarget Target = new("C:/Shop/Shop.Tests/Shop.Tests.csproj", "net11.0", "C:/Shop/Shop.Tests/bin/Shop.Tests.dll", IsTestingPlatformApplication: false, IsForDotNetFramework: false);

    // A test whose cases are known only while it runs, and a test that has none.
    private static readonly TestCase Checks = Test("Checks");

    private static readonly TestCase Adds = Test("Adds_the_price");

    private static TestCase Test(string methodName) => new($"Shop.Tests.CartTests.{methodName}", Executor, Target.AssemblyPath) { DisplayName = $"Shop.Tests.CartTests.{methodName}" };

    // A result under the name of one case of a test, as a test framework gives it for a test that it runs with several sets of arguments.
    private static PlatformResult Case(TestCase test, int number, PlatformOutcome outcome, string? message = null, double microseconds = 0) =>
        new(test) { DisplayName = $"{test.DisplayName}(amount: {number})", Outcome = outcome, ErrorMessage = message, Duration = TimeSpan.FromMicroseconds(microseconds) };

    private static IReadOnlyList<TestResult> ResultsIn(HostOutput output) =>
        [.. output.BodiesOf<TestResultsNotification>("testResultsNotification").SelectMany(notification => notification.Results)];

    private static IReadOnlyList<TestOutput> SaidIn(HostOutput output) =>
        [.. output.BodiesOf<TestOutputNotification>("testOutputNotification").SelectMany(notification => notification.Outputs)];

    /// <summary>TESTEXP-125: a test that began is named once, and a test that ends under its own name, or under none, has its result at once.</summary>
    [Fact]
    public void Progress_WhenTestsBeginAndEndUnderTheirOwnNames_ShouldNameEachStartOnceAndSendEachResultAtOnce()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks, ["adds"] = Adds });

        // Act
        run.Progress([Adds], []);
        run.Progress([Adds, Checks], [new PlatformResult(Adds) { DisplayName = Adds.DisplayName, Outcome = PlatformOutcome.Passed }]);
        run.Progress([], [new PlatformResult(Checks) { Outcome = PlatformOutcome.Failed, ErrorMessage = "Expected 5" }]);

        // Assert
        IReadOnlyList<TestResultsNotification> notifications = output.BodiesOf<TestResultsNotification>("testResultsNotification");
        Assert.Equal(3, notifications.Count);
        Assert.Equal(["adds"], notifications[0].StartedTestIdentifiers);
        Assert.Empty(notifications[0].Results);
        Assert.Equal(["checks"], notifications[1].StartedTestIdentifiers);
        Assert.Equal([new TestResult("adds", "passed", 0, null, null, null, false)], notifications[1].Results);
        Assert.Empty(notifications[2].StartedTestIdentifiers);
        Assert.Equal([new TestResult("checks", "failed", 0, "Expected 5", null, null, false)], notifications[2].Results);
        Assert.All(notifications, notification => Assert.Equal(RequestId, notification.RequestId));
        Assert.Empty(SaidIn(output));
    }

    /// <summary>What the test platform says of a test that was not to run is left out.</summary>
    [Fact]
    public void Progress_WhenATestWasNotToRun_ShouldSayNothingOfIt()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["adds"] = Adds });

        // Act
        run.Progress([Checks], [new PlatformResult(Checks) { Outcome = PlatformOutcome.Failed, ErrorMessage = "Expected 5" }, Case(Checks, 2, PlatformOutcome.Failed, "Expected 6")]);

        // Assert
        Assert.Empty(output.Lines);
    }

    /// <summary>
    /// The edge case "A test that reports several results in one run": a result under the name of a case is not yet the
    /// result of its test, since another case may follow as long as the tests of the target run. That the test began is
    /// said all the same, and a test without cases has its result at once.
    /// </summary>
    [Fact]
    public void Progress_WhenAResultNamesACaseOfItsTest_ShouldSendNoResultOfThatTestYet()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks, ["adds"] = Adds });

        // Act
        run.Progress([Checks], [Case(Checks, 1, PlatformOutcome.Passed), new PlatformResult(Adds) { DisplayName = Adds.DisplayName, Outcome = PlatformOutcome.Passed }]);
        run.Progress([], [Case(Checks, 2, PlatformOutcome.Failed, "the second case fails")]);

        // Assert
        Assert.Equal([new TestResult("adds", "passed", 0, null, null, null, false)], ResultsIn(output));
        Assert.Equal(["checks"], output.BodiesOf<TestResultsNotification>("testResultsNotification").SelectMany(notification => notification.StartedTestIdentifiers));
        Assert.Empty(SaidIn(output));
    }

    /// <summary>
    /// The edge case "A test that reports several results in one run" and TESTEXP-125: when the run has ended, the test
    /// gets exactly one result, which is the worst of its cases, and nothing about its cases goes to the output instead.
    /// </summary>
    [Fact]
    public void End_WhenATestReportedSeveralCases_ShouldSendTheWorstOfThemAsItsOneResult()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks });
        run.Progress([Checks], [Case(Checks, 1, PlatformOutcome.Passed)]);
        run.Progress([], [Case(Checks, 2, PlatformOutcome.Failed, "the second case fails"), Case(Checks, 3, PlatformOutcome.Passed)]);

        // Act
        run.End();

        // Assert
        Assert.Equal([new TestResult("checks", "failed", 0, "the second case fails", null, null, false)], ResultsIn(output));
        Assert.Empty(SaidIn(output));
    }

    /// <summary>The edge case "A test that reports several results in one run": the duration of the test is the sum of the durations of its cases.</summary>
    [Fact]
    public void End_WhenATestReportedSeveralCases_ShouldAddUpTheirDurations()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks });
        run.Progress([Checks], [Case(Checks, 1, PlatformOutcome.Passed, microseconds: 1_500)]);
        run.Progress([], [Case(Checks, 2, PlatformOutcome.Failed, microseconds: 250), Case(Checks, 3, PlatformOutcome.Skipped, microseconds: 4)]);

        // Act
        run.End();

        // Assert
        Assert.Equal(1_754ul, Assert.Single(ResultsIn(output)).DurationMicroseconds);
    }

    /// <summary>The edge case "A test that reports several results in one run": skipped comes before passed, also when the skipped case is the last one.</summary>
    [Fact]
    public void End_WhenACaseIsSkippedAfterOthersPassed_ShouldReportTheTestAsSkippedWithTheReason()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks });
        run.Progress([Checks], [Case(Checks, 1, PlatformOutcome.Passed), Case(Checks, 2, PlatformOutcome.Passed)]);
        run.Progress([], [Case(Checks, 3, PlatformOutcome.Skipped, "not today")]);

        // Act
        run.End();

        // Assert
        Assert.Equal([new TestResult("checks", "skipped", 0, "not today", null, null, false)], ResultsIn(output));
        Assert.Empty(SaidIn(output));
    }

    /// <summary>
    /// The edge case "A test that reports several results in one run" and TESTEXP-024: failed before skipped before
    /// passed, in whatever order the cases ended, and their messages one after another in the order they came.
    /// </summary>
    [Theory]
    [InlineData(new[] { PlatformOutcome.Passed, PlatformOutcome.Skipped, PlatformOutcome.Failed }, "failed")]
    [InlineData(new[] { PlatformOutcome.Passed, PlatformOutcome.Failed, PlatformOutcome.Skipped }, "failed")]
    [InlineData(new[] { PlatformOutcome.Skipped, PlatformOutcome.Passed, PlatformOutcome.Failed }, "failed")]
    [InlineData(new[] { PlatformOutcome.Skipped, PlatformOutcome.Failed, PlatformOutcome.Passed }, "failed")]
    [InlineData(new[] { PlatformOutcome.Failed, PlatformOutcome.Passed, PlatformOutcome.Skipped }, "failed")]
    [InlineData(new[] { PlatformOutcome.Failed, PlatformOutcome.Skipped, PlatformOutcome.Passed }, "failed")]
    [InlineData(new[] { PlatformOutcome.Skipped, PlatformOutcome.Passed, PlatformOutcome.Passed }, "skipped")]
    [InlineData(new[] { PlatformOutcome.Passed, PlatformOutcome.Skipped, PlatformOutcome.Passed }, "skipped")]
    [InlineData(new[] { PlatformOutcome.Passed, PlatformOutcome.Passed, PlatformOutcome.Passed }, "passed")]
    public void End_WhenTheCasesEndedInDifferentWays_ShouldReportTheWorstInWhateverOrderTheyCame(PlatformOutcome[] outcomes, string outcome)
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks });
        PlatformResult[] cases = [.. outcomes.Select((each, number) => Case(Checks, number, each, each == PlatformOutcome.Passed ? null : $"case {number} {each}"))];
        string[] messages = [.. cases.Select(each => each.ErrorMessage).OfType<string>()];
        run.Progress([Checks], cases[..1]);
        run.Progress([], cases[1..]);

        // Act
        run.End();

        // Assert
        TestResult result = Assert.Single(ResultsIn(output));
        Assert.Equal(outcome, result.Outcome);
        Assert.Equal(messages.Length == 0 ? null : string.Join('\n', messages), result.Message);
    }

    /// <summary>
    /// The edge case "A test that reports several results in one run": the messages of the cases one after another, each
    /// unchanged and beginning on a line of its own, and their stack traces likewise.
    /// </summary>
    [Fact]
    public void End_WhenSeveralCasesFailed_ShouldPutTheirMessagesAndTheirStackTracesOneAfterAnother()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks });
        PlatformResult first = Case(Checks, 1, PlatformOutcome.Failed, "Expected 1\r\nbut was 2 \u0001");
        first.ErrorStackTrace = "   at Shop.Tests.CartTests.Checks(Int32 amount) in Cart.cs:line 12";
        PlatformResult third = Case(Checks, 3, PlatformOutcome.Failed, "Expected 3");
        third.ErrorStackTrace = "   at Shop.Tests.CartTests.Checks(Int32 amount) in Cart.cs:line 14";
        run.Progress([Checks], [first, Case(Checks, 2, PlatformOutcome.Passed)]);
        run.Progress([], [third]);

        // Act
        run.End();

        // Assert
        TestResult expected = new(
            "checks",
            "failed",
            0,
            "Expected 1\r\nbut was 2 \u0001\nExpected 3",
            "   at Shop.Tests.CartTests.Checks(Int32 amount) in Cart.cs:line 12\n   at Shop.Tests.CartTests.Checks(Int32 amount) in Cart.cs:line 14",
            null,
            false);
        Assert.Equal([expected], ResultsIn(output));
    }

    /// <summary>
    /// The edge case "A test that reports several results in one run" and TESTEXP-125: the messages of the cases together,
    /// and their stack traces together, are cut like any text of a result, after 262,144 characters, and the result says so.
    /// </summary>
    [Fact]
    public void End_WhenTheMessagesOfTheCasesAreLongerThanTheLimitTogether_ShouldCutThemAndSaySo()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks });
        int half = TestDescription.MaximumTextLength / 2;
        string[] texts = [new string('a', half), new string('b', half), new string('c', half)];
        PlatformResult[] cases = [.. texts.Select((text, number) => Case(Checks, number, PlatformOutcome.Failed, text))];
        foreach (PlatformResult each in cases)
        {
            each.ErrorStackTrace = each.ErrorMessage;
        }
        run.Progress([Checks], cases[..2]);
        run.Progress([], cases[2..]);

        // Act
        run.End();

        // Assert
        TestResult result = Assert.Single(ResultsIn(output));
        string kept = string.Join('\n', texts)[..TestDescription.MaximumTextLength];
        Assert.Equal(kept, result.Message);
        Assert.Equal(kept, result.StackTrace);
        Assert.True(result.IsTextCut);
        Assert.Equal("failed", result.Outcome);
    }

    /// <summary>The edge case "A test that reports several results in one run": what the cases wrote, one after another with nothing between.</summary>
    [Fact]
    public void End_WhenSeveralCasesWroteSomething_ShouldPutItOneAfterAnother()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks });
        PlatformResult first = Case(Checks, 1, PlatformOutcome.Passed);
        first.Messages.Add(new TestResultMessage(TestResultMessage.StandardOutCategory, "one\n"));
        PlatformResult third = Case(Checks, 3, PlatformOutcome.Passed);
        third.Messages.Add(new TestResultMessage(TestResultMessage.StandardOutCategory, "three\n"));
        run.Progress([Checks], [first, Case(Checks, 2, PlatformOutcome.Passed)]);
        run.Progress([], [third]);

        // Act
        run.End();

        // Assert
        Assert.Equal([new TestResult("checks", "passed", 0, null, null, "one\nthree\n", false)], ResultsIn(output));
    }

    /// <summary>
    /// The edge case "A test that reports several results in one run" and TESTEXP-125: what a later case wrote is cut where
    /// all that the cases wrote reaches 262,144 characters, and the result says so.
    /// </summary>
    [Fact]
    public void End_WhenALaterCaseWritesPastTheLimit_ShouldCutWhatItWroteAndSaySo()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks });
        string early = new('a', TestDescription.MaximumTextLength - 3);
        PlatformResult first = Case(Checks, 1, PlatformOutcome.Passed);
        first.Messages.Add(new TestResultMessage(TestResultMessage.StandardOutCategory, early));
        PlatformResult second = Case(Checks, 2, PlatformOutcome.Passed);
        second.Messages.Add(new TestResultMessage(TestResultMessage.StandardOutCategory, "second"));
        run.Progress([Checks], [first]);
        run.Progress([], [second]);

        // Act
        run.End();

        // Assert
        TestResult result = Assert.Single(ResultsIn(output));
        Assert.Equal(early + "sec", result.StandardOutput);
        Assert.True(result.IsTextCut);
    }

    /// <summary>The edge case "A test that reports several results in one run": a result without a name of its own that follows a case of the test is one more of its cases.</summary>
    [Fact]
    public void End_WhenAResultUnderTheNameOfTheTestFollowsACase_ShouldTakeItAsOneMoreCase()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks });
        run.Progress([Checks], [Case(Checks, 1, PlatformOutcome.Passed), new PlatformResult(Checks) { DisplayName = Checks.DisplayName, Outcome = PlatformOutcome.Failed, ErrorMessage = "Expected 5" }]);

        // Act
        run.End();

        // Assert
        Assert.Equal([new TestResult("checks", "failed", 0, "Expected 5", null, null, false)], ResultsIn(output));
        Assert.Empty(SaidIn(output));
    }

    /// <summary>
    /// TESTEXP-125 and TESTEXP-126: a test that ended under its own name has its one result already. When a test framework
    /// lets it end once more without naming a case, that cannot become its result any more, so it is said in the "Tests"
    /// output, as an error when it failed and as a warning when it was skipped, with its message cut like any text of a
    /// result.
    /// </summary>
    [Theory]
    [InlineData(PlatformOutcome.Failed, "error")]
    [InlineData(PlatformOutcome.Skipped, "warning")]
    public void Progress_WhenATestThatHasItsResultEndsOnceMore_ShouldSayItInTheOutputWithTheMessageCut(PlatformOutcome outcome, string severity)
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["adds"] = Adds });
        string message = new string('a', TestDescription.MaximumTextLength) + "bbb";
        run.Progress([Adds], [new PlatformResult(Adds) { DisplayName = Adds.DisplayName, Outcome = PlatformOutcome.Passed }]);

        // Act
        run.Progress([], [new PlatformResult(Adds) { DisplayName = Adds.DisplayName, Outcome = outcome, ErrorMessage = message }]);
        run.End();

        // Assert
        Assert.Equal([new TestResult("adds", "passed", 0, null, null, null, false)], ResultsIn(output));
        TestOutput said = Assert.Single(SaidIn(output));
        Assert.Equal(severity, said.Severity);
        Assert.StartsWith(Adds.DisplayName, said.Text, StringComparison.Ordinal);
        Assert.EndsWith(message[..TestDescription.MaximumTextLength], said.Text, StringComparison.Ordinal);
    }

    /// <summary>TESTEXP-126: a test that has its result and fails once more without a message is said in the output all the same.</summary>
    [Fact]
    public void Progress_WhenATestThatHasItsResultFailsOnceMoreWithoutAMessage_ShouldStillSayIt()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["adds"] = Adds });
        run.Progress([Adds], [new PlatformResult(Adds) { Outcome = PlatformOutcome.Passed }]);

        // Act
        run.Progress([], [new PlatformResult(Adds) { Outcome = PlatformOutcome.Failed }]);

        // Assert
        TestOutput said = Assert.Single(SaidIn(output));
        Assert.Equal("error", said.Severity);
        Assert.StartsWith(Adds.DisplayName, said.Text, StringComparison.Ordinal);
        Assert.Equal([new TestResult("adds", "passed", 0, null, null, null, false)], ResultsIn(output));
    }

    /// <summary>A test that has its result and passes once more has nothing new to say.</summary>
    [Fact]
    public void Progress_WhenATestThatHasItsResultPassesOnceMore_ShouldSayNothing()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["adds"] = Adds });
        run.Progress([Adds], [new PlatformResult(Adds) { Outcome = PlatformOutcome.Failed, ErrorMessage = "Expected 5" }]);

        // Act
        run.Progress([], [new PlatformResult(Adds) { Outcome = PlatformOutcome.Passed }]);
        run.End();

        // Assert
        Assert.Equal([new TestResult("adds", "failed", 0, "Expected 5", null, null, false)], ResultsIn(output));
        Assert.Empty(SaidIn(output));
    }

    /// <summary>
    /// Item 5 of "What the host has to deliver" in specs/test/test-explorer.md and TESTEXP-125: a test without a result
    /// when the run has ended gets the one that says so, and the output says of which project and how many they are.
    /// </summary>
    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    public void End_WhenTestsGotNoResult_ShouldReportThatTheirProgramEndedAndSayHowMany(int count)
    {
        // Arrange
        HostOutput output = new();
        Dictionary<string, TestCase> tests = Enumerable.Range(0, count).ToDictionary(number => $"never-{number}", number => Test($"Never_ends_{number}"));
        string[] unfinished = [.. tests.Keys];
        tests.Add("adds", Adds);
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, tests);
        run.Progress(tests.Values, [new PlatformResult(Adds) { Outcome = PlatformOutcome.Passed }]);

        // Act
        run.End();

        // Assert
        TestResult[] expected = [new("adds", "passed", 0, null, null, null, false), .. unfinished.Select(identifier => new TestResult(identifier, "processEnded", 0, null, null, null, false))];
        Assert.Equal(expected.OrderBy(result => result.TestIdentifier, StringComparer.Ordinal), ResultsIn(output).OrderBy(result => result.TestIdentifier, StringComparer.Ordinal));
        TestOutput said = Assert.Single(SaidIn(output));
        Assert.Equal("error", said.Severity);
        Assert.StartsWith($"{count} test", said.Text, StringComparison.Ordinal);
        Assert.Contains(Target.ProjectPath, said.Text, StringComparison.Ordinal);
        Assert.Contains(Target.TargetFramework, said.Text, StringComparison.Ordinal);
    }

    /// <summary>
    /// TESTEXP-125: exactly one result for every test. A test whose cases were reported has them as its result when the
    /// run has ended and is not among the tests without one.
    /// </summary>
    [Fact]
    public void End_WhenATestReportedCasesAndAnotherGotNoResult_ShouldGiveEachItsOneResult()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["checks"] = Checks, ["adds"] = Adds });
        run.Progress([Checks, Adds], [Case(Checks, 1, PlatformOutcome.Passed)]);

        // Act
        run.End();

        // Assert
        TestResult[] expected = [new("adds", "processEnded", 0, null, null, null, false), new("checks", "passed", 0, null, null, null, false)];
        Assert.Equal(expected, ResultsIn(output).OrderBy(result => result.TestIdentifier, StringComparer.Ordinal));
        Assert.StartsWith("1 test", Assert.Single(SaidIn(output)).Text, StringComparison.Ordinal);
    }

    /// <summary>TESTEXP-125: when every test has its result, the end of the run adds nothing.</summary>
    [Fact]
    public void End_WhenEveryTestHasItsResult_ShouldSayNothingMore()
    {
        // Arrange
        HostOutput output = new();
        TestTargetRun run = new(new TestReporter(output.Writer, RequestId), Target, new Dictionary<string, TestCase> { ["adds"] = Adds });
        run.Progress([Adds], [new PlatformResult(Adds) { Outcome = PlatformOutcome.Passed }]);
        int lineCount = output.Lines.Count;

        // Act
        run.End();

        // Assert
        Assert.Equal(lineCount, output.Lines.Count);
    }
}
