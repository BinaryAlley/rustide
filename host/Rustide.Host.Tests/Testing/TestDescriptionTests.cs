using Microsoft.VisualStudio.TestPlatform.ObjectModel;
using Rustide.Host.Protocol;
using Rustide.Host.Testing;
using PlatformOutcome = Microsoft.VisualStudio.TestPlatform.ObjectModel.TestOutcome;
using PlatformResult = Microsoft.VisualStudio.TestPlatform.ObjectModel.TestResult;
using TestResult = Rustide.Host.Protocol.TestResult;

namespace Rustide.Host.Tests.Testing;

/// <summary>
/// Tests for <see cref="TestDescription"/>: what the test platform names and measures, in the words of TESTEXP-123 and
/// TESTEXP-125 of specs/test/test-explorer.md.
/// </summary>
public sealed class TestDescriptionTests
{
    private static readonly Uri Executor = new("executor://sample");

    private static readonly TestTarget Target = new("C:/Shop/Shop.Tests/Shop.Tests.csproj", "net11.0", "C:/Shop/Shop.Tests/bin/Shop.Tests.dll", IsTestingPlatformApplication: false, IsForDotNetFramework: false);

    /// <summary>TESTEXP-123: the names, the place in the source and the traits, in the order the test platform reports them.</summary>
    [Fact]
    public void Of_WhenATestHasItsNamesItsSourceAndTraits_ShouldNameAllOfThem()
    {
        // Arrange
        TestCase testCase = new("Shop.Tests.CartTests.Adds_the_price", Executor, Target.AssemblyPath)
        {
            DisplayName = "Shop.Tests.CartTests.Adds_the_price",
            CodeFilePath = "C:/Shop/Shop.Tests/CartTests.cs",
            LineNumber = 12,
        };
        testCase.Traits.Add("Kind", "Fast");
        testCase.Traits.Add("Area", "Cart");

        // Act
        DiscoveredTest test = TestDescription.Of(Target, testCase);

        // Assert
        Assert.Equal(TestDescription.IdentifierOf(Target.ProjectPath, Target.TargetFramework, testCase.Id), test.Identifier);
        Assert.Equal(
            ("Shop.Tests.CartTests.Adds_the_price", "Adds_the_price", "Shop.Tests", "CartTests", "Adds_the_price"),
            (test.FullyQualifiedName, test.Name, test.NamespaceName, test.ClassName, test.MethodName));
        Assert.Equal(("C:/Shop/Shop.Tests/CartTests.cs", 12u), (test.SourcePath, test.SourceLine));
        Assert.Equal([new TestTrait("Kind", "Fast"), new TestTrait("Area", "Cart")], test.Traits);
    }

    /// <summary>TESTEXP-123: the list shows the method's name, for a case with its arguments, or the name its author gave it.</summary>
    [Theory]
    [InlineData("Shop.Tests.CartTests.Takes", "Shop.Tests.CartTests.Takes(count: 1)", "Takes(count: 1)", "Shop.Tests", "CartTests", "Takes")]
    [InlineData("Shop.Tests.CartTests.Takes", "Takes a count", "Takes a count", "Shop.Tests", "CartTests", "Takes")]
    [InlineData("Shop.Tests.CartTests.Takes(System.Int32)", "Takes (1)", "Takes (1)", "Shop.Tests", "CartTests", "Takes")]
    [InlineData("Shop.Tests.Outer+Inner.Runs", "Shop.Tests.Outer+Inner.Runs", "Runs", "Shop.Tests", "Outer+Inner", "Runs")]
    [InlineData("CartTests.Takes", "", "Takes", null, "CartTests", "Takes")]
    [InlineData("Takes", "Takes", "Takes", null, null, null)]
    [InlineData("Takes", "", "Takes", null, null, null)]
    [InlineData(".Takes", ".Takes", ".Takes", null, null, null)]
    [InlineData("CartTests.", "CartTests.", "CartTests.", null, null, null)]
    public void Of_WhenTheNamesHaveAnyShape_ShouldTakeThemApartAtTheLastTwoPeriods(
        string fullyQualifiedName, string displayName, string name, string? namespaceName, string? className, string? methodName)
    {
        // Arrange
        TestCase testCase = new(fullyQualifiedName, Executor, Target.AssemblyPath) { DisplayName = displayName };

        // Act
        DiscoveredTest test = TestDescription.Of(Target, testCase);

        // Assert
        Assert.Equal((name, namespaceName, className, methodName), (test.Name, test.NamespaceName, test.ClassName, test.MethodName));
        Assert.Equal((fullyQualifiedName, 0), (test.FullyQualifiedName, test.Traits.Count));
    }

    /// <summary>TESTEXP-123: the line is not known exactly when the path is not.</summary>
    [Theory]
    [InlineData(null, 12)]
    [InlineData("", 12)]
    [InlineData("C:/Shop/Shop.Tests/CartTests.cs", 0)]
    [InlineData("C:/Shop/Shop.Tests/CartTests.cs", -1)]
    public void Of_WhenThePathOrTheLineIsNotKnown_ShouldLeaveOutBoth(string? path, int line)
    {
        // Arrange
        TestCase testCase = new("Shop.Tests.CartTests.Takes", Executor, Target.AssemblyPath) { CodeFilePath = path, LineNumber = line };

        // Act
        DiscoveredTest test = TestDescription.Of(Target, testCase);

        // Assert
        Assert.Equal((null, null), (test.SourcePath, test.SourceLine));
    }

    /// <summary>TESTEXP-123: an identifier names a test among all tests of the solution, and stays the same in later requests.</summary>
    [Fact]
    public void IdentifierOf_WhenTheProjectTheFrameworkOrTheTestDiffers_ShouldDiffer()
    {
        // Arrange
        Guid first = Guid.Parse("11111111-1111-1111-1111-111111111111");
        Guid second = Guid.Parse("22222222-2222-2222-2222-222222222222");

        // Act
        string identifier = TestDescription.IdentifierOf("C:/Shop/Shop.Tests.csproj", "net11.0", first);
        string[] others =
        [
            TestDescription.IdentifierOf("C:/Shop/Shop.More.csproj", "net11.0", first),
            TestDescription.IdentifierOf("C:/Shop/Shop.Tests.csproj", "net10.0", first),
            TestDescription.IdentifierOf("C:/Shop/Shop.Tests.csproj", "net11.0", second),
        ];

        // Assert
        Assert.Equal(identifier, TestDescription.IdentifierOf("C:/Shop/Shop.Tests.csproj", "net11.0", first));
        Assert.Equal(4, others.Append(identifier).Distinct().Count());
        Assert.Matches("^[0-9a-f]{32}$", identifier);
    }

    /// <summary>TESTEXP-125: how a test ended. What the test platform calls neither passed nor failed did not run.</summary>
    [Theory]
    [InlineData(PlatformOutcome.Passed, "passed", null)]
    [InlineData(PlatformOutcome.Failed, "failed", null)]
    [InlineData(PlatformOutcome.Skipped, "skipped", null)]
    [InlineData(PlatformOutcome.None, "skipped", null)]
    [InlineData(PlatformOutcome.NotFound, "skipped", "The test framework did not find this test when it was to run.")]
    public void Of_WhenATestEnded_ShouldSayHow(PlatformOutcome platformOutcome, string outcome, string? message)
    {
        // Arrange
        PlatformResult platformResult = new(new TestCase("Shop.Tests.CartTests.Takes", Executor, Target.AssemblyPath)) { Outcome = platformOutcome };

        // Act
        TestResult result = TestDescription.Of("one", platformResult);

        // Assert
        Assert.Equal(new TestResult("one", outcome, 0, message, null, null, false), result);
    }

    /// <summary>TESTEXP-125: the duration in microseconds, and the three texts unchanged. Only what the test wrote to its standard output counts as that.</summary>
    [Fact]
    public void Of_WhenAResultHasTextsAndADuration_ShouldPassThemOn()
    {
        // Arrange
        PlatformResult platformResult = new(new TestCase("Shop.Tests.CartTests.Takes", Executor, Target.AssemblyPath))
        {
            Outcome = PlatformOutcome.Failed,
            ErrorMessage = "Expected 5\r\nbut was 4 \u0001",
            ErrorStackTrace = "   at Shop.Tests.CartTests.Takes()",
            Duration = TimeSpan.FromMicroseconds(1_500),
        };
        platformResult.Messages.Add(new TestResultMessage(TestResultMessage.StandardOutCategory, "first\n"));
        platformResult.Messages.Add(new TestResultMessage(TestResultMessage.StandardErrorCategory, "not this\n"));
        platformResult.Messages.Add(new TestResultMessage(TestResultMessage.StandardOutCategory, "second\n"));

        // Act
        TestResult result = TestDescription.Of("one", platformResult);

        // Assert
        Assert.Equal(new TestResult("one", "failed", 1_500, "Expected 5\r\nbut was 4 \u0001", "   at Shop.Tests.CartTests.Takes()", "first\nsecond\n", false), result);
    }

    /// <summary>TESTEXP-125: a text longer than 262,144 characters is cut, the result says so, and no character is cut in two.</summary>
    [Theory]
    [InlineData(TestDescription.MaximumTextLength, "", TestDescription.MaximumTextLength, false)]
    [InlineData(TestDescription.MaximumTextLength, "b", TestDescription.MaximumTextLength, true)]
    [InlineData(TestDescription.MaximumTextLength - 1, "\U0001F600", TestDescription.MaximumTextLength - 1, true)]
    public void Of_WhenATextIsLong_ShouldCutItAndSaySo(int length, string end, int keptLength, bool isTextCut)
    {
        // Arrange
        string text = new string('a', length) + end;
        TestCase testCase = new("Shop.Tests.CartTests.Takes", Executor, Target.AssemblyPath);
        PlatformResult[] platformResults =
        [
            new(testCase) { ErrorMessage = text },
            new(testCase) { ErrorStackTrace = text },
            new(testCase) { Messages = { new TestResultMessage(TestResultMessage.StandardOutCategory, text) } },
        ];

        // Act
        TestResult[] results = [.. platformResults.Select(each => TestDescription.Of("one", each))];

        // Assert
        Assert.Equal(new int?[] { keptLength, keptLength, keptLength }, new[] { results[0].Message?.Length, results[1].StackTrace?.Length, results[2].StandardOutput?.Length });
        Assert.All(results, result => Assert.Equal(isTextCut, result.IsTextCut));
        Assert.StartsWith(results[0].Message!, text, StringComparison.Ordinal);
    }

    /// <summary>
    /// The edge case "A test that reports several results in one run" of specs/test/test-explorer.md: the worse of two
    /// outcomes, failed before skipped before passed, whichever of them came first.
    /// </summary>
    [Theory]
    [InlineData("passed", "passed", "passed")]
    [InlineData("passed", "skipped", "skipped")]
    [InlineData("skipped", "passed", "skipped")]
    [InlineData("skipped", "skipped", "skipped")]
    [InlineData("passed", "failed", "failed")]
    [InlineData("failed", "passed", "failed")]
    [InlineData("skipped", "failed", "failed")]
    [InlineData("failed", "skipped", "failed")]
    [InlineData("failed", "failed", "failed")]
    public void Combine_WhenTwoCasesEnded_ShouldSayTheWorseOfTheTwo(string earlier, string later, string outcome)
    {
        // Act
        TestResult result = TestDescription.Combine(new TestResult("one", earlier, 0, null, null, null, false), new TestResult("one", later, 0, null, null, null, false));

        // Assert
        Assert.Equal(new TestResult("one", outcome, 0, null, null, null, false), result);
    }

    /// <summary>
    /// The edge case "A test that reports several results in one run": the texts of two cases one after another, the
    /// messages and the stack traces each beginning on a line of its own and what the cases wrote with nothing between. A
    /// case without a text adds nothing.
    /// </summary>
    [Theory]
    [InlineData(null, null, null, null)]
    [InlineData("first", null, "first", "first")]
    [InlineData(null, "second", "second", "second")]
    [InlineData("first", "second", "first\nsecond", "firstsecond")]
    public void Combine_WhenACaseHasATextOrNone_ShouldPutTheTextsOneAfterAnother(string? earlier, string? later, string? lines, string? written)
    {
        // Act
        TestResult result = TestDescription.Combine(new TestResult("one", "failed", 0, earlier, earlier, earlier, false), new TestResult("one", "failed", 0, later, later, later, false));

        // Assert
        Assert.Equal(new TestResult("one", "failed", 0, lines, lines, written, false), result);
    }

    /// <summary>
    /// The edge case "A test that reports several results in one run": the sum of the durations, which stays at the largest
    /// number when no number holds it.
    /// </summary>
    [Theory]
    [InlineData(1_500ul, 250ul, 1_750ul)]
    [InlineData(ulong.MaxValue - 1, 1ul, ulong.MaxValue)]
    [InlineData(ulong.MaxValue - 1, 2ul, ulong.MaxValue)]
    [InlineData(ulong.MaxValue, ulong.MaxValue, ulong.MaxValue)]
    public void Combine_WhenTwoCasesRan_ShouldAddUpTheirDurationsUpToTheLargestNumber(ulong earlier, ulong later, ulong duration)
    {
        // Act
        TestResult result = TestDescription.Combine(new TestResult("one", "passed", earlier, null, null, null, false), new TestResult("one", "passed", later, null, null, null, false));

        // Assert
        Assert.Equal(new TestResult("one", "passed", duration, null, null, null, false), result);
    }

    /// <summary>
    /// TESTEXP-125 and the edge case "A test that reports several results in one run": texts that are longer than 262,144
    /// characters together are cut, the result says so, and no character is cut in two. A text that is as long as that
    /// already takes nothing more.
    /// </summary>
    [Theory]
    [InlineData(TestDescription.MaximumTextLength - 7, "second", TestDescription.MaximumTextLength, false)]
    [InlineData(TestDescription.MaximumTextLength - 6, "second", TestDescription.MaximumTextLength, true)]
    [InlineData(TestDescription.MaximumTextLength - 2, "\U0001F600", TestDescription.MaximumTextLength - 1, true)]
    [InlineData(TestDescription.MaximumTextLength, "second", TestDescription.MaximumTextLength, true)]
    public void Combine_WhenTheTextsAreLongTogether_ShouldCutThemAndSaySo(int earlierLength, string later, int keptLength, bool isTextCut)
    {
        // Arrange
        string earlier = new('a', earlierLength);
        string whole = earlier + "\n" + later;

        // Act
        TestResult[] results =
        [
            TestDescription.Combine(new TestResult("one", "failed", 0, earlier, null, null, false), new TestResult("one", "failed", 0, later, null, null, false)),
            TestDescription.Combine(new TestResult("one", "failed", 0, null, earlier, null, false), new TestResult("one", "failed", 0, null, later, null, false)),
        ];

        // Assert
        Assert.Equal(new int?[] { keptLength, keptLength }, new[] { results[0].Message?.Length, results[1].StackTrace?.Length });
        Assert.All(results, result => Assert.Equal(isTextCut, result.IsTextCut));
        Assert.StartsWith(results[0].Message!, whole, StringComparison.Ordinal);
        Assert.StartsWith(results[1].StackTrace!, whole, StringComparison.Ordinal);
    }

    /// <summary>TESTEXP-125: a result made of two says that a text was cut when a text of either was.</summary>
    [Theory]
    [InlineData(true, false)]
    [InlineData(false, true)]
    public void Combine_WhenATextOfOneCaseWasCut_ShouldStillSaySo(bool isEarlierCut, bool isLaterCut)
    {
        // Act
        TestResult result = TestDescription.Combine(new TestResult("one", "passed", 0, null, null, "a", isEarlierCut), new TestResult("one", "passed", 0, null, null, "b", isLaterCut));

        // Assert
        Assert.Equal(new TestResult("one", "passed", 0, null, null, "ab", true), result);
    }
}
