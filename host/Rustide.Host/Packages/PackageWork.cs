using Rustide.Host.Building;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>
/// Answers requests about packages: finds the .NET SDK for the folder, and only then goes on to the classes that use the SDK's NuGet (NUGET-049). The
/// functions given to <see cref="AnswerAsync"/> are the only ones here that reach them, because the types of NuGet can only be loaded once the SDK is registered.
/// </summary>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
internal sealed class PackageWork(TextWriter diagnostics)
{
    private readonly SemaphoreSlim _sdkGate = new(1);
    private readonly SourceConnections _connections = new();

    /// <summary>Lists the sources. Asks none.</summary>
    public Task<ListPackageSourcesOutcome> ListSourcesAsync(ListPackageSourcesRequest request, CancellationToken cancellationToken) => AnswerAsync<ListPackageSourcesOutcome>(
        request.Folder,
        () => Task.FromResult<ListPackageSourcesOutcome>(new ListPackageSourcesOutcome.Listed(PackageConfiguration.Load(request.Folder).ListSources())),
        failure => new ListPackageSourcesOutcome.Failed(failure),
        cancellationToken);

    /// <summary>Lists the configuration files. Without a folder those of the user and of the computer count, and the SDK is the one for the folder of the user.</summary>
    public Task<ListPackageFilesOutcome> ListFilesAsync(ListPackageFilesRequest request, CancellationToken cancellationToken) => AnswerAsync<ListPackageFilesOutcome>(
        request.Folder ?? Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),
        () => Task.FromResult<ListPackageFilesOutcome>(new ListPackageFilesOutcome.Listed(PackageConfiguration.ListFiles(request.Folder))),
        failure => new ListPackageFilesOutcome.Failed(failure),
        cancellationToken);

    /// <summary>Searches a source.</summary>
    public Task<SearchPackagesOutcome> SearchAsync(SearchPackagesRequest request, CancellationToken cancellationToken) => AnswerAsync<SearchPackagesOutcome>(
        request.Folder,
        () => PackageSearcher.SearchAsync(PackageConfiguration.Load(request.Folder), _connections, request, cancellationToken),
        failure => new SearchPackagesOutcome.Failed(failure),
        cancellationToken);

    /// <summary>Lists the packages of a project. Asks no source.</summary>
    public Task<ListInstalledPackagesOutcome> ListInstalledAsync(ListInstalledPackagesRequest request, CancellationToken cancellationToken) => AnswerAsync<ListInstalledPackagesOutcome>(
        request.Folder,
        () => Task.FromResult(InstalledPackageReader.List(PackageConfiguration.Load(request.Folder), request, cancellationToken)),
        failure => new ListInstalledPackagesOutcome.Failed(failure),
        cancellationToken);

    /// <summary>Asks a source what is new about packages.</summary>
    public Task<CheckPackagesOutcome> CheckAsync(CheckPackagesRequest request, CancellationToken cancellationToken) => AnswerAsync<CheckPackagesOutcome>(
        request.Folder,
        () => PackageChecker.CheckAsync(PackageConfiguration.Load(request.Folder), _connections, request, cancellationToken),
        failure => new CheckPackagesOutcome.Failed(failure),
        cancellationToken);

    /// <summary>Asks a source for the versions of a package.</summary>
    public Task<ListPackageVersionsOutcome> ListVersionsAsync(ListPackageVersionsRequest request, CancellationToken cancellationToken) => AnswerAsync<ListPackageVersionsOutcome>(
        request.Folder,
        () => PackageChecker.ListVersionsAsync(PackageConfiguration.Load(request.Folder), _connections, request, cancellationToken),
        failure => new ListPackageVersionsOutcome.Failed(failure),
        cancellationToken);

    /// <summary>Describes a version of a package.</summary>
    public Task<DescribePackageOutcome> DescribeAsync(DescribePackageRequest request, CancellationToken cancellationToken) => AnswerAsync<DescribePackageOutcome>(
        request.Folder,
        () => PackageDescriber.DescribeAsync(PackageConfiguration.Load(request.Folder), _connections, request, cancellationToken),
        failure => new DescribePackageOutcome.Failed(failure),
        cancellationToken);

    /// <summary>Reads a text of a package.</summary>
    public Task<ReadPackageTextOutcome> ReadTextAsync(ReadPackageTextRequest request, CancellationToken cancellationToken) => AnswerAsync<ReadPackageTextOutcome>(
        request.Folder,
        () => PackageContentReader.ReadTextAsync(PackageConfiguration.Load(request.Folder), _connections, request, cancellationToken),
        failure => new ReadPackageTextOutcome.Failed(failure),
        cancellationToken);

    /// <summary>Reads the picture of a package.</summary>
    public Task<ReadPackageIconOutcome> ReadIconAsync(ReadPackageIconRequest request, CancellationToken cancellationToken) => AnswerAsync<ReadPackageIconOutcome>(
        request.Folder,
        () => PackageContentReader.ReadIconAsync(PackageConfiguration.Load(request.Folder), _connections, request, cancellationToken),
        failure => new ReadPackageIconOutcome.Failed(failure),
        cancellationToken);

    /// <summary>Tries out a change to the packages of a project. Asks the sources that a restore asks.</summary>
    public Task<PreparePackageChangeOutcome> PrepareChangeAsync(PreparePackageChangeRequest request, BuildMessageSender sender, CancellationToken cancellationToken) =>
        AnswerAsync<PreparePackageChangeOutcome>(
            request.Folder,
            () => PackageChanger.PrepareAsync(request, sender, cancellationToken),
            failure => new PreparePackageChangeOutcome.Failed(failure),
            cancellationToken);

    // Throws only when the request was cancelled.
    private async Task<TOutcome> AnswerAsync<TOutcome>(string folder, Func<Task<TOutcome>> answer, Func<PackageFailure, TOutcome> fail, CancellationToken cancellationToken)
    {
        try
        {
            FolderSdk.SpeakEnglish();
            FolderSdk.CheckAbsolute(folder);
            if (FolderSdk.FindFileInTheWay(folder) is { } naming)
            {
                return fail(new PackageFailure.SdkBroughtAlong(naming));
            }
            if (!await HasSdkAsync(folder, cancellationToken).ConfigureAwait(false))
            {
                (string? globalJson, string? version) = FolderSdk.RequestOf(folder);
                return fail(new PackageFailure.NoSdk(version, globalJson));
            }
            cancellationToken.ThrowIfCancellationRequested();
            return await answer().ConfigureAwait(false);
        }
        catch (PackageFailureException exception)
        {
            return fail(exception.Failure);
        }
        catch (Exception exception) when (!cancellationToken.IsCancellationRequested)
        {
            string message = PlainWords.Describe(exception);
            // The type of the exception matters only to people who look for a mistake of ours, so it goes to them, without the rest, which could tell a secret.
            await diagnostics.WriteLineAsync($"A request about packages failed: {exception.GetType()}: {message}").ConfigureAwait(false);
            return fail(new PackageFailure.Failed(message));
        }
    }

    // Several first requests can come at once, and one search is enough for them.
    private async Task<bool> HasSdkAsync(string folder, CancellationToken cancellationToken)
    {
        await _sdkGate.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            return await FolderSdk.FindAsync(folder, diagnostics, cancellationToken).ConfigureAwait(false) is not null;
        }
        finally
        {
            _sdkGate.Release();
        }
    }
}
