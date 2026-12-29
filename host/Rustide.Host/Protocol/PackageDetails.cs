namespace Rustide.Host.Protocol;

/// <summary>
/// Everything the details show about a version of a package (NUGET-020, NUGET-026). What nobody says is <see langword="null"/>; a package on this computer
/// knows neither its owners nor its downloads, for example.
/// </summary>
/// <param name="Package">The version, spelled as the package spells it.</param>
/// <param name="Description">The author's description.</param>
/// <param name="Authors">The authors, as the package names them. Anybody can write anything there.</param>
/// <param name="Owners">Who the package belongs to at the source, at most <see cref="PackageMessageLimits.OwnerCount"/>.</param>
/// <param name="IsNameReserved">Whether the source has reserved the name for its owner.</param>
/// <param name="License">The license.</param>
/// <param name="MustAcceptLicense">Whether the license has to be accepted before the package is installed (NUGET-033).</param>
/// <param name="DownloadCount">How often it was downloaded.</param>
/// <param name="PublishedDate">The day on which it was published, in universal time, such as <c>2026-12-29</c>.</param>
/// <param name="ProjectAddress">The address of the project's page, which the author chose.</param>
/// <param name="SourcePageAddress">The address of the package's page at the source.</param>
/// <param name="ReportAddress">The address at which the package can be reported.</param>
/// <param name="Deprecation">What the author says about it, if it is deprecated.</param>
/// <param name="Vulnerabilities">Its known weaknesses, at most <see cref="PackageMessageLimits.WarningCount"/>.</param>
/// <param name="DependencyGroups">The packages it needs, for each framework that it names, at most <see cref="PackageMessageLimits.FrameworkCount"/> groups.</param>
/// <param name="LeftOutDependencyCount">How many dependencies are missing, because they are past a limit.</param>
internal sealed record PackageDetails(
    PackageIdentity Package,
    string? Description,
    string? Authors,
    IReadOnlyList<PackageOwner> Owners,
    bool IsNameReserved,
    PackageLicense? License,
    bool MustAcceptLicense,
    ulong? DownloadCount,
    string? PublishedDate,
    string? ProjectAddress,
    string? SourcePageAddress,
    string? ReportAddress,
    PackageDeprecation? Deprecation,
    IReadOnlyList<PackageVulnerability> Vulnerabilities,
    IReadOnlyList<PackageDependencyGroup> DependencyGroups,
    uint LeftOutDependencyCount);
