using Rustide.Host.Protocol;

namespace Rustide.Host.Building;

/// <summary>
/// Sends the messages of one build, or of one change to packages that is tried out, in the order they are given, with its output in batches, at the pace the frontend
/// sets: when too many batches are on their way, output waits here. The room for plain lines is limited. What comes when
/// it is full is left out and counted. Errors, warnings, messages and everything else are never left out.
/// </summary>
internal sealed class BuildMessageSender
{
    /// <summary>The most outputs in one batch.</summary>
    public const int MaximumBatchOutputCount = 1_000;

    /// <summary>How many outputs may wait before plain lines are left out.</summary>
    public const int MaximumWaitingOutputCount = 20_000;

    // Lengths are in UTF-16 units, as strings count them. A single longer output still makes a batch of its own.
    private const long MaximumBatchLength = 1 << 20;

    private const long MaximumWaitingLength = 16 << 20;

    // Beyond this, even errors and warnings do not wait here: the build does, until the frontend takes some.
    private const long MaximumHeldLength = 64 << 20;

    // How long a batch waits for more output, so that a slow trickle does not become a message for each line.
    private static readonly TimeSpan BatchDelay = TimeSpan.FromMilliseconds(20);

    private readonly MessageWriter _output;
    private readonly ulong _requestId;
    private readonly PendingBatches _pendingBatches;

    // Guards everything below, and is signaled whenever some of it changes.
    private readonly object _gate = new();
    private readonly Queue<Waiting> _waiting = new();
    private int _waitingOutputCount;
    private long _waitingLength;
    private int _waitingMessageCount;
    private ulong _omittedOutputCount; // The outputs left out since something was last given a place in `_waiting`.
    private bool _isLeavingOut;
    private bool _isHoldingBack = true;
    private bool _isCompleted;
    private bool _isAbandoned;
    private bool _isCutShort;
    private bool _isDone;

    /// <summary>Creates the sender of one build and starts its thread.</summary>
    /// <param name="output">Where the messages go.</param>
    /// <param name="requestId">The request the output belongs to.</param>
    /// <param name="maximumPendingBatchCount">How many batches may be on their way without having been taken.</param>
    public BuildMessageSender(MessageWriter output, ulong requestId, uint maximumPendingBatchCount)
    {
        _output = output;
        _requestId = requestId;
        _pendingBatches = new PendingBatches(maximumPendingBatchCount);
        new Thread(SendAll) { IsBackground = true, Name = "Build messages" }.Start();
    }

    /// <summary>Sends <paramref name="message"/> after everything given before it. Nothing happens after <see cref="Complete"/>.</summary>
    /// <param name="message">A message that is not output.</param>
    public void Send(IMessageFromHost message)
    {
        lock (_gate)
        {
            if (_isCompleted || _isAbandoned)
            {
                return;
            }
            GiveOmittedOutputItsPlace();
            _waiting.Enqueue(new Waiting(message, null, 0));
            _waitingMessageCount++;
            Monitor.PulseAll(_gate);
        }
    }

    /// <summary>
    /// Sends <paramref name="output"/> after everything given before it, or leaves it out when it is a plain line and there
    /// is no room. Nothing happens after <see cref="Complete"/>.
    /// </summary>
    /// <param name="output">The output.</param>
    public void Send(BuildOutput output)
    {
        lock (_gate)
        {
            while (output.Diagnostic is not null && _isHoldingBack && !_isCompleted && !_isAbandoned && _waitingLength > MaximumHeldLength)
            {
                Monitor.Wait(_gate);
            }
            if (_isCompleted || _isAbandoned)
            {
                return;
            }
            if (output.Diagnostic is null && IsFullFor(output))
            {
                _omittedOutputCount++;
                return;
            }
            _waiting.Enqueue(new Waiting(null, output, _omittedOutputCount));
            _omittedOutputCount = 0;
            _waitingOutputCount++;
            _waitingLength += LengthOf(output);
            // The thread only has to know of the first output and of a full batch.
            if (_waitingOutputCount == 1 || IsBatchFull)
            {
                Monitor.PulseAll(_gate);
            }
        }
    }

    /// <summary>Takes note that the frontend has taken <paramref name="batchCount"/> batches.</summary>
    /// <param name="batchCount">The number of batches, more than were sent if the frontend miscounts.</param>
    public void Take(uint batchCount)
    {
        lock (_gate)
        {
            _pendingBatches.Take(batchCount);
            Monitor.PulseAll(_gate);
        }
    }

    /// <summary>No longer lets the build wait for the frontend, so that it can end.</summary>
    public void StopHoldingBack()
    {
        lock (_gate)
        {
            _isHoldingBack = false;
            Monitor.PulseAll(_gate);
        }
    }

    /// <summary>Drops everything that waits and everything given from now on: nobody reads it.</summary>
    public void Abandon()
    {
        lock (_gate)
        {
            _isAbandoned = true;
            Monitor.PulseAll(_gate);
        }
    }

    /// <summary>Takes nothing more, and returns once everything given before was sent or dropped.</summary>
    public void Complete()
    {
        lock (_gate)
        {
            if (!_isCompleted)
            {
                GiveOmittedOutputItsPlace();
                _isCompleted = true;
                Monitor.PulseAll(_gate);
            }
            while (!_isAbandoned && !_isDone)
            {
                Monitor.Wait(_gate);
            }
        }
    }

    /// <summary>Drops everything that waits, sends <paramref name="last"/> without waiting for the frontend, and takes nothing more.</summary>
    /// <param name="last">The last message.</param>
    /// <returns>Whether it will be sent. It will not when everything was sent already or nobody reads it.</returns>
    public bool CutShort(IMessageFromHost last)
    {
        lock (_gate)
        {
            if (_isDone || _isAbandoned)
            {
                return false;
            }
            _waiting.Clear();
            _waitingOutputCount = 0;
            _waitingLength = 0;
            _omittedOutputCount = 0;
            _waiting.Enqueue(new Waiting(last, null, 0));
            _waitingMessageCount = 1;
            _isCutShort = true;
            _isCompleted = true;
            Monitor.PulseAll(_gate);
            return true;
        }
    }

    private bool IsBatchFull => _waitingOutputCount >= MaximumBatchOutputCount || _waitingLength >= MaximumBatchLength;

    private static long LengthOf(BuildOutput output) => output.Text.Length + (output.Diagnostic?.Text.Length ?? 0);

    // Once there is no room, lines are left out until half of it is free: one gap of many lines instead of many small ones.
    private bool IsFullFor(BuildOutput output)
    {
        _isLeavingOut = _isLeavingOut
            ? _waitingOutputCount > MaximumWaitingOutputCount / 2 || _waitingLength > MaximumWaitingLength / 2
            : _waitingOutputCount >= MaximumWaitingOutputCount || (_waitingOutputCount > 0 && _waitingLength + LengthOf(output) > MaximumWaitingLength);
        return _isLeavingOut;
    }

    private void GiveOmittedOutputItsPlace()
    {
        if (_omittedOutputCount > 0)
        {
            _waiting.Enqueue(new Waiting(null, null, _omittedOutputCount));
            _omittedOutputCount = 0;
        }
    }

    private void SendAll()
    {
        try
        {
            while (TakeNext() is { } message)
            {
                _output.Write(message);
            }
        }
        catch (IOException)
        {
            // The frontend is gone. Its end of the input closes too, which ends the build.
            Abandon();
        }
        lock (_gate)
        {
            _isDone = true;
            Monitor.PulseAll(_gate);
        }
    }

    // Waits for the next message to write; null when there is none any more.
    private IMessageFromHost? TakeNext()
    {
        lock (_gate)
        {
            while (_waiting.Count == 0 && !_isAbandoned && !_isCompleted)
            {
                Monitor.Wait(_gate);
            }
            if (_isAbandoned || _waiting.Count == 0)
            {
                _isDone = true;
                return null;
            }
            if (TakeMessage() is { } message)
            {
                return message;
            }
            long deadline = Environment.TickCount64 + (long)BatchDelay.TotalMilliseconds;
            while (_waitingMessageCount == 0 && !IsBatchFull && !_isCompleted && !_isAbandoned && deadline - Environment.TickCount64 is > 0 and var remaining)
            {
                Monitor.Wait(_gate, (int)remaining);
            }
            // Meanwhile the output may have been dropped for a last message.
            return WaitUntilTaken() ? TakeMessage() ?? TakeBatch() : null;
        }
    }

    private IMessageFromHost? TakeMessage()
    {
        if (_waiting.Peek().Message is not { } message)
        {
            return null;
        }
        _waiting.Dequeue();
        _waitingMessageCount--;
        return message;
    }

    // Waits until one more batch may be on its way; false when nobody reads it any more.
    private bool WaitUntilTaken()
    {
        while (_pendingBatches.IsFull && !_isAbandoned && !_isCutShort)
        {
            Monitor.Wait(_gate);
        }
        return !_isAbandoned;
    }

    private BuildOutputNotification TakeBatch()
    {
        List<BuildOutput> outputs = [];
        long length = 0;
        ulong omittedOutputCount = 0;
        while (outputs.Count < MaximumBatchOutputCount && _waiting.TryPeek(out Waiting next) && next.Message is null)
        {
            if (next.Output is { } output)
            {
                if (outputs.Count > 0 && length + LengthOf(output) > MaximumBatchLength)
                {
                    break;
                }
                outputs.Add(output);
                length += LengthOf(output);
            }
            omittedOutputCount += next.OmittedOutputCount;
            _waiting.Dequeue();
        }
        _waitingOutputCount -= outputs.Count;
        _waitingLength -= length;
        _pendingBatches.Add();
        Monitor.PulseAll(_gate);
        return new BuildOutputNotification(_requestId, omittedOutputCount, outputs);
    }

    // Something that waits to be sent: a message, or an output that goes into a batch, with how many were left out just
    // before it. Without both, it only says that.
    private readonly record struct Waiting(IMessageFromHost? Message, BuildOutput? Output, ulong OmittedOutputCount);
}
