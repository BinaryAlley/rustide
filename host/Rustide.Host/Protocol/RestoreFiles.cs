using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>The files that say whether the packages of a project have to be restored.</summary>
/// <param name="Folder">The absolute path of the folder that a restore of the project writes to.</param>
/// <param name="Inputs">
/// The absolute paths of the files that decide which packages the project needs and where they come from, beginning with the project file, or none when they
/// are more than <see cref="MaximumInputCount"/>, which says that they are not known.
/// </param>
/// <param name="CentralVersionsFile">
/// The absolute path of the file that has the versions of the packages for several projects, or <see langword="null"/>, which is not written, when the project has
/// them itself (NUGET-057).
/// </param>
internal sealed record RestoreFiles(
    string Folder,
    IReadOnlyList<string> Inputs,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? CentralVersionsFile = null)
{
    /// <summary>How many files may decide about the packages of one project.</summary>
    public const int MaximumInputCount = 10_000;
}
