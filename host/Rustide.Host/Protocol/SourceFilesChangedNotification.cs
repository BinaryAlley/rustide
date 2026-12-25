namespace Rustide.Host.Protocol;

/// <summary>
/// Tells the host that files were changed, made, replaced or deleted on disk, so that the language services go by the files as
/// they are now (DIAG-015, DIAG-044). Only files of the open solution count that are not open.
/// </summary>
/// <param name="Paths">The absolute paths of the files, at most <see cref="MaximumPathCount"/>. The host ignores a notification with more.</param>
internal sealed record SourceFilesChangedNotification(IReadOnlyList<string> Paths) : IMessageToHost
{
    /// <summary>How many paths one notification may have. The frontend sends more in several.</summary>
    public const int MaximumPathCount = 1_000;
}
