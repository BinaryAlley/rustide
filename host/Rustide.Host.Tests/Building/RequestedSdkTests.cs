using Rustide.Host.Building;

namespace Rustide.Host.Tests.Building;

/// <summary>Tests for <see cref="RequestedSdk"/>.</summary>
public sealed class RequestedSdkTests : IDisposable
{
    private readonly DirectoryInfo _folder = Directory.CreateTempSubdirectory("rustide-sdk-tests-");

    [Fact]
    public void DescribeMissing_WhenAFileAboveNamesAVersion_ShouldNameTheVersionAndTheFile()
    {
        // Arrange
        string file = Path.Combine(_folder.FullName, "global.json");
        File.WriteAllText(file, """{ /* why */ "sdk": { "version": "99.0.100", }, }""");
        string solutionFolder = _folder.CreateSubdirectory("Shop").FullName;

        // Act
        string message = RequestedSdk.DescribeMissing(solutionFolder);

        // Assert
        Assert.Contains("99.0.100", message, StringComparison.Ordinal);
        Assert.Contains(file, message, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("")]
    [InlineData("[]")]
    [InlineData("""{ "sdk": 1 }""")]
    [InlineData("""{ "sdk": { "version": 99 } }""")]
    [InlineData("""{ "sdk": { } }""")]
    public void DescribeMissing_WhenTheFileNamesNoVersion_ShouldSayThatNoneIsInstalled(string content)
    {
        // Arrange
        File.WriteAllText(Path.Combine(_folder.FullName, "global.json"), content);

        // Act
        string message = RequestedSdk.DescribeMissing(_folder.FullName);

        // Assert
        Assert.StartsWith("No .NET SDK is installed", message, StringComparison.Ordinal);
    }

    /// <summary>Covers SYNTAX-082.</summary>
    [Fact]
    public void DescribeMissingForLoading_WhenTheFileIsInTheSolutionsFolder_ShouldNameTheVersionAndTheFile()
    {
        // Arrange
        string file = Path.Combine(_folder.FullName, "global.json");
        File.WriteAllText(file, """{ "sdk": { "version": "99.0.100" } }""");

        // Act
        string message = RequestedSdk.DescribeMissingForLoading(_folder.FullName);

        // Assert
        Assert.Contains("99.0.100", message, StringComparison.Ordinal);
        Assert.Contains(file, message, StringComparison.Ordinal);
    }

    /// <summary>Covers SYNTAX-082: agents read the message, so it does not name a folder outside the solution's.</summary>
    [Fact]
    public void DescribeMissingForLoading_WhenTheFileIsAboveTheSolutionsFolder_ShouldNotNameItsFolder()
    {
        // Arrange
        File.WriteAllText(Path.Combine(_folder.FullName, "global.json"), """{ "sdk": { "version": "99.0.100" } }""");
        string solutionFolder = _folder.CreateSubdirectory("Shop").FullName;

        // Act
        string message = RequestedSdk.DescribeMissingForLoading(solutionFolder);

        // Assert
        Assert.Contains("99.0.100", message, StringComparison.Ordinal);
        Assert.Contains("global.json 1 folder above the solution's folder", message, StringComparison.Ordinal);
        Assert.DoesNotContain(_folder.Name, message, StringComparison.Ordinal);
    }

    /// <summary>Covers SYNTAX-082.</summary>
    [Fact]
    public void DescribeMissingForLoading_WhenTheFileNamesNoVersion_ShouldSayThatNoneIsInstalled()
    {
        // Arrange
        File.WriteAllText(Path.Combine(_folder.FullName, "global.json"), "{}");

        // Act
        string message = RequestedSdk.DescribeMissingForLoading(_folder.FullName);

        // Assert
        Assert.StartsWith("No .NET SDK is installed", message, StringComparison.Ordinal);
    }

    public void Dispose() => _folder.Delete(recursive: true);
}
