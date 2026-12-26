namespace Rustide.Host.Protocol;

/// <summary>The empty solution that a <see cref="CreateProjectRequest"/> has made. The frontend adds the projects to it.</summary>
/// <param name="Name">The name of the solution. The SDK decides the extension of its file.</param>
/// <param name="Folder">The absolute path of the folder for the solution file. It need not exist and can be that of the project.</param>
internal sealed record NewSolution(string Name, string Folder);
