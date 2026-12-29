using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests that a host for packages names the configuration files that count (OPTNUGET-012).</summary>
public sealed class PackageFilesListTests
{
    /// <summary>Covers OPTNUGET-012: the file next to the solution comes before that of the folder above, and that of the user after both.</summary>
    [Fact]
    public async Task List_WhenSeveralFilesCount_ShouldNameTheClosestFirst()
    {
        // Arrange
        using PackagePlaces places = new();
        string inner = places.Solution.WriteFile("inner/nuget.config", "<configuration />");
        PackageRequest request = PackageRequest.Files();
        request.Fields["folder"] = places.Solution.PathOf("inner");

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, request);

        // Assert
        string[] files = PathsOf(answer);
        Assert.Equal([Path.GetFullPath(inner), Path.GetFullPath(places.Solution.PathOf("nuget.config"))], files.Take(2).Select(Path.GetFullPath), StringComparer.OrdinalIgnoreCase);
        Assert.Contains(files.Skip(2), file => Path.GetFullPath(file).StartsWith(places.ProfileFolder, StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>Covers OPTNUGET-012: without a solution only the files of the user and of the computer count.</summary>
    [Fact]
    public async Task List_WhenThereIsNoFolder_ShouldLeaveOutTheSolution()
    {
        // Arrange
        using PackagePlaces places = new();
        PackageRequest request = PackageRequest.Files();
        request.Fields["folder"] = null;

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, request);

        // Assert
        string[] files = PathsOf(answer);
        Assert.NotEmpty(files);
        Assert.DoesNotContain(files, file => file.StartsWith(places.Folder, StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>Covers OPTNUGET-012 and OPTNUGET-020: a broken file is a failure in words, and no secret of it is told.</summary>
    [Fact]
    public async Task List_WhenAFileIsBroken_ShouldFailWithAMessage()
    {
        // Arrange
        using PackagePlaces places = new();
        places.Secrets.Add("word-secret");
        places.Solution.WriteFile("nuget.config", """<configuration><packageSources><add key="Own" value="https://ann:word-secret@packages.invalid/" </packageSources>""");

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Files());

        // Assert
        Assert.Equal("failed", answer.Failure);
    }

    private static string[] PathsOf(PackageAnswer answer)
    {
        answer.AssertKind("listed");
        return [.. answer.Outcome["files"]!.AsArray().Select(file => file!["path"]!.GetValue<string>())];
    }
}
