using Rustide.Host.Building;
using Rustide.Host.Protocol;

namespace Rustide.Host.Testing;

/// <summary>
/// One run of the host in its test mode: announces itself, takes one request to find tests or one to run them, and
/// returns once its input has ended. If that happens before the request is answered, the work is ended first, with every
/// program it started.
/// </summary>
/// <param name="input">The frontend's messages, one per line.</param>
/// <param name="output">Where messages to the frontend go.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
/// <param name="track">
/// Begins to keep together what this process starts, all of which is ended with the work; or <see langword="null"/> in a process that does other work too,
/// whose programs would be ended as well. Then those of the test platform end by themselves.
/// </param>
internal sealed class TestSession(TextReader input, MessageWriter output, TextWriter diagnostics, Func<StartedPrograms>? track = null)
{
    private readonly CancellationTokenSource _cancellation = new();
    private TestReporter? _reporter;
    private UseTestCollectorsNotification? _collectors;
    private Task _work = Task.CompletedTask;

    /// <summary>Sends the ready notification, handles every line of the input, and returns once the input and the work have ended.</summary>
    /// <returns>A task that ends with the session.</returns>
    public async Task RunAsync()
    {
        await MessageLoop.RunAsync(input, output, diagnostics, Handle).ConfigureAwait(false);
        // Nobody reads the output any more, so nothing may wait for it to be taken.
        _reporter?.Abandon();
        await _cancellation.CancelAsync().ConfigureAwait(false);
        await _work.ConfigureAwait(false);
    }

    private void Handle(IMessageToHost message)
    {
        switch (message)
        {
            case UseTestCollectorsNotification collectors when _reporter is null:
                _collectors = collectors;
                break;
            case DiscoverTestsRequest request when _reporter is null:
                _work = Start(request.RequestId, request.SolutionPath, request.Configuration, request.Platform, tests => tests.DiscoverAsync(request.ProjectPaths, _cancellation.Token));
                break;
            case RunTestsRequest request when _reporter is null:
                _work = Start(request.RequestId, request.SolutionPath, request.Configuration, request.Platform, tests => tests.RunAsync(request.Projects, CollectorsOf(request.RequestId), _cancellation.Token));
                break;
            case DiscoverTestsRequest or RunTestsRequest:
                diagnostics.WriteLine($"Ignored a second request: this process finds or runs tests once, for request {_reporter?.RequestId}.");
                break;
            case CancelRequestNotification cancellation when _reporter is not null && cancellation.RequestId == _reporter.RequestId:
                _cancellation.CancelAsync();
                break;
            case CancelRequestNotification cancellation:
                diagnostics.WriteLine($"Ignored the cancellation of request {cancellation.RequestId}: there is no such request.");
                break;
            default:
                diagnostics.WriteLine($"Ignored a {message.GetType().Name}: this process only finds and runs tests.");
                break;
        }
    }

    private IReadOnlyList<TestCollector> CollectorsOf(ulong requestId) => _collectors is { } announced && announced.RequestId == requestId ? announced.Collectors : [];

    private Task Start(ulong requestId, string solutionPath, string? configuration, string? platform, Func<SolutionTests, Task> answer)
    {
        TestReporter reporter = new(output, requestId);
        _reporter = reporter;
        return Task.Run(() => answer(new SolutionTests(solutionPath, configuration, platform, reporter, diagnostics, track)));
    }
}
