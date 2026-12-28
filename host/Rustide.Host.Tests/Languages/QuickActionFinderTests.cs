using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CodeActions;
using Microsoft.CodeAnalysis.CodeFixes;
using Microsoft.CodeAnalysis.CodeRefactorings;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="QuickActionFinder"/>, <see cref="QuickActionList"/> and <see cref="QuickActionProviders"/> with providers of their own.</summary>
public sealed class QuickActionFinderTests
{
    private const string Code = "class Use { Missing first; Missing second; }\n";

    private readonly List<string> _log = [];

    /// <summary>Covers QUICKACT-027: a provider that fails, when it is created or when it is asked, is left out with a line in the log, and the others stay.</summary>
    [Fact]
    public async Task FindAsync_WhenAProviderThrows_ShouldLeaveItOutAndLogIt()
    {
        // Arrange
        QuickActionProviders providers = new(
            [
                Named<CodeFixProvider>("Fix that cannot be made", () => throw new InvalidOperationException("no parts")),
                Named<CodeFixProvider>("Broken fix", () => new Fixes(_ => throw new InvalidOperationException("broken"))),
                Named<CodeFixProvider>("Good fix", () => new Fixes(_ => [Action("Fix it")])),
            ],
            [
                Named<CodeRefactoringProvider>("Broken refactoring", () => new Refactorings(() => throw new OperationCanceledException("not ours"))),
                Named<CodeRefactoringProvider>("Good refactoring", () => new Refactorings(() => [Action("Change it")])),
            ]);

        // Act
        IReadOnlyList<FoundQuickAction> found = await FindAsync(providers);

        // Assert
        Assert.Equal(["Fix it", "Change it"], found.Select(action => action.Action.Title));
        Assert.All(["Fix that cannot be made", "Broken fix", "Broken refactoring"], name => Assert.Contains(_log, line => line.Contains($"'{name}'", StringComparison.Ordinal)));
        Assert.DoesNotContain(_log, line => line.Contains("Good", StringComparison.Ordinal));
    }

    /// <summary>Covers QUICKACT-021 and QUICKACT-027: an action with a dialog is left out, also from a submenu, and a submenu without actions as well.</summary>
    [Fact]
    public async Task FindAsync_WhenAnActionNeedsADialog_ShouldLeaveItOut()
    {
        // Arrange
        QuickActionProviders providers = new([], [
            Named<CodeRefactoringProvider>("Refactoring", () => new Refactorings(() =>
            [
                new ActionWithDialog(),
                CodeAction.Create("Only dialogs", [new ActionWithDialog()], isInlinable: false),
                CodeAction.Create("Some dialogs", [new ActionWithDialog(), Action("Without one")], isInlinable: false),
            ])),
        ]);

        // Act
        IReadOnlyList<FoundQuickAction> found = await FindAsync(providers);

        // Assert
        FoundQuickAction only = Assert.Single(found);
        Assert.Equal("Some dialogs", only.Action.Title);
        Assert.Equal("Without one", Assert.Single(only.Children).Action.Title);
    }

    /// <summary>Covers QUICKACT-007: what is wrong twice on a line has one row, and actions of one provider are in one group.</summary>
    [Fact]
    public async Task FindAsync_WhenTheSameIsWrongTwice_ShouldOfferTheFixOnce()
    {
        // Arrange
        QuickActionProviders providers = new(
            [Named<CodeFixProvider>("Fix", () => new Fixes(_ => [Action("Fix it")]))],
            [
                Named<CodeRefactoringProvider>("Two", () => new Refactorings(() => [Action("One"), Action("Two")])),
                Named<CodeRefactoringProvider>("Another", () => new Refactorings(() => [Action("Three")])),
            ]);

        // Act
        IReadOnlyList<FoundQuickAction> found = await FindAsync(providers);

        // Assert
        Assert.Equal(["Fix it", "One", "Two", "Three"], found.Select(action => action.Action.Title));
        Assert.Equal(found[1].Group, found[2].Group);
        Assert.Equal(3, found.Select(action => action.Group).Distinct().Count());
    }

    /// <summary>Covers QUICKACT-027 (a file in several projects): what only another project reports has its fix, and what both report has it once.</summary>
    [Fact]
    public async Task FindAsync_WhenAFileIsInTwoProjects_ShouldOfferTheFixesForWhatAnyOfThemReports()
    {
        // Arrange
        const string Shared = "class Use {\n#if OTHER\n Missing first;\n#endif\n}\n";
        using AdhocWorkspace workspace = new();
        MetadataReference library = MetadataReference.CreateFromFile(typeof(object).Assembly.Location);
        DocumentId first = DocumentId.CreateNewId(ProjectId.CreateNewId());
        DocumentId second = DocumentId.CreateNewId(ProjectId.CreateNewId());
        Solution solution = workspace.CurrentSolution
            .AddProject(first.ProjectId, "First", "First", LanguageNames.CSharp)
            .AddProject(second.ProjectId, "Second", "Second", LanguageNames.CSharp)
            .WithProjectParseOptions(second.ProjectId, new CSharpParseOptions(preprocessorSymbols: ["OTHER"]))
            .AddMetadataReference(first.ProjectId, library)
            .AddMetadataReference(second.ProjectId, library)
            .AddDocument(first, "Use.cs", Shared, filePath: "/s/Use.cs")
            .AddDocument(second, "Use.cs", Shared, filePath: "/s/Use.cs");
        QuickActionProviders providers = new([Named<CodeFixProvider>("Fix", () => new Fixes(_ => [Action("Fix it")]))], []);
        TextSpan place = new(Shared.IndexOf("Missing", StringComparison.Ordinal), 0);

        // Act
        IReadOnlyList<FoundQuickAction> found = await new QuickActionFinder(solution.GetDocument(first)!, isLoose: false, place, providers, _log.Add).FindAsync(TestContext.Current.CancellationToken);
        IReadOnlyList<FoundQuickAction> foundAlone = await new QuickActionFinder(solution.GetDocument(first)!, isLoose: true, place, providers, _log.Add).FindAsync(TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal("Fix it", Assert.Single(found).Action.Title);
        Assert.Empty(foundAlone);
    }

    /// <summary>Covers QUICKACT-023: a long title and a long message are cut, and the log says so.</summary>
    [Fact]
    public async Task FindAsync_WhenTextsAreTooLong_ShouldCutThemAndLogIt()
    {
        // Arrange
        string name = new('M', QuickActionDiagnostic.MaximumMessageLength);
        QuickActionProviders providers = new([Named<CodeFixProvider>("Fix", () => new Fixes(_ => [Action(new string('t', QuickAction.MaximumTitleLength + 1))]))], []);

        // Act
        QuickActionList list = new(await FindAsync(providers, $"class Use {{ {name} first; }}\n"), new AdhocWorkspace().CurrentSolution, _log.Add);

        // Assert
        QuickAction action = Assert.Single(list.Actions);
        Assert.Equal(QuickAction.MaximumTitleLength, action.Title.Length);
        Assert.Equal(QuickActionDiagnostic.MaximumMessageLength, action.Diagnostic!.Message.Length);
        Assert.Contains(_log, line => line.Contains("title", StringComparison.Ordinal));
        Assert.Contains(_log, line => line.Contains("message", StringComparison.Ordinal));
    }

    /// <summary>Covers QUICKACT-023: at most 200 actions, children counted, and the log says that others are left out.</summary>
    [Theory]
    [InlineData("as many as there may be", 200, 200, false)]
    [InlineData("one more", 201, 200, true)]
    public async Task FindAsync_WhenThereAreManyActions_ShouldListAsManyAsThereMayBe(string testCase, int offered, int expected, bool isLogged)
    {
        // Arrange: the first is a submenu, which counts as well.
        CodeAction[] actions = [CodeAction.Create("Submenu", [Action("Child")], isInlinable: false), .. Enumerable.Range(0, offered - 2).Select(number => Action($"Action {number}"))];
        QuickActionProviders providers = new([], [Named<CodeRefactoringProvider>("Many", () => new Refactorings(() => actions))]);

        // Act
        QuickActionList list = new(await FindAsync(providers), new AdhocWorkspace().CurrentSolution, _log.Add);

        // Assert
        int count = list.Actions.Sum(action => 1 + action.Children.Count);
        Assert.True(count == expected, $"{testCase}: {count}");
        Assert.Equal(isLogged, _log.Count > 0);
        Assert.True(list.TryGet((uint)expected - 1, out _));
        Assert.False(list.TryGet((uint)expected, out _));
    }

    /// <summary>Covers QUICKACT-023: at most three levels; a submenu that would open a fourth is left out.</summary>
    [Fact]
    public async Task FindAsync_WhenSubmenusAreDeep_ShouldLeaveOutTheFourthLevel()
    {
        // Arrange
        CodeAction tooDeep = CodeAction.Create("Third", [Action("Fourth")], isInlinable: false);
        CodeAction[] actions =
        [
            CodeAction.Create("First", [CodeAction.Create("Second", [tooDeep, Action("Third too")], isInlinable: false)], isInlinable: false),
            CodeAction.Create("Only deep", [CodeAction.Create("Second", [tooDeep], isInlinable: false)], isInlinable: false),
            Action("Last"),
        ];
        QuickActionProviders providers = new([], [Named<CodeRefactoringProvider>("Deep", () => new Refactorings(() => actions))]);

        // Act
        QuickActionList list = new(await FindAsync(providers), new AdhocWorkspace().CurrentSolution, _log.Add);

        // Assert
        Assert.Equal(["First", "Last"], list.Actions.Select(action => action.Title));
        Assert.Equal("Third too", Assert.Single(Assert.Single(list.Actions[0].Children).Children).Title);
        Assert.Equal([0u, 3u], list.Actions.Select(action => action.Action));
        Assert.Single(_log);
    }

    /// <summary>Covers QUICKACT-007: providers are in the order that they ask for, and a circle ends.</summary>
    [Fact]
    public void InOrder_WhenProvidersNameOthers_ShouldPutThemBehindOrBefore()
    {
        // Arrange
        QuickActionProvider<CodeFixProvider> Wishing(string name, string[] after, string[] before) => Named<CodeFixProvider>(name, () => new Fixes(_ => [])) with { After = after, Before = before };

        // Act
        IReadOnlyList<QuickActionProvider<CodeFixProvider>> ordered = QuickActionProviders.InOrder(
            [Wishing("c", ["b"], []), Wishing("b", ["unknown"], []), Wishing("a", [], ["b"]), Wishing("x", ["y"], []), Wishing("y", ["x"], [])]);

        // Assert
        Assert.Equal(["a", "b", "c", "y", "x"], ordered.Select(provider => provider.Name));
    }

    /// <summary>Covers QUICKACT-027: each provider that is treated in its own way is one that Roslyn has, so a rename in a new version is noticed.</summary>
    [Fact]
    public void From_WhenRoslynsProvidersAreLookedUp_ShouldHaveThoseThatAreTreatedInTheirOwnWay()
    {
        // Act
        string[] names = [.. RoslynServices.QuickActions.Fixes.Select(provider => provider.Name), .. RoslynServices.QuickActions.Refactorings.Select(provider => provider.Name)];

        // Assert
        Assert.Contains(QuickActionProviders.RemovesUnnecessaryUsings, names);
        Assert.Empty(QuickActionProviders.NotOnlyTexts.Except(names));
    }

    /// <summary>Covers QUICKACT-007: each provider whose place was observed is one that Roslyn has, so a rename in a new version is noticed.</summary>
    [Fact]
    public void From_WhenRoslynsProvidersAreLookedUp_ShouldHaveThoseWhosePlaceWasObserved()
    {
        // Act
        string[] names = [.. RoslynServices.QuickActions.Refactorings.Select(provider => provider.Name)];

        // Assert
        Assert.Empty(QuickActionProviders.ObservedAfter.Keys.Concat(QuickActionProviders.ObservedAfter.Values.SelectMany(earlier => earlier)).Except(names));
        Assert.All(
            QuickActionProviders.ObservedAfter,
            observed => Assert.All(observed.Value, earlier => Assert.True(Array.IndexOf(names, earlier) < Array.IndexOf(names, observed.Key), $"{observed.Key} is before {earlier}")));
    }

    private async Task<IReadOnlyList<FoundQuickAction>> FindAsync(QuickActionProviders providers, string code = Code)
    {
        using AdhocWorkspace workspace = new();
        Project project = workspace.AddProject("App", LanguageNames.CSharp).AddMetadataReference(MetadataReference.CreateFromFile(typeof(object).Assembly.Location));
        Document document = project.AddDocument("Use.cs", SourceText.From(code));
        return await new QuickActionFinder(document, isLoose: false, new TextSpan(code.IndexOf('{', StringComparison.Ordinal) + 3, 0), providers, _log.Add)
            .FindAsync(TestContext.Current.CancellationToken);
    }

    private static CodeAction Action(string title) => CodeAction.Create(title, _ => Task.FromResult(new AdhocWorkspace().CurrentSolution));

    private static QuickActionProvider<TProvider> Named<TProvider>(string name, Func<TProvider> create)
        where TProvider : class => new(name, new Lazy<TProvider>(create), [], []);

    private sealed class ActionWithDialog : CodeActionWithOptions
    {
        public override string Title => "Ask first...";

        public override object? GetOptions(CancellationToken cancellationToken) => null;

        protected override Task<IEnumerable<CodeActionOperation>> ComputeOperationsAsync(object options, CancellationToken cancellationToken) => Task.FromResult<IEnumerable<CodeActionOperation>>([]);
    }

    private sealed class Fixes(Func<Diagnostic, IReadOnlyList<CodeAction>> offer) : CodeFixProvider
    {
        public override ImmutableArray<string> FixableDiagnosticIds => ["CS0246"];

        public override Task RegisterCodeFixesAsync(CodeFixContext context)
        {
            foreach (CodeAction action in offer(context.Diagnostics[0]))
            {
                context.RegisterCodeFix(action, context.Diagnostics);
            }
            return Task.CompletedTask;
        }
    }

    private sealed class Refactorings(Func<IReadOnlyList<CodeAction>> offer) : CodeRefactoringProvider
    {
        public override Task ComputeRefactoringsAsync(CodeRefactoringContext context)
        {
            foreach (CodeAction action in offer())
            {
                context.RegisterRefactoring(action);
            }
            return Task.CompletedTask;
        }
    }
}
