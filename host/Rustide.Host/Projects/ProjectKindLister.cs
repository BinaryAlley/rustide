using Microsoft.TemplateEngine.Abstractions;
using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>Lists the kinds of projects that the .NET SDK and the user's packages offer (NEWPROJ-082).</summary>
internal static class ProjectKindLister
{
    /// <summary>Lists the kinds.</summary>
    /// <param name="sdkFolder">The folder of the registered .NET SDK.</param>
    /// <param name="request">The request.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>The kinds.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<ListProjectKindsOutcome> ListAsync(string sdkFolder, ListProjectKindsRequest request, CancellationToken cancellationToken)
    {
        using ProjectKindEngine engine = await ProjectKindEngine.OpenAsync(sdkFolder, request.CacheFolder, request.UserSettingsFolder, cancellationToken).ConfigureAwait(false);
        ProjectKindReader reader = new(engine);
        List<OfferedProjectKind> kinds = [];
        uint leftOutCount = 0;
        foreach (IReadOnlyList<ITemplateInfo> editions in await reader.FindAsync(group: null, cancellationToken).ConfigureAwait(false))
        {
            cancellationToken.ThrowIfCancellationRequested();
            if (kinds.Count < ProjectMessageLimits.KindCount && reader.Read(editions) is { } kind)
            {
                kinds.Add(kind);
            }
            else
            {
                leftOutCount++;
            }
        }
        return new ListProjectKindsOutcome.Listed(engine.SdkVersion, kinds, leftOutCount);
    }
}
