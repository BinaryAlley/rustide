using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for what <see cref="HostSession"/> says about the new name of a rename: names that cannot be one, names that are taken, and those
/// for which the code can be written in another way (RENAME-013, RENAME-016, RENAME-017, RENAME-028, RENAME-029 and RENAME-031). In the code
/// of a test, <c>$</c> stands for the position asked about, and the marks of <see cref="MarkedRename"/> for conflicts.
/// </summary>
public sealed class HostSessionRenameConflictsTests(RenameSolution solution) : IClassFixture<RenameSolution>, IAsyncLifetime
{
    private const string InvalidName = """{"kind":"invalidName"}""";

    public ValueTask InitializeAsync() => new(solution.CloseAllAsync());

    public ValueTask DisposeAsync() => ValueTask.CompletedTask;

    /// <summary>Covers RENAME-013, RENAME-028 and RENAME-029: the host has the last word on what can be a name.</summary>
    [Theory]
    [InlineData("nothing", "")]
    [InlineData("white space", " ")]
    [InlineData("a digit first", "1a")]
    [InlineData("two words", "a b")]
    [InlineData("two parts", "a.b")]
    [InlineData("a sign in it", "a-b")]
    [InlineData("a type with arguments", "List<int>")]
    [InlineData("a line end", "a\n")]
    [InlineData("a character of no name", "a\0")]
    [InlineData("white space before it", " Hamper")]
    [InlineData("white space behind it", "Hamper ")]
    [InlineData("the sign that the host writes", "@Hamper")]
    [InlineData("var", "var")]
    [InlineData("dynamic", "dynamic")]
    [InlineData("unmanaged", "unmanaged")]
    [InlineData("notnull", "notnull")]
    public async Task RunAsync_WhenTheNewNameCannotBeOne_ShouldAnswerInvalidName(string testCase, string newName)
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse("class A { int co$unt; int M() => count; }");
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode outcome = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, newName);

        // Assert
        Assert.True(outcome.ToJsonString() == InvalidName, $"{testCase}: {outcome.ToJsonString()}");
    }

    /// <summary>Covers RENAME-028: the longest name is taken, and one that is longer is answered as failed with a reason.</summary>
    [Fact]
    public async Task RunAsync_WhenTheNewNameIsVeryLong_ShouldTakeItUpToTheLimit()
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse("class A { int «co$unt»; int M() => «count»; }");
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);
        string longest = new('a', 512);

        // Act
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, longest);
        JsonNode failed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, longest + "a");

        // Assert
        JsonNode file = Assert.Single(RenameSolution.RenamedFilesOf(renamed)).Value;
        Assert.Equal(code.WithName(longest), OfferedActions.Apply(code.Text, file["edits"]!));
        Assert.Equal("failed", RenameSolution.KindOf(failed));
        Assert.False(string.IsNullOrWhiteSpace(failed["message"]?.GetValue<string>()));
    }

    /// <summary>Covers RENAME-028 and RENAME-029: the present name, which the frontend never asks for, changes nothing.</summary>
    [Fact]
    public async Task RunAsync_WhenTheNewNameIsThePresentOne_ShouldChangeNothing()
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse("class A { int co$unt; int M() => count; }");
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode outcome = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "count");

        // Assert
        Assert.Equal("""{"kind":"renamed","files":[],"conflicts":[],"hasMoreConflicts":false}""", outcome.ToJsonString());
    }

    /// <summary>
    /// Covers RENAME-017 and RENAME-029: where a use keeps its meaning by being written in full, the edits write it so, also for a name that is
    /// not renamed itself, and it is no conflict. Nor is a name that another method has, whose calls still tell the two apart.
    /// </summary>
    [Theory]
    [InlineData("a field beside a parameter", "class A { int bas$ket; void M(int crate) { basket = crate; } }", "class A { int crate; void M(int crate) { this.crate = crate; } }")]
    [InlineData("a parameter beside a field", "class A { int crate; void M(int bas$ket) { crate = basket; } }", "class A { int crate; void M(int crate) { this.crate = crate; } }")]
    [InlineData(
        "a field of an outer type",
        "class A { static int bas$ket; class B { int crate; int M() => basket + crate; } }",
        "class A { static int crate; class B { int crate; int M() => A.crate + crate; } }")]
    [InlineData("a method that becomes an overload", "class A { void A$dd(int a) { } void crate(string a) { } void M() { Add(1); crate(\"\"); } }", "class A { void crate(int a) { } void crate(string a) { } void M() { crate(1); crate(\"\"); } }")]
    public async Task RunAsync_WhenTheCodeKeepsItsMeaning_ShouldTellNoConflict(string testCase, string marked, string expected)
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse(marked);
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "crate");

        // Assert
        string made = OfferedActions.Apply(code.Text, Assert.Single(RenameSolution.RenamedFilesOf(renamed)).Value["edits"]!);
        Assert.True(made == expected, $"{testCase}: {made}");
        Assert.Empty(RenameSolution.ConflictsOf(renamed));
        Assert.False(renamed["hasMoreConflicts"]!.GetValue<bool>());
    }

    /// <summary>
    /// Covers RENAME-016, RENAME-029 and RENAME-031: a name that is taken is told with places of the text before the rename, and the edits are
    /// there all the same. The marked place must be among them; others may be, where the old or the new name stands.
    /// </summary>
    [Theory]
    [InlineData("two variables", "class A { void M() { int bas$ket = 1; int «crate» = 2; basket = crate; } }", "class A { void M() { int crate = 1; int crate = 2; crate = crate; } }")]
    [InlineData("two members", "class A { int bas$ket; void «crate»() { } }", "class A { int crate; void crate() { } }")]
    [InlineData("two types", "class Bas$ket { }\nclass «crate» { }\nclass U { Basket b; crate c; }\n", "class crate { }\nclass crate { }\nclass U { crate b; crate c; }\n")]
    [InlineData("a use that means nothing any more", "class A { int M(int bas$ket) { var t = (basket, 1); return t.«basket»; } }", "class A { int M(int crate) { var t = (crate, 1); return t.basket; } }")]
    public async Task RunAsync_WhenTheNewNameIsTaken_ShouldTellTheConflictsAndTheEdits(string testCase, string marked, string expected)
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse(marked);
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "crate");

        // Assert
        string made = OfferedActions.Apply(code.Text, Assert.Single(RenameSolution.RenamedFilesOf(renamed)).Value["edits"]!);
        Assert.True(made == expected, $"{testCase}: {made}");
        IReadOnlyList<(string Path, RenamedPlace Place)> conflicts = RenameSolution.ConflictsOf(renamed);
        string described = $"{testCase}: {code.Describe(conflicts.Select(conflict => conflict.Place))}";
        Assert.True(conflicts.All(conflict => conflict.Path == solution.UsePath), described);
        Assert.True(code.Places.All(place => conflicts.Any(conflict => conflict.Place == place)), described);
        Assert.True(conflicts.All(conflict => code.TextOf(conflict.Place) is "crate" or "basket" or "Basket"), described);
        Assert.Equal(conflicts.Distinct(), conflicts);
        Assert.False(renamed["hasMoreConflicts"]!.GetValue<bool>());
    }

    /// <summary>Covers RENAME-031: a mistake that was there before the rename is no conflict, also when the new name moves it.</summary>
    [Fact]
    public async Task RunAsync_WhenTheCodeHadErrorsBefore_ShouldNotTellThemAsConflicts()
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse("class Bas$ket { Missing gone; }\nclass U { Basket b; Missing gone; int M() => \"\"; }\n");
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "AMuchLongerName");

        // Assert
        Assert.Empty(RenameSolution.ConflictsOf(renamed));
    }

    /// <summary>Covers RENAME-016, RENAME-029 and RENAME-031: a conflict in a file that is not open and has no place of the rename.</summary>
    [Fact]
    public async Task RunAsync_WhenTheNewNameIsTakenInAnotherFile_ShouldTellTheConflictThere()
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse("namespace Models;\n\npublic class Bas$ket\n{\n    public int Count { get; set; }\n}\n");
        ulong version = await solution.OpenAsync(solution.PathOf("Models/Basket.cs"), code.Text);
        MarkedRename shelf = MarkedRename.Parse("namespace Models;\n\npublic class «Shelf»;\n");

        // Act
        JsonNode renamed = await solution.AskForEditsAsync(solution.PathOf("Models/Basket.cs"), version, code.Position, "Shelf");

        // Assert
        Assert.Equal(shelf.Text, File.ReadAllText(solution.PathOf("Models/Shelf.cs")));
        Assert.Contains((solution.PathOf("Models/Shelf.cs"), Assert.Single(shelf.Places)), RenameSolution.ConflictsOf(renamed));
        Assert.DoesNotContain(solution.PathOf("Models/Shelf.cs"), RenameSolution.RenamedFilesOf(renamed).Keys);
    }

    /// <summary>Covers RENAME-029: of very many conflicts the first 1,000 are told, and that there are more.</summary>
    [Fact]
    public async Task RunAsync_WhenThereAreVeryManyConflicts_ShouldTellThatThereAreMore()
    {
        // Arrange
        string uses = string.Concat(Enumerable.Range(0, 1_100).Select(index => $"    int M{index}() => basket;\n"));
        MarkedRename code = MarkedRename.Parse($"class A\n{{\n    const int bas$ket = 1;\n    const int crate = 2;\n{uses}}}\n");
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "crate");

        // Assert
        IReadOnlyList<(string Path, RenamedPlace Place)> conflicts = RenameSolution.ConflictsOf(renamed);
        Assert.Equal(1_000, conflicts.Count);
        Assert.Equal(conflicts.Distinct(), conflicts);
        Assert.True(renamed["hasMoreConflicts"]!.GetValue<bool>());
        Assert.Equal(1_101, Assert.Single(RenameSolution.RenamedFilesOf(renamed)).Value["edits"]!.AsArray().Count);
    }
}
