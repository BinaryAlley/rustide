using NuGet.Protocol;
using NuGet.Protocol.Core.Types;

namespace Rustide.Host.Packages;

/// <summary>
/// Makes NuGet speak with sources our way: left out is what starts plug-ins, which are programs (NUGET-060), and what we do ourselves for servers.
/// </summary>
internal static class SourceRepositories
{
    /// <summary>Returns NuGet's view of <paramref name="source"/>.</summary>
    /// <param name="source">The source.</param>
    /// <param name="handler">Sends the requests to a server; <see langword="null"/> for a folder.</param>
    public static SourceRepository Open(NamedSource source, HttpHandlerResource? handler)
    {
        List<INuGetResourceProvider> providers =
        [
            .. Repository.Provider.GetCoreV3().Select(provider => provider.Value).Where(provider =>
                !provider.GetType().Name.Contains("Plugin", StringComparison.Ordinal)
                && provider.ResourceType != typeof(PluginResource) && provider.ResourceType != typeof(HttpHandlerResource) && provider.ResourceType != typeof(HttpSourceResource)),
        ];
        if (handler is not null)
        {
            providers.Add(new HttpSourceProvider(source.Source, handler));
        }
        return Repository.CreateSource(providers.Select(provider => new Lazy<INuGetResourceProvider>(() => provider)), source.Source);
    }

    /// <summary>Gives the parts of NuGet that speak with a server our way to it.</summary>
    private sealed class HttpSourceProvider(NuGet.Configuration.PackageSource source, HttpHandlerResource handler)
        : ResourceProvider(typeof(HttpSourceResource), nameof(HttpSourceProvider), NuGetResourceProviderPositions.Last)
    {
        private readonly HttpSourceResource _resource = new(new FreshHttpSource(source, () => Task.FromResult(handler)));

        public override Task<Tuple<bool, INuGetResource?>> TryCreate(SourceRepository source, CancellationToken token) => Task.FromResult(Tuple.Create(true, (INuGetResource?)_resource));
    }
}
