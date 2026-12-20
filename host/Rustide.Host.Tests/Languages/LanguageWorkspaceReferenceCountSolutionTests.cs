using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.CountReferencesAsync"/> over the files and projects of a solution
/// (specs/editor/reference-hints.md).
/// </summary>
public sealed class LanguageWorkspaceReferenceCountSolutionTests(ReferenceSolution solution) : IClassFixture<ReferenceSolution>
{
    [Theory]
    [InlineData("REFHINT-020 a class used in its own project and in another", "Models/Crate.cs", "class Crate", "Crate", 3U)]
    [InlineData("REFHINT-020 a property used in two files of another project", "Models/Crate.cs", "int Weight", "Weight", 2U)]
    [InlineData("REFHINT-020 a file with two target frameworks", "Many/Barrel.cs", "class Barrel", "Barrel", 2U)]
    [InlineData("REFHINT-020 a file that belongs to two projects", "Shared/Token.cs", "class Token", "Token", 2U)]
    [InlineData("REFHINT-020 generated code that is in no file", "Models/Label.cs", "class Label", "Label", 1U)]
    public async Task CountReferencesAsync_WhenASolutionIsOpen_ShouldCountEachPlaceInItsFilesOnce(
        string requirement,
        string relativePath,
        string declaration,
        string name,
        uint expected)
    {
        // Act
        CountReferencesOutcome outcome = await solution.CountAsync(relativePath, declaration, name);

        // Assert
        Assert.True(new CountReferencesOutcome.Completed(expected, false) == outcome, $"{requirement}: expected {expected}, got {outcome}");
    }

    [Theory]
    [InlineData("REFHINT-022 more uses than saved", "Models/Jar.cs", "Jar", "App/Pantry.cs", "using Models;\n\nnamespace App;\n\ninternal class Pantry\n{\n    int _size;\n    Jar _first;\n    Jar _second;\n    Jar _third;\n}\n", 3U)]
    [InlineData("REFHINT-022 fewer uses than saved", "Models/Jar.cs", "Jar", "App/Pantry.cs", "namespace App;\n\ninternal class Pantry;\n", 0U)]
    [InlineData("REFHINT-020, REFHINT-022 a file with two target frameworks", "Many/Flask.cs", "Flask", "Many/Rack.cs", "namespace Many;\n\ninternal class Rack\n{\n    int _size;\n    Flask _first;\n    Flask _second;\n    Flask _third;\n}\n", 3U)]
    public async Task CountReferencesAsync_WhenAnOpenDocumentIsNotSaved_ShouldCountInItsTextAsItIsNow(
        string requirement,
        string relativePath,
        string name,
        string usingPath,
        string usingText,
        uint expected)
    {
        // Arrange
        solution.Open(usingPath, usingText);

        // Act
        CountReferencesOutcome outcome = await solution.CountAsync(relativePath, $"class {name}", name);

        // Assert
        Assert.True(new CountReferencesOutcome.Completed(expected, false) == outcome, $"{requirement}: expected {expected}, got {outcome}");
    }
}
