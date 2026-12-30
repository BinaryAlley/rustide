namespace Rustide.Host.Languages;

/// <summary>
/// Runs work that is not urgent, such as counting references, so that it gives way. It may use processor cores that are
/// idle, but the user's programs come first: every thread that works for it has a lower priority. When a request waits for
/// the work, that ends after a while, because on a busy computer the work would otherwise never end (REFHINT-014).
/// The host's other requests come first as well (REFHINT-014, REFHINT-032): when somebody begins to wait for one, the work
/// stops, and it starts again once nobody waits any more.
/// </summary>
/// <remarks>
/// Roslyn spreads a search over the thread pool until every thread is taken, and its public interface sets no limit to
/// that. A lower priority alone is therefore not enough: another request would wait for a free thread. The priority
/// follows the execution context, which everything that the work starts inherits; an <see cref="AsyncLocal{T}"/> tells when
/// a thread enters and leaves it. Roslyn keeps what it learned about each document, so starting again is cheap.
/// </remarks>
/// <param name="patience">How long work that a request waits for has a lower priority. Null for the usual time.</param>
internal sealed class BackgroundWork(TimeSpan? patience = null)
{
    private static readonly TimeSpan UsualPatience = TimeSpan.FromSeconds(10);

    private static readonly AsyncLocal<LowerPriority?> CurrentPriority = new(change =>
    {
        change.PreviousValue?.Leave();
        change.CurrentValue?.Enter();
    });

    private readonly Lock _lock = new();
    private int _waitedForCount;
    private TaskCompletionSource _nobodyWaits = CompletedSource();
    private CancellationTokenSource _somebodyWaits = new();

    /// <summary>Says that somebody waits for something else, which stops the work until the returned value is disposed.</summary>
    /// <returns>What to dispose, once, when nobody waits for it any more.</returns>
    public IDisposable GiveWay()
    {
        CancellationTokenSource? stopped = null;
        lock (_lock)
        {
            _waitedForCount++;
            if (_waitedForCount == 1)
            {
                _nobodyWaits = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
                stopped = _somebodyWaits;
                _somebodyWaits = new CancellationTokenSource();
            }
        }
        stopped?.Cancel();
        return new Waiting(this);
    }

    /// <summary>
    /// Runs <paramref name="work"/>, which a request waits for, and everything it starts, from the beginning again each time it had
    /// to give way.
    /// </summary>
    /// <typeparam name="T">What the work returns.</typeparam>
    /// <param name="work">The work, which ends when the token it gets is cancelled.</param>
    /// <param name="cancellationToken">Cancels the work for good.</param>
    /// <returns>What the work returned.</returns>
    public async Task<T> RunAsync<T>(Func<CancellationToken, Task<T>> work, CancellationToken cancellationToken)
    {
        LowerPriority priority = new();
        using Timer end = EndAfter(priority, patience);
        return await RunAsync(work, priority, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>Runs <paramref name="work"/> as <see cref="RunAsync"/> does, but with a lower priority until it ends, because no request waits for it.</summary>
    /// <typeparam name="T">What the work returns.</typeparam>
    /// <param name="work">The work, which ends when the token it gets is cancelled.</param>
    /// <param name="cancellationToken">Cancels the work for good.</param>
    /// <returns>What the work returned.</returns>
    public Task<T> RunAheadAsync<T>(Func<CancellationToken, Task<T>> work, CancellationToken cancellationToken) =>
        RunAsync(work, new LowerPriority(), cancellationToken);

    private async Task<T> RunAsync<T>(Func<CancellationToken, Task<T>> work, LowerPriority priority, CancellationToken cancellationToken)
    {
        // An asynchronous method's changes to its context end with it, so the caller goes on at its own priority.
        CurrentPriority.Value = priority;
        while (true)
        {
            Task nobodyWaits;
            CancellationToken somebodyWaits;
            lock (_lock)
            {
                nobodyWaits = _nobodyWaits.Task;
                somebodyWaits = _somebodyWaits.Token;
            }
            await nobodyWaits.WaitAsync(cancellationToken).ConfigureAwait(false);
            using CancellationTokenSource stop = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken, somebodyWaits);
            try
            {
                return await work(stop.Token).ConfigureAwait(false);
            }
            catch (OperationCanceledException) when (somebodyWaits.IsCancellationRequested && !cancellationToken.IsCancellationRequested)
            {
                // It gave way, and starts again.
            }
        }
    }

    /// <summary>
    /// Runs <paramref name="work"/> and everything it starts with a lower priority, but never stops it: for work that somebody waits
    /// for and that takes long, such as finding all references, while the host's other requests go on.
    /// </summary>
    /// <typeparam name="T">What the work returns.</typeparam>
    /// <param name="work">The work.</param>
    /// <param name="patience">How long the work has a lower priority. Null for the usual time.</param>
    /// <returns>What the work returned.</returns>
    public static async Task<T> RunBesideAsync<T>(Func<Task<T>> work, TimeSpan? patience = null)
    {
        LowerPriority priority = new();
        using Timer end = EndAfter(priority, patience);
        CurrentPriority.Value = priority;
        return await work().ConfigureAwait(false);
    }

    /// <summary>Ends <paramref name="priority"/> after <paramref name="patience"/>, on a thread that has not got a lower priority itself.</summary>
    private static Timer EndAfter(LowerPriority priority, TimeSpan? patience)
    {
        using AsyncFlowControl withoutContext = ExecutionContext.SuppressFlow();
        return new Timer(_ => priority.End(), null, patience ?? UsualPatience, Timeout.InfiniteTimeSpan);
    }

    private static TaskCompletionSource CompletedSource()
    {
        TaskCompletionSource source = new();
        source.SetResult();
        return source;
    }

    private void EndWaiting()
    {
        lock (_lock)
        {
            _waitedForCount--;
            if (_waitedForCount == 0)
            {
                _nobodyWaits.SetResult();
            }
        }
    }

    /// <summary>Somebody who waits for something else than the work.</summary>
    private sealed class Waiting(BackgroundWork work) : IDisposable
    {
        public void Dispose() => work.EndWaiting();
    }
}
