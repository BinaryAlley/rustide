using Rustide.Host.Projects;

namespace Rustide.Host.Tests.Projects;

/// <summary>Tests for <see cref="ProjectPlaceRule"/> (NEWPROJ-027, NEWPROJ-028 and NEWPROJ-085 in specs/shell/new-project.md).</summary>
public sealed class ProjectPlaceRuleTests
{
    [Theory]
    [InlineData("River.Gate")]
    [InlineData("1 River # & Gate")]
    [InlineData("Fluß")]
    [InlineData("Console")]
    [InlineData("COM10")]
    [InlineData("River.CON")]
    public void IsName_WhenANameIsRight_ShouldAcceptIt(string name) => Assert.True(ProjectPlaceRule.IsName(name));

    [Theory]
    [InlineData("Gate ")]
    [InlineData("con")]
    [InlineData("nul.Gate")]
    [InlineData("CON .Gate")]
    [InlineData("LPT¹")]
    [InlineData("a\"b")]
    [InlineData("a|b")]
    public void IsName_WhenTheSystemWouldChangeOrKeepTheName_ShouldRefuseIt(string name) => Assert.False(ProjectPlaceRule.IsName(name));

    [Fact]
    public void IsFolder_WhenThePathTakesNoDetour_ShouldAcceptIt()
    {
        // Arrange
        string missing = Path.Combine(Path.GetTempPath(), "rustide-not-there", "Gate");

        // Act and assert
        Assert.True(ProjectPlaceRule.IsFolder(missing));
        Assert.True(ProjectPlaceRule.IsFolder(missing + Path.DirectorySeparatorChar));
        Assert.True(ProjectPlaceRule.IsFolder(missing.Replace(Path.DirectorySeparatorChar, '/')));
    }

    /// <summary>Covers NEWPROJ-087: the frontend would not find such a folder again in the plan.</summary>
    [Theory]
    [InlineData("..")]
    [InlineData(".")]
    [InlineData("a/../Gate")]
    [InlineData("Gate\0")]
    public void IsFolder_WhenThePathTakesADetour_ShouldRefuseIt(string end) =>
        Assert.False(ProjectPlaceRule.IsFolder($"{Path.Combine(Path.GetTempPath(), "rustide-not-there")}{Path.DirectorySeparatorChar}{end}"));

    [Fact]
    public void IsFolder_WhenAFileStandsAboveIt_ShouldRefuseIt()
    {
        // Arrange
        string file = Path.GetTempFileName();
        try
        {
            // Act and assert
            Assert.False(ProjectPlaceRule.IsFolder(Path.Combine(file, "River", "Gate")));
        }
        finally
        {
            File.Delete(file);
        }
    }
}
