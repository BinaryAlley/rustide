namespace Rustide.Host.Protocol;

/// <summary>A line is not a valid message of the expected direction.</summary>
/// <param name="reason">What is wrong with the line.</param>
/// <param name="innerException">The JSON reader's error, if it found the problem.</param>
internal sealed class InvalidMessageException(string reason, Exception? innerException = null)
    : Exception($"invalid message: {reason}", innerException);
