using Rustide.Host.Protocol;

namespace Rustide.Host.Building;

/// <summary>
/// One run of the host in its build mode: announces itself, takes one request to build a solution, and returns once its
/// input has ended. If that happens during the build, the build is ended first, with every program it started.
/// </summary>
/// <param name="input">The frontend's messages, one per line.</param>
/// <param name="output">Where messages to the frontend go.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
internal sealed class BuildSession(TextReader input, MessageWriter output, TextWriter diagnostics)
{
    private readonly CancellationTokenSource _cancellation = new();
    private ulong _requestId;
    private BuildMessageSender? _sender;
    private Task _build = Task.CompletedTask;

    /// <summary>Sends the ready notification, handles every line of the input, and returns once the input and the build have ended.</summary>
    /// <returns>A task that ends with the session.</returns>
    public async Task RunAsync()
    {
        output.Write(new HostReadyNotification(ProtocolVersion.Current));
        while (await input.ReadLineAsync().ConfigureAwait(false) is { } line)
        {
            HandleLine(line);
        }
        // Nobody reads the output any more, so nothing may wait for it to be taken.
        _sender?.Abandon();
        await _cancellation.CancelAsync().ConfigureAwait(false);
        await _build.ConfigureAwait(false);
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
            case BuildSolutionRequest request when _sender is null:
                Start(request);
                break;
            case BuildSolutionRequest request:
                diagnostics.WriteLine($"Ignored request {request.RequestId}: this process builds once, for request {_requestId}.");
                break;
            case CancelRequestNotification cancellation when _sender is not null && cancellation.RequestId == _requestId:
                // The sender goes first, so that a build that waits for its output to be taken sees the cancellation.
                _sender.StopHoldingBack();
                _cancellation.CancelAsync();
                break;
            case CancelRequestNotification cancellation:
                diagnostics.WriteLine($"Ignored the cancellation of request {cancellation.RequestId}: there is no such request.");
                break;
            case BuildOutputTakenNotification taken when _sender is not null && taken.RequestId == _requestId:
                _sender.Take(taken.BatchCount);
                break;
            case BuildOutputTakenNotification taken:
                diagnostics.WriteLine($"Ignored that output of request {taken.RequestId} was taken: there is no such request.");
                break;
            default:
                diagnostics.WriteLine($"Ignored a {message.GetType().Name}: this process only builds.");
                break;
        }
    }

    private void Start(BuildSolutionRequest request)
    {
        _requestId = request.RequestId;
        BuildMessageSender sender = new(output, request.RequestId, request.MaximumPendingBatchCount);
        _sender = sender;
        _build = Task.Run(() => new SolutionBuild(request, new BuildReporter(request.RequestId, sender), diagnostics).RunAsync(_cancellation.Token));
    }
}
