namespace Rustide.Host.Protocol;

/// <summary>A test that was found.</summary>
/// <param name="Identifier">
/// Names the test among all tests of the solution, and stays the same in later requests while its project, target
/// framework and names stay the same. The frontend does not take it apart.
/// </param>
/// <param name="FullyQualifiedName">Namespace, class and method, such as <c>Shop.Tests.CartTests.Adds_the_price</c>. The cases of one method share it.</param>
/// <param name="Name">What the list shows: the method's name, for a case with its arguments, or the name its author gave it.</param>
/// <param name="NamespaceName">The namespace of its class, or <see langword="null"/> when it has none or it is not known.</param>
/// <param name="ClassName">The name of its class without the namespace, or <see langword="null"/> when not known.</param>
/// <param name="MethodName">The name of its method, or <see langword="null"/> when not known.</param>
/// <param name="SourcePath">The absolute path of the file with its method, or <see langword="null"/> when not known.</param>
/// <param name="SourceLine">The line of its method in that file, the first line being 1; <see langword="null"/> exactly when <paramref name="SourcePath"/> is.</param>
/// <param name="Traits">Its traits, in the order the test platform reports them.</param>
internal sealed record DiscoveredTest(
    string Identifier,
    string FullyQualifiedName,
    string Name,
    string? NamespaceName,
    string? ClassName,
    string? MethodName,
    string? SourcePath,
    uint? SourceLine,
    IReadOnlyList<TestTrait> Traits);
