namespace Rustide.Host.Protocol;

/// <summary>What its author says about a version that should not be used any more (NUGET-013).</summary>
/// <param name="Reasons">Why, each one of <see cref="DeprecationReason"/>, at most <see cref="PackageMessageLimits.WarningCount"/>. A reason that the source does not name is left out.</param>
/// <param name="Message">The author's own words.</param>
/// <param name="Alternative">What to use instead.</param>
internal sealed record PackageDeprecation(IReadOnlyList<string> Reasons, string? Message, PackageAlternative? Alternative);
