using Rustide.Host.Evaluation;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>Tests of <see cref="SolutionPairs.Read"/>: how long it goes by what it has read of a solution file (BUILDCONFIG-024).</summary>
public sealed class SolutionPairsTests : IDisposable
{
    private readonly string _folder = Directory.CreateTempSubdirectory("rustide-host-tests-").FullName;

    public SolutionPairsTests()
    {
        Assert.True(MSBuildRegistration.TryRegister(_folder, out string? failure), failure);
    }

    public void Dispose() => Directory.Delete(_folder, recursive: true);

    /// <summary>A solution is read once for all its projects, which the frontend asks for one by one.</summary>
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Read_WhenTheFileIsAsItWas_ShouldNotReadItAgain(bool isSound)
    {
        // Arrange
        string path = Write(isSound ? TextWith("Release") : "<Solution><");
        SolutionPairs first = SolutionPairs.Read(path);

        // Act
        SolutionPairs second = SolutionPairs.Read(path);

        // Assert
        Assert.Same(first, second);
    }

    /// <summary>A file that another program keeps from being read, for a moment, is read as soon as that is over, though it has not changed.</summary>
    [Fact]
    public void Read_WhenTheFileCouldNotBeReadBefore_ShouldReadItNow()
    {
        // Arrange
        Assert.SkipUnless(OperatingSystem.IsWindows(), "Only Windows keeps a file from being read while another program has it open.");
        string path = Write(TextWith("Release"));
        SolutionPairs before;
        using (new FileStream(path, FileMode.Open, FileAccess.ReadWrite, FileShare.None))
        {
            before = SolutionPairs.Read(path);
        }

        // Act
        SolutionPairs after = SolutionPairs.Read(path);

        // Assert
        Assert.Equal(["Debug", "Release"], new[] { before, after }.Select(ConfigurationOfTool));
    }

    private static string TextWith(string configuration) =>
        MappedSolutionFile.TextOf("slnx", ["Debug|Any CPU"], ["Tool"], new PairMapping("Tool", "Debug|Any CPU", configuration, "AnyCPU"));

    private string Write(string text)
    {
        string path = Path.Combine(_folder, "Shop.slnx");
        File.WriteAllText(path, text);
        return path;
    }

    private string ConfigurationOfTool(SolutionPairs pairs) => pairs.PairOf(Path.Combine(_folder, "Tool", "Tool.csproj"), pairs.Choose(null, null)).Configuration;
}
