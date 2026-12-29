namespace Rustide.Host.Protocol;

/// <summary>
/// Holds back whoever sends the batches of a request while too many of them are on their way, at the pace the frontend sets by saying which it
/// has taken (FINDREF-026, GOTOALL-022). Safe to use from several threads at once.
/// </summary>
/// <param name="maximumPendingCount">How many batches may be on their way.</param>
internal sealed class BatchPace(uint maximumPendingCount)
{
    private readonly Lock _lock = new();
    private readonly PendingBatches _pendingBatches = new(maximumPendingCount);
    private TaskCompletionSource _taken = new(TaskCreationOptions.RunContinuationsAsynchronously);

    /// <summary>Takes note that a batch is about to be sent.</summary>
    public void Add()
    {
        lock (_lock)
        {
            _pendingBatches.Add();
        }
    }

    /// <summary>Takes note that the frontend has taken <paramref name="batchCount"/> batches.</summary>
    /// <param name="batchCount">The number of batches, more than were sent if the frontend miscounts.</param>
    public void Take(uint batchCount)
    {
        TaskCompletionSource taken;
        lock (_lock)
        {
            _pendingBatches.Take(batchCount);
            taken = _taken;
            _taken = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        }
        taken.SetResult();
    }

    /// <summary>Waits until one more batch may be on its way.</summary>
    /// <param name="cancellationToken">Gives up waiting.</param>
    /// <returns>A task that ends then.</returns>
    public async Task WaitUntilTakenAsync(CancellationToken cancellationToken)
    {
        while (true)
        {
            Task taken;
            lock (_lock)
            {
                if (!_pendingBatches.IsFull)
                {
                    return;
                }
                taken = _taken.Task;
            }
            await taken.WaitAsync(cancellationToken).ConfigureAwait(false);
        }
    }
}
