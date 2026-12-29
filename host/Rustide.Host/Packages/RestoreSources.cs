using System.Reflection;
using NuGet.Configuration;
using NuGet.ProjectModel;
using NuGet.Protocol;
using NuGet.Protocol.Core.Types;

namespace Rustide.Host.Packages;

/// <summary>
/// The sources that a restore of a project would ask now (NUGET-069), such that NuGet asks them our way: with the limits, the redirections and the accounts of
/// <see cref="SourceHandler"/>.
/// </summary>
internal sealed class RestoreSources : IDisposable
{
    private readonly CredentialPrograms _programs = new();
    private readonly SourceConnections _connections = new(canSignIn: true);
    private readonly SourceTroubles _troubles = new();
    private readonly IReadOnlyList<NamedSource> _sources;

    private RestoreSources(PackageConfiguration configuration, IReadOnlyList<PackageSource> asked, IReadOnlyList<PackageSource> audits, CancellationToken end)
    {
        // NuGet tells sources apart by their addresses.
        PackageSource[] all = [.. asked.Concat(audits).DistinctBy(source => source.Source)];
        Configuration = configuration.With(all.ExceptBy(configuration.EnabledSources.Select(source => source.Source.Source), source => source.Source));
        // One that cannot be told is not asked.
        _sources = [.. Configuration.EnabledSources.IntersectBy(all.Select(source => source.Source), source => source.Source.Source)];
        HashSet<string> told = [.. _sources.Select(source => source.Source.Source)];
        Asked = [.. asked.Where(source => told.Contains(source.Source))];
        // NuGet must not find the other sources by itself, since it would make connections of its own to them.
        IPackageSourceProvider known = DispatchProxy.Create<IPackageSourceProvider, KnownSources>();
        ((KnownSources)known).Audits = [.. audits.Where(source => told.Contains(source.Source))];
        Provider = new CachingSourceProvider(known);
        foreach (NamedSource source in _sources)
        {
            Provider.AddSourceRepository(SourceRepositories.Open(source, source.Folder is null ? HandlerFor(source, end) : null));
        }
    }

    /// <summary>The configuration, which knows the names of all these sources.</summary>
    public PackageConfiguration Configuration { get; }

    /// <summary>The sources of packages.</summary>
    public IReadOnlyList<PackageSource> Asked { get; }

    /// <summary>Gives NuGet the way to each of the sources.</summary>
    public CachingSourceProvider Provider { get; }

    /// <summary>
    /// Finds the sources for <paramref name="project"/>, and writes them and the folders of the packages into it. What the notes say counts as long as the configuration files
    /// are the same as then, because a project can name sources and folders of its own; otherwise the files count, with the folders with packages that the notes name.
    /// </summary>
    /// <param name="configuration">The configuration as it is now.</param>
    /// <param name="project">The notes of the last restore.</param>
    /// <param name="notedAt">When they were written, in UTC.</param>
    /// <param name="end">Ends the reading of answers.</param>
    /// <exception cref="PackageFailureException">Thrown when the files hold a password that cannot be read on this computer.</exception>
    public static RestoreSources Follow(PackageConfiguration configuration, ProjectRestoreMetadata project, DateTime notedAt, CancellationToken end)
    {
        PackageSource[] own = [.. configuration.EnabledSources.Select(source => source.Source)];
        IList<string> files = configuration.Settings.GetConfigFilePaths();
        bool isSame = files.Order(StringComparer.Ordinal).SequenceEqual(project.ConfigFilePaths.Order(StringComparer.Ordinal)) && files.All(file => File.GetLastWriteTimeUtc(file) <= notedAt);
        PackageSource[] asked;
        if (isSame)
        {
            asked = [.. project.Sources.Select(noted => own.FirstOrDefault(source => source.Source == noted.Source) ?? noted)];
        }
        else
        {
            asked = [.. own, .. project.Sources.Where(noted => noted.IsLocal && Directory.Exists(noted.Source)).ExceptBy(own.Select(source => source.Source), noted => noted.Source)];
            project.PackagesPath = SettingsUtility.GetGlobalPackagesFolder(configuration.Settings);
            project.FallbackFolders = [.. SettingsUtility.GetFallbackPackageFolders(configuration.Settings)];
            project.ConfigFilePaths = files;
        }
        RestoreSources sources = new(configuration, asked, [.. new PackageSourceProvider(configuration.Settings).LoadAuditSources().Where(source => source.IsEnabled)], end);
        project.Sources = [.. sources.Asked];
        return sources;
    }

    /// <summary>Returns what is wrong with a source after NuGet could not ask all of them.</summary>
    /// <returns>One of <see cref="Protocol.PackageSourceTrouble"/>, or <see langword="null"/> when nothing is known of any trouble.</returns>
    public string? FindTrouble() =>
        _troubles.Any ?? (_sources.Any(source => source.Folder is { } folder && !Directory.Exists(folder)) ? Protocol.PackageSourceTrouble.Unreachable : null);

    /// <inheritdoc/>
    public void Dispose()
    {
        _connections.Dispose();
        _programs.Dispose();
    }

    private HttpHandlerResourceV3 HandlerFor(NamedSource source, CancellationToken end)
    {
        (HttpClientHandler handler, SourceAccount account) = _connections.For(source);
        SourceSignIn signIn = new(source.Source.SourceUri, account, _programs.FindAccountAsync);
        return new HttpHandlerResourceV3(handler, new SourceHandler(handler, source.Source.IsHttps, end, signIn, _troubles));
    }

    /// <summary>
    /// Tells NuGet of no source but those for warnings about vulnerable packages. It is made while the host runs, because what NuGet wants of it differs between the versions of
    /// NuGet that the host can meet.
    /// </summary>
    internal class KnownSources : DispatchProxy
    {
        /// <summary>The sources for warnings, all of which were given their connections.</summary>
        public IReadOnlyList<PackageSource> Audits { get; set; } = [];

        /// <inheritdoc/>
        protected override object? Invoke(MethodInfo? targetMethod, object?[]? args) => targetMethod?.Name switch
        {
            nameof(IPackageSourceProvider.LoadPackageSources) => Array.Empty<PackageSource>(),
            nameof(IPackageSourceProvider.LoadAuditSources) => Audits,
            _ => throw new NotSupportedException($"NuGet asked for {targetMethod?.Name} while a change was tried out."),
        };
    }
}
