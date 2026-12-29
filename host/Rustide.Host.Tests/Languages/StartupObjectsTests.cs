using Microsoft.CodeAnalysis;
using Rustide.Host.Languages;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="StartupObjects"/> (PROJPROP-041, "Startup object").</summary>
public sealed class StartupObjectsTests
{
    /// <summary>Covers PROJPROP-041: only what a program can start with is listed.</summary>
    [Theory]
    [InlineData("no parameters", "namespace River; class Gate { static void Main() { } }", "River.Gate")]
    [InlineData("arguments and a number", "class Gate { static int Main(string[] arguments) => 0; }", "Gate")]
    [InlineData("a task", "class Gate { static async System.Threading.Tasks.Task Main() { } }", "Gate")]
    [InlineData("a task of a number", "class Gate { static async System.Threading.Tasks.Task<int> Main() => 0; }", "Gate")]
    [InlineData("a type in another", "class Gate { class Lock { static void Main() { } } }", "Gate.Lock")]
    [InlineData("two types, sorted", "class Lock { static void Main() { } } class Gate { static void Main() { } }", "Gate,Lock")]
    [InlineData("not static", "class Gate { void Main() { } }", "")]
    [InlineData("generic", "class Gate { static void Main<T>() { } }", "")]
    [InlineData("a generic type", "class Gate<T> { static void Main() { } }", "")]
    [InlineData("another parameter", "class Gate { static void Main(int count) { } }", "")]
    [InlineData("another result", "class Gate { static string Main() => \"\"; }", "")]
    public async Task FindAsync_WhenAProjectHasTypes_ShouldReturnThoseAProgramCanStartWith(string name, string code, string expected)
    {
        // Arrange
        using AdhocWorkspace workspace = new();
        MetadataReference core = MetadataReference.CreateFromFile(typeof(object).Assembly.Location);
        Project project = workspace.AddProject("Gate", LanguageNames.CSharp).AddMetadataReference(core).AddDocument("Gate.cs", code).Project;

        // Act
        IReadOnlyList<string> found = await StartupObjects.FindAsync(project, CancellationToken.None);

        // Assert
        Assert.True(string.Join(',', found) == expected, $"{name}: {string.Join(',', found)}");
    }
}
