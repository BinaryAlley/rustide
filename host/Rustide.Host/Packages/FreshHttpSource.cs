using System.Net;
using System.Net.Http.Headers;
using NuGet.Common;
using NuGet.Configuration;
using NuGet.Protocol;
using NuGet.Protocol.Core.Types;

namespace Rustide.Host.Packages;

/// <summary>
/// NuGet's way to a server, but always asking it: NuGet keeps answers on the disk, reads them again for half an hour, and writes even those there that it does not
/// keep. Nothing here touches the disk (NUGET-068), except for packages while a change is tried out: they can be large and are read twice, so they go to the folder for
/// scratch files that the change has for itself.
/// </summary>
/// <param name="source">The source.</param>
/// <param name="handler">Sends the requests.</param>
internal sealed class FreshHttpSource(PackageSource source, Func<Task<HttpHandlerResource>> handler) : HttpSource(source, handler, NullThrottle.Instance)
{
    // How NuGet begins the names of the files in which it keeps packages.
    private const string PackageKey = "nupkg_";

    /// <inheritdoc/>
    public override async Task<T> GetAsync<T>(HttpSourceCachedRequest request, Func<HttpSourceResult, Task<T>> processAsync, ILogger log, CancellationToken token)
    {
        if (!request.CacheContext.DirectDownload && request.CacheContext.MaxAge == TimeSpan.Zero && request.CacheKey.StartsWith(PackageKey, StringComparison.Ordinal))
        {
            SourceHandler.Allowance.Value = AnswerAllowance.ForPackage();
            return await base.GetAsync(request, processAsync, log, token).ConfigureAwait(false);
        }
        HttpSourceRequest fresh = new(() =>
        {
            HttpRequestMessage message = HttpRequestMessageFactory.Create(HttpMethod.Get, request.Uri, log);
            foreach (MediaTypeWithQualityHeaderValue accepted in request.AcceptHeaderValues)
            {
                message.Headers.Accept.Add(accepted);
            }
            return message;
        })
        {
            DownloadTimeout = request.DownloadTimeout,
            IgnoreNotFounds = request.IgnoreNotFounds,
            IsLastAttempt = request.IsLastAttempt,
            IsRetry = request.IsRetry,
            MaxTries = request.MaxTries,
            RequestTimeout = request.RequestTimeout,
        };
        return await ProcessResponseAsync(fresh, async response =>
        {
            if (response.StatusCode == HttpStatusCode.NotFound && request.IgnoreNotFounds)
            {
                return await processAsync(new HttpSourceResult(HttpSourceResultStatus.NotFound)).ConfigureAwait(false);
            }
            if (response.StatusCode == HttpStatusCode.NoContent)
            {
                return await processAsync(new HttpSourceResult(HttpSourceResultStatus.NoContent)).ConfigureAwait(false);
            }
            response.EnsureSuccessStatusCode();
            using HttpSourceResult result = new(HttpSourceResultStatus.OpenedFromNetwork, cacheFileName: null, await response.Content.ReadAsStreamAsync(token).ConfigureAwait(false));
            return await processAsync(result).ConfigureAwait(false);
        }, log, token).ConfigureAwait(false);
    }
}
