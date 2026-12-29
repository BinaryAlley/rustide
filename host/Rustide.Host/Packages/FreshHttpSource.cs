using System.Net;
using System.Net.Http.Headers;
using NuGet.Common;
using NuGet.Configuration;
using NuGet.Protocol;
using NuGet.Protocol.Core.Types;

namespace Rustide.Host.Packages;

/// <summary>
/// NuGet's way to a server, but always asking it: NuGet keeps answers on the disk, reads them again for half an hour, and writes even those there that it does not
/// keep. Nothing here touches the disk (NUGET-068).
/// </summary>
/// <param name="source">The source.</param>
/// <param name="handler">Sends the requests.</param>
internal sealed class FreshHttpSource(PackageSource source, Func<Task<HttpHandlerResource>> handler) : HttpSource(source, handler, NullThrottle.Instance)
{
    /// <inheritdoc/>
    public override Task<T> GetAsync<T>(HttpSourceCachedRequest request, Func<HttpSourceResult, Task<T>> processAsync, ILogger log, CancellationToken token)
    {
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
        return ProcessResponseAsync(fresh, async response =>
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
        }, log, token);
    }
}
