namespace Rustide.Host.Protocol;

/// <summary>A project as one build sees it.</summary>
/// <param name="Number">The project's number in this build, counted from 1 in the order in which projects start or need no building.</param>
/// <param name="Path">The absolute path of the project file.</param>
/// <param name="Configuration">The project's own configuration, if the solution names one for it.</param>
/// <param name="Platform">The project's own platform, if the solution names one for it.</param>
internal sealed record BuildProject(uint Number, string Path, string? Configuration, string? Platform);
