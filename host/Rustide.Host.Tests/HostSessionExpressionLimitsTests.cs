using System.Text.RegularExpressions;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for what <see cref="HostSession"/> says the debugger cannot do (EXPREAD-014), for arguments, which it would get wrong without an error
/// (EXPREAD-021), and for members that it would mistake or that are private (EXPREAD-024 and EXPREAD-025).
/// </summary>
public sealed partial class HostSessionExpressionLimitsTests(ExpressionSolution solution) : IClassFixture<ExpressionSolution>
{
    // The enum of the paused program whose constants are neither in order nor all different, so that .NET itself says where each one is.
    private enum Odd
    {
        Late = 5,
        Early = 1,
        AlsoEarly = 1,
        Below = -1,
    }

    /// <summary>Covers EXPREAD-014: each construct is named, wherever it stands, and the expression still has its type.</summary>
    [Theory]
    [InlineData("list.Exists(count => count > 1)", "lambda", "bool")]
    [InlineData("from count in numbers select count", "query", "IEnumerable<int>")]
    [InlineData("new Item(\"a\")", "creation", "Item")]
    [InlineData("new Item(\"a\").Amount + 1", "creation", "int")]
    [InlineData("total is > 3", "pattern", "bool")]
    [InlineData("thing is Item", "typeTest", "bool")]
    [InlineData("thing as Item", "typeTest", "Item")]
    [InlineData("(Item)thing", "conversion", "Item")]
    [InlineData("basket.Sum(1, 2)", "parameterArray", "int")]
    [InlineData("basket == same", "referenceComparison", "bool")]
    [InlineData("basket != same", "referenceComparison", "bool")]
    [InlineData("numbers[1..3]", "range", "int[]")]
    [InlineData("1 + (total = 5)", "assignment", "int")]
    [InlineData("basket.Add(total++)", "assignment", "int")]
    [InlineData("basket.TryTake(out int taken)", "declaration", "bool")]
    public async Task RunAsync_WhenTheDebuggerCannotDoSomething_ShouldNameIt(string expression, string construct, string type)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertCannotDo(construct);
        Assert.Equal(type, read.Type);
    }

    /// <summary>Covers EXPREAD-014: <c>await</c>, where it is allowed.</summary>
    [Fact]
    public async Task RunAsync_WhenAnExpressionAwaits_ShouldNameIt()
    {
        // Arrange
        string code = ExpressionSolution.AmongMembers("private async Task Go(Basket basket)\n{\n    await basket.LaterAsync();\n    $$Water();\n}");

        // Act
        ReadExpression read = await solution.ReadInAsync(code, "await basket.LaterAsync()");

        // Assert
        read.AssertCannotDo("await");
        Assert.Equal("int", read.Type);
        Assert.True(read.HasEffects);
    }

    /// <summary>Covers EXPREAD-014: of several constructs the first is named.</summary>
    [Theory]
    [InlineData("basket.Sum(1, 2) + new Item(\"a\").Amount", "parameterArray")]
    [InlineData("new Item(\"a\").Amount + basket.Sum(1, 2)", "creation")]
    public async Task RunAsync_WhenTheDebuggerCannotDoSeveralThings_ShouldNameTheFirst(string expression, string construct)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertCannotDo(construct);
    }

    /// <summary>Covers EXPREAD-014: a method of a structure is not called inside of it, although its fields are read there.</summary>
    [Fact]
    public async Task RunAsync_WhenAStructureCallsItsOwnMethod_ShouldSayThatItCannotBeDone()
    {
        // Arrange
        string code = ExpressionSolution.AmongMembers("private struct Walker\n{\n    public int Steps;\n    public int Twice() => Steps * 2;\n    public void Go()\n    {\n        $$Water(Steps);\n    }\n}");

        // Act
        ReadExpression field = await solution.ReadInAsync(code, "Steps");
        ReadExpression call = await solution.ReadInAsync(code, "Twice()");
        ReadExpression callOfThis = await solution.ReadInAsync(code, "this.Twice()");

        // Assert
        field.AssertAsks("Steps");
        call.AssertIs("notEvaluable");
        callOfThis.AssertIs("notEvaluable");
    }

    /// <summary>Covers EXPREAD-021: an argument that the debugger does not take, or would give as another value.</summary>
    [Theory]
    [InlineData("for a parameter of the type object", "basket.Show(item)")]
    [InlineData("for a base class", "basket.ShowShape(circle)")]
    [InlineData("for an interface", "basket.ShowQuiet(quiet)")]
    [InlineData("for a nullable value", "basket.TakeMaybe(total)")]
    [InlineData("an enum that a method returns", "basket.Paint(basket.NextColor())")]
    [InlineData("a constant that is none of the values of its enum", "basket.Open(Access.Read | Access.Write)")]
    public async Task RunAsync_WhenAnArgumentWouldNotArrive_ShouldSayThatItCannotBeDone(string testCase, string expression)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        Assert.True(read is { Kind: "notEvaluable", Construct: "argument" }, $"{testCase}: {read}");
    }

    /// <summary>Covers EXPREAD-021: an argument that C# converts, or that is in an <c>object</c>, never goes to the debugger as it is.</summary>
    [Theory]
    [InlineData("basket.Take(small)", "Take(small)")]
    [InlineData("basket.Take(letter)", "Take(letter)")]
    [InlineData("Math.Sqrt(total)", "Sqrt(total)")]
    [InlineData("basket.Take((int)thing)", "Take((int)thing) ¦ Take(thing)")]
    public async Task RunAsync_WhenAnArgumentIsConverted_ShouldNotAskItAsItIs(string expression, string lacking)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        if (read.Kind != "notEvaluable")
        {
            read.AssertAsks("", lacking);
        }
    }

    /// <summary>Covers EXPREAD-021: what arrives rightly is asked.</summary>
    [Theory]
    [InlineData("a variable that is an enum", "basket.Paint(color)", "basket.Paint(color)")]
    [InlineData("a constant of an enum", "basket.Paint(Color.Green)", "basket.Paint(System.Enum.GetValues<Shop.Color>()[1])")]
    [InlineData("a flag", "basket.Open(Access.Write)", "basket.Open(System.Enum.GetValues<Shop.Access>()[2])")]
    [InlineData("a text", "basket.Rename(\"a\")", "basket.Rename(\"a\")")]
    public async Task RunAsync_WhenAnArgumentArrives_ShouldAskForTheCall(string testCase, string expression, string held)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        Assert.True(read.Kind == "readable", $"{testCase}: {read}");
        read.AssertAsks(held);
    }

    /// <summary>Covers EXPREAD-021: the place of a constant is the one that .NET gives it, not the one in the code.</summary>
    [Theory]
    [InlineData("Late")]
    [InlineData("Early")]
    [InlineData("AlsoEarly")]
    [InlineData("Below")]
    public async Task RunAsync_WhenTheConstantsOfAnEnumAreNotInOrder_ShouldCountThemAsTheFrameworkDoes(string name)
    {
        // Act
        ReadExpression read = await solution.ReadAsync($"basket.PaintOdd(Odd.{name})");

        // Assert
        read.AssertAsks("basket.PaintOdd(");
        Match place = PlaceAmongValues().Match(read.Texts);
        Assert.True(place.Success, $"{read} does not take the constant from its enum");
        Assert.Equal(Enum.Parse<Odd>(name), Enum.GetValues<Odd>()[int.Parse(place.Groups[1].ValueSpan, provider: null)]);
    }

    /// <summary>Covers EXPREAD-024.</summary>
    [Theory]
    [InlineData("basket._secret", "field", "basket._secret")]
    [InlineData("basket.Hidden()", "method", "basket.Hidden()")]
    public async Task RunAsync_WhenAMemberIsPrivate_ShouldReadIt(string expression, string symbol, string held)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertAsks(held);
        Assert.Equal((symbol, "int"), (read.Symbol, read.Type));
    }

    /// <summary>Covers EXPREAD-025: a type that derives from that of the variable, also in another project, hides the member, or it is implemented explicitly.</summary>
    [Theory]
    [InlineData("a field", "shape.Id")]
    [InlineData("a method", "shape.Turn()")]
    [InlineData("a field that another project hides", "vessel.Size")]
    [InlineData("a member of an interface", "face.Title")]
    public async Task RunAsync_WhenTheDebuggerCouldTakeAnotherMember_ShouldSayThatItCannotBeDone(string testCase, string expression)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        Assert.True(read is { Kind: "notEvaluable", Construct: "hiddenMember" }, $"{testCase}: {read}");
    }

    /// <summary>Covers EXPREAD-025: members beside a hidden one, overridden ones and those of the derived type itself are read.</summary>
    [Theory]
    [InlineData("a member that nothing hides", "shape.Corners")]
    [InlineData("a member that is overridden", "shape.Name")]
    [InlineData("the member that hides", "circle.Id")]
    [InlineData("a member beside one that another project hides", "vessel.Height")]
    [InlineData("a member of an interface that is implemented under its name", "quiet.Tone")]
    public async Task RunAsync_WhenTheDebuggerFindsTheRightMember_ShouldAskForIt(string testCase, string expression)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        Assert.True(read.Kind == "readable", $"{testCase}: {read}");
        read.AssertAsks(expression);
    }

    [GeneratedRegex(@"System\.Enum\.GetValues<Shop\.Odd>\(\)\[(\d+)\]")]
    private static partial Regex PlaceAmongValues();
}
