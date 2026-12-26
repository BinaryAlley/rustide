using Microsoft.TemplateEngine.Abstractions;
using Microsoft.TemplateEngine.Abstractions.Components;
using Microsoft.TemplateEngine.Abstractions.Installer;
using Microsoft.TemplateEngine.Abstractions.PhysicalFileSystem;
using Microsoft.TemplateEngine.Abstractions.TemplatePackage;
using Microsoft.TemplateEngine.Edge;
using Microsoft.TemplateEngine.Edge.Installers.NuGet;
using Microsoft.TemplateEngine.Edge.Settings;
using Microsoft.TemplateEngine.Edge.Template;

namespace Rustide.Host.Projects;

/// <summary>
/// The template engine of the .NET SDK, the library behind <c>dotnet new</c>, with everything it offers for one folder. It
/// comes from the SDK that <see cref="Evaluation.MSBuildRegistration"/> has registered, so no code may reach this class or
/// another one that uses the engine's types before that.
/// </summary>
internal sealed class ProjectKindEngine : IDisposable
{
    private readonly KindFileSystem _fileSystem;
    private readonly EngineHost _host;
    private readonly IReadOnlyList<string> _sdkPackageFolders;

    private ProjectKindEngine(string sdkFolder, string cacheFolder, string? userSettingsFolder, bool isCacheHidden, CancellationToken cancellationToken)
    {
        SdkVersion = Path.GetFileName(Path.TrimEndingDirectorySeparator(sdkFolder));
        string cache = Path.Combine(cacheFolder, SdkVersion);
        _fileSystem = new KindFileSystem(cache, isCacheHidden, cancellationToken);
        _sdkPackageFolders = SdkKindPackages.FoldersOf(sdkFolder);
        // Without a folder there is nothing to read, and the engine would look for the one of whoever runs the host.
        bool hasUserKinds = userSettingsFolder is not null && Directory.Exists(userSettingsFolder);
        List<(Type, IIdentifiedComponent)> components =
        [
            .. Microsoft.TemplateEngine.Orchestrator.RunnableProjects.Components.AllComponents,
            // Reading the user's packages needs nothing that could install one or reach a server.
            .. Components.AllComponents.Where(component => component.Instance is not NuGetInstallerFactory && (hasUserKinds || component.Type != typeof(ITemplatePackageProviderFactory))),
            (typeof(ITemplatePackageProviderFactory), new SdkKindPackages(_sdkPackageFolders)),
            (typeof(ISdkInfoProvider), new SdkInformation(sdkFolder, SdkVersion)),
        ];
        _host = new EngineHost(SdkVersion, components, _fileSystem);
        DefaultPathInfo paths = new(new DefaultEnvironment(), _host, hasUserKinds ? userSettingsFolder : Path.Combine(cache, "user"), Path.Combine(cache, "host"), cache);
        Settings = new EngineEnvironmentSettings(_host, pathInfo: paths);
    }

    /// <summary>The version of the .NET SDK, such as <c>11.0.101</c>.</summary>
    public string SdkVersion { get; }

    /// <summary>What the engine's own parts are made with.</summary>
    public IEngineEnvironmentSettings Settings { get; }

    /// <summary>Everything that the SDK and the user's packages offer: kinds of projects, solutions, and single files.</summary>
    public IReadOnlyList<ITemplateInfo> Templates { get; private set; } = [];

    /// <summary>Loads the engine and what it offers.</summary>
    /// <param name="sdkFolder">The folder of the registered .NET SDK.</param>
    /// <param name="cacheFolder">The absolute path of the folder for what is remembered. Each version of the SDK has a part of its own there.</param>
    /// <param name="userSettingsFolder">The folder with the user's packages, or <see langword="null"/> to leave them out.</param>
    /// <param name="cancellationToken">Ends the loading, and every later use of the engine.</param>
    /// <returns>The engine.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<ProjectKindEngine> OpenAsync(string sdkFolder, string cacheFolder, string? userSettingsFolder, CancellationToken cancellationToken)
    {
        try
        {
            return await OpenAsync(isCacheHidden: false).ConfigureAwait(false);
        }
        catch (Exception) when (!cancellationToken.IsCancellationRequested)
        {
            // The engine builds a cache that it cannot read again by itself, but not each that is damaged.
            return await OpenAsync(isCacheHidden: true).ConfigureAwait(false);
        }

        async Task<ProjectKindEngine> OpenAsync(bool isCacheHidden)
        {
            ProjectKindEngine engine = new(sdkFolder, cacheFolder, userSettingsFolder, isCacheHidden, cancellationToken);
            try
            {
                using TemplatePackageManager packages = new(engine.Settings);
                engine.Templates = await packages.GetTemplatesAsync(cancellationToken).ConfigureAwait(false);
                // The engine leaves out a package that it could not read, also when that was because of the cancellation.
                cancellationToken.ThrowIfCancellationRequested();
                return engine;
            }
            catch
            {
                engine.Dispose();
                throw;
            }
        }
    }

    /// <summary>Returns whether <paramref name="template"/> came with the SDK and not from the user.</summary>
    public bool IsFromSdk(ITemplateInfo template) => _sdkPackageFolders.Contains(Path.GetDirectoryName(template.MountPointUri), StringComparer.Ordinal);

    /// <summary>Has the engine make what <paramref name="template"/> describes, in memory. Nothing is written, and no step that follows is done.</summary>
    /// <param name="template">One of <see cref="Templates"/>.</param>
    /// <param name="name">The name of what is made.</param>
    /// <param name="folder">The absolute path of the folder it is made for.</param>
    /// <param name="values">The values of options. The others have their defaults.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>What the engine says, and what it made.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public async Task<(ITemplateCreationResult Result, ProducedFiles Files)> ProduceAsync(
        ITemplateInfo template, string name, string folder, IReadOnlyDictionary<string, string?> values, CancellationToken cancellationToken)
    {
        ProducedFiles files = new();
        _fileSystem.Produced = files;
        try
        {
            // What is on the disk already is looked at later, and so it is no reason for the engine to stop.
            ITemplateCreationResult result = await new TemplateCreator(Settings)
                .InstantiateAsync(template, name, fallbackName: null, folder, values, forceCreation: true, cancellationToken: cancellationToken)
                .ConfigureAwait(false);
            // The engine takes a cancellation for an error of the kind.
            cancellationToken.ThrowIfCancellationRequested();
            return (result, files);
        }
        finally
        {
            _fileSystem.Produced = null;
        }
    }

    /// <inheritdoc/>
    public void Dispose()
    {
        Settings.Dispose();
        _host.Dispose();
    }

    /// <summary>Rustide as the engine sees it. A kind that knows nothing of Rustide treats it like <c>dotnet new</c>.</summary>
    private sealed class EngineHost(string version, IReadOnlyList<(Type, IIdentifiedComponent)> components, IPhysicalFileSystem fileSystem)
        : DefaultTemplateEngineHost("rustide", version, new Dictionary<string, string> { ["prefs:language"] = "C#" }, components, ["dotnetcli"]), ITemplateEngineHost
    {
        IPhysicalFileSystem ITemplateEngineHost.FileSystem => fileSystem;

        void ITemplateEngineHost.VirtualizeDirectory(string path) => throw new NotSupportedException("The files of the engine are in memory anyway.");
    }

    /// <summary>Tells kinds that are only for some versions of the .NET SDK which one this is.</summary>
    private sealed class SdkInformation(string sdkFolder, string sdkVersion) : ISdkInfoProvider
    {
        public Guid Id { get; } = Guid.Parse("0f5a0a0c-6c54-4c40-9c5e-5a6a5f0f3b11");

        public Task<string> GetCurrentVersionAsync(CancellationToken cancellationToken) => Task.FromResult(sdkVersion);

        public Task<IEnumerable<string>> GetInstalledVersionsAsync(CancellationToken cancellationToken) =>
            Task.FromResult(new DirectoryInfo(Path.TrimEndingDirectorySeparator(sdkFolder)).Parent?.EnumerateDirectories().Select(folder => folder.Name) ?? [sdkVersion]);

        public string ProvideConstraintRemedySuggestion(IReadOnlyList<string> supportedVersions, IReadOnlyList<string> viableInstalledVersions) => "";
    }
}
