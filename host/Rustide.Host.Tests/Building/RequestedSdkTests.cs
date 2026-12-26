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

    /// <summary>Covers NEWPROJ-114: any place but that of the installed .NET counts, also beside it, and when the file says something twice.</summary>
    [Theory]
    [InlineData("""{ "sdk": { "version": "11.0.101", "paths": [ "own" ] } }""", true)]
    [InlineData("""{ "sdk": { "paths": [ "$host$", "own" ] } }""", true)]
    [InlineData("""{ /* why */ "sdk": { "paths": [ "own", ], }, }""", true)]
    [InlineData("""{ "sdk": { "paths": [ "own" ] }, "sdk": { "version": "11.0.101" } }""", true)]
    [InlineData("""{ "sdk": { "paths": [ "own" ], "paths": [] } }""", true)]
    [InlineData("""{ "sdk": { "paths": "own" } }""", true)]
    [InlineData("""{ "sdk": { "paths": [ 1 ] } }""", true)]
    [InlineData("""{ "sdk": { "paths": [ "$host$" ] } }""", false)]
    [InlineData("""{ "sdk": { "paths": [] } }""", false)]
    [InlineData("""{ "sdk": { "version": "11.0.101", "rollForward": "latestMajor" } }""", false)]
    [InlineData("""{ "paths": [ "own" ], "sdk": 1 }""", false)]
    [InlineData("[]", false)]
    [InlineData("not JSON", false)]
    [InlineData("", false)]
    [InlineData("""{ "sdk": { "version": "11.0.101" } } x""", true)]
    [InlineData("{ \"a\": 1 // \r /* \n , \"sdk\": { \"paths\": [ \"own\" ] } // \r */ \n }", true)]
    [InlineData("// \u2028 \n { \"sdk\": { \"paths\": [ \"own\" ] } }", true)]
    [InlineData("{ // why\r\n \"sdk\": { \"version\": \"11.0.101\" }\r\n}\r\n", false)]
    public void FindFileThatNamesPlaces_WhenAFileAboveCounts_ShouldReturnItOnlyWhenItNamesPlaces(string content, bool isNamed)
    {
        // Arrange
        string file = Path.Combine(_folder.FullName, "global.json");
        File.WriteAllText(file, content);

        // Act
        string? found = RequestedSdk.FindFileThatNamesPlaces(Path.Combine(_folder.FullName, "Shop", "New"));

        // Assert
        Assert.Equal(isNamed ? file : null, found);
    }

    /// <summary>Covers NEWPROJ-114: the .NET runtime looks at the nearest file only.</summary>
    [Fact]
    public void FindFileThatNamesPlaces_WhenANearerFileNamesNone_ShouldReturnNull()
    {
        // Arrange
        File.WriteAllText(Path.Combine(_folder.FullName, "global.json"), """{ "sdk": { "paths": [ "own" ] } }""");
        string nearer = _folder.CreateSubdirectory("Shop").FullName;
        File.WriteAllText(Path.Combine(nearer, "global.json"), "{ }");

        // Act
        string? found = RequestedSdk.FindFileThatNamesPlaces(nearer);

        // Assert
        Assert.Null(found);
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
