namespace Rustide.Host.Protocol;

/// <summary>The tests of one project that a <see cref="RunTestsRequest"/> chooses.</summary>
/// <param name="ProjectPath">The absolute path of the project file.</param>
/// <param name="TargetFramework">The target framework to run, such as <c>net10.0</c>, or <see langword="null"/> for each one the project has.</param>
/// <param name="TestIdentifiers">
/// The <see cref="DiscoveredTest.Identifier"/>s of the tests to run, or <see langword="null"/> for all tests of the
/// project. One that names no test any more is not an error; the response counts it.
/// </param>
internal sealed record TestProjectSelection(string ProjectPath, string? TargetFramework, IReadOnlyList<string>? TestIdentifiers);
