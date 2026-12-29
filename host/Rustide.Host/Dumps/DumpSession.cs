using Rustide.Host.Protocol;

namespace Rustide.Host.Dumps;

/// <summary>
/// One run of the host in its mode for dumps (MEMPROF-113): announces itself, reads one dump, and returns once its input has ended. If that happens before the
/// dump is read, the work is ended first, and then there is no answer.
/// </summary>
/// <param name="input">The frontend's messages, one per line.</param>
/// <param name="output">Where messages to the frontend go.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error. Nothing that a dump holds goes there.</param>
internal sealed class DumpSession(TextReader input, MessageWriter output, TextWriter diagnostics)
{
    private readonly CancellationTokenSource _cancellation = new();
    private ulong? _requestId;
    private volatile bool _isAbandoned;
    private Task _work = Task.CompletedTask;

    /// <summary>Sends the ready notification, handles every line of the input, and returns once the input and the work have ended.</summary>
    /// <returns>A task that ends with the session.</returns>
    public async Task RunAsync()
    {
        await MessageLoop.RunAsync(input, output, diagnostics, Handle).ConfigureAwait(false);
        _isAbandoned = true;
        await _cancellation.CancelAsync().ConfigureAwait(false);
        await _work.ConfigureAwait(false);
    }

    private void Handle(IMessageToHost message)
    {
        switch (message)
        {
            case ReadDumpRequest request when _requestId is null:
                _requestId = request.RequestId;
                _work = Task.Run(() => Answer(request));
                break;
            case ReadDumpRequest:
                diagnostics.WriteLine($"Ignored a second request: this process reads one dump, for request {_requestId}.");
                break;
            case CancelRequestNotification cancellation when cancellation.RequestId == _requestId:
                _cancellation.CancelAsync();
                break;
            case CancelRequestNotification cancellation:
                diagnostics.WriteLine($"Ignored the cancellation of request {cancellation.RequestId}: there is no such request.");
                break;
            default:
                diagnostics.WriteLine($"Ignored a {message.GetType().Name}: this process only reads a dump.");
                break;
        }
    }

    private void Answer(ReadDumpRequest request)
    {
        try
        {
            ReadDumpOutcome outcome = new DumpWork(request, output, diagnostics).Read(_cancellation.Token);
            if (!_isAbandoned)
            {
                output.Write(new ReadDumpResponse(request.RequestId, outcome));
            }
        }
        catch (IOException exception)
        {
            // Only writing to the frontend can fail here, and then there is nobody left to tell.
            diagnostics.WriteLine($"The frontend does not read any more: {exception.GetType().Name}");
        }
    }
}
