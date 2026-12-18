using Rustide.Host.WorkerLogging;

namespace Rustide.Host.Tests.WorkerLogging;

/// <summary>Tests for <see cref="QuietTasks"/>: which tasks leave a project up to date.</summary>
public sealed class QuietTasksTests
{
    [Theory]
    [InlineData("Message", "C:/Shop/Shop.csproj", true)]
    [InlineData("ResolveAssemblyReference", "C:/sdk/11.0.101/Microsoft.Common.CurrentVersion.targets", true)]
    [InlineData("WriteLinesToFile", "C:/sdk/11.0.101/Microsoft.Common.CurrentVersion.targets", true)]
    [InlineData("WriteLinesToFile", "C:/Shop/Shop.csproj", false)]
    [InlineData("WriteLinesToFile", null, false)]
    [InlineData("Csc", "C:/sdk/11.0.101/Roslyn/Microsoft.CSharp.Core.targets", false)]
    [InlineData("Exec", "C:/Shop/Shop.csproj", false)]
    [InlineData("SomeTaskOfAPackage", "C:/packages/a.targets", false)]
    public void Contains_WhenATaskRuns_ShouldTellWhetherItCanLeaveTheProjectUpToDate(string taskName, string? definingFile, bool expected)
    {
        // Act
        bool isQuiet = QuietTasks.Contains(taskName, definingFile, "C:/sdk/11.0.101/");

        // Assert
        Assert.Equal(expected, isQuiet);
    }
}
