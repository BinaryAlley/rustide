using Microsoft.TemplateEngine.Abstractions;
using Microsoft.TemplateEngine.Abstractions.TemplatePackage;

namespace Rustide.Host.Projects;

/// <summary>
/// Tells the template engine which packages with kinds the .NET SDK has. They lie beside the SDKs in the folder
/// <c>templates</c>, which has a folder for each version of .NET that is installed.
/// </summary>
/// <param name="folders">The folders whose packages are offered.</param>
internal sealed class SdkKindPackages(IReadOnlyList<string> folders) : ITemplatePackageProviderFactory
{
    /// <inheritdoc/>
    public Guid Id { get; } = Guid.Parse("7f0c4e3a-8e6b-4d0e-9d52-0d4d6a3c8a01");

    /// <inheritdoc/>
    public string DisplayName => ".NET SDK";

    /// <summary>
    /// Returns the folders for the SDK in <paramref name="sdkFolder"/>: the newest patch of each version of .NET up to the
    /// SDK's own, so that a project for an older .NET can be made as well (NEWPROJ-036).
    /// </summary>
    public static IReadOnlyList<string> FoldersOf(string sdkFolder)
    {
        DirectoryInfo sdk = new(Path.TrimEndingDirectorySeparator(sdkFolder));
        if (sdk.Parent?.Parent is not { } root || VersionOf(sdk.Name) is not { } sdkVersion)
        {
            return [];
        }
        DirectoryInfo packages = new(Path.Combine(root.FullName, "templates"));
        if (!packages.Exists)
        {
            return [];
        }
        return
        [
            .. packages.EnumerateDirectories()
                .Select(folder => (folder.FullName, folder.Name, Version: VersionOf(folder.Name)))
                .Where(folder => folder.Version is not null && (folder.Version.Major, folder.Version.Minor).CompareTo((sdkVersion.Major, sdkVersion.Minor)) <= 0)
                .GroupBy(folder => (folder.Version!.Major, folder.Version.Minor))
                .OrderBy(group => group.Key)
                // A release comes after the previews of its version, and those come after each other by name.
                .Select(group => group.OrderBy(folder => folder.Version).ThenBy(folder => !folder.Name.Contains('-')).ThenBy(folder => folder.Name, StringComparer.Ordinal).Last().FullName),
        ];
    }

    /// <inheritdoc/>
    public ITemplatePackageProvider CreateProvider(IEngineEnvironmentSettings settings) => new Provider(this, folders);

    private static Version? VersionOf(string name) => Version.TryParse(name.Split('-')[0], out Version? version) ? version : null;

    private sealed class Provider(ITemplatePackageProviderFactory factory, IReadOnlyList<string> folders) : ITemplatePackageProvider
    {
        /// <summary>Never happens: the host answers one request and ends.</summary>
        public event Action? TemplatePackagesChanged
        {
            add { }
            remove { }
        }

        public ITemplatePackageProviderFactory Factory => factory;

        public Task<IReadOnlyList<ITemplatePackage>> GetAllTemplatePackagesAsync(CancellationToken cancellationToken) => Task.FromResult<IReadOnlyList<ITemplatePackage>>(
            [.. folders.SelectMany(folder => Directory.EnumerateFiles(folder, "*.nupkg")).Order(StringComparer.Ordinal).Select(file => new TemplatePackage(this, file, File.GetLastWriteTimeUtc(file)))]);
    }
}
