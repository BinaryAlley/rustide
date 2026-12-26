namespace Rustide.Host.Protocol;

/// <summary>The files that say whether the packages of a project have to be restored.</summary>
/// <param name="Folder">The absolute path of the folder that a restore of the project writes to.</param>
/// <param name="Inputs">The absolute paths of the files that decide which packages the project needs and where they come from, beginning with the project file.</param>
internal sealed record RestoreFiles(string Folder, IReadOnlyList<string> Inputs);
