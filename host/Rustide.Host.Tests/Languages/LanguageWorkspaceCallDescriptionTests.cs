using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.DescribeCallAsync"/> (specs/editor/parameter-info.md). <see cref="CompletionCode.Caret"/> marks the caret.
/// </summary>
public sealed class LanguageWorkspaceCallDescriptionTests(CompletionSolution solution) : IClassFixture<CompletionSolution>
{
    /// <summary>Declares what the calls in the tests call. A test puts its statements in <c>Run</c>.</summary>
    private const string Basket = """
        using System;
        using System.Collections.Generic;

        class NoteAttribute(string text, int level = 1) : Attribute { public string Author { get; set; } = ""; }

        class Basket
        {
            /// <summary>An empty one.</summary>
            public Basket() { }
            /// <summary>One with a label.</summary>
            /// <param name="label">What stands on it.</param>
            public Basket(string label) { }
            /// <summary>Puts one thing in.</summary>
            /// <param name="name">What it is called.</param>
            public void Add(string name) { }
            public void Add(string name, int count, bool washed = false) { }
            /// <summary>Puts several in, see <see cref="Basket"/> or
            ///     <see langword="null"/>.</summary>
            public void Add(string name, int count) { }
            public string Join(string between, params string[] names) => between;
            private void Hidden(int secret) { }
            public static Basket Make(int size) => new();
            public T Pick<T>(int index) => default!;
            /// <summary>One of them.</summary>
            /// <param name="index">Which one.</param>
            public string this[int index] => "";
            public string this[string name, int nth] => "";
        }

        static class BasketExtensions { public static int Weigh(this Basket basket, int unit) => unit; }

        class Use
        {
            static int Twice(int number) => number * 2;
            void Run(Basket basket, Action<int> action)
            {
                CODE
            }
        }
        """;

    [Theory]
    [InlineData("PARAMINFO-001 method", "basket.Add($$", "basket", "void Basket.Add(string name)")]
    [InlineData("PARAMINFO-001 static method", "Basket.Make($$", "Basket", "Basket Basket.Make(int size)")]
    [InlineData("PARAMINFO-001 constructor", "var made = new Basket($$", "Basket", "Basket()")]
    [InlineData("PARAMINFO-001 constructor by the target's type", "Basket made = new($$", "new", "Basket()")]
    [InlineData("PARAMINFO-001 indexer", "var found = basket[$$", "basket", "string Basket[int index]")]
    [InlineData("PARAMINFO-001 indexer of what may be null", "var found = basket?[$$", "basket", "string Basket[int index]")]
    [InlineData("PARAMINFO-001 generic type", "var made = new Dictionary<$$", "Dictionary", "Dictionary<TKey, TValue>")]
    [InlineData("PARAMINFO-001 generic method", "basket.Pick<$$", "basket", "T Basket.Pick<T>(int index)")]
    [InlineData("PARAMINFO-006 rest of the arguments", "basket.Join($$", "basket", "string Basket.Join(string between, params string[] names)")]
    [InlineData("PARAMINFO-006 extension method", "basket.Weigh($$", "basket", "int BasketExtensions.Weigh(int unit)")]
    [InlineData("PARAMINFO-006 delegate", "action($$", "action", "void Action<int>(int obj)")]
    [InlineData("PARAMINFO-010 inner call", "basket.Add(\"x\", Twice($$", "Twice", "int Use.Twice(int number)")]
    [InlineData("PARAMINFO-010 outer call behind an inner one", "basket.Add(\"x\", Twice(1)$$)", "basket", "void Basket.Add(string name)")]
    [InlineData("PARAMINFO-010 brackets that are no call", "basket.Add(($$", "basket", "void Basket.Add(string name)")]
    [InlineData("edge case, errors below", "basket.Add($$\n        var other = ;\n        }}}", "basket", "void Basket.Add(string name)")]
    public async Task DescribeCallAsync_WhenTheCaretIsInBrackets_ShouldDescribeTheInnermostCall(string testCase, string code, string startsWith, string firstSignature)
    {
        // Arrange
        string marked = Basket.Replace("CODE", code, StringComparison.Ordinal);

        // Act
        DescribedCall? call = await DescribeAsync(marked, null);

        // Assert
        Assert.True(call is not null, $"{testCase}: nothing was described");
        string text = CompletionCode.WithoutCaret(marked).Text;
        Assert.True(text[(int)call.Start..].StartsWith(startsWith, StringComparison.Ordinal), $"{testCase}: it starts at `{text.Substring((int)call.Start, 10)}`");
        Assert.True(text[(int)call.Open] is '(' or '[' or '<', $"{testCase}: the bracket is `{text[(int)call.Open]}`");
        Assert.True(SignatureOf(call.Overloads[0]) == firstSignature, $"{testCase}: got `{SignatureOf(call.Overloads[0])}`");
    }

    /// <summary>Covers PARAMINFO-006 and PARAMINFO-009.</summary>
    [Fact]
    public async Task DescribeCallAsync_WhenAMethodHasOverloads_ShouldOrderThemByTheirParameters()
    {
        // Act
        DescribedCall? call = await DescribeAsync(Basket.Replace("CODE", "basket.Add($$", StringComparison.Ordinal), "(");

        // Assert
        Assert.NotNull(call);
        Assert.Equal(
            ["void Basket.Add(string name)", "void Basket.Add(string name, int count)", "void Basket.Add(string name, int count, [bool washed = false])"],
            call.Overloads.Select(SignatureOf));
        Assert.Equal("Puts one thing in.", TextOf(call.Overloads[0].Documentation));
        Assert.Equal("What it is called.", TextOf(call.Overloads[0].Parameters[0].Documentation));
        Assert.Equal("Puts several in, see Basket or null.", TextOf(call.Overloads[1].Documentation));
        Assert.Empty(call.Overloads[2].Documentation);
    }

    /// <summary>Covers PARAMINFO-009: in a finished call the overload that is called.</summary>
    [Theory]
    [InlineData("the called one", "basket.Add(\"x\", $$2);", null, 1U)]
    [InlineData("typed just now", "basket.Add(\"x\",$$ 2);", ",", null)]
    [InlineData("not finished", "basket.Add(\"x\", 2$$", null, null)]
    [InlineData("a library's, by its type", "Console.WriteLine($$5);", null, 7U)]
    public async Task DescribeCallAsync_WhenTheCallIsFinished_ShouldTellWhichOverloadItCalls(string testCase, string code, string? typedCharacter, uint? called)
    {
        // Act
        DescribedCall? call = await DescribeAsync(Basket.Replace("CODE", code, StringComparison.Ordinal), typedCharacter);

        // Assert
        Assert.True(call is not null && call.Called == called, $"{testCase}: got {call?.Called}");
    }

    [Theory]
    [InlineData("outside of brackets", "basket.Add(\"x\")$$;", null)]
    [InlineData("a method that is not there", "basket.Missing($$", null)]
    [InlineData("a private method", "basket.Hidden($$", null)]
    [InlineData("a condition", "if ($$", "(")]
    [InlineData("a comparison", "var less = 1 <$$", "<")]
    [InlineData("typed into a text", "basket.Add(\"a,$$\");", ",")]
    [InlineData("typed into a comment", "basket.Add(/* a,$$ */ \"x\");", ",")]
    [InlineData("a block inside the brackets", "action.Invoke(((Func<int>)(() => { $$ return 1; }))());", null)]
    public async Task DescribeCallAsync_WhenThereIsNoCall_ShouldDescribeNothing(string place, string code, string? typedCharacter)
    {
        // Act
        DescribedCall? call = await DescribeAsync(Basket.Replace("CODE", code, StringComparison.Ordinal), typedCharacter);

        // Assert
        Assert.True(call is null, $"PARAMINFO-002 {place}: got {call}");
    }

    /// <summary>Covers PARAMINFO-001 and PARAMINFO-002: the command works in a text, and an attribute is told from a call.</summary>
    [Theory]
    [InlineData("in a text", "basket.Add(\"a,$$\");", "", false)]
    [InlineData("in an attribute", "", "[Note($$)] class Marked;", true)]
    [InlineData("of a base type", "", "class Big : Basket { public Big() : base($$) { } }", false)]
    [InlineData("of a primary constructor's base type", "", "class Big(int size) : Basket($$);", false)]
    public async Task DescribeCallAsync_WhenAskedByCommand_ShouldDescribeEveryKindOfCall(string place, string code, string declaration, bool isAttribute)
    {
        // Act
        DescribedCall? call = await DescribeAsync(Basket.Replace("CODE", code, StringComparison.Ordinal) + "\n" + declaration, null);

        // Assert
        Assert.True(call is not null && call.IsAttribute == isAttribute && call.Overloads.Count > 0, $"{place}: got {call}");
    }

    /// <summary>Covers PARAMINFO-006: a comment that says that it inherits its text.</summary>
    [Fact]
    public async Task DescribeCallAsync_WhenTheCommentIsInherited_ShouldTellTheTextOfTheBase()
    {
        // Arrange
        const string code = """
            interface IBox
            {
                /// <summary>Shuts it.</summary>
                /// <param name="hard">How.</param>
                void Shut(bool hard);
            }
            class Box : IBox { /** <inheritdoc/> */ public void Shut(bool hard) { } void Run() { Shut($$); } }
            """;

        // Act
        DescribedCall? call = await DescribeAsync(code, null);

        // Assert
        Assert.NotNull(call);
        Assert.Equal(("Shuts it.", "How."), (TextOf(call.Overloads[0].Documentation), TextOf(call.Overloads[0].Parameters[0].Documentation)));
    }

    /// <summary>Covers the watched edge of many overloads: all are given.</summary>
    [Fact]
    public async Task DescribeCallAsync_WhenThereAreAHundredOverloads_ShouldGiveAll()
    {
        // Arrange
        string overloads = string.Concat(Enumerable.Range(1, 100).Select(count => $"void Many({string.Join(", ", Enumerable.Range(0, count).Select(index => $"int p{index}"))}) {{ }}\n"));

        // Act
        DescribedCall? call = await DescribeAsync($"class Wide {{ {overloads} void Run() {{ Many($$); }} }}", "(");

        // Assert
        Assert.NotNull(call);
        Assert.Equal(Enumerable.Range(1, 100), call.Overloads.Select(overload => overload.Parameters.Count));
    }

    [Theory]
    [InlineData("older", 1UL, true)]
    [InlineData("of a path that is not open", 2UL, false)]
    public async Task DescribeCallAsync_WhenTheHostDoesNotHaveTheVersion_ShouldReturnCancelled(string versionKind, ulong version, bool isOpen)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        if (isOpen)
        {
            workspace.OpenDocument(SampleCode.LoosePath, 2, SampleCode.ShelfAndUse);
        }

        // Act
        ParameterInfoOutcome outcome = await workspace.DescribeCallAsync(SampleCode.LoosePath, version, 1, null, TestContext.Current.CancellationToken);

        // Assert
        Assert.True(outcome is ParameterInfoOutcome.Cancelled, $"PARAMINFO-012 {versionKind}: got {outcome}");
    }

    /// <summary>Covers PARAMINFO-012.</summary>
    [Fact]
    public async Task DescribeCallAsync_WhenTheRequestIsAlreadyCancelled_ShouldReturnCancelled()
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        using CancellationTokenSource cancellation = new();
        await cancellation.CancelAsync();

        // Act
        ParameterInfoOutcome outcome = await workspace.DescribeCallAsync(SampleCode.LoosePath, 1, 1, null, cancellation.Token);

        // Assert
        Assert.IsType<ParameterInfoOutcome.Cancelled>(outcome);
    }

    private static string TextOf(IEnumerable<DescriptionPart> parts) => string.Concat(parts.Select(part => part.Text));

    private static string SignatureOf(DescribedOverload overload) =>
        TextOf(overload.BeforeParameters) + string.Join(", ", overload.Parameters.Select(parameter => TextOf(parameter.Parts))) + TextOf(overload.AfterParameters);

    private async Task<DescribedCall?> DescribeAsync(string marked, string? typedCharacter)
    {
        OpenedText opened = solution.Open(marked);
        ParameterInfoOutcome outcome =
            await solution.Workspace.DescribeCallAsync(solution.DocumentPath, opened.Version, opened.Position, typedCharacter, TestContext.Current.CancellationToken);
        return Assert.IsType<ParameterInfoOutcome.Described>(outcome).Call;
    }
}
