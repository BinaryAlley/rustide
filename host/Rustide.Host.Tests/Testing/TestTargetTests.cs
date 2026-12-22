using Rustide.Host.Testing;

namespace Rustide.Host.Tests.Testing;

/// <summary>Tests for <see cref="TestTarget"/>: what the built files say about whether tests can be found (items 1 and 2 of "What the host has to deliver").</summary>
public sealed class TestTargetTests : IDisposable
{
    private readonly DirectoryInfo _folder = Directory.CreateTempSubdirectory("rustide-test-target-tests-");

    private string AssemblyPath => Path.Combine(_folder.FullName, "Shop.Tests.dll");

    public void Dispose() => _folder.Delete(recursive: true);

    [Fact]
    public void IsBuilt_WhenTheFileIsThereOrNot_ShouldSayWhetherItIs()
    {
        // Arrange
        TestTarget target = new("C:/Shop/Shop.Tests.csproj", "net11.0", AssemblyPath, IsTestingPlatformApplication: false, IsForDotNetFramework: false);
        TestTarget unnamed = target with { AssemblyPath = "" };

        // Act
        bool before = target.IsBuilt;
        File.WriteAllText(AssemblyPath, "");
        bool after = target.IsBuilt;

        // Assert
        Assert.Equal((false, true, false), (before, after, unnamed.IsBuilt));
    }

    /// <summary>TESTEXP-011: only a project that says it runs its tests itself, and that the test platform has nothing to start for, counts as not supported.</summary>
    [Theory]
    [InlineData(true, false, false, true)]
    [InlineData(true, false, true, false)]
    [InlineData(true, true, false, false)]
    [InlineData(false, false, false, false)]
    public void RunsItsTestsOnlyItself_WhenTheProjectSaysSoAndNothingElseCanLoadItsTests_ShouldBeTrue(
        bool isTestingPlatformApplication, bool isForDotNetFramework, bool hasTestHost, bool expected)
    {
        // Arrange
        File.WriteAllText(AssemblyPath, "");
        if (hasTestHost)
        {
            File.WriteAllText(Path.Combine(_folder.FullName, "testhost.dll"), "");
        }
        TestTarget target = new("C:/Shop/Shop.Tests.csproj", "net11.0", AssemblyPath, isTestingPlatformApplication, isForDotNetFramework);

        // Act
        bool runsOnlyItself = target.RunsItsTestsOnlyItself;

        // Assert
        Assert.Equal(expected, runsOnlyItself);
    }
}
