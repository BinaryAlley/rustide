namespace Rustide.Host.Languages;

/// <summary>
/// The lower priority of the threads that work for one piece of work. It can be ended while they work, because on a computer whose
/// cores are all busy threads of a lower priority get next to no time, and the work would never end.
/// </summary>
/// <remarks>
/// A thread may stand still from the moment its priority is lower. So none holds the lock then: whoever ends the lower priority
/// would wait for it.
/// </remarks>
internal sealed class LowerPriority
{
    private readonly Lock _lock = new();
    private readonly HashSet<Thread> _threads = [];
    private volatile bool _isOver;

    /// <summary>Lowers the priority of the current thread, which begins to work for the work, unless that is over.</summary>
    public void Enter()
    {
        lock (_lock)
        {
            if (_isOver)
            {
                return;
            }
            _threads.Add(Thread.CurrentThread);
        }
        Thread.CurrentThread.Priority = ThreadPriority.BelowNormal;
        if (_isOver)
        {
            Thread.CurrentThread.Priority = ThreadPriority.Normal;
        }
    }

    /// <summary>Gives the current thread, which no longer works for the work, its usual priority.</summary>
    public void Leave()
    {
        Thread.CurrentThread.Priority = ThreadPriority.Normal;
        lock (_lock)
        {
            _threads.Remove(Thread.CurrentThread);
        }
    }

    /// <summary>Gives every thread that works for the work its usual priority, now and from now on.</summary>
    public void End()
    {
        lock (_lock)
        {
            _isOver = true;
            foreach (Thread thread in _threads)
            {
                try
                {
                    thread.Priority = ThreadPriority.Normal;
                }
                catch (ThreadStateException)
                {
                    // The thread has ended, and needs no priority any more.
                }
            }
            _threads.Clear();
        }
    }
}
