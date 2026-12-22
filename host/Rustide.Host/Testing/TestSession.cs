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
internal sealed class TestSession(TextReader input, MessageWriter output, TextWriter diagnostics)
{
    private readonly CancellationTokenSource _cancellation = new();
    private TestReporter? _reporter;
    private Task _work = Task.CompletedTask;

    /// <summary>Sends the ready notification, handles every line of the input, and returns once the input and the work have ended.</summary>
    /// <returns>A task that ends with the session.</returns>
    public async Task RunAsync()
    {
        output.Write(new HostReadyNotification(ProtocolVersion.Current));
        while (await input.ReadLineAsync().ConfigureAwait(false) is { } line)
        {
            HandleLine(line);
        }
        // Nobody reads the output any more, so nothing may wait for it to be taken.
        _reporter?.Abandon();
        await _cancellation.CancelAsync().ConfigureAwait(false);
        await _work.ConfigureAwait(false);
    }

    private void HandleLine(string line)
    {
        IMessageToHost message;
        try
        {
            message = MessageCodec.DecodeMessageToHost(line);
        }
        catch (InvalidMessageException exception)
        {
            diagnostics.WriteLine($"Ignored a line from the frontend: {exception.Message}");
            return;
        }
        switch (message)
        {
            case DiscoverTestsRequest request when _reporter is null:
                _work = Start(request.RequestId, request.SolutionPath, request.Configuration, request.Platform, tests => tests.DiscoverAsync(request.ProjectPaths, _cancellation.Token));
                break;
            case RunTestsRequest request when _reporter is null:
                _work = Start(request.RequestId, request.SolutionPath, request.Configuration, request.Platform, tests => tests.RunAsync(request.Projects, _cancellation.Token));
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

    private Task Start(ulong requestId, string solutionPath, string? configuration, string? platform, Func<SolutionTests, Task> answer)
    {
        TestReporter reporter = new(output, requestId);
        _reporter = reporter;
        return Task.Run(() => answer(new SolutionTests(solutionPath, configuration, platform, reporter, diagnostics)));
    }
}
