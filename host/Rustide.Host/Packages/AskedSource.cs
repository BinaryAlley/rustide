using System.Net;
using System.Net.Sockets;
using NuGet.Common;
using NuGet.Protocol;
using NuGet.Protocol.Core.Types;
using Rustide.Host.Protocol;
using PackageIdentity = NuGet.Packaging.Core.PackageIdentity;

namespace Rustide.Host.Packages;

/// <summary>
/// One source while one request asks it. Everything that asks goes through <see cref="AskAsync"/>, which gives up at the end of the time of the request
/// (NUGET-048) or when it is cancelled, whatever NuGet still waits for, and says what is wrong with a source that fails.
/// </summary>
internal sealed class AskedSource : IDisposable
{
    // The kinds of resources in the index of a server. Behind them stands a version.
    private const string SearchResource = "SearchQueryService";
    private const string VersionsResource = "RegistrationsBaseUrl";

    private readonly PackageConfiguration _configuration;
    private readonly CancellationToken _cancellation;
    private readonly CancellationTokenSource _end;
    private readonly SourceRepository _repository;

    /// <summary>Begins to ask. The time runs from now on.</summary>
    /// <param name="configuration">The configuration that names the source.</param>
    /// <param name="connections">The connections of the host.</param>
    /// <param name="source">The source.</param>
    /// <param name="maximumWaitMilliseconds">How long the source may take for everything.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <exception cref="PackageFailureException">Thrown when the account of the source cannot be read.</exception>
    public AskedSource(PackageConfiguration configuration, SourceConnections connections, NamedSource source, uint maximumWaitMilliseconds, CancellationToken cancellationToken)
    {
        _configuration = configuration;
        Source = source;
        _cancellation = cancellationToken;
        HttpClientHandler? handler = source.Folder is null ? connections.For(source) : null;
        _end = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        _end.CancelAfter(TimeSpan.FromMilliseconds(maximumWaitMilliseconds));
        // Left out is what starts plug-ins, which are programs (NUGET-060), and what we do ourselves.
        List<INuGetResourceProvider> providers =
        [
            .. Repository.Provider.GetCoreV3().Select(provider => provider.Value).Where(provider =>
                !provider.GetType().Name.Contains("Plugin", StringComparison.Ordinal)
                && provider.ResourceType != typeof(PluginResource) && provider.ResourceType != typeof(HttpHandlerResource) && provider.ResourceType != typeof(HttpSourceResource)),
        ];
        if (handler is not null)
        {
            providers.Add(new HttpSourceProvider(source.Source, new HttpHandlerResourceV3(handler, new SourceHandler(handler, source.Source.IsHttps, _end.Token))));
        }
        _repository = Repository.CreateSource(providers.Select(provider => new Lazy<INuGetResourceProvider>(() => provider)), source.Source);
    }

    /// <summary>The source.</summary>
    public NamedSource Source { get; }

    /// <summary>Checks that the source can be searched, so that one that cannot is no broken one.</summary>
    /// <exception cref="PackageFailureException">Thrown when it cannot, or when it is in trouble.</exception>
    public Task RequireSearchAsync() => RequireAsync(SearchResource, "The source {0} cannot be searched.");

    /// <summary>Checks that the source can say which versions packages have.</summary>
    /// <exception cref="PackageFailureException">Thrown when it cannot, or when it is in trouble.</exception>
    public Task RequireVersionsAsync() => RequireAsync(VersionsResource, "The source {0} does not say which versions a package has.");

    /// <summary>Asks for a resource of the source and with it for something else.</summary>
    /// <typeparam name="TResource">The kind of the resource.</typeparam>
    /// <typeparam name="T">What is asked for.</typeparam>
    /// <param name="ask">Asks the resource. All that NuGet gives has to be turned into something of ours here, because some of it asks again when it is looked at.</param>
    /// <returns>The answer.</returns>
    /// <exception cref="PackageFailureException">Thrown when the source is in trouble or offers no such resource.</exception>
    /// <exception cref="OperationCanceledException">Thrown when the request was cancelled.</exception>
    public Task<T> AskAsync<TResource, T>(Func<TResource, SourceCacheContext, CancellationToken, Task<T>> ask)
        where TResource : class, INuGetResource =>
        AskAsync(async (repository, end) =>
        {
            TResource resource = await repository.GetResourceAsync<TResource>(end).ConfigureAwait(false)
                ?? throw PackageFailureException.OfSource(PackageSourceTrouble.NotOffered, $"The source {Source.Name} does not offer what was asked for.");
            using SourceCacheContext context = new() { NoCache = true, DirectDownload = true };
            return await ask(resource, context, end).ConfigureAwait(false);
        });

    /// <summary>Asks the source for something.</summary>
    /// <typeparam name="T">What is asked for.</typeparam>
    /// <param name="ask">Asks, on a thread of its own, since NuGet also waits without giving the thread back.</param>
    /// <returns>The answer.</returns>
    /// <exception cref="PackageFailureException">Thrown when the source is in trouble.</exception>
    /// <exception cref="OperationCanceledException">Thrown when the request was cancelled.</exception>
    public async Task<T> AskAsync<T>(Func<SourceRepository, CancellationToken, Task<T>> ask)
    {
        CancellationToken end = _end.Token;
        Task<T> asking = Task.Run(async () =>
        {
            SourceHandler.Allowance.Value = new AnswerAllowance();
            return await ask(_repository, end).ConfigureAwait(false);
        }, end);
        // Nobody waits any more for one that was given up, so its failure is looked at here.
        _ = asking.ContinueWith(given => _ = given.Exception, CancellationToken.None, TaskContinuationOptions.OnlyOnFaulted | TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
        try
        {
            return await asking.WaitAsync(end).ConfigureAwait(false);
        }
        catch (Exception exception)
        {
            _cancellation.ThrowIfCancellationRequested();
            if (end.IsCancellationRequested)
            {
                throw PackageFailureException.OfSource(PackageSourceTrouble.TimedOut, $"The source {Source.Name} did not answer in time.");
            }
            throw FailureIn(exception) ?? PackageFailureException.OfSource(TroubleOf(exception), _configuration.Describe(exception));
        }
    }

    /// <summary>Asks a folder for the files of a package, or a server for whether it has a file.</summary>
    /// <param name="package">The version of the package.</param>
    /// <param name="read">Reads the files. They are closed afterwards.</param>
    /// <returns>What was read, or <see langword="null"/> when the folder does not have the package.</returns>
    /// <exception cref="PackageFailureException">Thrown when the source is in trouble.</exception>
    /// <exception cref="OperationCanceledException">Thrown when the request was cancelled.</exception>
    public async Task<T?> ReadPackedAsync<T>(PackageIdentity package, Func<PackageFiles, T> read)
        where T : class
    {
        await RequireFolderAsync().ConfigureAwait(false);
        return await AskAsync<FindLocalPackagesResource, T?>((folder, _, end) =>
        {
            if (folder.GetPackage(package, NullLogger.Instance, end) is not { } found)
            {
                return Task.FromResult<T?>(null);
            }
            using PackageFiles files = PackageFiles.OfArchive(found.Path);
            return Task.FromResult<T?>(read(files));
        }).ConfigureAwait(false);
    }

    /// <inheritdoc/>
    public void Dispose()
    {
        // What was given up may still use it for a moment, and it holds nothing but a timer that is over then.
        _end.Cancel();
    }

    private async Task RequireAsync(string resource, string otherwise)
    {
        if (Source.Folder is not null)
        {
            await RequireFolderAsync().ConfigureAwait(false);
            return;
        }
        bool isOffered = await AskAsync(async (repository, end) =>
            // A server with the older protocol has no index, and offers everything.
            await repository.GetResourceAsync<ServiceIndexResourceV3>(end).ConfigureAwait(false) is not { } index
            || index.Entries.Any(entry => entry.Type.Split('/')[0] == resource)).ConfigureAwait(false);
        if (!isOffered)
        {
            throw PackageFailureException.OfSource(PackageSourceTrouble.NotOffered, otherwise.Replace("{0}", Source.Name, StringComparison.Ordinal));
        }
    }

    private async Task RequireFolderAsync()
    {
        string folder = Source.Folder!;
        if (!await AskAsync((_, _) => Task.FromResult(Directory.Exists(folder))).ConfigureAwait(false))
        {
            throw PackageFailureException.OfSource(PackageSourceTrouble.Unreachable, PlainWords.Limit($"The folder of the source {Source.Name} is not there: {folder}"));
        }
    }

    private static PackageFailureException? FailureIn(Exception exception)
    {
        for (Exception? cause = exception; cause is not null; cause = cause.InnerException)
        {
            if (cause is PackageFailureException failure)
            {
                return failure;
            }
        }
        return null;
    }

    // NuGet puts its own exceptions around those that say what happened.
    private static string TroubleOf(Exception exception)
    {
        for (Exception? cause = exception; cause is not null; cause = cause.InnerException)
        {
            switch (cause)
            {
                case HttpRequestException { StatusCode: HttpStatusCode.Unauthorized or HttpStatusCode.Forbidden or HttpStatusCode.ProxyAuthenticationRequired }:
                    return PackageSourceTrouble.NeedsSigningIn;
                case HttpRequestException { StatusCode: not null } or HttpRequestException { HttpRequestError: HttpRequestError.InvalidResponse } or HttpIOException { HttpRequestError: HttpRequestError.InvalidResponse }:
                    return PackageSourceTrouble.InvalidAnswer;
                case HttpRequestException or SocketException or IOException or UnauthorizedAccessException:
                    return PackageSourceTrouble.Unreachable;
                case TimeoutException or OperationCanceledException:
                    return PackageSourceTrouble.TimedOut;
            }
        }
        return PackageSourceTrouble.InvalidAnswer;
    }

    /// <summary>Gives the parts of NuGet that speak with a server our way to it.</summary>
    private sealed class HttpSourceProvider(NuGet.Configuration.PackageSource source, HttpHandlerResource handler)
        : ResourceProvider(typeof(HttpSourceResource), nameof(HttpSourceProvider), NuGetResourceProviderPositions.Last)
    {
        private readonly HttpSourceResource _resource = new(new FreshHttpSource(source, () => Task.FromResult(handler)));

        public override Task<Tuple<bool, INuGetResource?>> TryCreate(SourceRepository source, CancellationToken token) => Task.FromResult(Tuple.Create(true, (INuGetResource?)_resource));
    }
}
