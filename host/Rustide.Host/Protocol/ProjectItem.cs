namespace Rustide.Host.Protocol;

/// <summary>A file or folder that a project includes, as MSBuild evaluated it.</summary>
/// <param name="ItemType">The MSBuild item type, such as <c>Compile</c>, <c>None</c> or <c>Folder</c>.</param>
/// <param name="Path">The absolute path of the file or folder.</param>
/// <param name="Link">The <c>Link</c> metadata, where the item appears when that differs from its location on disk.</param>
/// <param name="DependentUpon">The <c>DependentUpon</c> metadata, as written in the project.</param>
internal sealed record ProjectItem(string ItemType, string Path, string? Link, string? DependentUpon);
