using System.Text;
using Rustide.Host.Projects;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Projects;

/// <summary>
/// Tests for <see cref="CreationPlan"/> and <see cref="CreationWriter"/>: what comes in the way after a creation was planned
/// is neither written over nor followed (NEWPROJ-061 and NEWPROJ-086 in specs/shell/new-project.md).
/// </summary>
public sealed class CreationWriterTests : IDisposable
{
    private readonly string _root = Directory.CreateTempSubdirectory("rustide-creation-").FullName;

    private string ProjectFolder => Path.Combine(_root, "Gate");

    public void Dispose() => Directory.Delete(_root, recursive: true);

    /// <summary>Covers NEWPROJ-084.</summary>
    [Fact]
    public void Write_WhenNothingIsInTheWay_ShouldWriteThePlan()
    {
        // Arrange
        CreationPlan plan = Plan("Gate.csproj", "inner/a.txt");

        // Act
        new CreationWriter(plan).Write(CancellationToken.None);

        // Assert
        Assert.Equal([ProjectFolder, Path.Combine(ProjectFolder, "inner")], plan.Folders);
        Assert.Equal(plan.Files.Select(file => file.Path).Order(StringComparer.Ordinal), FolderContents.Files(_root));
        Assert.Equal("inner/a.txt", File.ReadAllText(Path.Combine(ProjectFolder, "inner", "a.txt")));
    }

    [Fact]
    public void Write_WhenAFileCameAfterThePlan_ShouldLeaveItAndThrow()
    {
        // Arrange
        CreationPlan plan = Plan("a.txt", "b.txt");
        Directory.CreateDirectory(ProjectFolder);
        string theirs = Path.Combine(ProjectFolder, "b.txt");
        File.WriteAllText(theirs, "mine");

        // Act and assert
        Assert.Throws<IOException>(() => new CreationWriter(plan).Write(CancellationToken.None));
        Assert.Equal("mine", File.ReadAllText(theirs));
    }

    [Theory]
    [InlineData("inner", true)]
    [InlineData("inner", false)]
    [InlineData("inner/a.txt", true)]
    [InlineData("inner/a.txt", false)]
    public void Write_WhenALinkCameAfterThePlan_ShouldWriteNothingBehindIt(string place, bool isTargetThere)
    {
        // Arrange
        CreationPlan plan = Plan("inner/a.txt");
        string target = Path.Combine(_root, "elsewhere");
        if (isTargetThere)
        {
            Directory.CreateDirectory(target);
        }
        string link = Path.Combine(ProjectFolder, place.Replace('/', Path.DirectorySeparatorChar));
        Directory.CreateDirectory(Path.GetDirectoryName(link)!);
        FolderLink.Make(link, target);

        // Act and assert
        Assert.Throws<IOException>(() => new CreationWriter(plan).Write(CancellationToken.None));
        Assert.Empty(FolderContents.Files(_root));
        Assert.Equal(isTargetThere, Directory.Exists(target));
    }

    /// <summary>Covers NEWPROJ-086.</summary>
    [Fact]
    public void Write_WhenItIsCancelled_ShouldWriteNothing()
    {
        // Arrange
        CreationPlan plan = Plan("a.txt");

        // Act and assert
        Assert.Throws<OperationCanceledException>(() => new CreationWriter(plan).Write(new CancellationToken(canceled: true)));
        Assert.Empty(FolderContents.Describe(_root));
    }

    /// <summary>Covers NEWPROJ-061: the kind itself makes the file that the solution needs.</summary>
    [Fact]
    public void Make_WhenTheKindMakesTheSolutionFile_ShouldRefuse()
    {
        // Arrange
        string solution = Path.Combine(ProjectFolder, "Gate.slnx");

        // Act
        CreationPlan? plan = CreationPlan.Make(ProjectFolder, Produced("Gate.slnx"), (solution, []), out CreationRefusal? refusal);

        // Assert
        Assert.Null(plan);
        Assert.Equal(new CreationRefusal.AlreadyExists(solution), refusal);
    }

    /// <summary>Covers NEWPROJ-061: a folder that stays empty counts as well.</summary>
    [Fact]
    public void Make_WhenTheKindMakesAFolderOutside_ShouldRefuse()
    {
        // Arrange
        ProducedFiles produced = Produced("Gate.csproj");
        produced.AddFolder(Path.Combine(ProjectFolder, "..", "Gate2"));

        // Act
        CreationPlan? plan = CreationPlan.Make(ProjectFolder, produced, solution: null, out CreationRefusal? refusal);

        // Assert
        Assert.Null(plan);
        Assert.Equal(new CreationRefusal.OutsideFolder(Path.Combine(_root, "Gate2")), refusal);
    }

    /// <summary>Covers NEWPROJ-061: a file stands where a folder has to go.</summary>
    [Fact]
    public void Make_WhenAFileIsWhereAFolderHasToGo_ShouldRefuse()
    {
        // Arrange
        Directory.CreateDirectory(ProjectFolder);
        string file = Path.Combine(ProjectFolder, "inner");
        File.WriteAllText(file, "mine");

        // Act
        CreationPlan? plan = CreationPlan.Make(ProjectFolder, Produced("inner/a.txt"), solution: null, out CreationRefusal? refusal);

        // Assert
        Assert.Null(plan);
        Assert.Equal(new CreationRefusal.AlreadyExists(file), refusal);
    }

    /// <summary>Covers NEWPROJ-061: with a colon the text would go into a file that is there, unseen.</summary>
    [Fact]
    public void AddFile_WhenANameHasAColon_ShouldThrowOnWindows()
    {
        // Arrange
        ProducedFiles files = new();

        // Act
        Exception? thrown = Record.Exception(() => files.AddFile(Path.Combine(ProjectFolder, "Gate.csproj:hidden")));

        // Assert
        Assert.Equal(OperatingSystem.IsWindows(), thrown is IOException);
    }

    // Each file holds its own name.
    private ProducedFiles Produced(params string[] files)
    {
        ProducedFiles produced = new();
        foreach (string file in files)
        {
            using Stream content = produced.AddFile(Path.Combine(ProjectFolder, file));
            content.Write(Encoding.UTF8.GetBytes(file));
        }
        return produced;
    }

    private CreationPlan Plan(params string[] files)
    {
        CreationPlan? plan = CreationPlan.Make(ProjectFolder, Produced(files), solution: null, out CreationRefusal? refusal);
        Assert.Null(refusal);
        Assert.NotNull(plan);
        return plan;
    }
}
