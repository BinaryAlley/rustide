namespace Rustide.Host.Protocol;

/// <summary>
/// Tells the host that files were made on disk which a project compiles, so that the language services know them before the
/// project is evaluated again.
/// </summary>
/// <param name="ProjectPath">The absolute path of the project file.</param>
/// <param name="Paths">The absolute paths of the new files.</param>
internal sealed record SourceFilesAddedNotification(string ProjectPath, IReadOnlyList<string> Paths) : IMessageToHost;
