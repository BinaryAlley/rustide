using System.Text.RegularExpressions;
using NuGet.Common;
using NuGet.Configuration;
using NuGet.Packaging;
using NuGet.Versioning;
using Rustide.Host.Protocol;
using PackageSource = Rustide.Host.Protocol.PackageSource;

namespace Rustide.Host.Packages;

/// <summary>What the NuGet configuration files say that count for a folder: the sources, which names may be asked of which, and where the packages of this computer lie.</summary>
internal sealed class PackageConfiguration
{
    // The longest name for which NuGet looks into the mapping.
    private const int MappedNameLength = 100;

    private readonly ISettings _settings;
    private readonly PackageSourceMapping _mapping;
    private readonly IReadOnlyList<NamedSource> _sources;

    private PackageConfiguration(ISettings settings, IEnumerable<NuGet.Configuration.PackageSource> sources)
    {
        _settings = settings;
        _mapping = PackageSourceMapping.GetPackageSourceMapping(settings);
        _sources = Name(sources);
    }

    /// <summary>The files themselves.</summary>
    public ISettings Settings => _settings;

    /// <summary>The sources that are switched on, in their order.</summary>
    public IEnumerable<NamedSource> EnabledSources => _sources.Where(source => source.Source.IsEnabled);

    /// <summary>Reads the configuration files, each time anew, because the user may have changed them.</summary>
    /// <param name="folder">The absolute path of the folder.</param>
    /// <returns>What they say.</returns>
    /// <exception cref="NuGetConfigurationException">Thrown when a file cannot be read.</exception>
    public static PackageConfiguration Load(string folder)
    {
        ISettings settings = NuGet.Configuration.Settings.LoadDefaultSettings(folder);
        return new PackageConfiguration(settings, new PackageSourceProvider(settings).LoadPackageSources());
    }

    /// <summary>Lists the configuration files that count for a folder, the one with the highest priority first (OPTNUGET-012).</summary>
    /// <param name="folder">The absolute path of the folder, or <see langword="null"/> for the files of the user and of the computer alone.</param>
    /// <returns>The files, at most as many as a message can hold.</returns>
    /// <exception cref="NuGetConfigurationException">Thrown when a file cannot be read.</exception>
    public static IReadOnlyList<PackageFile> ListFiles(string? folder)
    {
        HashSet<string> machineWide = [.. new XPlatMachineWideSetting().Settings.GetConfigFilePaths()];
        return
        [
            .. NuGet.Configuration.Settings.LoadDefaultSettings(folder).GetConfigFilePaths()
                .Take(PackageMessageLimits.ConfigurationFileCount)
                .Select(path => new PackageFile(path, machineWide.Contains(path))),
        ];
    }

    /// <summary>Returns the same configuration with <paramref name="more"/> sources behind its own, which then have names too.</summary>
    public PackageConfiguration With(IEnumerable<NuGet.Configuration.PackageSource> more) => new(_settings, _sources.Select(source => source.Source).Concat(more));

    /// <summary>Returns the sources as the frontend is told about them.</summary>
    public IReadOnlyList<PackageSource> ListSources() => [.. _sources.Select(source => new PackageSource(source.Name, source.Place, source.Source.IsEnabled))];

    /// <summary>Returns the source <paramref name="name"/>.</summary>
    /// <exception cref="PackageFailureException">Thrown when there is none or it is switched off.</exception>
    public NamedSource Find(string name) =>
        _sources.FirstOrDefault(source => source.Source.IsEnabled && source.Name.Equals(name, StringComparison.OrdinalIgnoreCase))
        ?? throw new PackageFailureException(new PackageFailure.UnknownSource());

    /// <summary>Returns whether <paramref name="source"/> may be asked about the package <paramref name="packageName"/> (NUGET-062).</summary>
    public bool IsMapped(string packageName, NamedSource source) =>
        !_mapping.IsEnabled
        || (packageName.Length <= MappedNameLength && _mapping.GetConfiguredPackageSources(packageName).Contains(source.Source.Name, StringComparer.OrdinalIgnoreCase));

    /// <summary>Checks that <paramref name="source"/> may be asked about the package <paramref name="packageName"/>.</summary>
    /// <exception cref="PackageFailureException">Thrown when it may not.</exception>
    public void CheckMapped(string packageName, NamedSource source)
    {
        if (!IsMapped(packageName, source))
        {
            throw new PackageFailureException(new PackageFailure.NotMapped());
        }
    }

    /// <summary>Opens a package that a restore has unpacked on this computer.</summary>
    /// <param name="name">The name, one that NuGet allows.</param>
    /// <param name="version">The version.</param>
    /// <param name="moreFolders">More folders in which packages may lie.</param>
    /// <returns>The files of the package, or <see langword="null"/> when it is not there.</returns>
    public PackageFiles? OpenUnpacked(string name, NuGetVersion version, IEnumerable<string>? moreFolders = null)
    {
        string[] folders = [SettingsUtility.GetGlobalPackagesFolder(_settings), .. SettingsUtility.GetFallbackPackageFolders(_settings), .. moreFolders ?? []];
        foreach (string folder in folders)
        {
            VersionFolderPathResolver places = new(folder);
            // These are the last files that NuGet writes, so without them the package is not there as a whole. Old versions wrote only the second.
            if (File.Exists(places.GetNupkgMetadataPath(name, version)) || File.Exists(places.GetHashPath(name, version)))
            {
                return PackageFiles.OfFolder(places.GetInstallPath(name, version), places.GetManifestFilePath(name, version));
            }
        }
        return null;
    }

    /// <summary>Returns the words of <paramref name="exception"/> as the frontend may read them: the names of sources in place of their addresses, and neither an account nor a password (NUGET-061).</summary>
    public string Describe(Exception exception) => Describe(PlainWords.Join(exception));

    /// <summary>Returns <paramref name="text"/>, words of NuGet, as the frontend may read it, like those of an exception.</summary>
    public string Describe(string text)
    {
        foreach ((string address, string name) in _sources
            .Where(source => source.Folder is null)
            .SelectMany(source => new[] { source.Source.Source, source.Source.SourceUri.AbsoluteUri, source.Source.SourceUri.ToString() }.Select(address => (address, source.Name)))
            .OrderByDescending(replaced => replaced.address.Length))
        {
            text = text.Replace(address, name, StringComparison.OrdinalIgnoreCase);
        }
        text = PlainWords.ShortenAddresses(text);
        foreach (PackageSourceCredential account in _sources.Select(source => source.Source.Credentials).OfType<PackageSourceCredential>())
        {
            text = text.Replace(PasswordOf(account), "…", StringComparison.Ordinal);
            if (!string.IsNullOrEmpty(account.Username))
            {
                // A short name of an account can be a part of any word.
                text = Regex.Replace(text, $@"(?<!\w){Regex.Escape(account.Username)}(?!\w)", "…");
            }
        }
        return PlainWords.Limit(text);
    }

    private static string PasswordOf(PackageSourceCredential account)
    {
        try
        {
            return string.IsNullOrEmpty(account.Password) ? account.PasswordText : account.Password;
        }
        catch (Exception)
        {
            // It is encrypted in a way that this system cannot read, so nobody can have told it.
            return account.PasswordText;
        }
    }

    // Gives the sources the names of NUGET-061 and NUGET-068, and leaves out those that cannot be told.
    private static List<NamedSource> Name(IEnumerable<NuGet.Configuration.PackageSource> sources)
    {
        List<NamedSource> named = [];
        HashSet<string> names = new(StringComparer.OrdinalIgnoreCase);
        foreach (NuGet.Configuration.PackageSource source in sources)
        {
            if (named.Count == PackageMessageLimits.SourceCount)
            {
                break;
            }
            if (PlaceOf(source) is not { } place)
            {
                continue;
            }
            string plain = string.Concat(ShortNameOf(source.Name).Select(character => PlainWords.IsHarmful(character) ? '\uFFFD' : character));
            string name = plain;
            for (int number = 2; names.Contains(name); number++)
            {
                name = $"{plain} ({number})";
            }
            if (PackageFields.IsName(name))
            {
                names.Add(name);
                named.Add(new NamedSource(name, place, source));
            }
        }
        return named;
    }

    private static string ShortNameOf(string name) =>
        name.Contains("://", StringComparison.Ordinal) && Uri.TryCreate(name, UriKind.Absolute, out Uri? address) && !address.IsFile
            ? PackageFields.ServerOf(address)
            : PlainWords.ShortenAddresses(name);

    // A source that is neither a server nor a folder is none for NuGet either.
    private static PackageSourcePlace? PlaceOf(NuGet.Configuration.PackageSource source)
    {
        if (source.IsHttp)
        {
            return Uri.TryCreate(source.Source, UriKind.Absolute, out Uri? address) ? new PackageSourcePlace.Server(PackageFields.ServerOf(address)) : null;
        }
        string folder = UriUtility.GetLocalPath(source.Source);
        return Path.IsPathFullyQualified(folder) && ProjectText.Length(folder) <= PackageMessageLimits.PathLength ? new PackageSourcePlace.Folder(folder) : null;
    }
}
