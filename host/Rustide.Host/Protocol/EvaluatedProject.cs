namespace Rustide.Host.Protocol;

/// <summary>What MSBuild evaluation found in one project: its kind, its files and folders, and what it depends on.</summary>
/// <param name="IsWebProject">Whether the project uses the web SDK.</param>
/// <param name="IsTestProject">Whether the project is a test project.</param>
/// <param name="IsSdkStyle">Whether the project is an SDK-style project.</param>
/// <param name="PropertiesFolder">The folder, relative to the project folder, that holds the project's properties files, if any.</param>
/// <param name="TargetFrameworks">The target frameworks, such as <c>net10.0</c>.</param>
/// <param name="Items">The files and folders the project shows.</param>
/// <param name="PackageReferences">The packages the project references.</param>
/// <param name="ProjectReferences">The absolute paths of the projects the project references.</param>
/// <param name="FrameworkReferences">The shared frameworks the project references, such as <c>Microsoft.AspNetCore.App</c>.</param>
/// <param name="Analyzers">The absolute paths of the analyzer assemblies the project references.</param>
internal sealed record EvaluatedProject(
    bool IsWebProject,
    bool IsTestProject,
    bool IsSdkStyle,
    string? PropertiesFolder,
    IReadOnlyList<string> TargetFrameworks,
    IReadOnlyList<ProjectItem> Items,
    IReadOnlyList<PackageReference> PackageReferences,
    IReadOnlyList<string> ProjectReferences,
    IReadOnlyList<string> FrameworkReferences,
    IReadOnlyList<string> Analyzers);
