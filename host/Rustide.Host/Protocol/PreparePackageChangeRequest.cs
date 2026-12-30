using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>
/// Asks a host for packages to try out a change to the packages of a project (NUGET-053). The host answers with one <see cref="PreparePackageChangeResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Folder">The folder whose configuration counts, as in <see cref="ListPackageSourcesRequest"/>.</param>
/// <param name="ProjectPath">The absolute path of the project file.</param>
/// <param name="RestoreFolder">The absolute path of the folder with the notes of the last restore, as in <see cref="RestoreFiles"/>.</param>
/// <param name="Changes">What to change, all of it or nothing: at least one change, at most <see cref="PackageMessageLimits.ChangeCount"/>, and each package once.</param>
/// <param name="MaximumPendingBatchCount">How many batches of output the host may send ahead, at least 1, as in <see cref="BuildSolutionRequest"/>.</param>
/// <param name="CentralProjectPaths">
/// The absolute paths of the other projects whose versions are in the same central file, so that an update reaches them too (NUGET-069), at most
/// <see cref="PackageMessageLimits.CentralProjectCount"/>, or <see langword="null"/>, which is not written, when there are none.
/// </param>
/// <param name="OtherProjects">
/// The changes that the same change of the solution makes to other projects, which count as made when this one builds on them (NUGET-069), at most
/// <see cref="PackageMessageLimits.CentralProjectCount"/> projects, or <see langword="null"/>, which is not written, when there are none.
/// </param>
internal sealed record PreparePackageChangeRequest(
    ulong RequestId,
    string Folder,
    string ProjectPath,
    string RestoreFolder,
    IReadOnlyList<PackageChange> Changes,
    uint MaximumPendingBatchCount,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? CentralProjectPaths = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<OtherProjectChange>? OtherProjects = null) : IMessageToHost;
