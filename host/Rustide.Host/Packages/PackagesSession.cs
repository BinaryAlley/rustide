using Rustide.Host.Building;
using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>
/// One run of the host in its mode for packages (NUGET-046): announces itself, takes any number of requests about packages, and returns once its input has
/// ended. What is not answered by then is ended and gets no answer.
/// </summary>
/// <param name="input">The frontend's messages, one per line.</param>
/// <param name="output">Where messages to the frontend go.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
internal sealed class PackagesSession(TextReader input, MessageWriter output, TextWriter diagnostics)
{
    /// <summary>How many requests are worked on at the same time. The others wait in their order.</summary>
    public const int MaximumRunningCount = 8;

    // What is ended gives up at once, so this is only for what the operating system does not let go of.
    private static readonly TimeSpan EndLimit = TimeSpan.FromSeconds(1);

    private readonly PackageWork _work = new(diagnostics);
    private readonly Lock _lock = new();

    // The requests without an answer. Whoever takes one out answers it, so there is never a second answer.
    private readonly Dictionary<ulong, OpenRequest> _open = [];
    private readonly Queue<OpenRequest> _waiting = [];
    private readonly HashSet<Task> _running = [];

    /// <summary>Sends the ready notification, handles every line of the input, and returns once the input has ended and the work has been given up.</summary>
    /// <returns>A task that ends with the session.</returns>
    public async Task RunAsync()
    {
        await MessageLoop.RunAsync(input, output, diagnostics, Handle).ConfigureAwait(false);
        OpenRequest[] left;
        Task[] running;
        lock (_lock)
        {
            left = [.. _open.Values];
            _open.Clear();
            _waiting.Clear();
            running = [.. _running];
        }
        foreach (OpenRequest request in left)
        {
            request.Output?.Abandon();
        }
        await Task.WhenAll(left.Select(request => request.Cancellation.CancelAsync())).ConfigureAwait(false);
        await Task.WhenAny(Task.WhenAll(running), Task.Delay(EndLimit)).ConfigureAwait(false);
    }

    private void Handle(IMessageToHost message)
    {
        switch (message)
        {
            case ListPackageSourcesRequest request:
                Take(request.RequestId, new ListPackageSourcesResponse(request.RequestId, new ListPackageSourcesOutcome.Cancelled()),
                    async end => new ListPackageSourcesResponse(request.RequestId, await _work.ListSourcesAsync(request, end).ConfigureAwait(false)));
                break;
            case ListPackageFilesRequest request:
                Take(request.RequestId, new ListPackageFilesResponse(request.RequestId, new ListPackageFilesOutcome.Cancelled()),
                    async end => new ListPackageFilesResponse(request.RequestId, await _work.ListFilesAsync(request, end).ConfigureAwait(false)));
                break;
            case SearchPackagesRequest request:
                Take(request.RequestId, new SearchPackagesResponse(request.RequestId, new SearchPackagesOutcome.Cancelled()),
                    async end => new SearchPackagesResponse(request.RequestId, await _work.SearchAsync(request, end).ConfigureAwait(false)));
                break;
            case ListInstalledPackagesRequest request:
                Take(request.RequestId, new ListInstalledPackagesResponse(request.RequestId, new ListInstalledPackagesOutcome.Cancelled()),
                    async end => new ListInstalledPackagesResponse(request.RequestId, await _work.ListInstalledAsync(request, end).ConfigureAwait(false)));
                break;
            case CheckPackagesRequest request:
                Take(request.RequestId, new CheckPackagesResponse(request.RequestId, new CheckPackagesOutcome.Cancelled()),
                    async end => new CheckPackagesResponse(request.RequestId, await _work.CheckAsync(request, end).ConfigureAwait(false)));
                break;
            case ListPackageVersionsRequest request:
                Take(request.RequestId, new ListPackageVersionsResponse(request.RequestId, new ListPackageVersionsOutcome.Cancelled()),
                    async end => new ListPackageVersionsResponse(request.RequestId, await _work.ListVersionsAsync(request, end).ConfigureAwait(false)));
                break;
            case DescribePackageRequest request:
                Take(request.RequestId, new DescribePackageResponse(request.RequestId, new DescribePackageOutcome.Cancelled()),
                    async end => new DescribePackageResponse(request.RequestId, await _work.DescribeAsync(request, end).ConfigureAwait(false)));
                break;
            case ReadPackageTextRequest request:
                Take(request.RequestId, new ReadPackageTextResponse(request.RequestId, new ReadPackageTextOutcome.Cancelled()),
                    async end => new ReadPackageTextResponse(request.RequestId, await _work.ReadTextAsync(request, end).ConfigureAwait(false)));
                break;
            case ReadPackageIconRequest request:
                Take(request.RequestId, new ReadPackageIconResponse(request.RequestId, new ReadPackageIconOutcome.Cancelled()),
                    async end => new ReadPackageIconResponse(request.RequestId, await _work.ReadIconAsync(request, end).ConfigureAwait(false)));
                break;
            case PreparePackageChangeRequest request:
                Take(new OpenRequest(
                    request.RequestId,
                    new PreparePackageChangeResponse(request.RequestId, new PreparePackageChangeOutcome.Cancelled()),
                    async (sender, end) => new PreparePackageChangeResponse(request.RequestId, await _work.PrepareChangeAsync(request, sender!, end).ConfigureAwait(false)),
                    () => new BuildMessageSender(output, request.RequestId, request.MaximumPendingBatchCount)));
                break;
            case BuildOutputTakenNotification taken:
                // The answer can have crossed it, and then nothing waits for it any more.
                FindOutput(taken.RequestId)?.Take(taken.BatchCount);
                break;
            case CancelRequestNotification cancellation:
                Cancel(cancellation.RequestId);
                break;
            default:
                diagnostics.WriteLine($"Ignored a {message.GetType().Name}: this process only answers requests about packages.");
                break;
        }
    }

    private void Take(ulong requestId, IMessageFromHost cancelled, Func<CancellationToken, Task<IMessageFromHost>> answer) =>
        Take(new OpenRequest(requestId, cancelled, (_, end) => answer(end), OpenOutput: null));

    private void Take(OpenRequest request)
    {
        lock (_lock)
        {
            if (_open.TryAdd(request.RequestId, request))
            {
                _waiting.Enqueue(request);
                StartWaiting();
                return;
            }
        }
        diagnostics.WriteLine($"Ignored a second request with the number {request.RequestId}: the first one is not answered yet.");
    }

    // The answer does not wait for the work to notice, because NuGet does not look for a cancellation everywhere.
    private void Cancel(ulong requestId)
    {
        if (TryClose(requestId) is not { } request)
        {
            diagnostics.WriteLine($"Ignored the cancellation of request {requestId}: there is no such request.");
            return;
        }
        if (request.Output is { } sender && sender.CutShort(request.Cancelled))
        {
            sender.Complete();
        }
        else
        {
            Write(request.Cancelled);
        }
        request.Cancellation.CancelAsync();
    }

    private BuildMessageSender? FindOutput(ulong requestId)
    {
        lock (_lock)
        {
            return _open.GetValueOrDefault(requestId)?.Output;
        }
    }

    private OpenRequest? TryClose(ulong requestId)
    {
        lock (_lock)
        {
            return _open.Remove(requestId, out OpenRequest? request) ? request : null;
        }
    }

    // Only called with the lock.
    private void StartWaiting()
    {
        while (_running.Count < MaximumRunningCount && _waiting.TryDequeue(out OpenRequest? request))
        {
            // One that was cancelled while it waited has its answer.
            if (_open.TryGetValue(request.RequestId, out OpenRequest? open) && open == request)
            {
                request.Output = request.OpenOutput?.Invoke();
                Task work = Task.Run(() => AnswerAsync(request));
                _running.Add(work);
                // The work ends without the lock, and this waits for it, so that it is among those that run before it is taken out.
                _ = work.ContinueWith(ended =>
                {
                    lock (_lock)
                    {
                        _running.Remove(ended);
                        StartWaiting();
                    }
                }, TaskScheduler.Default);
            }
        }
    }

    private async Task AnswerAsync(OpenRequest request)
    {
        IMessageFromHost response;
        try
        {
            response = await request.Answer(request.Output, request.Cancellation.Token).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            // Whoever cancelled it has answered it, or nobody waits any more.
            return;
        }
        // The output goes first, at the pace of the frontend, and until then the request can be cancelled.
        request.Output?.Complete();
        if (IsOpen(request))
        {
            Write(response);
        }

        bool IsOpen(OpenRequest answered)
        {
            lock (_lock)
            {
                return _open.TryGetValue(answered.RequestId, out OpenRequest? open) && open == answered && _open.Remove(answered.RequestId);
            }
        }
    }

    private void Write(IMessageFromHost response)
    {
        try
        {
            output.Write(response);
        }
        catch (IOException exception)
        {
            // Only writing to the frontend can fail here, and then there is nobody left to tell.
            diagnostics.WriteLine($"The frontend does not read any more: {exception.Message}");
        }
    }

    private sealed record OpenRequest(
        ulong RequestId, IMessageFromHost Cancelled, Func<BuildMessageSender?, CancellationToken, Task<IMessageFromHost>> Answer, Func<BuildMessageSender>? OpenOutput)
    {
        public CancellationTokenSource Cancellation { get; } = new();

        // Set when the work begins, for one that sends output.
        public BuildMessageSender? Output { get; set; }
    }
}
