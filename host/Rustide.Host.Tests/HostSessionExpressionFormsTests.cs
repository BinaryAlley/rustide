using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for the forms in which <see cref="HostSession"/> has the debugger asked, one group for each row of the table of EXPREAD-020, and for the
/// framework of the program (EXPREAD-023). They look for what a form must have, not for one way to write it; <c>¦</c> separates what is looked for.
/// </summary>
public sealed class HostSessionExpressionFormsTests(ExpressionSolution solution) : IClassFixture<ExpressionSolution>
{
    /// <summary>Covers EXPREAD-020: what the debugger evaluates as it is typed goes to it, with the names of types in full.</summary>
    [Theory]
    [InlineData("a variable", "total", "total", "", "int")]
    [InlineData("a calculation", "weight * 2", "weight*", "", "double")]
    [InlineData("a property", "basket.Label", "basket.Label", "", "string")]
    [InlineData("an element", "map[\"one\"]", "map[\"one\"]", "", "int")]
    [InlineData("a call", "basket.Add(5)", "basket.Add(5)", "", "int")]
    [InlineData("a type of the same namespace", "Basket.Made", "Shop.Basket.Made", "", "int")]
    [InlineData("a type inside another", "Outer.Inside.Twice(4)", "Shop.Outer.Inside.Twice(4)", "", "int")]
    [InlineData("a type of a using directive", "Below.Plus(1)", "Shop.Deep.Below.Plus(1)", "", "int")]
    [InlineData("a type under another name", "Deepest.Plus(1)", "Shop.Deep.Below.Plus(1)", "Deepest", "int")]
    [InlineData("a member of a static using directive", "Plainly(1)", "Shop.Deep.Loose.Plainly(1)", "", "int")]
    [InlineData("a type of the framework", "Math.Max(total, 3)", "System.Math.Max(total,3)", "", "int")]
    [InlineData("a type with a word of its own", "string.IsNullOrEmpty(text)", "System.String.IsNullOrEmpty(text)", "", "bool")]
    public async Task RunAsync_WhenAnExpressionCanBeAskedAsItIs_ShouldNameTypesInFull(string testCase, string expression, string held, string lacking, string type) =>
        await AssertAsksAsync(testCase, expression, held, lacking, type);

    /// <summary>Covers EXPREAD-020: the length and the characters of a text, and the members of a nullable value.</summary>
    [Theory]
    [InlineData("the length of a text", "text.Length", "text.get_Length()", "text.Length", "int")]
    [InlineData("the length of a property", "basket.Label.Length", "basket.Label.get_Length()", "Label.Length", "int")]
    [InlineData("a character of a text", "text[0]", "text.get_Chars(0)", "text[", "char")]
    [InlineData("the value of a nullable value", "some.Value", "some.get_Value()", "some.Value", "int")]
    [InlineData("whether there is a value", "some.HasValue", "some.get_HasValue()", "some.HasValue", "bool")]
    public async Task RunAsync_WhenAMemberIsNotKnownToTheDebugger_ShouldAskItsMethod(string testCase, string expression, string held, string lacking, string type) =>
        await AssertAsksAsync(testCase, expression, held, lacking, type);

    /// <summary>Covers EXPREAD-013 and EXPREAD-020: the array is asked, and its length is a step of its own, also inside of something larger.</summary>
    [Theory]
    [InlineData("numbers.Length", "4")]
    [InlineData("numbers.Length + 1", "5")]
    [InlineData("numbers.Length > 3", "true")]
    public async Task RunAsync_WhenTheLengthOfAnArrayIsRead_ShouldTakeItFromTheArray(string expression, string result)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertAsks("numbers", "numbers.Length");
        Assert.Contains("length", read.StepKinds);
        Assert.Equal(result, new PlanRun(read, "numbers => {int[4]}").Result);
    }

    /// <summary>Covers EXPREAD-020: a nullable value is looked at first, and what C# gives for none is given without asking for the value.</summary>
    [Theory]
    [InlineData("some + 1", "int?", "false", "null", "")]
    [InlineData("some + 1", "int?", "true", "5", "some")]
    [InlineData("some == 4", "bool", "false", "false", "")]
    [InlineData("some == 4", "bool", "true", "true", "some")]
    [InlineData("some != 4", "bool", "false", "true", "")]
    [InlineData("some != 4", "bool", "true", "false", "some")]
    [InlineData("some > 3", "bool", "false", "false", "")]
    [InlineData("some > 3", "bool", "true", "true", "some")]
    public async Task RunAsync_WhenANullableValueIsCalculatedWith_ShouldChooseByWhetherItHasOne(string expression, string type, string hasValue, string result, string asked)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertAsks("some.get_HasValue()");
        Assert.Equal(type, read.Type);
        Assert.Contains("choose", read.StepKinds);
        PlanRun run = new(read, $"some.get_HasValue() => {hasValue}; *some.get_Value() => 4; *some.GetValueOrDefault => 4");
        Assert.True(run.Result == result, $"{read}\ngives {run.Result}, asked\n{run.Asked}");
        Assert.Equal(asked.Length > 0, run.CountOf("some.get_Value()") + run.CountOf("some.GetValueOrDefault") > 0);
    }

    /// <summary>Covers EXPREAD-020: elements of a tuple by the names that they really have, through <c>Rest</c> from the eighth.</summary>
    [Theory]
    [InlineData("the first", "pair.First", "pair.Item1", "First", "int")]
    [InlineData("the second", "pair.Second", "pair.Item2", "Second", "string")]
    [InlineData("the eighth", "wide.Eighth", "wide.Rest.Item1", "Eighth", "int")]
    [InlineData("the eighth by its number", "wide.Item8", "wide.Rest.Item1", "Item8", "int")]
    public async Task RunAsync_WhenAnElementOfATupleIsRead_ShouldAskForItsRealName(string testCase, string expression, string held, string lacking, string type) =>
        await AssertAsksAsync(testCase, expression, held, lacking, type);

    /// <summary>Covers EXPREAD-020: <c>null</c> and an empty text are not equal, and texts are compared only when both are there.</summary>
    [Theory]
    [InlineData("text == other", "null", "null", "true", false)]
    [InlineData("text == other", "null", "\"\"", "false", false)]
    [InlineData("text == other", "\"\"", "null", "false", false)]
    [InlineData("text == other", "\"a\"", "\"a\"", "true", true)]
    [InlineData("text != other", "null", "null", "false", false)]
    [InlineData("text != other", "\"\"", "null", "true", false)]
    [InlineData("text != other", "\"a\"", "\"a\"", "false", true)]
    public async Task RunAsync_WhenTextsAreCompared_ShouldTellNullFromEmpty(string expression, string text, string other, string result, bool isCompared)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertAsks("System.String.Equals(", "text==other ¦ text!=other");
        Assert.Equal("bool", read.Type);
        PlanRun run = new(read, $"text => {text}; other => {other}; *System.String.Equals( => true");
        Assert.True(run.Result == result, $"{read}\ngives {run.Result}, asked\n{run.Asked}");
        Assert.Equal(isCompared ? 1 : 0, run.CountOf("System.String.Equals("));
    }

    /// <summary>Covers EXPREAD-020: whether something is <c>null</c> is seen from what it is.</summary>
    [Theory]
    [InlineData("basket == null", "basket => null", "true")]
    [InlineData("basket == null", "basket => {Shop.Basket}", "false")]
    [InlineData("null == basket", "basket => null", "true")]
    [InlineData("basket != null", "basket => null", "false")]
    [InlineData("basket is null", "basket => null", "true")]
    [InlineData("basket is not null", "basket => {Shop.Basket}", "true")]
    [InlineData("text == null", "text => \"\"", "false")]
    [InlineData("text is null", "text => null", "true")]
    [InlineData("tag is null", "tag => null", "true")]
    public async Task RunAsync_WhenSomethingIsComparedWithNull_ShouldLookAtItsValue(string expression, string answer, string result)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("readable");
        Assert.Equal("bool", read.Type);
        Assert.Contains("isNull", read.StepKinds);
        Assert.DoesNotContain("null", read.Texts, StringComparison.Ordinal);
        PlanRun run = new(read, answer);
        Assert.True(run.Result == result, $"{read}\ngives {run.Result}, asked\n{run.Asked}");
    }

    /// <summary>Covers EXPREAD-020.</summary>
    [Theory]
    [InlineData("some == null", "false", "true")]
    [InlineData("some == null", "true", "false")]
    [InlineData("some != null", "true", "true")]
    [InlineData("some is null", "false", "true")]
    [InlineData("some is not null", "false", "false")]
    public async Task RunAsync_WhenANullableValueIsComparedWithNull_ShouldAskWhetherItHasOne(string expression, string hasValue, string result)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertAsks("some.get_HasValue()");
        PlanRun run = new(read, $"some.get_HasValue() => {hasValue}");
        Assert.True(run.Result == result, $"{read}\ngives {run.Result}, asked\n{run.Asked}");
    }

    /// <summary>Covers EXPREAD-003: an operator of the program runs when C# runs it, so that looking for <c>null</c> is not the same.</summary>
    [Fact]
    public async Task RunAsync_WhenATypeHasItsOwnComparison_ShouldRunItOrSayThatItCannotBeDone()
    {
        // Act
        ReadExpression read = await solution.ReadAsync("tag == null");

        // Assert
        Assert.True(
            read.Kind == "notEvaluable" || read.Texts.Contains("op_Equality(", StringComparison.Ordinal) || read.Texts.Contains("tag==", StringComparison.Ordinal),
            $"{read} does not run the operator");
    }

    /// <summary>Covers EXPREAD-020: enums are compared and calculated with as numbers, and their constants are written as numbers.</summary>
    [Theory]
    [InlineData("equal", "color == Color.Green", "color.value__ ¦ 1", "Color.Green", "bool")]
    [InlineData("not equal", "color != Color.Blue", "color.value__ ¦ 2", "Color.Blue", "bool")]
    [InlineData("less", "color < Color.Blue", "color.value__ ¦ 2", "Color.Blue", "bool")]
    [InlineData("two flags", "access & Access.Write", "access.value__ ¦ 2", "Access.Write", "Access")]
    [InlineData("a flag that is looked for", "(access & Access.Read) != 0", "access.value__ ¦ 1", "Access.Read", "bool")]
    [InlineData("the number of an enum", "(int)color", "color.value__", "(int)", "int")]
    public async Task RunAsync_WhenEnumsAreCalculatedWith_ShouldAskForTheirNumbers(string testCase, string expression, string held, string lacking, string type) =>
        await AssertAsksAsync(testCase, expression, held, lacking, type);

    /// <summary>Covers EXPREAD-013 and EXPREAD-020: what the compiler knows is not asked. The value is compared by its meaning.</summary>
    [Theory]
    [InlineData("a constant of the program", "Basket.Largest", "99", "int")]
    [InlineData("a constant of the method", "limit", "3", "int")]
    [InlineData("a constant of the framework", "int.MaxValue", "2147483647", "int")]
    [InlineData("a calculation with constants", "Basket.Largest + 1", "100", "int")]
    [InlineData("a constant text", "Basket.Motto", "\"a \\\"b\\\"\\n\"", "string")]
    [InlineData("half a character, as it is written", "\"\\ud83d\"", "\"\\ud83d\"", "string")]
    [InlineData("a name", "nameof(total)", "\"total\"", "string")]
    [InlineData("the name of a method", "nameof(basket.Add)", "\"Add\"", "string")]
    [InlineData("the default of a number", "default(int)", "0", "int")]
    [InlineData("the default of a truth value", "default(bool)", "false", "bool")]
    public async Task RunAsync_WhenTheValueIsAConstant_ShouldAskNothing(string testCase, string expression, string value, string type)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        Assert.True(read.Kind == "readable" && read.StepKinds is ["constant"], $"{testCase}: {read}");
        LiteralExpressionSyntax written = Assert.IsType<LiteralExpressionSyntax>(SyntaxFactory.ParseExpression(read.Plan["value"]!.GetValue<string>()));
        LiteralExpressionSyntax expected = Assert.IsType<LiteralExpressionSyntax>(SyntaxFactory.ParseExpression(value));
        Assert.Equal(expected.Token.Value, written.Token.Value);
        Assert.Equal(type, read.Plan["type"]?.GetValue<string>());
        Assert.Equal(type, read.Type);
    }

    /// <summary>Covers EXPREAD-020: a cast that loses nothing is a calculation, and any other a method of the framework.</summary>
    [Theory]
    [InlineData("a larger whole number", "(long)total", "total", "(long) ¦ Create ¦ Convert", "long")]
    [InlineData("a number with a fraction", "(double)total", "total", "(double) ¦ Create ¦ Convert", "double")]
    [InlineData("a decimal number", "(decimal)total", "total", "(decimal) ¦ Create ¦ Convert", "decimal")]
    [InlineData("the number of a character", "(int)letter", "letter", "(int)", "int")]
    [InlineData("a fraction that is cut off", "(int)weight", "CreateTruncating ¦ weight", "(int) ¦ Convert", "int")]
    [InlineData("a smaller whole number", "(int)big", "CreateTruncating ¦ big", "(int) ¦ Convert", "int")]
    [InlineData("a checked cast", "checked((int)big)", "CreateChecked ¦ big", "(int) ¦ CreateTruncating ¦ checked(", "int")]
    [InlineData("an unchecked cast", "unchecked((int)big)", "CreateTruncating ¦ big", "(int) ¦ CreateChecked ¦ unchecked(", "int")]
    public async Task RunAsync_WhenANumberIsCast_ShouldAskForAFormWithTheSameResult(string testCase, string expression, string held, string lacking, string type) =>
        await AssertAsksAsync(testCase, expression, held, lacking, type);

    /// <summary>Covers EXPREAD-020: every argument is written, in the order of the parameters.</summary>
    [Theory]
    [InlineData("left out", "basket.Pick(5)", "Pick(5,7,false)", "")]
    [InlineData("with a name", "basket.Pick(5, isLast: true)", "Pick(5,7,true)", "isLast")]
    [InlineData("with names in another order", "basket.Pick(from: 2, count: total)", "Pick(total,2,false)", "from: ¦ count:")]
    public async Task RunAsync_WhenArgumentsAreLeftOutOrNamed_ShouldWriteThemAll(string testCase, string expression, string held, string lacking) =>
        await AssertAsksAsync(testCase, expression, held, lacking, "int");

    /// <summary>Covers EXPREAD-020.</summary>
    [Fact]
    public async Task RunAsync_WhenAMethodExtendsAType_ShouldCallItAsAStaticOne() =>
        await AssertAsksAsync("an extension method", "total.Doubled()", "Shop.Deep.Extensions.Doubled(total)", "total.Doubled", "int");

    /// <summary>Covers EXPREAD-020: a type argument that the compiler finds is written.</summary>
    [Fact]
    public async Task RunAsync_WhenATypeArgumentIsLeftOut_ShouldWriteIt() =>
        await AssertAsksAsync("a generic method", "basket.Same(5)", "basket.Same< ¦ >(5)", "basket.Same(", "int");

    /// <summary>Covers EXPREAD-020: a text with <c>$</c> is put together, and nothing that is asked has one, since DEBUGRUN-151 would stop it.</summary>
    [Theory]
    [InlineData("a number", "$\"total {total}!\"", "total", "$")]
    [InlineData("a format", "$\"{total:D4}\"", "total.ToString(\"D4\")", "$ ¦ :D4")]
    [InlineData("an object of the framework", "$\"on {money:F2} of {total}\"", "money.ToString(\"F2\") ¦ total", "$")]
    public async Task RunAsync_WhenATextHasExpressionsInIt_ShouldJoinItsParts(string testCase, string expression, string held, string lacking) =>
        await AssertAsksAsync(testCase, expression, held, lacking, "string");

    /// <summary>Covers EXPREAD-003 and EXPREAD-020: C# writes nothing for <c>null</c>, where calling <c>ToString</c> would throw.</summary>
    [Fact]
    public async Task RunAsync_WhenAnObjectInATextIsNull_ShouldNotCallItsToString()
    {
        // Act
        ReadExpression read = await solution.ReadAsync("$\"in {basket}\"");

        // Assert
        PlanRun run = new(read, "basket => null");
        Assert.True(run.CountOf("basket.ToString") == 0, $"{read}\nasks\n{run.Asked}");
    }

    /// <summary>Covers EXPREAD-020: the debugger takes no <c>null</c> for a class.</summary>
    [Fact]
    public async Task RunAsync_WhenAnArgumentIsNull_ShouldGiveItItsType() =>
        await AssertAsksAsync("null", "basket.Rename(null)", "basket.Rename(System.Runtime.CompilerServices.Unsafe.As< ¦ >(null))", "Rename(null)", "int");

    /// <summary>Covers EXPREAD-023: what the framework of the project does not have is not used, and what needs nothing of it still is.</summary>
    [Fact]
    public async Task RunAsync_WhenTheFrameworkLacksAMethod_ShouldNotUseIt()
    {
        // Arrange
        (_, uint line, uint column) = ExpressionSolution.Paused(ExpressionSolution.OldUse);

        // Act
        ReadExpression plain = await solution.AskAsync(solution.OldUsePath, null, line, column, "total + 1");
        ReadExpression noClass = await solution.AskAsync(solution.OldUsePath, null, line, column, "Rename(null)");
        ReadExpression noMathematics = await solution.AskAsync(solution.OldUsePath, null, line, column, "(int)weight");

        // Assert
        plain.AssertAsks("total");
        noClass.AssertCannotDo("argument");
        noMathematics.AssertCannotDo("conversion");
    }

    private async Task AssertAsksAsync(string testCase, string expression, string held, string lacking, string type)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertAsks(held, lacking);
        Assert.True(read.Type == type, $"{testCase}: {read} is not of the type {type}");
    }
}
