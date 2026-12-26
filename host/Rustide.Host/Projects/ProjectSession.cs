using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>
/// One run of the host in its mode for projects (NEWPROJ-080): announces itself, takes one request to list the kinds of
/// projects or one to create a project, and returns once its input has ended. If that happens before the request is
/// answered, the work is ended first, and then there is no answer.
/// </summary>
/// <param name="input">The frontend's messages, one per line.</param>
/// <param name="output">Where messages to the frontend go.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
internal sealed class ProjectSession(TextReader input, MessageWriter output, TextWriter diagnostics)
{
    private readonly CancellationTokenSource _cancellation = new();
    private ulong? _requestId;
    private volatile bool _isAbandoned;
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
        _isAbandoned = true;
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
            case ListProjectKindsRequest request when _requestId is null:
                Start(request.RequestId, async work => new ListProjectKindsResponse(request.RequestId, await work.ListAsync(request, _cancellation.Token).ConfigureAwait(false)));
                break;
            case CreateProjectRequest request when _requestId is null:
                Start(request.RequestId, async work => new CreateProjectResponse(request.RequestId, await work.CreateAsync(request, _cancellation.Token).ConfigureAwait(false)));
                break;
            case ListProjectKindsRequest or CreateProjectRequest:
                diagnostics.WriteLine($"Ignored a second request: this process lists kinds or creates a project once, for request {_requestId}.");
                break;
            case CancelRequestNotification cancellation when cancellation.RequestId == _requestId:
                _cancellation.CancelAsync();
                break;
            case CancelRequestNotification cancellation:
                diagnostics.WriteLine($"Ignored the cancellation of request {cancellation.RequestId}: there is no such request.");
                break;
            default:
                diagnostics.WriteLine($"Ignored a {message.GetType().Name}: this process only lists kinds of projects and creates projects.");
                break;
        }
    }

    private void Start(ulong requestId, Func<ProjectWork, Task<IMessageFromHost>> answer)
    {
        _requestId = requestId;
        _work = Task.Run(async () =>
        {
            try
            {
                IMessageFromHost response = await answer(new ProjectWork(output, diagnostics)).ConfigureAwait(false);
                if (!_isAbandoned)
                {
                    output.Write(response);
                }
            }
            catch (IOException exception)
            {
                // Only writing to the frontend can fail here, and then there is nobody left to tell.
                await diagnostics.WriteLineAsync($"The frontend does not read any more: {exception.Message}").ConfigureAwait(false);
            }
        });
    }
}
