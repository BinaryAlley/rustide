namespace Rustide.Host.Packages;

/// <summary>How much the answers to one question to a server may take, whatever the server sends: how many bytes, once they are unpacked.</summary>
internal sealed class AnswerAllowance
{
    /// <summary>The bytes of one answer that is kept in memory. The largest known ones, which describe thousands of versions of a package at once, have less than half of it.</summary>
    public const long AnswerLength = 32 << 20;

    private long _left;

    /// <summary>The allowance for answers that are kept in memory.</summary>
    public AnswerAllowance()
        : this(AnswerLength, 3 * AnswerLength) // A package with many versions takes several answers.
    {
    }

    private AnswerAllowance(long eachLength, long length)
    {
        EachLength = eachLength;
        _left = length;
    }

    /// <summary>The bytes that each answer may have.</summary>
    public long EachLength { get; }

    /// <summary>Returns the allowance for a package that goes to the disk piece by piece. A restore sets no limit either (NUGET-069).</summary>
    public static AnswerAllowance ForPackage() => new(long.MaxValue, long.MaxValue);

    /// <summary>Takes <paramref name="count"/> bytes from what is left.</summary>
    /// <returns>Whether there was so much.</returns>
    public bool TryTake(int count) => Interlocked.Add(ref _left, -count) >= 0;
}
