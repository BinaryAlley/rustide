namespace Rustide.Host.Protocol;

/// <summary>
/// How much the messages about packages can hold (NUGET-065 in specs/packages/nuget-window.md). A message past one of these limits is no message for either
/// side. Lengths are counted in characters: Unicode code points, not UTF-16 units.
/// </summary>
internal static class PackageMessageLimits
{
    /// <summary>The length of an address, and of the expression of a license.</summary>
    public const int AddressLength = 2_048;

    /// <summary>The packages in one change.</summary>
    public const int ChangeCount = 100;

    /// <summary>The packages in one check.</summary>
    public const int CheckedCount = 100;

    /// <summary>The configuration files in a list.</summary>
    public const int ConfigurationFileCount = 256;

    /// <summary>The dependencies of a version, for all frameworks together.</summary>
    public const int DependencyCount = 1_000;

    /// <summary>The length of the description in the details, of a deprecation's or a failure's message, and of a line of output.</summary>
    public const int DescriptionLength = 4_096;

    /// <summary>The frameworks of a project, a package or an effect.</summary>
    public const int FrameworkCount = 100;

    /// <summary>The size of a picture in bytes, before it is written in Base64.</summary>
    public const int IconBytes = 1_048_576;

    /// <summary>The packages of a project, and those that a change affects.</summary>
    public const int InstalledCount = 10_000;

    /// <summary>The length of the name of a package, a source, an owner or a framework, of a version or a range, and of a date.</summary>
    public const int NameLength = 256;

    /// <summary>The owners of a package, and those that need one.</summary>
    public const int OwnerCount = 32;

    /// <summary>The other projects whose versions are in the same central file.</summary>
    public const int CentralProjectCount = 10_000;

    /// <summary>The length of a README or a license.</summary>
    public const int PackageTextLength = 262_144;

    /// <summary>The length of a path.</summary>
    public const int PathLength = 32_767;

    /// <summary>The results in one part.</summary>
    public const int ResultCount = 100;

    /// <summary>The length of the text of a search.</summary>
    public const int SearchLength = 1_024;

    /// <summary>The results that a search can leave out.</summary>
    public const int SkippedResultCount = 10_000;

    /// <summary>The sources in a list.</summary>
    public const int SourceCount = 256;

    /// <summary>The length of the description in a row, and of the authors.</summary>
    public const int SummaryLength = 512;

    /// <summary>The versions of a package.</summary>
    public const int VersionCount = 5_000;

    /// <summary>The time for asking a source, in milliseconds.</summary>
    public const int WaitMilliseconds = 100_000;

    /// <summary>The vulnerabilities of a version, and the reasons of a deprecation.</summary>
    public const int WarningCount = 32;
}
