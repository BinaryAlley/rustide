using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for how <see cref="HostSession"/> answers which methods use a member (REFHINT-033, REFHINT-034), written from
/// specs/editor/reference-hints.md alone. Every answer is checked for its fields: see <see cref="CallersSolution"/>.
/// </summary>
public sealed class HostSessionCallersLimitsTests(CallersSolution solution) : IClassFixture<CallersSolution>
{
    /// <summary>The members that the tests ask about.</summary>
    private const string Shelf =
        "using System;\n\nnamespace App\n{\n    class Shelf\n    {\n        public Shelf(int size) { }\n        public int Fill() => 1;\n        public int Size { get; set; }\n        public int this[int index] => index;\n        public static int Twice() => new Shelf(1).Fill();\n    }\n}\n\n";

    /// <summary>Covers REFHINT-033: a method counts that bears an attribute and uses the member in its own body, once, with the full name of its type.</summary>
    [Theory]
    [InlineData("in a block", "namespace App { class Checks { [Obsolete] void Runs() { new Shelf(1).Fill(); } } }", "App:App.Checks.Runs")]
    [InlineData("as an expression", "namespace App { class Checks { [Obsolete] int Runs() => new Shelf(1).Fill(); } }", "App:App.Checks.Runs")]
    [InlineData("three times", "namespace App { class Checks { [Obsolete] int Runs() => new Shelf(1).Fill() + new Shelf(2).Fill() + new Shelf(3).Fill(); } }", "App:App.Checks.Runs")]
    [InlineData("in a lambda", "namespace App { class Checks { [Obsolete] void Runs() { Func<int> later = () => new Shelf(1).Fill(); } } }", "App:App.Checks.Runs")]
    [InlineData("in a local function", "namespace App { class Checks { [Obsolete] void Runs() { int Later() { return new Shelf(1).Fill(); } } } }", "App:App.Checks.Runs")]
    [InlineData("without type parameters", "namespace App { class Checks<T> { class Inner<U> { [Obsolete] void Runs<V>() { new Shelf(1).Fill(); } } } }", "App:App.Checks.Inner.Runs")]
    [InlineData("in no namespace", "class Checks { [Obsolete] void Runs() { new App.Shelf(1).Fill(); } }", "App:Checks.Runs")]
    [InlineData("in a namespace of several parts", "namespace App.Deep.Down { class Checks { [Obsolete] void Runs() { new Shelf(1).Fill(); } } }", "App:App.Deep.Down.Checks.Runs")]
    [InlineData("with other characters", "namespace App { class Prüfung { [Obsolete] void Läuft() { new Shelf(1).Fill(); } } }", "App:App.Prüfung.Läuft")]
    [InlineData("in code with errors", "namespace App { class Checks { [Obsolete] void Runs() { new Shelf(1).Fill(); Missing gone; } } }", "App:App.Checks.Runs")]
    public async Task RunAsync_WhenAMethodWithAnAttributeUsesTheMember_ShouldListItOnce(string testCase, string code, string expected)
    {
        // Act
        string[] callers = await solution.FindAsync(solution.UsePath, Shelf + code, "int Fill()", "Fill", solution.AppProject);

        // Assert
        Assert.True(callers is [string only] && only == expected, $"{testCase}: got {string.Join(' ', callers)}");
    }

    /// <summary>Covers REFHINT-033: what cannot be a test, or uses the member only through something else, is not listed.</summary>
    [Theory]
    [InlineData("a method without an attribute", "namespace App { class Checks { void Runs() { new Shelf(1).Fill(); } } }")]
    [InlineData("an attribute of the type", "namespace App { [Obsolete] class Checks { void Runs() { new Shelf(1).Fill(); } } }")]
    [InlineData("an attribute of a parameter", "namespace App { class Checks { void Runs([System.Runtime.InteropServices.In] int first) { new Shelf(1).Fill(); } } }")]
    [InlineData("an attribute of a local function", "namespace App { class Checks { void Runs() { [Obsolete] int Later() => new Shelf(1).Fill(); } } }")]
    [InlineData("a use in the attribute alone", "namespace App { class Checks { [Obsolete(nameof(Shelf.Fill))] void Runs() { } } }")]
    [InlineData("a use through another method", "namespace App { class Checks { [Obsolete] void Runs() { Shelf.Twice(); } } }")]
    [InlineData("a property", "namespace App { class Checks { [Obsolete] int Runs => new Shelf(1).Fill(); } }")]
    [InlineData("a field", "namespace App { class Checks { [Obsolete] int _runs = new Shelf(1).Fill(); } }")]
    [InlineData("a member of the same name", "namespace App { class Other { public long Fill() => 1; } class Checks { [Obsolete] void Runs() { new Other().Fill(); } } }")]
    [InlineData("a comment and a text", "namespace App { class Checks { [Obsolete] string Runs() { /* new Shelf(1).Fill(); */ return \"new Shelf(1).Fill()\"; } } }")]
    public async Task RunAsync_WhenNothingCanBeATestOfTheMember_ShouldListNone(string testCase, string code)
    {
        // Act
        string[] callers = await solution.FindAsync(solution.UsePath, Shelf + code, "int Fill()", "Fill", solution.AppProject);

        // Assert
        Assert.True(callers.Length == 0, $"{testCase}: got {string.Join(' ', callers)}");
    }

    /// <summary>Covers REFHINT-033: every kind of member is asked about by the place of its name, and where none is declared there are no methods.</summary>
    [Theory]
    [InlineData("a constructor", "public Shelf(int size)", "Shelf", "App:App.Checks.Creates")]
    [InlineData("a property", "int Size", "Size", "App:App.Checks.Sizes")]
    [InlineData("an indexer", "int this[", "this", "App:App.Checks.Indexes")]
    [InlineData("a type", "class Shelf", "Shelf", "")]
    [InlineData("a namespace", "namespace App\n", "App", "")]
    [InlineData("a keyword", "class Shelf", "class", "")]
    [InlineData("a use", "first.Size = 2", "Size", "")]
    public async Task RunAsync_WhenAskedAtAPlace_ShouldListWhatUsesTheMemberDeclaredThere(string testCase, string declaration, string name, string expected)
    {
        // Arrange
        const string Checks =
            "namespace App.More\n{\n    class None { }\n}\nnamespace App { class Checks { [Obsolete] void Creates() { new Shelf(1); } [Obsolete] void Sizes(Shelf first) { first.Size = 2; } [Obsolete] int Indexes(Shelf first) => first[3]; } }";

        // Act
        string[] callers = await solution.FindAsync(solution.UsePath, Shelf + Checks, declaration, name, solution.AppProject);

        // Assert
        Assert.True(string.Join(' ', callers) == expected, $"{testCase}: got {string.Join(' ', callers)}");
    }

    /// <summary>
    /// Covers REFHINT-033: a method is listed once for a project, also for one with two target frameworks, and only for the projects that were named. A path
    /// that is no project of the solution, or that is there twice, changes nothing.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenTheFileIsInSeveralProjects_ShouldListTheMethodOnceForEachProjectNamed()
    {
        // Arrange
        const string Text = "using System;\n\nnamespace Shared;\n\nclass Token\n{\n    public int Read() => 1;\n    [Obsolete] void Runs() { Read(); }\n}\n";
        string shared = solution.PathOf("Shared/Token.cs");
        string many = solution.PathOf("Many/Many.csproj");
        (string Case, string[] Projects, string[] Expected)[] cases =
        [
            ("both", [solution.AppProject, many], ["App:Shared.Token.Runs", "Many:Shared.Token.Runs"]),
            ("one with two frameworks", [many], ["Many:Shared.Token.Runs"]),
            ("one that is there twice", [many, many], ["Many:Shared.Token.Runs"]),
            ("one that uses nothing of it", [solution.PathOf("Models/Models.csproj")], []),
            ("none", [], []),
            ("no projects of the solution", ["", "\0", "Many.csproj", "C:/<é𝄞>|?*.csproj", solution.PathOf("Sample.slnx"), solution.PathOf("Many"), shared], []),
            ("one among 10,000 others", [.. Enumerable.Range(0, 10_000).Select(index => solution.PathOf($"Gone/{index}.csproj")), many], ["Many:Shared.Token.Runs"]),
        ];

        foreach ((string testCase, string[] projects, string[] expected) in cases)
        {
            // Act
            string[] callers = await solution.FindAsync(shared, Text, "int Read()", "Read", projects);

            // Assert
            Assert.True(expected.SequenceEqual(callers), $"{testCase}: got {string.Join(' ', callers)}");
        }
    }

    /// <summary>Covers REFHINT-033: in a file that belongs to no project no member is used by a method of a project.</summary>
    [Fact]
    public async Task RunAsync_WhenTheFileIsInNoProject_ShouldListNone()
    {
        // Act
        string[] callers = await solution.FindAsync(
            SampleCode.LoosePath, "class Loose\n{\n    int Read() => 1;\n    [System.Obsolete] void Runs() { Read(); }\n}\n", "int Read()", "Read", solution.AppProject);

        // Assert
        Assert.Empty(callers);
    }

    /// <summary>
    /// Covers REFHINT-034 with REFHINT-031: a position behind the text, which has 21 units, is answered as failed with a message, as for counting, and the host goes on.
    /// </summary>
    [Theory]
    [InlineData("behind the text", 22L)]
    [InlineData("the largest position", 4_294_967_295L)]
    public async Task RunAsync_WhenThePositionOfTheMemberIsOutside_ShouldAnswerFailedAndGoOn(string testCase, long position)
    {
        // Arrange
        const string Text = "/*𝄞*/ class Use { }\n";
        Assert.Equal(21, Text.Length);
        ulong version = await solution.OpenAsync(solution.UsePath, Text);

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, position, solution.AppProject);

        // Assert
        Assert.True(outcome["kind"]?.GetValue<string>() == "failed", $"{testCase}: {outcome.ToJsonString()}");
        Assert.Equal(["kind", "message"], outcome.AsObject().Select(property => property.Key));
        Assert.False(string.IsNullOrWhiteSpace(outcome["message"]?.GetValue<string>()), testCase);
        await AssertGoesOnAsync();
    }

    /// <summary>Covers REFHINT-034 with REFHINT-031: a version that the host does not have, and a document that is not open, are answered as cancelled.</summary>
    [Fact]
    public async Task RunAsync_WhenTheHostDoesNotHaveTheTextOfTheMember_ShouldAnswerCancelled()
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, Shelf);
        (string Case, string Path, ulong Version)[] cases =
        [
            ("the version before", solution.UsePath, version - 1),
            ("a version that is still to come", solution.UsePath, version + 1_000_000),
            ("a document that is not open", solution.PathOf("App/Missing.cs"), version),
            ("a path that no file can have", "\0", version),
            ("no path", "", version),
        ];

        foreach ((string testCase, string path, ulong asked) in cases)
        {
            // Act
            JsonNode outcome = await solution.AskAsync(path, asked, 0, solution.AppProject);

            // Assert
            Assert.True(outcome.ToJsonString() == CallersSolution.Cancelled, $"{testCase}: {outcome.ToJsonString()}");
        }
    }

    /// <summary>Covers REFHINT-034 with REFHINT-017: after an edit of a body the methods are those of the new text, whatever was kept from before.</summary>
    [Fact]
    public async Task RunAsync_WhenABodyChanges_ShouldListTheMethodsOfTheNewText()
    {
        // Arrange
        const string Empty = "namespace App { class Checks { [Obsolete] void Runs() { } } }";
        string[] before = await solution.FindAsync(solution.UsePath, Shelf + Empty, "int Fill()", "Fill", solution.AppProject);
        string text = Shelf + Empty;
        int start = text.IndexOf("{ } } }", StringComparison.Ordinal) + 2;
        ulong version = solution.NextNumber();
        await solution.Host.SendAsync(JsonSerializer.Serialize(new
        {
            type = "documentChangedNotification",
            body = new { path = solution.UsePath, version, changes = new[] { new { start, end = start, text = "new Shelf(1).Fill(); " } } },
        }));

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, ClassifiedText.OffsetOf(text, "int Fill()", "Fill"), solution.AppProject);

        // Assert
        Assert.Empty(before);
        Assert.Equal(["App:App.Checks.Runs"], CallersSolution.CallersOf(outcome));
    }

    /// <summary>Covers REFHINT-034: callers do not end early as the count does, so each of 2,000 methods is listed.</summary>
    [Fact]
    public async Task RunAsync_WhenVeryManyMethodsUseTheMember_ShouldListEach()
    {
        // Act
        string[] callers = await solution.FindAsync(solution.UsePath, TextWithCallers(2_000), "int Fill()", "Fill", solution.AppProject);

        // Assert
        Assert.Equal(Enumerable.Range(0, 2_000).Select(index => $"App:App.Checks.Runs{index}").Order(StringComparer.Ordinal), callers);
    }

    /// <summary>Covers REFHINT-034 with REFHINT-014: a request that is cancelled is answered once, as cancelled or, when it was quicker, completed, and the host goes on.</summary>
    [Fact]
    public async Task RunAsync_WhenLookingForMethodsIsCancelled_ShouldAnswerOnceAndGoOn()
    {
        // Arrange
        string text = TextWithCallers(5_000);
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        ulong requestId = solution.NextNumber();
        string request = CallersSolution.RequestLine(requestId, solution.UsePath, version, ClassifiedText.OffsetOf(text, "int Fill()", "Fill"), solution.AppProject);
        string cancellation = CallersSolution.CancellationLine(requestId);

        // Act
        await solution.Host.SendAsync($"{request}\n{cancellation}\n{cancellation}");
        (ulong answered, JsonNode outcome) = await solution.ReceiveAnswerAsync();

        // Assert: the next answer is the one to the next request, so the first was answered once.
        Assert.Equal(requestId, answered);
        Assert.True(outcome.ToJsonString() == CallersSolution.Cancelled || CallersSolution.CallersOf(outcome).Length == 5_000);
        await AssertGoesOnAsync();
    }

    /// <summary>Covers REFHINT-034 with REFHINT-032: another request that comes while methods are looked for is answered without waiting for that.</summary>
    [Fact]
    public async Task RunAsync_WhenAnotherRequestComesMeanwhile_ShouldAnswerItFirst()
    {
        // Arrange: a document that is not open is answered at once, and 5,000 new bodies are not read at once.
        string text = TextWithCallers(5_000);
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        string request = CallersSolution.RequestLine(
            solution.NextNumber(), solution.UsePath, version, ClassifiedText.OffsetOf(text, "int Fill()", "Fill"), solution.AppProject);
        string other = FormattingSolution.RequestLine(solution.NextNumber(), solution.PathOf("App/Missing.cs"), 1, FormattingSolution.WholeDocument);

        // Act
        await solution.Host.SendAsync($"{request}\n{other}");
        List<string> answers = [];
        while (answers.Count < 2)
        {
            (string type, _) = await solution.Host.ReceiveNextAsync();
            if (type is CallersSolution.ResponseType or "formatResponse")
            {
                answers.Add(type);
            }
        }

        // Assert
        Assert.Equal(["formatResponse", CallersSolution.ResponseType], answers);
    }

    // Returns the members with `count` methods with an attribute that each use `Fill`.
    private static string TextWithCallers(int count) =>
        $"{Shelf}namespace App\n{{\nclass Checks\n{{\n{string.Concat(Enumerable.Range(0, count).Select(index => $"[Obsolete] void Runs{index}() {{ new Shelf({index}).Fill(); }}\n"))}}}\n}}\n";

    // Checks that the host still finds a method.
    private async Task AssertGoesOnAsync() =>
        Assert.Equal(
            ["App:App.Checks.Runs"],
            await solution.FindAsync(
                solution.UsePath, $"{Shelf}namespace App {{ class Checks {{ [Obsolete] void Runs() {{ new Shelf(1).Fill(); }} }} }}", "int Fill()", "Fill", solution.AppProject));
}
