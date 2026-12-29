namespace Rustide.Host.Packages;

/// <summary>An answer of a server that is read. It fails when it becomes too long, and ends with the question, also for those who read without waiting for anything else.</summary>
/// <param name="answer">The answer as it comes.</param>
/// <param name="allowance">What this answer and the others of the question may take.</param>
/// <param name="end">Ends the reading.</param>
/// <param name="fail">Is told why the answer could not be read to its end, unless the question itself has ended.</param>
internal sealed class AnswerStream(Stream answer, AnswerAllowance allowance, CancellationToken end, Action<Exception>? fail = null) : Stream
{
    private long _length;

    /// <inheritdoc/>
    public override bool CanRead => true;

    /// <inheritdoc/>
    public override bool CanSeek => false;

    /// <inheritdoc/>
    public override bool CanWrite => false;

    /// <inheritdoc/>
    public override long Length => throw new NotSupportedException();

    /// <inheritdoc/>
    public override long Position
    {
        get => throw new NotSupportedException();
        set => throw new NotSupportedException();
    }

    /// <inheritdoc/>
    public override int Read(byte[] buffer, int offset, int count) => ReadAsync(buffer.AsMemory(offset, count), CancellationToken.None).AsTask().GetAwaiter().GetResult();

    /// <inheritdoc/>
    public override Task<int> ReadAsync(byte[] buffer, int offset, int count, CancellationToken cancellationToken) => ReadAsync(buffer.AsMemory(offset, count), cancellationToken).AsTask();

    /// <inheritdoc/>
    /// <exception cref="InvalidDataException">Thrown when the answer is too long.</exception>
    public override async ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken cancellationToken = default)
    {
        try
        {
            using CancellationTokenSource either = CancellationTokenSource.CreateLinkedTokenSource(end, cancellationToken);
            int count = await answer.ReadAsync(buffer, either.Token).ConfigureAwait(false);
            _length += count;
            return _length <= allowance.EachLength && allowance.TryTake(count) ? count : throw new InvalidDataException("The answer of the source is too long.");
        }
        catch (Exception exception) when (!end.IsCancellationRequested)
        {
            fail?.Invoke(exception);
            throw;
        }
    }

    /// <inheritdoc/>
    public override void Flush()
    {
    }

    /// <inheritdoc/>
    public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();

    /// <inheritdoc/>
    public override void SetLength(long value) => throw new NotSupportedException();

    /// <inheritdoc/>
    public override void Write(byte[] buffer, int offset, int count) => throw new NotSupportedException();

    /// <inheritdoc/>
    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            answer.Dispose();
        }
        base.Dispose(disposing);
    }
}
