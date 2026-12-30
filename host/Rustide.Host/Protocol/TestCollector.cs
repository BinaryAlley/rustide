namespace Rustide.Host.Protocol;

/// <summary>A collector of the test platform, and what the host does for it.</summary>
/// <param name="Name">The name by which the test platform knows it.</param>
/// <param name="InProcessTypeName">The type of its part inside the test program, with its namespace.</param>
/// <param name="AssemblyPath">The absolute path of its assembly, for tests of .NET.</param>
/// <param name="DotnetFrameworkAssemblyPath">The same for tests of the .NET Framework, or <see langword="null"/> when it cannot take part in those.</param>
/// <param name="Settings">Its settings, in order.</param>
/// <param name="FilesFolder">Where the host moves the files that it leaves.</param>
/// <param name="KeptFolder">Where the host keeps the originals of files that it changes.</param>
/// <param name="KeptAssemblyNames">The names of the assemblies, without an extension, that it may change beside a test project's built file.</param>
internal sealed record TestCollector(
    string Name,
    string InProcessTypeName,
    string AssemblyPath,
    string? DotnetFrameworkAssemblyPath,
    IReadOnlyList<TestCollectorSetting> Settings,
    string FilesFolder,
    string KeptFolder,
    IReadOnlyList<string> KeptAssemblyNames);
