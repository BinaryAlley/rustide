using System.Xml.Linq;
using Microsoft.TestPlatform.VsTestConsole.TranslationLayer;
using Microsoft.VisualStudio.TestPlatform.ObjectModel;
using Microsoft.VisualStudio.TestPlatform.ObjectModel.Client;
using Microsoft.VisualStudio.TestPlatform.ObjectModel.Logging;
using Rustide.Host.Protocol;
using PlatformResult = Microsoft.VisualStudio.TestPlatform.ObjectModel.TestResult;

namespace Rustide.Host.Testing;

/// <summary>
/// The test platform of a .NET SDK, running as a program of its own that starts the test programs in turn. This class
/// only asks it to find and to run tests, and passes on what it answers. Calls wait until the platform is done;
/// <see cref="Cancel"/> may be called from another thread meanwhile.
/// </summary>
internal sealed class TestPlatform
{
    private readonly VsTestConsoleWrapper _console;
    private readonly string _settings;

    private TestPlatform(VsTestConsoleWrapper console, string settings)
    {
        _console = console;
        _settings = settings;
    }

    /// <summary>Receives a text of the test platform or of a test framework, with one of <see cref="TestOutputSeverity"/>.</summary>
    /// <param name="severity">The severity.</param>
    /// <param name="text">The text, unchanged.</param>
    public delegate void OutputHandler(string severity, string text);

    /// <summary>Receives progress of a run: the tests that are running, and the results that are new.</summary>
    /// <param name="activeTests">The tests that run at the moment.</param>
    /// <param name="results">The results since the call before.</param>
    public delegate void ProgressHandler(IEnumerable<TestCase> activeTests, IEnumerable<PlatformResult> results);

    /// <summary>Starts the test platform, with the first <c>dotnet</c> program on the path of this process.</summary>
    /// <param name="consolePath">The absolute path of the SDK's <c>vstest.console.dll</c>.</param>
    /// <param name="resultsFolder">Where the platform puts files that a run leaves behind, so that none land in the solution.</param>
    /// <returns>The running platform.</returns>
    public static TestPlatform Start(string consolePath, string resultsFolder)
    {
        VsTestConsoleWrapper console = new(consolePath, new ConsoleParameters());
        console.StartSession();
        // The elements are those that the public documentation of run settings files lists.
        XElement configuration = new("RunConfiguration", new XElement("ResultsDirectory", resultsFolder), new XElement("CollectSourceInformation", "true"));
        return new TestPlatform(console, new XElement("RunSettings", configuration).ToString(SaveOptions.DisableFormatting));
    }

    /// <summary>Finds the tests of one built file, without running them.</summary>
    /// <param name="assemblyPath">The absolute path of the built file.</param>
    /// <param name="onFound">Receives the tests, in batches.</param>
    /// <param name="onOutput">Receives what the platform and the test framework say.</param>
    /// <returns>Whether the platform looked through all of the file; <see langword="false"/> when it gave up or was cancelled.</returns>
    public bool Discover(string assemblyPath, Action<IEnumerable<TestCase>> onFound, OutputHandler onOutput)
    {
        DiscoveryHandler handler = new(onFound, onOutput);
        _console.DiscoverTests([assemblyPath], _settings, new TestPlatformOptions(), handler);
        return handler.IsComplete;
    }

    /// <summary>Runs tests of one built file.</summary>
    /// <param name="testCases">The tests, as <see cref="Discover"/> named them.</param>
    /// <param name="onProgress">Receives starts and results while the run goes on.</param>
    /// <param name="onOutput">Receives what the platform and the test framework say.</param>
    /// <param name="collection">What collectors add to the run. It gets what they say and the files that they leave.</param>
    /// <returns>Whether the run went to its end; <see langword="false"/> when the test program ended before or the run was cancelled.</returns>
    public bool Run(IEnumerable<TestCase> testCases, ProgressHandler onProgress, OutputHandler onOutput, TestCollection collection)
    {
        RunHandler handler = new(
            onProgress,
            (severity, text) =>
            {
                if (!collection.TakeOutput(severity, text))
                {
                    onOutput(severity, text);
                }
            },
            collection);
        _console.RunTests(testCases, collection.Begin(_settings), handler);
        return handler.IsComplete;
    }

    /// <summary>Asks the platform to stop what it is finding or running.</summary>
    public void Cancel()
    {
        _console.CancelDiscovery();
        _console.CancelTestRun();
    }

    /// <summary>Ends the platform's program.</summary>
    public void End() => _console.EndSession();

    private static void Pass(OutputHandler onOutput, TestMessageLevel level, string? message)
    {
        if (string.IsNullOrEmpty(message))
        {
            return;
        }
        string severity = level switch
        {
            TestMessageLevel.Error => TestOutputSeverity.Error,
            TestMessageLevel.Warning => TestOutputSeverity.Warning,
            _ => TestOutputSeverity.Information,
        };
        onOutput(severity, message);
    }

    private sealed class DiscoveryHandler(Action<IEnumerable<TestCase>> onFound, OutputHandler onOutput) : ITestDiscoveryEventsHandler2
    {
        public bool IsComplete { get; private set; }

        public void HandleDiscoveredTests(IEnumerable<TestCase>? discoveredTestCases)
        {
            if (discoveredTestCases is not null)
            {
                onFound(discoveredTestCases);
            }
        }

        public void HandleDiscoveryComplete(DiscoveryCompleteEventArgs? discoveryCompleteEventArgs, IEnumerable<TestCase>? lastChunk)
        {
            HandleDiscoveredTests(lastChunk);
            IsComplete = discoveryCompleteEventArgs is { IsAborted: false };
        }

        public void HandleLogMessage(TestMessageLevel level, string? message) => Pass(onOutput, level, message);

        public void HandleRawMessage(string? rawMessage)
        {
            // The same messages arrive taken apart.
        }
    }

    private sealed class RunHandler(ProgressHandler onProgress, OutputHandler onOutput, TestCollection collection) : ITestRunEventsHandler
    {
        public bool IsComplete { get; private set; }

        public void HandleTestRunStatsChange(TestRunChangedEventArgs? testRunChangedArgs)
        {
            if (testRunChangedArgs is not null)
            {
                onProgress(testRunChangedArgs.ActiveTests ?? [], testRunChangedArgs.NewTestResults ?? []);
            }
        }

        public void HandleTestRunComplete(
            TestRunCompleteEventArgs? testRunCompleteArgs,
            TestRunChangedEventArgs? lastChunkArgs,
            ICollection<AttachmentSet>? runContextAttachments,
            ICollection<string>? executorUris)
        {
            HandleTestRunStatsChange(lastChunkArgs);
            collection.TakeFiles(runContextAttachments ?? []);
            if (testRunCompleteArgs?.Error is { } error)
            {
                Pass(onOutput, TestMessageLevel.Error, error.Message);
            }
            IsComplete = testRunCompleteArgs is { IsAborted: false, IsCanceled: false };
        }

        public void HandleLogMessage(TestMessageLevel level, string? message) => Pass(onOutput, level, message);

        public void HandleRawMessage(string? rawMessage)
        {
            // The same messages arrive taken apart.
        }

        // Tests are not run under a debugger here, so the platform never asks for this.
        public int LaunchProcessWithDebuggerAttached(TestProcessStartInfo? testProcessStartInfo) => -1;
    }
}
