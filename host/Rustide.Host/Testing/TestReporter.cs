using Rustide.Host.Protocol;

namespace Rustide.Host.Testing;

/// <summary>
/// Tells the frontend what finding and running tests yield, from any thread. Once the request is cancelled no further
/// result is sent, and once nobody reads the output any more nothing is.
/// </summary>
/// <param name="output">Where messages to the frontend go.</param>
/// <param name="requestId">The request all of it belongs to.</param>
internal sealed class TestReporter(MessageWriter output, ulong requestId)
{
    /// <summary>The largest number of results in one notification.</summary>
    public const int MaximumBatchSize = 1_000;

    private readonly Lock _stateLock = new();
    private bool _isCancelled;
    private bool _isAbandoned;

    /// <summary>The request all of it belongs to.</summary>
    public ulong RequestId => requestId;

    /// <summary>Sends a text of our own or of the test platform for the "Tests" output.</summary>
    /// <param name="severity">One of <see cref="TestOutputSeverity"/>.</param>
    /// <param name="text">The text, unchanged.</param>
    public void AddOutput(string severity, string text) => Write(new TestOutputNotification(requestId, [new TestOutput(severity, text)]));

    /// <summary>Names tests that were found in <paramref name="target"/>.</summary>
    /// <param name="target">The project and target framework.</param>
    /// <param name="tests">The tests; may be none.</param>
    /// <param name="isLast">Whether the target has no tests but those named for it so far.</param>
    public void AddDiscovered(TestTarget target, IReadOnlyList<DiscoveredTest> tests, bool isLast) =>
        Write(new TestsDiscoveredNotification(requestId, target.ProjectPath, target.TargetFramework, tests, isLast));

    /// <summary>Says that the run begins.</summary>
    /// <param name="testCount">The number of tests that will run.</param>
    public void StartRun(uint testCount) => Write(new TestRunStartedNotification(requestId, testCount));

    /// <summary>Sends starts and results, in notifications of at most <see cref="MaximumBatchSize"/> results. Nothing is sent after <see cref="Cancel"/>.</summary>
    /// <param name="startedTestIdentifiers">The tests that began to run.</param>
    /// <param name="results">The tests that ended.</param>
    public void AddResults(IReadOnlyList<string> startedTestIdentifiers, IReadOnlyList<TestResult> results)
    {
        if (startedTestIdentifiers.Count == 0 && results.Count == 0)
        {
            return;
        }
        lock (_stateLock)
        {
            if (_isCancelled)
            {
                return;
            }
        }
        IReadOnlyList<string> started = startedTestIdentifiers;
        for (int start = 0; start == 0 || start < results.Count; start += MaximumBatchSize)
        {
            Write(new TestResultsNotification(requestId, started, [.. results.Skip(start).Take(MaximumBatchSize)]));
            started = [];
        }
    }

    /// <summary>Says what a collector left.</summary>
    /// <param name="collected">What it left, for this request.</param>
    public void AddCollected(TestsCollectedNotification collected) => Write(collected);

    /// <summary>Stops the results: the request was cancelled.</summary>
    public void Cancel()
    {
        lock (_stateLock)
        {
            _isCancelled = true;
        }
    }

    /// <summary>Stops everything: nobody reads the output any more, so nothing may wait for it to be taken.</summary>
    public void Abandon()
    {
        lock (_stateLock)
        {
            _isAbandoned = true;
        }
    }

    /// <summary>Sends the response, which ends the request.</summary>
    /// <param name="response">The response.</param>
    public void Respond(IMessageFromHost response) => Write(response);

    private void Write(IMessageFromHost message)
    {
        lock (_stateLock)
        {
            if (_isAbandoned)
            {
                return;
            }
        }
        try
        {
            output.Write(message);
        }
        catch (Exception exception) when (exception is IOException or ObjectDisposedException)
        {
            // The frontend has closed its end.
            Abandon();
        }
    }
}
