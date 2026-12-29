namespace Rustide.Host.Protocol;

/// <summary>A configuration and a platform of a project, as the project names them.</summary>
/// <param name="Configuration">The configuration, such as <c>Debug</c>.</param>
/// <param name="Platform">The platform, such as <c>AnyCPU</c>.</param>
internal sealed record ConfigurationPair(string Configuration, string Platform);
