using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host;

/// <summary>
/// One run of the host: announces itself, then answers each message the frontend sends until its input ends. Requests
/// run in the background, so a cancellation can arrive while they work.
/// </summary>
/// <param name="input">The frontend's messages, one per line.</param>
/// <param name="output">Where messages to the frontend go.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
internal sealed class HostSession(TextReader input, MessageWriter output, TextWriter diagnostics)
{
    private readonly TextWriter _diagnostics = TextWriter.Synchronized(diagnostics);
    private readonly Lock _requestsLock = new();
    private readonly Dictionary<ulong, CancellationTokenSource> _cancellationByRequest = [];
    private readonly List<Task> _requestTasks = [];

    /// <summary>
    /// Sends the ready notification, handles every line of the input, and returns once the input has ended and every
    /// request it started has been answered.
    /// </summary>
    /// <returns>A task that ends with the session.</returns>
    public async Task RunAsync()
    {
        output.Write(new HostReadyNotification(ProtocolVersion.Current));
        while (await input.ReadLineAsync().ConfigureAwait(false) is { } line)
        {
            HandleLine(line);
        }
        Task[] remainingTasks;
        lock (_requestsLock)
        {
            remainingTasks = [.. _requestTasks];
        }
        await Task.WhenAll(remainingTasks).ConfigureAwait(false);
    }

    /// <summary>Answers the request: one notification per project, then the response.</summary>
    /// <param name="request">The request to answer.</param>
    /// <param name="cancellationToken">Cancels the request: projects not started yet are skipped.</param>
    /// <returns>A task that ends once the response is written.</returns>
    internal async Task AnswerRequestAsync(EvaluateProjectsRequest request, CancellationToken cancellationToken)
    {
        EvaluationCompletion completion = await EvaluateAsync(request, cancellationToken).ConfigureAwait(false);
        output.Write(new EvaluateProjectsResponse(request.RequestId, completion));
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
            _diagnostics.WriteLine($"Ignored a line from the frontend: {exception.Message}");
            return;
        }
        switch (message)
        {
            case EvaluateProjectsRequest request:
                StartRequest(request);
                break;
            case CancelRequestNotification cancellation:
                CancelRequest(cancellation.RequestId);
                break;
        }
    }

    private void StartRequest(EvaluateProjectsRequest request)
    {
        lock (_requestsLock)
        {
            if (_cancellationByRequest.ContainsKey(request.RequestId))
            {
                _diagnostics.WriteLine($"Ignored request {request.RequestId}: a request with that id is still running.");
                return;
            }
            CancellationTokenSource cancellation = new();
            _cancellationByRequest.Add(request.RequestId, cancellation);
            _requestTasks.RemoveAll(task => task.IsCompleted);
            _requestTasks.Add(Task.Run(() => RunRequestAsync(request, cancellation)));
        }
    }

    private async Task RunRequestAsync(EvaluateProjectsRequest request, CancellationTokenSource cancellation)
    {
        try
        {
            await AnswerRequestAsync(request, cancellation.Token).ConfigureAwait(false);
        }
        catch (Exception exception)
        {
            _diagnostics.WriteLine($"Request {request.RequestId} could not be answered: {exception}");
        }
        finally
        {
            lock (_requestsLock)
            {
                _cancellationByRequest.Remove(request.RequestId);
                cancellation.Dispose();
            }
        }
    }

    private void CancelRequest(ulong requestId)
    {
        lock (_requestsLock)
        {
            if (_cancellationByRequest.TryGetValue(requestId, out CancellationTokenSource? cancellation))
            {
                cancellation.Cancel();
            }
            else
            {
                _diagnostics.WriteLine($"Ignored the cancellation of request {requestId}: no such request is running.");
            }
        }
    }

    private async Task<EvaluationCompletion> EvaluateAsync(EvaluateProjectsRequest request, CancellationToken cancellationToken)
    {
        if (cancellationToken.IsCancellationRequested)
        {
            return new EvaluationCompletion.Cancelled();
        }
        if (!MSBuildRegistration.TryRegister(request.SolutionFolder, out string? failure))
        {
            return new EvaluationCompletion.Failed(failure);
        }
        try
        {
            await ProjectEvaluator.EvaluateAsync(
                    request.ProjectPaths,
                    (projectPath, outcome) => output.Write(new ProjectEvaluatedNotification(request.RequestId, projectPath, outcome)),
                    cancellationToken)
                .ConfigureAwait(false);
            return new EvaluationCompletion.Completed();
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new EvaluationCompletion.Cancelled();
        }
    }
}
