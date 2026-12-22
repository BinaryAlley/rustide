namespace Rustide.Host.Testing;

/// <summary>What a test project builds for one of its target frameworks: the file its tests are found in and run from.</summary>
/// <param name="ProjectPath">The absolute path of the project file.</param>
/// <param name="TargetFramework">The target framework, such as <c>net10.0</c>.</param>
/// <param name="AssemblyPath">The absolute path of the file the project builds, whether it exists or not; empty when the project names none.</param>
/// <param name="IsTestingPlatformApplication">Whether the project says that it runs its tests itself, with Microsoft.Testing.Platform.</param>
/// <param name="IsForDotNetFramework">Whether the target framework is a .NET Framework, for which the test platform brings the program that loads the tests.</param>
internal sealed record TestTarget(string ProjectPath, string TargetFramework, string AssemblyPath, bool IsTestingPlatformApplication, bool IsForDotNetFramework)
{
    /// <summary>Whether the built file is there, so that its tests can be found.</summary>
    public bool IsBuilt => AssemblyPath.Length > 0 && File.Exists(AssemblyPath);

    /// <summary>
    /// Whether only the project itself can run its tests: it says that it does, and the program that the test platform
    /// starts to load the tests of a .NET project, which a project that the platform can run has among its built files, is
    /// not there.
    /// </summary>
    public bool RunsItsTestsOnlyItself =>
        IsTestingPlatformApplication && !IsForDotNetFramework && !File.Exists(Path.Combine(Path.GetDirectoryName(AssemblyPath) ?? "", "testhost.dll"));
}
