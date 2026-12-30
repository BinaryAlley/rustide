using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.CompilerServices;
using Microsoft.VisualStudio.TestPlatform.ObjectModel;
using Rustide.Host.Building;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Testing;

/// <summary>
/// Finds or runs the tests of one solution with the test platform of the .NET SDK that the solution's folder selects.
/// Nothing is built, restored or changed: a test project without a built file is named in the response instead. The test
/// platform and the test programs run in processes of their own, and all of them have ended when the response is sent.
/// </summary>
/// <param name="solutionPath">The absolute path of the solution file.</param>
/// <param name="configuration">The solution configuration whose built files are used, or <see langword="null"/> for the default.</param>
/// <param name="platform">The solution platform, or <see langword="null"/> for the default.</param>
/// <param name="reporter">Who tells the frontend.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
/// <param name="track">Begins to keep together what this process starts, as <see cref="TestSession"/> says.</param>
internal sealed class SolutionTests(
    string solutionPath,
    string? configuration,
    string? platform,
    TestReporter reporter,
    TextWriter diagnostics,
    Func<StartedPrograms>? track)
{
    // What has not ended so long after a cancellation is ended by force. The frontend waits two seconds for the response.
    private static readonly TimeSpan CancellationLimit = TimeSpan.FromSeconds(1);

    // How long the test platform's client gets to notice that its programs are gone. After that, the request is over without it.
    private static readonly TimeSpan ForcedEndLimit = TimeSpan.FromMilliseconds(500);

    private readonly Lock _stateLock = new();

    // Where the test platform puts files that a run leaves behind, so that none land in the solution.
    private readonly string _resultsFolder = Path.Combine(Path.GetTempPath(), $"rustide-test-results-{Guid.NewGuid():N}");

    private readonly List<string> _notBuiltProjectPaths = [];
    private TestPlatform? _testPlatform;
    private uint _testProjectCount;
    private uint _missingTestCount;

    /// <summary>Finds the tests and sends the response. No program that was started for it runs after that.</summary>
    /// <param name="projectPaths">The project files to look in, or <see langword="null"/> for every test project of the solution.</param>
    /// <param name="cancellationToken">Ends the search.</param>
    /// <returns>A task that ends once the response was sent.</returns>
    public async Task DiscoverAsync(IReadOnlyList<string>? projectPaths, CancellationToken cancellationToken)
    {
        Stopwatch watch = Stopwatch.StartNew();
        string outcome = await AnswerAsync(() => Discover(projectPaths, cancellationToken), cancellationToken).ConfigureAwait(false);
        lock (_stateLock)
        {
            reporter.Respond(new DiscoverTestsResponse(reporter.RequestId, outcome, _testProjectCount, [.. _notBuiltProjectPaths], (ulong)watch.ElapsedMilliseconds));
        }
    }

    /// <summary>Finds the tests of the chosen projects again, runs the chosen ones and sends the response. No program that was started for it runs after that.</summary>
    /// <param name="projects">What to run, or <see langword="null"/> for all tests of every test project of the solution.</param>
    /// <param name="collectors">The collectors that take part in the run.</param>
    /// <param name="cancellationToken">Ends the run.</param>
    /// <returns>A task that ends once the response was sent.</returns>
    public async Task RunAsync(IReadOnlyList<TestProjectSelection>? projects, IReadOnlyList<TestCollector> collectors, CancellationToken cancellationToken)
    {
        Stopwatch watch = Stopwatch.StartNew();
        string outcome = await AnswerAsync(() => Run(projects, collectors, cancellationToken), cancellationToken).ConfigureAwait(false);
        lock (_stateLock)
        {
            reporter.Respond(new RunTestsResponse(reporter.RequestId, outcome, _missingTestCount, [.. _notBuiltProjectPaths], (ulong)watch.ElapsedMilliseconds));
        }
    }

    // Finds the SDK, does the work on another thread and returns the outcome, one of TestRequestOutcome. The work returns whether it could be done at all.
    private async Task<string> AnswerAsync(Func<bool> work, CancellationToken cancellationToken)
    {
        try
        {
            StartedPrograms? programs = track?.Invoke();
            try
            {
                Task<bool> task = Task.Run(async () => await FindSdkAsync(cancellationToken).ConfigureAwait(false) && work(), CancellationToken.None);
                return await EndInTimeAsync(task, programs, cancellationToken).ConfigureAwait(false);
            }
            finally
            {
                // The test platform keeps its programs for a moment after it was told to end, and a test may have started one.
                End(programs);
                DeleteResultsFolder();
            }
        }
        catch (Exception exception)
        {
            diagnostics.WriteLine($"Finding or running tests ended unexpectedly: {exception}");
            reporter.AddOutput(TestOutputSeverity.Error, exception.Message);
            return TestRequestOutcome.Failed;
        }
    }

    // Waits for the work, but not for long once it was cancelled.
    private async Task<string> EndInTimeAsync(Task<bool> task, StartedPrograms? programs, CancellationToken cancellationToken)
    {
        try
        {
            bool isDone = await task.WaitAsync(cancellationToken).ConfigureAwait(false);
            // Cancelled work stops early and says that it is done.
            return cancellationToken.IsCancellationRequested ? TestRequestOutcome.Cancelled : isDone ? TestRequestOutcome.Completed : TestRequestOutcome.Failed;
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            reporter.Cancel();
            CancelTestPlatform();
            await Task.WhenAny(task, Task.Delay(CancellationLimit, CancellationToken.None)).ConfigureAwait(false);
            if (!task.IsCompleted)
            {
                diagnostics.WriteLine("The cancelled tests did not end by themselves, so their programs are ended by force.");
                End(programs);
                await Task.WhenAny(task, Task.Delay(ForcedEndLimit, CancellationToken.None)).ConfigureAwait(false);
            }
            // How work that was cancelled fails does not matter any more, but it must not go unseen.
            _ = task.ContinueWith(static ended => _ = ended.Exception, CancellationToken.None, TaskContinuationOptions.OnlyOnFaulted, TaskScheduler.Default);
            return TestRequestOutcome.Cancelled;
        }
    }

    private void End(StartedPrograms? programs)
    {
        try
        {
            programs?.EndAll();
        }
        catch (Win32Exception exception)
        {
            diagnostics.WriteLine($"Some test programs may still run: {exception.Message}");
        }
    }

    private void DeleteResultsFolder()
    {
        try
        {
            if (Directory.Exists(_resultsFolder))
            {
                Directory.Delete(_resultsFolder, recursive: true);
            }
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            diagnostics.WriteLine($"The folder {_resultsFolder} could not be deleted: {exception.Message}");
        }
    }

    private bool Discover(IReadOnlyList<string>? projectPaths, CancellationToken cancellationToken)
    {
        if (FindTargets(cancellationToken) is not { } targets)
        {
            return false;
        }
        HashSet<string>? wanted = projectPaths is null ? null : new(projectPaths.Select(Path.GetFullPath), ProjectPath.Comparer);
        List<TestTarget> built = Note([.. targets.Where(target => wanted is null || wanted.Contains(target.ProjectPath))]);
        if (built.Count == 0)
        {
            return true;
        }
        if (StartTestPlatform() is not { } testPlatform)
        {
            return false;
        }
        foreach (TestTarget target in built.TakeWhile(_ => !cancellationToken.IsCancellationRequested))
        {
            FindTestsOf(testPlatform, target, cancellationToken);
        }
        testPlatform.End();
        return true;
    }

    private bool Run(IReadOnlyList<TestProjectSelection>? selections, IReadOnlyList<TestCollector> collectors, CancellationToken cancellationToken)
    {
        if (FindTargets(cancellationToken) is not { } targets)
        {
            return false;
        }
        Dictionary<TestTarget, HashSet<string>?> chosen = Choose(targets, selections);
        List<TestTarget> built = Note([.. targets.Where(chosen.ContainsKey)]);
        List<(TestTarget Target, Dictionary<string, TestCase> Cases)> runs = [];
        HashSet<string> found = [];
        TestPlatform? testPlatform = null;
        if (built.Count > 0)
        {
            testPlatform = StartTestPlatform();
            if (testPlatform is null)
            {
                return false;
            }
            foreach (TestTarget target in built.TakeWhile(_ => !cancellationToken.IsCancellationRequested))
            {
                Dictionary<string, TestCase> tests = FindTestsOf(testPlatform, target, cancellationToken);
                found.UnionWith(tests.Keys);
                Dictionary<string, TestCase> cases = chosen[target] is { } identifiers ? tests.Where(test => identifiers.Contains(test.Key)).ToDictionary() : tests;
                if (cases.Count > 0)
                {
                    runs.Add((target, cases));
                }
            }
        }
        lock (_stateLock)
        {
            // An identifier that names no test any more is not an error: it is counted.
            _missingTestCount = (uint)(selections ?? []).SelectMany(selection => selection.TestIdentifiers ?? []).Distinct(StringComparer.Ordinal).Count(identifier => !found.Contains(identifier));
        }
        if (!cancellationToken.IsCancellationRequested)
        {
            reporter.StartRun((uint)runs.Sum(run => run.Cases.Count));
            int number = 0;
            foreach ((TestTarget target, Dictionary<string, TestCase> cases) in runs.TakeWhile(_ => !cancellationToken.IsCancellationRequested))
            {
                RunTestsOf(testPlatform, target, cases, new TestCollection(collectors, target, number), cancellationToken);
                number++;
            }
        }
        testPlatform?.End();
        return true;
    }

    // Returns what to run of each target: its chosen identifiers, or null for all of its tests.
    private Dictionary<TestTarget, HashSet<string>?> Choose(IReadOnlyList<TestTarget> targets, IReadOnlyList<TestProjectSelection>? selections)
    {
        if (selections is null)
        {
            return targets.ToDictionary(target => target, _ => (HashSet<string>?)null);
        }
        Dictionary<TestTarget, HashSet<string>?> chosen = [];
        foreach (TestProjectSelection selection in selections)
        {
            string path = Path.GetFullPath(selection.ProjectPath);
            TestTarget[] own =
            [
                .. targets.Where(target => ProjectPath.Comparer.Equals(target.ProjectPath, path)
                    && (selection.TargetFramework is null || string.Equals(target.TargetFramework, selection.TargetFramework, StringComparison.OrdinalIgnoreCase))),
            ];
            if (own.Length == 0)
            {
                string framework = selection.TargetFramework is null ? "" : $" for {selection.TargetFramework}";
                reporter.AddOutput(TestOutputSeverity.Warning, $"{selection.ProjectPath} is not a test project of the solution{framework}, so none of its tests were run.");
            }
            foreach (TestTarget target in own)
            {
                if (selection.TestIdentifiers is null)
                {
                    chosen[target] = null;
                }
                else if (chosen.TryGetValue(target, out HashSet<string>? identifiers))
                {
                    identifiers?.UnionWith(selection.TestIdentifiers);
                }
                else
                {
                    chosen[target] = new(selection.TestIdentifiers, StringComparer.Ordinal);
                }
            }
        }
        return chosen;
    }

    // Counts the projects, names those without a built file, and returns the targets whose tests can be found.
    private List<TestTarget> Note(IReadOnlyList<TestTarget> chosen)
    {
        string[] notBuilt = [.. chosen.Where(target => !target.IsBuilt).Select(target => target.ProjectPath).Distinct(ProjectPath.Comparer)];
        lock (_stateLock)
        {
            _testProjectCount = (uint)chosen.Select(target => target.ProjectPath).Distinct(ProjectPath.Comparer).Count();
            _notBuiltProjectPaths.AddRange(notBuilt);
        }
        foreach (string path in notBuilt)
        {
            reporter.AddOutput(TestOutputSeverity.Information, $"{path} has not been built in this configuration, so its tests cannot be found.");
        }
        return [.. chosen.Where(target => target.IsBuilt)];
    }

    private async Task<bool> FindSdkAsync(CancellationToken cancellationToken)
    {
        string solutionFolder = Path.GetDirectoryName(solutionPath) ?? solutionPath;
        if (await MSBuildRegistration.TryRegisterAsync(solutionFolder, diagnostics, cancellationToken).ConfigureAwait(false))
        {
            return true;
        }
        reporter.AddOutput(TestOutputSeverity.Error, RequestedSdk.DescribeMissing(solutionFolder));
        return false;
    }

    // Reaches MSBuild's types, so it must not be compiled before MSBuild is registered.
    [MethodImpl(MethodImplOptions.NoInlining)]
    private IReadOnlyList<TestTarget>? FindTargets(CancellationToken cancellationToken)
    {
        if (TestTargets.TryFind(solutionPath, configuration, platform, cancellationToken, out IReadOnlyList<TestTarget>? targets, out string? failure))
        {
            return targets;
        }
        reporter.AddOutput(TestOutputSeverity.Error, failure);
        return null;
    }

    private TestPlatform? StartTestPlatform()
    {
        string? sdkFolder = MSBuildRegistration.SdkFolder;
        string consolePath = Path.Combine(sdkFolder ?? "", "vstest.console.dll");
        if (sdkFolder is null || !File.Exists(consolePath))
        {
            reporter.AddOutput(TestOutputSeverity.Error, $"The .NET SDK in {sdkFolder} has no test platform, so tests can neither be found nor run.");
            return null;
        }
        PutDotnetFirstOnThePath(sdkFolder);
        TestPlatform testPlatform = TestPlatform.Start(consolePath, _resultsFolder);
        lock (_stateLock)
        {
            _testPlatform = testPlatform;
        }
        return testPlatform;
    }

    private void CancelTestPlatform()
    {
        TestPlatform? testPlatform;
        lock (_stateLock)
        {
            testPlatform = _testPlatform;
        }
        try
        {
            testPlatform?.Cancel();
        }
        catch (Exception exception)
        {
            // Its program may be gone already. What is left is ended by force.
            diagnostics.WriteLine($"The test platform could not be asked to stop: {exception.Message}");
        }
    }

    // The test platform's client runs the platform with the first dotnet program on the path. An SDK lies in the folder
    // sdk/<version> beside the program that runs it, and that one is to run the SDK's test platform too. This process only
    // finds and runs tests, so nothing else reads its path.
    private static void PutDotnetFirstOnThePath(string sdkFolder)
    {
        string dotnetFolder = Path.GetFullPath(Path.Combine(sdkFolder, "..", ".."));
        if (File.Exists(Path.Combine(dotnetFolder, OperatingSystem.IsWindows() ? "dotnet.exe" : "dotnet")))
        {
            Environment.SetEnvironmentVariable("PATH", dotnetFolder + Path.PathSeparator + Environment.GetEnvironmentVariable("PATH"));
        }
    }

    // Names the tests of a target to the frontend and returns them by identifier.
    private Dictionary<string, TestCase> FindTestsOf(TestPlatform testPlatform, TestTarget target, CancellationToken cancellationToken)
    {
        Dictionary<string, TestCase> tests = new(StringComparer.Ordinal);
        if (target.RunsItsTestsOnlyItself)
        {
            // The test platform would give up on it. It is named, never shown as a project without tests.
            reporter.AddOutput(TestOutputSeverity.Warning, NotSupported(target));
            return tests;
        }
        bool isComplete = testPlatform.Discover(
            target.AssemblyPath,
            testCases =>
            {
                List<DiscoveredTest> batch = [];
                foreach (TestCase testCase in testCases)
                {
                    DiscoveredTest test = TestDescription.Of(target, testCase);
                    tests[test.Identifier] = testCase;
                    batch.Add(test);
                }
                reporter.AddDiscovered(target, batch, isLast: false);
            },
            reporter.AddOutput);
        if (cancellationToken.IsCancellationRequested)
        {
            return tests;
        }
        if (!isComplete)
        {
            // Without the last notification the frontend keeps the tests it knew: nobody knows whether they are gone.
            reporter.AddOutput(TestOutputSeverity.Error, $"The test platform gave up looking for the tests of {target.ProjectPath} ({target.TargetFramework}), so some may be missing.");
            return tests;
        }
        reporter.AddDiscovered(target, [], isLast: true);
        if (tests.Count == 0 && target.IsTestingPlatformApplication)
        {
            reporter.AddOutput(TestOutputSeverity.Warning, NotSupported(target));
        }
        return tests;
    }

    private static string NotSupported(TestTarget target) =>
        $"{target.ProjectPath} ({target.TargetFramework}) runs its tests with Microsoft.Testing.Platform only, which is not supported yet, so its tests are not shown.";

    // Runs tests of one target. Unless the run is cancelled, each of them has exactly one result afterwards.
    private void RunTestsOf(TestPlatform? testPlatform, TestTarget target, Dictionary<string, TestCase> cases, TestCollection collection, CancellationToken cancellationToken)
    {
        if (testPlatform is null)
        {
            return;
        }
        TestTargetRun run = new(reporter, target, cases);
        testPlatform.Run(cases.Values, run.Progress, reporter.AddOutput, collection);
        IReadOnlyList<TestsCollectedNotification> collected = collection.End(reporter.RequestId);
        // A cancelled run sends no further result, not even for a test whose cases were reported so far: more of them might have followed.
        if (!cancellationToken.IsCancellationRequested)
        {
            run.End();
            foreach (TestsCollectedNotification left in collected)
            {
                reporter.AddCollected(left);
            }
        }
    }
}
