namespace Rustide.Host.Protocol;

/// <summary>
/// Counts the batches of a request that are on their way: sent, and not yet said to be taken by the frontend. Whoever sends them
/// holds back while it is full. Not safe to use from several threads at once.
/// </summary>
/// <param name="maximumCount">How many batches may be on their way.</param>
internal sealed class PendingBatches(uint maximumCount)
{
    private uint _count;

    /// <summary>Whether no more batches may be sent until some are taken.</summary>
    public bool IsFull => _count >= maximumCount;

    /// <summary>Takes note that a batch is sent.</summary>
    public void Add() => _count++;

    /// <summary>Takes note that the frontend has taken <paramref name="batchCount"/> batches.</summary>
    /// <param name="batchCount">The number of batches, more than were sent if the frontend miscounts.</param>
    public void Take(uint batchCount) => _count -= Math.Min(_count, batchCount);
}
