namespace Rustide.Host.Protocol;

/// <summary>
/// Asks a host for packages which packages a project has (NUGET-050). The host reads what the last restore wrote and the packages on this computer; it
/// evaluates no project and asks no source. It answers with one <see cref="ListInstalledPackagesResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Folder">The folder whose configuration counts, as in <see cref="ListPackageSourcesRequest"/>.</param>
/// <param name="ProjectPath">The absolute path of the project file. Notes about another project count as none.</param>
/// <param name="RestoreFolder">The absolute path of the folder with the notes of the last restore, as in <see cref="RestoreFiles"/>.</param>
internal sealed record ListInstalledPackagesRequest(ulong RequestId, string Folder, string ProjectPath, string RestoreFolder) : IMessageToHost;
