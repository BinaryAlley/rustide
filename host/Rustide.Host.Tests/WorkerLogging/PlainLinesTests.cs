using Microsoft.Build.Framework;
using Rustide.Host.Evaluation;
using Rustide.Host.WorkerLogging;

namespace Rustide.Host.Tests.WorkerLogging;

/// <summary>Tests for <see cref="PlainLines"/>.</summary>
public sealed class PlainLinesTests
{
    // MSBuild has to be found before the first test that uses its types is compiled.
    public PlainLinesTests() => Assert.True(MSBuildRegistration.TryRegister(AppContext.BaseDirectory, out string? failure), failure);

    [Fact]
    public void Split_WhenLinesWereJoined_ShouldReturnThemUnchanged()
    {
        // Arrange
        string[] lines = ["a", "", "two\r\nrows", "1,2,", "é𝄞\0", ""];
        BuildEventContext context = new(1, 2, 3, 4);

        // Act
        BuildMessageEventArgs joined = PlainLines.Join(lines, context);

        // Assert
        Assert.Equal(lines, PlainLines.Split(joined));
        Assert.Equal(context, joined.BuildEventContext);
    }

    [Fact]
    public void Split_WhenTheMessageIsAnother_ShouldReturnNull()
    {
        // Act
        IReadOnlyList<string>? lines = PlainLines.Split(new BuildMessageEventArgs("text", "3,", "Exec", MessageImportance.High));

        // Assert
        Assert.Null(lines);
    }
}
