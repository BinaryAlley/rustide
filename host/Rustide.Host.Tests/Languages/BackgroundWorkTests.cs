using Rustide.Host.Languages;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="BackgroundWork"/>.</summary>
public sealed class BackgroundWorkTests
{
    private readonly BackgroundWork _work = new();

    /// <summary>Covers REFHINT-014.</summary>
    [Fact]
    public async Task RunAsync_WhenTheWorkSpreadsOverThreads_ShouldLowerTheirPriorityOnlyForTheWork()
    {
        // Act: all these threads are the pool's, as they are for Roslyn's searches.
        (ThreadPriority[] During, ThreadPriority After) result = await Task.Run(async () =>
        {
            ThreadPriority[] during = await _work.RunAsync(PrioritiesAsync, TestContext.Current.CancellationToken);
            return (during, Thread.CurrentThread.Priority);
        }, TestContext.Current.CancellationToken);
        ThreadPriority[] others = await Task.WhenAll(Enumerable.Range(0, 64).Select(_ => Task.Run(() => Thread.CurrentThread.Priority)));

        // Assert
        Assert.All(result.During, priority => Assert.Equal(ThreadPriority.BelowNormal, priority));
        Assert.Equal(ThreadPriority.Normal, result.After);
        Assert.All(others, priority => Assert.Equal(ThreadPriority.Normal, priority));
    }

    /// <summary>Covers FINDREF-024: a long search somebody waits for leaves the processor to other requests, and the threads as they were.</summary>
    [Fact]
    public async Task RunBesideAsync_WhenTheWorkSpreadsOverThreads_ShouldLowerTheirPriorityOnlyForTheWork()
    {
        // Act
        (ThreadPriority[] During, ThreadPriority After) result = await Task.Run(async () =>
        {
            ThreadPriority[] during = await BackgroundWork.RunBesideAsync(() => PrioritiesAsync(TestContext.Current.CancellationToken));
            return (during, Thread.CurrentThread.Priority);
        }, TestContext.Current.CancellationToken);

        // Assert
        Assert.All(result.During, priority => Assert.Equal(ThreadPriority.BelowNormal, priority));
        Assert.Equal(ThreadPriority.Normal, result.After);
    }

    /// <summary>Covers REFHINT-032.</summary>
    [Fact]
    public async Task RunAsync_WhenSomebodyWaitsForSomethingElse_ShouldStopAndStartAgainOnceNobodyWaits()
    {
        // Arrange
        using SemaphoreSlim started = new(0);
        TaskCompletionSource stopped = new(TaskCreationOptions.RunContinuationsAsynchronously);
        int startCount = 0;
        Task<int> running = _work.RunAsync(
            async stopToken =>
            {
                int start = Interlocked.Increment(ref startCount);
                started.Release();
                if (start > 1)
                {
                    return start;
                }
                try
                {
                    await Task.Delay(Timeout.Infinite, stopToken);
                }
                finally
                {
                    stopped.SetResult();
                }
                return start;
            },
            TestContext.Current.CancellationToken);
        await started.WaitAsync(TestContext.Current.CancellationToken);

        // Act
        IDisposable first = _work.GiveWay();
        IDisposable second = _work.GiveWay();
        await stopped.Task;
        first.Dispose();
        int startCountWhileOneWaits = Volatile.Read(ref startCount);
        bool isEndedWhileOneWaits = running.IsCompleted;
        second.Dispose();

        // Assert
        Assert.Equal(2, await running);
        Assert.Equal(1, startCountWhileOneWaits);
        Assert.False(isEndedWhileOneWaits);
    }

    /// <summary>Covers REFHINT-014.</summary>
    [Fact]
    public async Task RunAsync_WhenItIsCancelledWhileItGivesWay_ShouldEndAsCancelledWithoutStarting()
    {
        // Arrange
        using CancellationTokenSource cancellation = new();
        using IDisposable waiting = _work.GiveWay();
        bool hasStarted = false;
        Task<int> running = _work.RunAsync(
            _ =>
            {
                hasStarted = true;
                return Task.FromResult(1);
            },
            cancellation.Token);

        // Act
        await cancellation.CancelAsync();

        // Assert
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => running);
        Assert.False(hasStarted);
    }

    private static async Task<ThreadPriority[]> PrioritiesAsync(CancellationToken cancellationToken)
    {
        ThreadPriority[] priorities = new ThreadPriority[64];
        await Parallel.ForAsync(0, priorities.Length, cancellationToken, async (index, _) =>
        {
            await Task.Yield();
            priorities[index] = Thread.CurrentThread.Priority;
        });
        return priorities;
    }
}
