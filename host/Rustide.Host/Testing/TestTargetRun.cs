using Microsoft.VisualStudio.TestPlatform.ObjectModel;
using Rustide.Host.Protocol;
using PlatformOutcome = Microsoft.VisualStudio.TestPlatform.ObjectModel.TestOutcome;
using PlatformResult = Microsoft.VisualStudio.TestPlatform.ObjectModel.TestResult;
using TestOutcome = Rustide.Host.Protocol.TestOutcome;
using TestResult = Rustide.Host.Protocol.TestResult;

namespace Rustide.Host.Testing;

/// <summary>
/// The run of tests of one test target, as the frontend is told of it: which tests began, and how each of them ended.
/// The test platform calls <see cref="Progress"/> while the tests run, and <see cref="End"/> follows once when the
/// platform is done with them, unless the run was cancelled.
/// </summary>
/// <param name="reporter">Who tells the frontend.</param>
/// <param name="target">What the tests are of.</param>
/// <param name="cases">The tests that are to run, by identifier.</param>
internal sealed class TestTargetRun(TestReporter reporter, TestTarget target, IReadOnlyDictionary<string, TestCase> cases)
{
    private readonly Dictionary<Guid, string> _identifiers = cases.ToDictionary(test => test.Value.Id, test => test.Key);
    private readonly HashSet<string> _started = new(StringComparer.Ordinal);
    private readonly HashSet<string> _finished = new(StringComparer.Ordinal);

    /// <summary>Tells the frontend which tests began and which ended. What is said of a test that was not to run is left out.</summary>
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
            if (_finished.Add(identifier))
            {
                finishedNow.Add(TestDescription.Of(identifier, result));
            }
            else if (result.Outcome == PlatformOutcome.Failed)
            {
                // A test whose cases are only known when it runs reports each of them. The first one is the test's result.
                reporter.AddOutput(TestOutputSeverity.Error, $"{result.TestCase.DisplayName}: another case of this test failed: {result.ErrorMessage}");
            }
        }
        reporter.AddResults(startedNow, finishedNow);
    }

    /// <summary>Gives every test that has no result one that says so, so that each test has exactly one.</summary>
    public void End()
    {
        string[] unfinished = [.. cases.Keys.Where(identifier => !_finished.Contains(identifier))];
        if (unfinished.Length == 0)
        {
            return;
        }
        // A test framework that runs the tests in a program of its own may call the run complete although that program ended early.
        string count = unfinished.Length == 1 ? "1 test" : $"{unfinished.Length} tests";
        reporter.AddOutput(
            TestOutputSeverity.Error,
            $"{count} of {target.ProjectPath} ({target.TargetFramework}) got no result: the test program ended before, or the run was given up.");
        reporter.AddResults([], [.. unfinished.Select(identifier => new TestResult(identifier, TestOutcome.ProcessEnded, 0, null, null, null, false))]);
    }
}
