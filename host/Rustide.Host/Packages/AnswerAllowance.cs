namespace Rustide.Host.Packages;

/// <summary>How much memory the answers to one question to a server may take, whatever the server sends: how many bytes, once they are unpacked.</summary>
internal sealed class AnswerAllowance
{
    /// <summary>The bytes of one answer. The largest known ones, which describe thousands of versions of a package at once, have less than half of it.</summary>
    public const long AnswerLength = 32 << 20;

    // A package with many versions takes several answers.
    private long _left = 3 * AnswerLength;

    /// <summary>Takes <paramref name="count"/> bytes from what is left.</summary>
    /// <returns>Whether there was so much.</returns>
    public bool TryTake(int count) => Interlocked.Add(ref _left, -count) >= 0;
}
