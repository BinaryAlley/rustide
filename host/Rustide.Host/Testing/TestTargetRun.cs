using Microsoft.VisualStudio.TestPlatform.ObjectModel;
using Rustide.Host.Protocol;
using PlatformResult = Microsoft.VisualStudio.TestPlatform.ObjectModel.TestResult;
using TestOutcome = Rustide.Host.Protocol.TestOutcome;
using TestResult = Rustide.Host.Protocol.TestResult;

namespace Rustide.Host.Testing;

/// <summary>
/// The run of tests of one test target, as the frontend is told of it: which tests began, and how each of them ended.
/// The test platform calls <see cref="Progress"/> while the tests run, and <see cref="End"/> follows once when the
/// platform is done with them, unless the run was cancelled.
/// <para>
/// Every test gets exactly one result. A test whose cases are known only while it runs reports a result for each
/// case, under the name of that case; its one result is made of all of them (<see cref="TestDescription.Combine"/>).
/// The test platform does not say when a test has reported its last case, so the frontend gets that result when the
/// run has ended, and until then the test counts as running. A result under the name of the test itself, or under
/// none, is the only one of its test and is passed on at once.
/// </para>
/// </summary>
/// <param name="reporter">Who tells the frontend.</param>
/// <param name="target">What the tests are of.</param>
/// <param name="cases">The tests that are to run, by identifier.</param>
internal sealed class TestTargetRun(TestReporter reporter, TestTarget target, IReadOnlyDictionary<string, TestCase> cases)
{
    private readonly Dictionary<Guid, string> _identifiers = cases.ToDictionary(test => test.Value.Id, test => test.Key);
    private readonly HashSet<string> _started = new(StringComparer.Ordinal);

    // The tests whose result the frontend has.
    private readonly HashSet<string> _reported = new(StringComparer.Ordinal);

    // The tests that reported cases, each with the one result of its cases so far, in the order in which they first did.
    private readonly OrderedDictionary<string, TestResult> _withCases = new(StringComparer.Ordinal);

    /// <summary>
    /// Tells the frontend which tests began and which ended. The result of a case is kept for <see cref="End"/>. What is
    /// said of a test that was not to run is left out.
    /// </summary>
    /// <param name="activeTests">The tests that run at the moment.</param>
    /// <param name="results">The results since the call before.</param>
    public void Progress(IEnumerable<TestCase> activeTests, IEnumerable<PlatformResult> results)
    {
        List<string> startedNow = [.. activeTests.Select(test => _identifiers.GetValueOrDefault(test.Id)).OfType<string>().Where(_started.Add)];
        List<TestResult> finishedNow = [];
        foreach (PlatformResult result in results)
        {
            if (!_identifiers.TryGetValue(result.TestCase.Id, out string? identifier))
            {
                continue;
            }
            TestResult described = TestDescription.Of(identifier, result);
            if (_withCases.TryGetValue(identifier, out TestResult? earlier))
            {
                _withCases[identifier] = TestDescription.Combine(earlier, described);
            }
            else if (_reported.Contains(identifier))
            {
                SayThatItEndedOnceMore(result.TestCase, described);
            }
            else if (NamesACase(result))
            {
                _withCases.Add(identifier, described);
            }
            else
            {
                _reported.Add(identifier);
                finishedNow.Add(described);
            }
        }
        reporter.AddResults(startedNow, finishedNow);
    }

    /// <summary>
    /// Gives every test that has none yet its result, so that each has exactly one: a test that reported cases the one
    /// made of them, and a test that reported nothing the one that says so.
    /// </summary>
    public void End()
    {
        string[] unfinished = [.. cases.Keys.Where(identifier => !_reported.Contains(identifier) && !_withCases.ContainsKey(identifier))];
        if (unfinished.Length > 0)
        {
            // A test framework that runs the tests in a program of its own may call the run complete although that program ended early.
            string count = unfinished.Length == 1 ? "1 test" : $"{unfinished.Length} tests";
            reporter.AddOutput(
                TestOutputSeverity.Error,
                $"{count} of {target.ProjectPath} ({target.TargetFramework}) got no result: the test program ended before, or the run was given up.");
        }
        reporter.AddResults([], [.. _withCases.Values, .. unfinished.Select(identifier => new TestResult(identifier, TestOutcome.ProcessEnded, 0, null, null, null, false))]);
    }

    // The test platform gives a result a name of its own for a test that is run with data (the public documentation of
    // TestResult.DisplayName), and test frameworks give every other result the name of its test, or none.
    private static bool NamesACase(PlatformResult result) =>
        !string.IsNullOrEmpty(result.DisplayName) && !string.Equals(result.DisplayName, result.TestCase.DisplayName, StringComparison.Ordinal);

    // The frontend has the result of the test and takes no second one, so one that is not better can only be said.
    private void SayThatItEndedOnceMore(TestCase test, TestResult described)
    {
        if (described.Outcome == TestOutcome.Passed)
        {
            return;
        }
        (string severity, string how) = described.Outcome == TestOutcome.Failed ? (TestOutputSeverity.Error, "failed") : (TestOutputSeverity.Warning, "was skipped");
        string message = described.Message is null ? "." : $": {described.Message}";
        reporter.AddOutput(severity, $"{test.DisplayName} ended once more after its result was reported, and that time it {how}{message}");
    }
}
