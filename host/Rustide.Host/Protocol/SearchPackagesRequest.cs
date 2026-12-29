namespace Rustide.Host.Protocol;

/// <summary>Asks a host for packages to look for packages in one source (NUGET-047, NUGET-063). The host answers with one <see cref="SearchPackagesResponse"/>.</summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Folder">The folder whose configuration counts, as in <see cref="ListPackageSourcesRequest"/>.</param>
/// <param name="SourceName">The source to ask, as in <see cref="PackageSource"/>.</param>
/// <param name="Text">What to look for, as the user typed it. It is sent to the source. An empty text finds the most used packages.</param>
/// <param name="ShouldIncludePrerelease">Whether versions before a release count.</param>
/// <param name="SkippedCount">How many results to leave out, because they are known already; at most <see cref="PackageMessageLimits.SkippedResultCount"/>.</param>
/// <param name="MaximumCount">How many results to name, at least 1 and at most <see cref="PackageMessageLimits.ResultCount"/>.</param>
/// <param name="MaximumWaitMilliseconds">How long the source may take, with all attempts; at least 1 and at most <see cref="PackageMessageLimits.WaitMilliseconds"/>.</param>
internal sealed record SearchPackagesRequest(
    ulong RequestId, string Folder, string SourceName, string Text, bool ShouldIncludePrerelease, uint SkippedCount, uint MaximumCount, uint MaximumWaitMilliseconds) : IMessageToHost;
