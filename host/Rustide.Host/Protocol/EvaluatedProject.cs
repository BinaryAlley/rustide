using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>What MSBuild evaluation found in one project: its kind, its files and folders, and what it depends on.</summary>
/// <param name="IsWebProject">Whether the project uses the web SDK.</param>
/// <param name="IsTestProject">Whether the project is a test project.</param>
/// <param name="IsSdkStyle">Whether the project is an SDK-style project.</param>
/// <param name="PropertiesFolder">The folder, relative to the project folder, that holds the project's properties files, if any.</param>
/// <param name="TargetFrameworks">The target frameworks, such as <c>net10.0</c>.</param>
/// <param name="RootNamespace">The namespace that the code of a new file begins with, if the project has one.</param>
/// <param name="LanguageVersion">The version of the project's language, as the project or its SDK names it, such as <c>14.0</c> or <c>latest</c>; the lowest one when its target frameworks have several.</param>
/// <param name="Items">The files and folders the project shows.</param>
/// <param name="ItemPatterns">The patterns by which the project includes files it does not name, in the order it evaluates them.</param>
/// <param name="PackageReferences">The packages the project references.</param>
/// <param name="ProjectReferences">The absolute paths of the projects the project references.</param>
/// <param name="FrameworkReferences">The shared frameworks the project references, such as <c>Microsoft.AspNetCore.App</c>.</param>
/// <param name="Analyzers">The absolute paths of the analyzer assemblies the project references.</param>
/// <param name="StartTarget">How the program that the project builds is started; <see langword="null"/> for a project that builds no program.</param>
/// <param name="Restore">The files that say whether the project's packages have to be restored, or <see langword="null"/> when nothing is ever restored for it.</param>
/// <param name="InputFiles">The absolute paths of the files outside the .NET SDK that the evaluation read, or would have read if they had been there; <see langword="null"/> when they are not known, and then not written.</param>
/// <param name="AssemblyName">The name of the assembly that the project builds, without an extension; <see langword="null"/> when nothing names one, and then not written.</param>
internal sealed record EvaluatedProject(
    bool IsWebProject,
    bool IsTestProject,
    bool IsSdkStyle,
    string? PropertiesFolder,
    IReadOnlyList<string> TargetFrameworks,
    string? RootNamespace,
    string? LanguageVersion,
    IReadOnlyList<ProjectItem> Items,
    IReadOnlyList<ItemPattern> ItemPatterns,
    IReadOnlyList<PackageReference> PackageReferences,
    IReadOnlyList<string> ProjectReferences,
    IReadOnlyList<string> FrameworkReferences,
    IReadOnlyList<string> Analyzers,
    StartTarget? StartTarget,
    RestoreFiles? Restore,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? InputFiles = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? AssemblyName = null);
