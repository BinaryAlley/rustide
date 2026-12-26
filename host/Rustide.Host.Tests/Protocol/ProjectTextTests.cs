using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>Tests for <see cref="ProjectText"/> (NEWPROJ-088 in specs/shell/new-project.md).</summary>
public sealed class ProjectTextTests
{
    [Theory]
    [InlineData("water", 5, "water")]
    [InlineData("waters", 5, "wate…")]
    [InlineData("𝄞𝄞𝄞", 3, "𝄞𝄞𝄞")]
    [InlineData("𝄞𝄞𝄞𝄞", 3, "𝄞𝄞…")]
    [InlineData("water", 1, "…")]
    [InlineData("", 1, "")]
    public void Cut_WhenATextHasMoreCharactersThanTheLimit_ShouldEndItWithAnEllipsis(string text, int limit, string expected)
    {
        // Act
        string cut = ProjectText.Cut(text, limit);

        // Assert
        Assert.Equal(expected, cut);
        Assert.True(ProjectText.Length(cut) <= limit);
    }
}
