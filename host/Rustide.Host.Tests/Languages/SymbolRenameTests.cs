using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="SymbolRename"/> in a project for two target frameworks, which is two projects for Roslyn: they have the same file, and only the first defines
/// <c>NEW</c>. <c>$</c> stands for the position asked about.
/// </summary>
public sealed class SymbolRenameTests : IDisposable
{
    private readonly AdhocWorkspace _workspace = new(RoslynServices.ForWorkspaces);

    /// <inheritdoc/>
    public void Dispose() => _workspace.Dispose();

    /// <summary>Covers RENAME-031: code that only one target framework compiles is renamed too, whichever of them the document is taken from.</summary>
    [Theory]
    [InlineData(0)]
    [InlineData(1)]
    public async Task WorkOutAsync_WhenTargetFrameworksLeaveOutCode_ShouldRenameTheCodeOfAll(int project)
    {
        // Arrange
        const string Code = "class Bas$ket\n{\n#if NEW\n    Basket next;\n#else\n    Basket before; // Basket\n#endif\n    object Make() => new Basket();\n}\n";
        (SymbolRename rename, int position, string text) = Prepare(Code, project);

        // Act
        RenamePlacesOutcome found = await rename.FindPlacesAsync(position, default, TestContext.Current.CancellationToken);
        RenameOutcome renamed = await rename.WorkOutAsync(position, default, "Crate", TestContext.Current.CancellationToken);

        // Assert
        FilePlaces places = Assert.Single(Assert.IsType<RenamePlacesOutcome.Found>(found).Files);
        RenameOutcome.Renamed edits = Assert.IsType<RenameOutcome.Renamed>(renamed);
        FileEdits file = Assert.Single(edits.Files);
        Assert.Equal(4, places.Places.Count);
        Assert.Equal(places.Places.Select(place => (place.Start, place.End)), file.Edits.Select(edit => (edit.Start, edit.End)));
        Assert.Equal(text.Replace("Basket", "Crate", StringComparison.Ordinal).Replace("// Crate", "// Basket", StringComparison.Ordinal), Applied(text, file));
        Assert.Empty(edits.Conflicts);
    }

    /// <summary>Covers RENAME-031: code that both target frameworks compile and that means another thing in each of them is not renamed.</summary>
    [Fact]
    public async Task WorkOutAsync_WhenActiveCodeMeansSomethingElseInOneTargetFramework_ShouldFail()
    {
        // Arrange
        const string Code = "#if NEW\nnamespace A { class Bas$ket { } }\n#else\nnamespace B { class Basket { } }\n#endif\nnamespace A { }\nnamespace B { }\n"
            + "namespace C { using A; using B; class Use { Basket held; } }\n";
        (SymbolRename rename, int position, _) = Prepare(Code, 0);

        // Act
        RenamePlacesOutcome found = await rename.FindPlacesAsync(position, default, TestContext.Current.CancellationToken);
        RenameOutcome renamed = await rename.WorkOutAsync(position, default, "Crate", TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(new RenamePlacesOutcome.Failed("This file means different things in two projects."), found);
        Assert.Equal(new RenameOutcome.Failed("This file means different things in two projects."), renamed);
    }

    /// <summary>Covers RENAME-003 and RENAME-031: names that nobody has given to something that a rename could change.</summary>
    [Theory]
    [InlineData("a member of an anonymous type", "class A { object M() { var a = new { Size = 1 }; return a.Si$ze; } }")]
    [InlineData("a member that the compiler writes", "record A { bool M() => this.Equ$als(this); }")]
    [InlineData("a symbol of the preprocessor", "#if NE$W\nclass A { }\n#endif\n")]
    public async Task FindPlacesAsync_WhenNobodyGaveTheName_ShouldSayThatThereIsNone(string testCase, string code)
    {
        // Arrange
        (SymbolRename rename, int position, _) = Prepare(code, 0);

        // Act
        RenamePlacesOutcome found = await rename.FindPlacesAsync(position, default, TestContext.Current.CancellationToken);

        // Assert
        Assert.True(found == new RenamePlacesOutcome.NotRenamable(RenameObstacle.NoName, null), $"{testCase}: {found}");
    }

    /// <summary>Covers RENAME-002: from an explicit implementation the member of the interface is renamed, with all that implement it.</summary>
    [Fact]
    public async Task FindPlacesAsync_WhenAskedAtAnExplicitImplementation_ShouldFindTheMemberOfTheInterface()
    {
        // Arrange
        (SymbolRename rename, int position, string text) = Prepare("interface I { void Draw(); }\nclass A : I { void I.Dr$aw() { } }\nclass B : I { public void Draw() { } }\n", 0);

        // Act
        RenamePlacesOutcome found = await rename.FindPlacesAsync(position, default, TestContext.Current.CancellationToken);

        // Assert
        FilePlaces file = Assert.Single(Assert.IsType<RenamePlacesOutcome.Found>(found).Files);
        Assert.Equal(["Draw", "Draw", "Draw"], file.Places.Select(place => text[(int)place.Start..(int)place.End]));
    }

    /// <summary>Covers RENAME-009 and RENAME-031: with an overload that overrides a member of a library, the overloads cannot be renamed, but the method alone can.</summary>
    [Theory]
    [InlineData(false, true)]
    [InlineData(true, false)]
    public async Task FindPlacesAsync_WhenAnOverloadBelongsToALibrary_ShouldRenameOnlyTheMethodAlone(bool includeOverloads, bool isFound)
    {
        // Arrange
        (SymbolRename rename, int position, _) = Prepare("class A { public string To$String(int a) => \"\"; public override string ToString() => ToString(1); }", 0);

        // Act
        RenamePlacesOutcome found = await rename.FindPlacesAsync(position, new RenameScope(includeOverloads, false, false), TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(isFound, found is RenamePlacesOutcome.Found);
        Assert.Equal(!isFound, found == new RenamePlacesOutcome.NotRenamable(RenameObstacle.Library, "ToString"));
    }

    /// <summary>Covers RENAME-016 and RENAME-031: the other symbol of the name is told also when it stands before the renamed one, where the compiler does not name it.</summary>
    [Theory]
    [InlineData("a member", "class A { int crate; int bas$ket; }")]
    [InlineData("a variable", "class A { void M() { int crate = 2; int bas$ket = 1; } }")]
    [InlineData("a type", "class crate { }\nclass bas$ket { }")]
    [InlineData("a method with the same parameters", "class A { void crate(int a) { } void bas$ket(int b) { } }")]
    public async Task WorkOutAsync_WhenTheTakenNameStandsFirst_ShouldTellItsDeclaration(string testCase, string code)
    {
        // Arrange
        (SymbolRename rename, int position, string text) = Prepare(code, 0);

        // Act
        RenameOutcome renamed = await rename.WorkOutAsync(position, default, "crate", TestContext.Current.CancellationToken);

        // Assert
        IReadOnlyList<RenameConflict> conflicts = Assert.IsType<RenameOutcome.Renamed>(renamed).Conflicts;
        Assert.True(conflicts.Any(conflict => conflict.Start == text.IndexOf("crate", StringComparison.Ordinal)), $"{testCase}: {string.Join(", ", conflicts)}");
        Assert.Equal(conflicts.Distinct(), conflicts);
    }

    /// <summary>Covers RENAME-031: a rename that is cancelled while it works ends as such.</summary>
    [Fact]
    public async Task WorkOutAsync_WhenCancelled_ShouldEnd()
    {
        // Arrange
        (SymbolRename rename, int position, _) = Prepare("class Bas$ket { }", 0);

        // Act
        Task Act() => rename.WorkOutAsync(position, default, "Crate", new CancellationToken(canceled: true));

        // Assert
        await Assert.ThrowsAnyAsync<OperationCanceledException>(Act);
    }

    private static string Applied(string text, FileEdits file) =>
        SourceText.From(text).WithChanges(file.Edits.Select(edit => new TextChange(TextSpan.FromBounds((int)edit.Start, (int)edit.End), edit.Text))).ToString();

    private (SymbolRename Rename, int Position, string Text) Prepare(string marked, int project)
    {
        int position = marked.IndexOf('$', StringComparison.Ordinal);
        string text = marked.Remove(position, 1);
        ProjectId[] projects = [ProjectId.CreateNewId(), ProjectId.CreateNewId()];
        DocumentId[] documents = [.. projects.Select(id => DocumentId.CreateNewId(id))];
        Solution solution = _workspace.CurrentSolution;
        for (int index = 0; index < projects.Length; index++)
        {
            solution = solution
                .AddProject(projects[index], $"App{index}", "App", LanguageNames.CSharp)
                .WithProjectFilePath(projects[index], "/s/App.csproj")
                .WithProjectParseOptions(projects[index], new CSharpParseOptions(LanguageVersion.Preview, preprocessorSymbols: index == 0 ? ["NEW"] : []))
                .WithProjectCompilationOptions(projects[index], new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary))
                .AddMetadataReference(projects[index], MetadataReference.CreateFromFile(typeof(object).Assembly.Location))
                .AddDocument(documents[index], "Basket.cs", text, filePath: "/s/Basket.cs");
        }
        Document document = solution.GetDocument(documents[project]) ?? throw new InvalidOperationException("the document was not added");
        return (new SymbolRename(document, isLoose: false, new Dictionary<DocumentId, OpenDocument>()), position, text);
    }
}
