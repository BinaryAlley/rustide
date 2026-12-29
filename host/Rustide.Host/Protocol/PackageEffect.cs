namespace Rustide.Host.Protocol;

/// <summary>What a change does to one package of the project.</summary>
/// <param name="Name">The name.</param>
/// <param name="VersionBefore">The version before, or <see langword="null"/> when the package comes new.</param>
/// <param name="VersionAfter">The version afterwards, or <see langword="null"/> when the package goes. At least one of the two is there.</param>
/// <param name="Frameworks">The target frameworks for which this happens, at most <see cref="PackageMessageLimits.FrameworkCount"/>. There is at least one.</param>
internal sealed record PackageEffect(string Name, string? VersionBefore, string? VersionAfter, IReadOnlyList<string> Frameworks);
