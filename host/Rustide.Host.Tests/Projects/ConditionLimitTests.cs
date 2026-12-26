using Rustide.Host.Projects;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Projects;

/// <summary>Tests for <see cref="ConditionLimit"/>, and for what the engine makes of the longest conditions that it lets through (NEWPROJ-082 in specs/shell/new-project.md).</summary>
public sealed class ConditionLimitTests(MadeProjectKinds kinds) : IClassFixture<MadeProjectKinds>
{
    /// <summary>Covers NEWPROJ-082 at the limit of the levels.</summary>
    [Theory]
    [InlineData("(", ")", 1)]
    [InlineData("!", "", 1)]
    [InlineData("!(", ")", 2)]
    [InlineData("(Warm == ", ")", 1)]
    public void Allows_WhenTheLevelsReachTheLimit_ShouldLetNoMoreThrough(string before, string after, int levelCount)
    {
        // Arrange
        string atLimit = Nested(before, after, ConditionLimit.LevelCount / levelCount);
        string pastLimit = Nested(before, after, (ConditionLimit.LevelCount / levelCount) + 1);

        // Act
        bool[] areAllowed = [ConditionLimit.Allows(atLimit), ConditionLimit.Allows(pastLimit)];

        // Assert
        Assert.Equal([true, false], areAllowed);
    }

    /// <summary>Covers NEWPROJ-082: levels that end before the next begin do not add up.</summary>
    [Fact]
    public void Allows_WhenManyLevelsStandSideBySide_ShouldLetThemThrough()
    {
        // Arrange
        string condition = string.Join(" || ", Enumerable.Repeat("!(Warm)", ConditionLimit.LevelCount * 2));

        // Act
        bool isAllowed = ConditionLimit.Allows(condition);

        // Assert
        Assert.True(isAllowed);
    }

    /// <summary>Covers NEWPROJ-082 and NEWPROJ-088.</summary>
    [Fact]
    public void Allows_WhenTheLengthReachesTheLimit_ShouldLetNoMoreThrough()
    {
        // Arrange
        string atLimit = new('w', ProjectMessageLimits.TextLength);

        // Act
        bool[] areAllowed = [ConditionLimit.Allows(null), ConditionLimit.Allows(""), ConditionLimit.Allows(atLimit), ConditionLimit.Allows(atLimit + "w")];

        // Assert
        Assert.Equal([true, true, true, false], areAllowed);
    }

    /// <summary>
    /// Covers NEWPROJ-082: whatever is let through does not end the host, also when it has more levels for the engine than the count sees: chains, and a
    /// parenthesis in a text that seems to close one.
    /// </summary>
    /// <param name="part">What is repeated up to the longest condition.</param>
    /// <param name="last">What stands behind it.</param>
    [Theory]
    [InlineData("Warm&&", "Warm")]
    [InlineData("Warm==", "Warm")]
    [InlineData("""')'==(""", "Warm")]
    [InlineData("""\")\"==(""", "Warm")]
    [InlineData("! ", "Warm")]
    public async Task List_WhenAConditionIsAsLongAsItCanBe_ShouldOfferTheOthers(string part, string last)
    {
        // Arrange
        string condition = string.Concat(Enumerable.Repeat(part, (ProjectMessageLimits.TextLength - last.Length) / part.Length)) + last;
        string settings = await InstalledKind.InstallAsync(kinds.NewFolder(), $$"""
            { "Warm": { "type": "parameter", "datatype": "bool" }, "Long": { "type": "parameter", "datatype": "bool", "isEnabled": "{{condition}}" } }
            """);
        ListProjectKindsRequest request = kinds.ListRequest(kinds.NewFolder()) with { CacheFolder = Path.Combine(kinds.NewFolder(), "cache"), UserSettingsFolder = settings };

        // Act
        ListProjectKindsOutcome outcome = await ProjectsProgram.ListAsync(kinds, request);

        // Assert
        Assert.Contains(Assert.IsType<ListProjectKindsOutcome.Listed>(outcome).Kinds, kind => kind.ShortNames.Contains("console"));
    }

    /// <summary>Covers NEWPROJ-082: the kind is not offered, which is told by the number.</summary>
    [Fact]
    public async Task List_WhenAConditionIsPastTheLimit_ShouldCountTheKindAsLeftOut()
    {
        // Arrange
        string condition = Nested("(", ")", ConditionLimit.LevelCount + 1);
        string settings = await InstalledKind.InstallAsync(kinds.NewFolder(), $$"""
            { "Warm": { "type": "parameter", "datatype": "bool" }, "Deep": { "type": "parameter", "datatype": "bool", "isEnabled": "{{condition}}" } }
            """);
        ListProjectKindsRequest request = kinds.ListRequest(kinds.NewFolder()) with { UserSettingsFolder = null };

        // Act
        ListProjectKindsOutcome without = await ProjectsProgram.ListAsync(kinds, request);
        ListProjectKindsOutcome with = await ProjectsProgram.ListAsync(kinds, request with { UserSettingsFolder = settings });

        // Assert
        ListProjectKindsOutcome.Listed usual = Assert.IsType<ListProjectKindsOutcome.Listed>(without);
        ListProjectKindsOutcome.Listed listed = Assert.IsType<ListProjectKindsOutcome.Listed>(with);
        Assert.DoesNotContain(listed.Kinds, kind => kind.Group == "River.Installed");
        Assert.Equal(usual.LeftOutKindCount + 1, listed.LeftOutKindCount);
        Assert.Equal(usual.Kinds.Count, listed.Kinds.Count);
    }

    private static string Nested(string before, string after, int count) =>
        $"{string.Concat(Enumerable.Repeat(before, count))}Warm{string.Concat(Enumerable.Repeat(after, count))}";
}
