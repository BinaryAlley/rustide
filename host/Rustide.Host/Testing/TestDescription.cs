using System.Security.Cryptography;
using System.Text;
using Microsoft.VisualStudio.TestPlatform.ObjectModel;
using Rustide.Host.Protocol;
using PlatformOutcome = Microsoft.VisualStudio.TestPlatform.ObjectModel.TestOutcome;
using PlatformResult = Microsoft.VisualStudio.TestPlatform.ObjectModel.TestResult;
using TestOutcome = Rustide.Host.Protocol.TestOutcome;
using TestResult = Rustide.Host.Protocol.TestResult;

namespace Rustide.Host.Testing;

/// <summary>Says what the test platform found and measured in the words of the protocol.</summary>
internal static class TestDescription
{
    /// <summary>The length, in characters, after which a text of a result is cut.</summary>
    public const int MaximumTextLength = 262_144;

    /// <summary>
    /// Returns the name of a test among all tests of a solution. It is the same in every request while the project, the
    /// target framework and the name that the test framework gave the test stay the same.
    /// </summary>
    /// <param name="projectPath">The absolute path of the test's project file.</param>
    /// <param name="targetFramework">The target framework the test was found for.</param>
    /// <param name="platformIdentifier">The test framework's own name for the test, which only tells the tests of one built file apart.</param>
    /// <returns>32 hexadecimal digits.</returns>
    public static string IdentifierOf(string projectPath, string targetFramework, Guid platformIdentifier)
    {
        byte[] hash = SHA256.HashData(Encoding.UTF8.GetBytes($"{projectPath}\n{targetFramework}\n{platformIdentifier:N}"));
        return Convert.ToHexStringLower(hash.AsSpan(0, 16));
    }

    /// <summary>Describes a test that was found.</summary>
    /// <param name="target">What the test was found in.</param>
    /// <param name="testCase">The test as the test platform names it.</param>
    /// <returns>The test for the frontend.</returns>
    public static DiscoveredTest Of(TestTarget target, TestCase testCase)
    {
        (string? namespaceName, string? className, string? methodName) = SplitName(testCase.FullyQualifiedName);
        bool hasSource = !string.IsNullOrEmpty(testCase.CodeFilePath) && testCase.LineNumber > 0;
        return new DiscoveredTest(
            IdentifierOf(target.ProjectPath, target.TargetFramework, testCase.Id),
            testCase.FullyQualifiedName,
            ShownName(testCase.DisplayName, testCase.FullyQualifiedName, methodName),
            namespaceName,
            className,
            methodName,
            hasSource ? testCase.CodeFilePath : null,
            hasSource ? (uint)testCase.LineNumber : null,
            [.. testCase.Traits.Select(trait => new TestTrait(trait.Name, trait.Value))]);
    }

    /// <summary>Describes how a test ended. The three texts are cut after <see cref="MaximumTextLength"/> characters.</summary>
    /// <param name="identifier">The test, as <see cref="IdentifierOf"/> names it.</param>
    /// <param name="result">The result as the test platform reports it.</param>
    /// <returns>The result for the frontend.</returns>
    public static TestResult Of(string identifier, PlatformResult result)
    {
        bool isTextCut = false;
        string? message = Cut(result.ErrorMessage, ref isTextCut);
        string? stackTrace = Cut(result.ErrorStackTrace, ref isTextCut);
        string? standardOutput = Cut(
            string.Concat(result.Messages.Where(each => each.Category == TestResultMessage.StandardOutCategory).Select(each => each.Text)), ref isTextCut);
        string outcome = result.Outcome switch
        {
            PlatformOutcome.Passed => TestOutcome.Passed,
            PlatformOutcome.Failed => TestOutcome.Failed,
            _ => TestOutcome.Skipped,
        };
        if (result.Outcome == PlatformOutcome.NotFound)
        {
            message ??= "The test framework did not find this test when it was to run.";
        }
        return new TestResult(identifier, outcome, (ulong)Math.Max(0, result.Duration.Ticks / TimeSpan.TicksPerMicrosecond), message, stackTrace, standardOutput, isTextCut);
    }

    /// <summary>
    /// Makes one result out of two that the same test reported in one run, as a test does whose cases are known only
    /// while it runs: the worse of the two outcomes, failed before skipped before passed; the sum of the durations; the
    /// messages one after another, each beginning on a line of its own, and the stack traces likewise; and what the two
    /// wrote, one after another with nothing between. Each of the three texts is cut after
    /// <see cref="MaximumTextLength"/> characters.
    /// </summary>
    /// <param name="earlier">The result so far, as <see cref="Of(string, PlatformResult)"/> or this method made it.</param>
    /// <param name="later">The result that the test reported after it.</param>
    /// <returns>The one result of both, for the test of <paramref name="earlier"/>.</returns>
    public static TestResult Combine(TestResult earlier, TestResult later)
    {
        bool isTextCut = earlier.IsTextCut || later.IsTextCut;
        string? message = Join(earlier.Message, "\n", later.Message, ref isTextCut);
        string? stackTrace = Join(earlier.StackTrace, "\n", later.StackTrace, ref isTextCut);
        string? standardOutput = Join(earlier.StandardOutput, "", later.StandardOutput, ref isTextCut);
        bool isLaterWorse = later.Outcome == TestOutcome.Failed || (later.Outcome == TestOutcome.Skipped && earlier.Outcome == TestOutcome.Passed);
        // A sum that no number holds stays at the largest one.
        ulong duration = later.DurationMicroseconds > ulong.MaxValue - earlier.DurationMicroseconds ? ulong.MaxValue : earlier.DurationMicroseconds + later.DurationMicroseconds;
        return new TestResult(earlier.TestIdentifier, isLaterWorse ? later.Outcome : earlier.Outcome, duration, message, stackTrace, standardOutput, isTextCut);
    }

    /// <summary>
    /// Takes a fully qualified name apart at its last two periods, leaving out the arguments of a case.
    /// </summary>
    /// <param name="fullyQualifiedName">A name such as <c>Shop.Tests.CartTests.Adds_the_price</c>.</param>
    /// <returns>The namespace, the class and the method; each is <see langword="null"/> when the name does not have it.</returns>
    public static (string? NamespaceName, string? ClassName, string? MethodName) SplitName(string fullyQualifiedName)
    {
        int argumentsStart = fullyQualifiedName.IndexOf('(', StringComparison.Ordinal);
        string name = argumentsStart < 0 ? fullyQualifiedName : fullyQualifiedName[..argumentsStart];
        int methodStart = name.LastIndexOf('.');
        if (methodStart <= 0 || methodStart == name.Length - 1)
        {
            return (null, null, null);
        }
        string typeName = name[..methodStart];
        int classStart = typeName.LastIndexOf('.');
        return classStart <= 0 || classStart == typeName.Length - 1
            ? (null, typeName, name[(methodStart + 1)..])
            : (typeName[..classStart], typeName[(classStart + 1)..], name[(methodStart + 1)..]);
    }

    // What the list shows: the name the author or the test framework gave the test, without the namespace and the class
    // that some frameworks put in front of it, since the list shows those as groups.
    private static string ShownName(string? displayName, string fullyQualifiedName, string? methodName)
    {
        if (string.IsNullOrEmpty(displayName))
        {
            return methodName ?? fullyQualifiedName;
        }
        if (methodName is null)
        {
            return displayName;
        }
        int argumentsStart = fullyQualifiedName.IndexOf('(', StringComparison.Ordinal);
        int methodStart = (argumentsStart < 0 ? fullyQualifiedName : fullyQualifiedName[..argumentsStart]).LastIndexOf('.') + 1;
        if (displayName.Length > methodStart && displayName.AsSpan().StartsWith(fullyQualifiedName.AsSpan(0, methodStart), StringComparison.Ordinal))
        {
            return displayName[methodStart..];
        }
        return displayName;
    }

    // Puts the second text after the first, with the separator between them, and cuts what is too long together.
    private static string? Join(string? first, string separator, string? second, ref bool isCut)
    {
        if (first is null || second is null)
        {
            return first ?? second;
        }
        if (first.Length >= MaximumTextLength)
        {
            // Nothing more fits, however many cases follow.
            isCut = true;
            return first;
        }
        return Cut(string.Concat(first, separator, second), ref isCut);
    }

    // Returns null for a text that is not there. A cut never falls between the two halves of one character.
    private static string? Cut(string? text, ref bool isCut)
    {
        if (string.IsNullOrEmpty(text))
        {
            return null;
        }
        if (text.Length <= MaximumTextLength)
        {
            return text;
        }
        isCut = true;
        return text[..(char.IsHighSurrogate(text[MaximumTextLength - 1]) ? MaximumTextLength - 1 : MaximumTextLength)];
    }
}
