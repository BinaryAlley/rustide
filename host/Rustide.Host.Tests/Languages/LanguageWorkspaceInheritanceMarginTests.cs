using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.InheritanceMarginAsync"/> (specs/editor/inheritance-margin.md). A marked text
/// puts a caret mark <c>$$</c> only where a test asks about a position; most requests cover the whole text.
/// </summary>
public sealed class LanguageWorkspaceInheritanceMarginTests(InheritanceSolution solution) : IClassFixture<InheritanceSolution>
{
    [Fact]
    public async Task InheritanceMarginAsync_WhenAClassHasABaseClassAndAnInterface_ShouldListBoth()
    {
        // Arrange
        const string Text = "namespace App;\npublic class Base { }\npublic interface IThing { }\npublic sealed class Derived : Base, IThing { }\n";

        // Act
        InheritanceMarginOutcome outcome = await solution.AskAsync(Text);

        // Assert
        IReadOnlyList<InheritanceMarginItem> items = Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items;
        InheritanceMarginItem derived = Assert.Single(items, item => item.Name == "Derived");
        Assert.Equal(4U, derived.Line);
        Assert.Null(derived.Title);
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.ImplementedInterface, "IThing", "interface", solution.UsePath, 3, 18),
                new InheritanceTarget(InheritanceRelationships.BaseType, "Base", "class", solution.UsePath, 2, 14),
            ],
            derived.Targets);
        InheritanceMarginItem baseClass = Assert.Single(items, item => item.Name == "Base");
        Assert.Equal(
            [new InheritanceTarget(InheritanceRelationships.DerivedType, "Derived", "class", solution.UsePath, 4, 21)],
            baseClass.Targets);
        InheritanceMarginItem thing = Assert.Single(items, item => item.Name == "IThing");
        Assert.Equal(
            [new InheritanceTarget(InheritanceRelationships.ImplementingType, "Derived", "class", solution.UsePath, 4, 21)],
            thing.Targets);
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenAnInterfaceIsInheritedAndImplemented_ShouldListInterfacesAndImplementingTypes()
    {
        // Arrange
        const string Text = "namespace App;\npublic interface IRoot { }\npublic interface IMiddle : IRoot { }\npublic sealed class Leaf : IMiddle { }\n";

        // Act
        InheritanceMarginOutcome outcome = await solution.AskAsync(Text);

        // Assert
        IReadOnlyList<InheritanceMarginItem> items = Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items;
        InheritanceMarginItem root = Assert.Single(items, item => item.Name == "IRoot");
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.ImplementingType, "IMiddle", "interface", solution.UsePath, 3, 18),
                new InheritanceTarget(InheritanceRelationships.ImplementingType, "Leaf", "class", solution.UsePath, 4, 21),
            ],
            root.Targets);
        InheritanceMarginItem middle = Assert.Single(items, item => item.Name == "IMiddle");
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.InheritedInterface, "IRoot", "interface", solution.UsePath, 2, 18),
                new InheritanceTarget(InheritanceRelationships.ImplementingType, "Leaf", "class", solution.UsePath, 4, 21),
            ],
            middle.Targets);
        InheritanceMarginItem leaf = Assert.Single(items, item => item.Name == "Leaf");
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.ImplementedInterface, "IMiddle", "interface", solution.UsePath, 3, 18),
                new InheritanceTarget(InheritanceRelationships.ImplementedInterface, "IRoot", "interface", solution.UsePath, 2, 18),
            ],
            leaf.Targets);
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenDeclarationsDeriveAcrossFiles_ShouldNameThemAndGiveTheirPlaces()
    {
        // Arrange: Local is an open document of App, Artist a file of Models; ask for the file of Artist.
        const string Text = "using Models;\nnamespace App;\npublic sealed class Local : Artist { }\n";
        solution.Open("App/Use.cs", Text);
        string artistPath = solution.PathOf("Models/Implementations.cs");
        string artistText = File.ReadAllText(artistPath);
        (_, ulong artistVersion) = solution.Open("Models/Implementations.cs", artistText);

        // Act
        InheritanceMarginOutcome outcome =
            await solution.Workspace.InheritanceMarginAsync(artistPath, artistVersion, 0, (uint)artistText.Length, false, TestContext.Current.CancellationToken);

        // Assert
        IReadOnlyList<InheritanceMarginItem> items = Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items;
        InheritanceMarginItem artist = Assert.Single(items, item => item.Name == "Artist");
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.ImplementedInterface, "IEquatable<T>", "interface", null, null, null),
                new InheritanceTarget(InheritanceRelationships.ImplementedInterface, "IRepository", "interface", solution.PathOf("Models/Contracts.cs"), 3, 18),
                new InheritanceTarget(InheritanceRelationships.BaseType, "AggregateRoot<TId>", "class", solution.PathOf("Models/Contracts.cs"), 26, 14),
                new InheritanceTarget(InheritanceRelationships.BaseType, "Entity<T>", "class", solution.PathOf("Models/Contracts.cs"), 15, 23),
                new InheritanceTarget(InheritanceRelationships.DerivedType, "DerivedArtist", "class", solution.PathOf("Models/Implementations.cs"), 12, 21),
                new InheritanceTarget(InheritanceRelationships.DerivedType, "Local", "class", solution.UsePath, 3, 21),
            ],
            artist.Targets);
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenMembersOverrideAndImplement_ShouldWalkTheChains()
    {
        // Arrange
        const string Text = """
            namespace App;
            public abstract class Animal
            {
                public virtual void Speak() { }
                public abstract void Move();
                public virtual int Age { get; set; }
                public virtual event System.EventHandler? Born;
            }
            public class Dog : Animal
            {
                public override void Speak() { }
                public override void Move() { }
                public override int Age { get; set; }
                public override event System.EventHandler? Born;
            }
            public class Puppy : Dog
            {
                public override void Speak() { }
            }
            """;

        // Act
        InheritanceMarginOutcome outcome = await solution.AskAsync(Text, includeGlobalImports: false);

        // Assert
        IReadOnlyList<InheritanceMarginItem> items = Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items;
        InheritanceMarginItem speak = Assert.Single(items, item => item.Name == "Animal.Speak");
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.OverridingMember, "Dog.Speak", "method", solution.UsePath, 11, 26),
                new InheritanceTarget(InheritanceRelationships.OverridingMember, "Puppy.Speak", "method", solution.UsePath, 18, 26),
            ],
            speak.Targets);
        InheritanceMarginItem dogSpeak = Assert.Single(items, item => item.Name == "Dog.Speak");
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.OverriddenMember, "Animal.Speak", "method", solution.UsePath, 4, 25),
                new InheritanceTarget(InheritanceRelationships.OverridingMember, "Puppy.Speak", "method", solution.UsePath, 18, 26),
            ],
            dogSpeak.Targets);
        InheritanceMarginItem puppySpeak = Assert.Single(items, item => item.Name == "Puppy.Speak");
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.OverriddenMember, "Animal.Speak", "method", solution.UsePath, 4, 25),
                new InheritanceTarget(InheritanceRelationships.OverriddenMember, "Dog.Speak", "method", solution.UsePath, 11, 26),
            ],
            puppySpeak.Targets);
        InheritanceMarginItem move = Assert.Single(items, item => item.Name == "Animal.Move");
        Assert.Equal(
            [new InheritanceTarget(InheritanceRelationships.OverridingMember, "Dog.Move", "method", solution.UsePath, 12, 26)],
            move.Targets);
        InheritanceMarginItem age = Assert.Single(items, item => item.Name == "Animal.Age");
        Assert.Equal(
            [new InheritanceTarget(InheritanceRelationships.OverridingMember, "Dog.Age", "property", solution.UsePath, 13, 25)],
            age.Targets);
        InheritanceMarginItem born = Assert.Single(items, item => item.Name == "Animal.Born");
        Assert.Equal(
            [new InheritanceTarget(InheritanceRelationships.OverridingMember, "Dog.Born", "event", solution.UsePath, 14, 48)],
            born.Targets);
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenAnInterfaceMemberIsImplemented_ShouldListItsImplementationsAndTheirOverrides()
    {
        // Arrange
        const string Text = """
            namespace App;
            public interface IRun
            {
                void Go();
            }
            public abstract class Runner : IRun
            {
                public abstract void Go();
            }
            public class FastRunner : Runner
            {
                public override void Go() { }
            }
            public class Direct : IRun
            {
                public void Go() { }
            }
            """;

        // Act
        InheritanceMarginOutcome outcome = await solution.AskAsync(Text, includeGlobalImports: false);

        // Assert
        IReadOnlyList<InheritanceMarginItem> items = Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items;
        InheritanceMarginItem interfaceGo = Assert.Single(items, item => item.Name == "IRun.Go");
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.ImplementingMember, "Direct.Go", "method", solution.UsePath, 16, 17),
                new InheritanceTarget(InheritanceRelationships.ImplementingMember, "FastRunner.Go", "method", solution.UsePath, 12, 26),
                new InheritanceTarget(InheritanceRelationships.ImplementingMember, "Runner.Go", "method", solution.UsePath, 8, 26),
            ],
            interfaceGo.Targets);
        InheritanceMarginItem runnerGo = Assert.Single(items, item => item.Name == "Runner.Go");
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.ImplementedMember, "IRun.Go", "method", solution.UsePath, 4, 10),
                new InheritanceTarget(InheritanceRelationships.OverridingMember, "FastRunner.Go", "method", solution.UsePath, 12, 26),
            ],
            runnerGo.Targets);
        InheritanceMarginItem fastGo = Assert.Single(items, item => item.Name == "FastRunner.Go");
        Assert.Equal(
            [
                new InheritanceTarget(InheritanceRelationships.ImplementedMember, "IRun.Go", "method", solution.UsePath, 4, 10),
                new InheritanceTarget(InheritanceRelationships.OverriddenMember, "Runner.Go", "method", solution.UsePath, 8, 26),
            ],
            fastGo.Targets);
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenAnOverrideTargetIsInMetadata_ShouldListItWithoutAPlace()
    {
        // Arrange
        const string Text = "namespace App;\npublic class Thing\n{\n    public override bool Equals(object? obj) => false;\n}\n";

        // Act
        InheritanceMarginOutcome outcome = await solution.AskAsync(Text, includeGlobalImports: false);

        // Assert
        IReadOnlyList<InheritanceMarginItem> items = Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items;
        InheritanceMarginItem equals = Assert.Single(items, item => item.Name == "Thing.Equals");
        Assert.Equal(
            [new InheritanceTarget(InheritanceRelationships.OverriddenMember, "object.Equals", "method", null, null, null)],
            equals.Targets);
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenADeclarationCannotTakePart_ShouldHaveNoItem()
    {
        // Arrange
        const string Text = """
            namespace App;
            public static class Helpers { public static void Help() { } }
            public enum Kind { One }
            public delegate void Notify();
            public class Shelf
            {
                public Shelf() { }
                private int _count;
                public int Count { get; set; }
            }
            """;

        // Act
        InheritanceMarginOutcome outcome = await solution.AskAsync(Text, includeGlobalImports: false);

        // Assert
        IReadOnlyList<InheritanceMarginItem> items = Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items;
        Assert.DoesNotContain(items, item => item.Name.Contains("Helpers", StringComparison.Ordinal));
        Assert.DoesNotContain(items, item => item.Name.Contains("Kind", StringComparison.Ordinal));
        Assert.DoesNotContain(items, item => item.Name.Contains("Notify", StringComparison.Ordinal));
        Assert.DoesNotContain(items, item => item.Name.Contains("Shelf.Shelf", StringComparison.Ordinal));
        Assert.DoesNotContain(items, item => item.Name.Contains("_count", StringComparison.Ordinal));
        Assert.DoesNotContain(items, item => item.Name.Contains("Shelf.Count", StringComparison.Ordinal));
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenTypesAreNestedOrGeneric_ShouldWriteTheirNamesWithContainingTypesAndParameters()
    {
        // Arrange
        const string Text = """
            namespace App;
            public class Base { }
            public class Outer<T>
            {
                public class Inner : Base { }
                public class Inner<TInner> : Base { }
            }
            """;

        // Act
        InheritanceMarginOutcome outcome = await solution.AskAsync(Text, includeGlobalImports: false);

        // Assert
        IReadOnlyList<InheritanceMarginItem> items = Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items;
        Assert.Contains(items, item => item.Name == "Outer<T>.Inner");
        Assert.Contains(items, item => item.Name == "Outer<T>.Inner<TInner>");
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenTheRangeCoversOnlySomeLines_ShouldReturnOnlyTheirItems()
    {
        // Arrange
        const string Text = "namespace App;\npublic class Base { }\npublic sealed class Derived : Base { }\n";
        (string path, ulong version) = solution.Open("App/Use.cs", Text);
        uint secondLineStart = (uint)Text.IndexOf("public class Base", StringComparison.Ordinal);
        uint secondLineEnd = (uint)Text.IndexOf("public sealed class Derived", StringComparison.Ordinal);

        // Act
        InheritanceMarginOutcome outcome = await solution.Workspace.InheritanceMarginAsync(path, version, secondLineStart, secondLineEnd, false, TestContext.Current.CancellationToken);

        // Assert
        InheritanceMarginItem baseClass = Assert.Single(Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items);
        Assert.Equal("Base", baseClass.Name);
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenGlobalImportsAreWanted_ShouldListProjectImportsAndOtherFiles()
    {
        // Arrange
        const string Text = "namespace App;\n\ninternal class Use;\n";

        // Act
        InheritanceMarginOutcome outcome = await solution.AskAsync(Text, includeGlobalImports: true);

        // Assert
        IReadOnlyList<InheritanceMarginItem> items = Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items;
        InheritanceMarginItem generatedImports = Assert.Single(items, item => item.Title == "Global usings in App.GlobalUsings.g.cs");
        Assert.Equal(1U, generatedImports.Line);
        Assert.Equal("Global usings in App.GlobalUsings.g.cs", generatedImports.Name);
        InheritanceTarget projectImport = Assert.Single(generatedImports.Targets);
        Assert.Equal(InheritanceRelationships.InheritedImport, projectImport.Relationship);
        Assert.Equal("System.Buffers", projectImport.Name);
        Assert.Equal("namespace", projectImport.Kind);
        Assert.True(projectImport.Path is not null && projectImport.Path.EndsWith("App.GlobalUsings.g.cs", StringComparison.Ordinal), projectImport.Path ?? "null");
        Assert.Equal(2U, projectImport.Line);
        Assert.Equal(1U, projectImport.Column);
        InheritanceMarginItem fileImports = Assert.Single(items, item => item.Title == "Global usings in GlobalUsings.cs");
        Assert.Equal(1U, fileImports.Line);
        Assert.Equal("Global usings in GlobalUsings.cs", fileImports.Name);
        Assert.Equal(
            [new InheritanceTarget(InheritanceRelationships.InheritedImport, "System.Text", "namespace", solution.PathOf("Shared/GlobalUsings.cs"), 1, 1)],
            fileImports.Targets);
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenGlobalImportsAreNotWanted_ShouldLeaveThemOut()
    {
        // Arrange
        const string Text = "namespace App;\n\ninternal class Use;\n";

        // Act
        InheritanceMarginOutcome outcome = await solution.AskAsync(Text, includeGlobalImports: false);

        // Assert
        Assert.Empty(Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items);
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenTheFileHasOwnUsings_ShouldAnchorGlobalImportsAtTheFirstOne()
    {
        // Arrange
        const string Text = "using System.Collections.Generic;\nusing Models;\nnamespace App;\ninternal class Use;\n";
        (string path, ulong version) = solution.Open("App/Use.cs", Text);
        uint firstLineEnd = (uint)Text.IndexOf('\n') + 1;

        // Act
        InheritanceMarginOutcome firstLine = await solution.Workspace.InheritanceMarginAsync(path, version, 0, firstLineEnd, true, TestContext.Current.CancellationToken);
        InheritanceMarginOutcome lastLine = await solution.Workspace.InheritanceMarginAsync(path, version, firstLineEnd, (uint)Text.Length, true, TestContext.Current.CancellationToken);

        // Assert
        Assert.Contains(Assert.IsType<InheritanceMarginOutcome.Completed>(firstLine).Items, item => item.Title == "Global usings in GlobalUsings.cs");
        Assert.DoesNotContain(Assert.IsType<InheritanceMarginOutcome.Completed>(lastLine).Items, item => item.Targets.All(target => target.Relationship == InheritanceRelationships.InheritedImport));
    }

    [Theory]
    [InlineData("inverted", 4U, 2U)]
    [InlineData("past the end", 0U, 10_000U)]
    public async Task InheritanceMarginAsync_WhenTheRangeDoesNotFit_ShouldFail(string kind, uint start, uint end)
    {
        // Arrange
        (string path, ulong version) = solution.Open("App/Use.cs", "namespace App;\n");

        // Act
        InheritanceMarginOutcome outcome = await solution.Workspace.InheritanceMarginAsync(path, version, start, end, false, TestContext.Current.CancellationToken);

        // Assert
        Assert.True(!string.IsNullOrEmpty(Assert.IsType<InheritanceMarginOutcome.Failed>(outcome).Message), kind);
    }

    [Theory]
    [InlineData("older than the document's", -1, true)]
    [InlineData("newer than the document's", 1, true)]
    [InlineData("of a path that is not open", 0, false)]
    public async Task InheritanceMarginAsync_WhenTheHostDoesNotHaveTheVersion_ShouldReturnCancelled(string kind, int versionOffset, bool isOpen)
    {
        // Arrange: the version the document gets depends on how many tests of this class ran before.
        (string path, ulong openVersion) = solution.Open("App/Use.cs", "namespace App;\n");
        ulong askedVersion = (ulong)((long)openVersion + versionOffset);
        if (!isOpen)
        {
            path = Path.Combine(Path.GetDirectoryName(path)!, "Missing.cs");
        }

        // Act
        InheritanceMarginOutcome outcome = await solution.Workspace.InheritanceMarginAsync(path, askedVersion, 0, 12, false, TestContext.Current.CancellationToken);

        // Assert
        Assert.True(outcome is InheritanceMarginOutcome.Cancelled, $"{kind}: got {outcome}");
    }

    [Fact]
    public async Task InheritanceMarginAsync_WhenTheFileIsLoose_ShouldFindRelationshipsInsideItOnly()
    {
        // Arrange
        string path = Path.Combine(Path.GetTempPath(), $"rustide-loose-{Guid.NewGuid():N}.cs");
        const string Text = "public class Base { }\npublic sealed class Derived : Base { }\n";
        solution.Workspace.OpenDocument(path, 1, Text);

        // Act
        InheritanceMarginOutcome outcome = await solution.Workspace.InheritanceMarginAsync(path, 1, 0, (uint)Text.Length, true, TestContext.Current.CancellationToken);

        // Assert
        IReadOnlyList<InheritanceMarginItem> items = Assert.IsType<InheritanceMarginOutcome.Completed>(outcome).Items;
        InheritanceMarginItem derived = Assert.Single(items, item => item.Name == "Derived");
        Assert.Equal(
            [new InheritanceTarget(InheritanceRelationships.BaseType, "Base", "class", path, 1, 14)],
            derived.Targets);
        Assert.DoesNotContain(items, item => item.Title != null);
    }

}
