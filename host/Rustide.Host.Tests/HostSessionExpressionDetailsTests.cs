using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for the cases inside of the forms that <see cref="HostSession"/> makes: conversions between types of every kind, operators of types, texts, and
/// nullable values and settings that are put together of several of them (EXPREAD-003, EXPREAD-013, EXPREAD-020 to EXPREAD-022).
/// </summary>
public sealed class HostSessionExpressionDetailsTests(ExpressionSolution solution) : IClassFixture<ExpressionSolution>
{
    private const string Null = "System.Runtime.CompilerServices.Unsafe.As";
    private const string FromNumber = "System.Runtime.CompilerServices.Unsafe.BitCast<int,";

    /// <summary>Covers EXPREAD-020 and EXPREAD-021: the forms that the trials of 2026-12-28 have shown to work.</summary>
    [Theory]
    [InlineData("Color.Green", "Shop.Color.Green")]
    [InlineData("(Color)1", "Shop.Color.Green")]
    [InlineData("(Color)7", FromNumber + "Shop.Color>(7)")]
    [InlineData("(Color)total", FromNumber + "Shop.Color>(total)")]
    [InlineData("access | Access.Write", FromNumber + "Shop.Access>(access.value__|2)")]
    [InlineData("access & ~Access.Write & Access.Read", FromNumber + "Shop.Access>(access.value__&(-3)&1)")]
    [InlineData("~access", FromNumber + "Shop.Access>(~access.value__)")]
    [InlineData("color + 1", FromNumber + "Shop.Color>(color.value__+1)")]
    [InlineData("color - Color.Green", "color.value__-1")]
    [InlineData("(byte)color", "System.Byte.CreateTruncating<int>(color.value__)")]
    [InlineData("(byte)weight", "System.Byte.CreateTruncating<int>(System.Int32.CreateTruncating<double>(weight))")]
    [InlineData("(uint)small", "small+0U")]
    [InlineData("(short)small", "System.Int16.CreateTruncating<int>(small+0)")]
    [InlineData("(int)money", "System.Decimal.ToInt32(money)")]
    [InlineData("(double)money", "System.Decimal.ToDouble(money)")]
    [InlineData("(decimal)weight", "System.Decimal.op_Explicit(weight)")]
    [InlineData("(long)(total / 2)", "total/2+0L")]
    [InlineData("(int)some", "some.get_Value()")]
    [InlineData("(object)basket", "basket")]
    [InlineData("basket.Take(small)", "basket.Take(small+0)")]
    [InlineData("Math.Sqrt(total)", "System.Math.Sqrt(total*1.0)")]
    [InlineData("basket.Sum()", "basket.Sum(System.Array.Empty<int>())")]
    [InlineData("basket.Sum(numbers)", "basket.Sum(numbers)")]
    [InlineData("basket.Show(null)", "basket.Show(null)")]
    [InlineData("tag == null", "Shop.Tag.op_Equality(tag," + Null + "<Shop.Tag>(null))")]
    [InlineData("DateTime.Now - DateTime.Today", "System.DateTime.op_Subtraction(System.DateTime.Now,System.DateTime.Today)")]
    [InlineData("text + null", "text+\"\"")]
    [InlineData("text + color", "text+color.ToString()")]
    [InlineData("text + (total + 1)", "text+(total+1)")]
    [InlineData("$\"{letter}{total}\"", "\"\"+letter+total")]
    [InlineData("$\"{{{total}}}\"", "\"{\"+total+\"}\"")]
    [InlineData("$\"{total,5}\"", "\"\"+total.ToString().PadLeft(5)")]
    [InlineData("$\"{total + 1,-6:D4}|\"", "\"\"+(total+1).ToString(\"D4\").PadRight(6)+\"|\"")]
    [InlineData("-(isOpen ? 1 : 2)", "-(…)\nisOpen")]
    [InlineData("basket.Describe() == \"a\"", "System.String.Equals(basket.Describe(),\"a\")")]
    public async Task RunAsync_WhenAFormHasSeveralParts_ShouldPutThemTogether(string expression, string texts)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("readable");
        Assert.Equal(texts, read.Texts);
    }

    /// <summary>Covers EXPREAD-003, EXPREAD-014 and EXPREAD-021: what has no plan with the meaning of C# is named.</summary>
    [Theory]
    [InlineData("(char)total", "conversion")]
    [InlineData("(int)thing", "conversion")]
    [InlineData("(Item)thing", "conversion")]
    [InlineData("basket.Same(color)", "argument")]
    [InlineData("basket.Rename(text ?? other)", "argument")]
    [InlineData("some > basket.Add(1)", "other")]
    [InlineData("basket?.Add(1) == null", "other")]
    [InlineData("(isOpen ? basket : same).Label", "other")]
    [InlineData("$\"{thing:D4}\"", "other")]
    [InlineData("text ??= \"a\"", "assignment")]
    [InlineData("total = limit + (total = 5)", "assignment")]
    [InlineData("letter++", "conversion")]
    [InlineData("basket.Inner.Amount = basket.Add(1)", "other")]
    [InlineData("numbers[numbers.Length - 1] = 5", "other")]
    [InlineData("text = isOpen ? null : \"a\"", "other")]
    public async Task RunAsync_WhenAFormHasNoRightMeaning_ShouldSayThatItCannotBeDone(string expression, string construct)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertCannotDo(construct);
    }

    /// <summary>Covers EXPREAD-003 and EXPREAD-013: choices inside of each other give what C# gives.</summary>
    [Theory]
    [InlineData("some + none", "some.get_HasValue() => true; none.get_HasValue() => false", "null")]
    [InlineData("some + none", "some.get_HasValue() => true; none.get_HasValue() => true; some.get_Value() => 4; none.get_Value() => 3", "7")]
    [InlineData("some == none", "some.get_HasValue() => false; none.get_HasValue() => false", "true")]
    [InlineData("some == none", "some.get_HasValue() => false; none.get_HasValue() => true", "false")]
    [InlineData("some != none", "some.get_HasValue() => true; none.get_HasValue() => false", "true")]
    [InlineData("some != none", "some.get_HasValue() => false; none.get_HasValue() => false", "false")]
    [InlineData("some + 1 + total", "some.get_HasValue() => true; some.get_Value() => 4; total => 2", "7")]
    [InlineData("(some + 1) ?? 9", "some.get_HasValue() => false", "9")]
    [InlineData("(some + 1).HasValue", "some.get_HasValue() => false", "false")]
    [InlineData("(isOpen ? some : none) ?? 9", "isOpen => false; none.get_HasValue() => false", "9")]
    [InlineData("(isOpen ? some : null) == null", "isOpen => false", "true")]
    [InlineData("basket?.Count + 1", "basket => null", "null")]
    [InlineData("basket?.Count + 1", "basket => {Shop.Basket}; basket.Count => 4", "5")]
    [InlineData("basket?.Count > 3", "basket => null", "false")]
    [InlineData("basket?.Inner?.Label", "basket => {Shop.Basket}; basket.Inner => null", "null")]
    [InlineData("basket?.Inner?.Label", "basket => {Shop.Basket}; basket.Inner => {Shop.Basket}; basket.Inner.Label => \"a\"", "\"a\"")]
    [InlineData("basket?.Add(1) ?? 3", "basket => {Shop.Basket}; basket.Add(1) => 8", "8")]
    [InlineData("some?.ToString()", "some.get_HasValue() => false", "null")]
    [InlineData("text ?? other ?? \"b\"", "text => null; other => null", "\"b\"")]
    [InlineData("isOpen ? 1 : 2.5", "isOpen => true", "1.0")]
    [InlineData("$\"{some}\"", "some.get_HasValue() => false; \"\" + \"\" => \"\"", "\"\"")]
    public async Task RunAsync_WhenChoicesAreInsideOfEachOther_ShouldGiveWhatCSharpGives(string expression, string answers, string result)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        PlanRun run = new(read, answers);
        Assert.True(run.Result == result, $"{read}\ngives {run.Result}, asked\n{run.Asked}");
    }

    /// <summary>Covers EXPREAD-022: what is set, for a value of each kind and for each kind of assignment.</summary>
    [Theory]
    [InlineData("some", "5", "some", "5")]
    [InlineData("some", "null", "some", "null")]
    [InlineData("some", "total", "some\ntotal", "")]
    [InlineData("small", "5", "small", "5")]
    [InlineData("weight", "total", "weight\ntotal*1.0", "")]
    [InlineData("color", "Color.Blue", "color\nShop.Color.Blue", "")]
    [InlineData("_width", "total", "_width\ntotal", "")]
    [InlineData("total", "isOpen ? 1 : 2", "total\nisOpen", "1\n2")]
    [InlineData("total", "5 // five", "total", "5")]
    [InlineData("access |= Access.Write", null, "access\n" + FromNumber + "Shop.Access>(access.value__|2)", "")]
    [InlineData("color++", null, "color\n" + FromNumber + "Shop.Color>(color.value__+1)", "")]
    [InlineData("small++", null, "small\nSystem.Byte.CreateTruncating<int>(small+1)", "")]
    [InlineData("big--", null, "big\nbig-1L", "")]
    [InlineData("weight -= 1", null, "weight\nweight-1.0", "")]
    [InlineData("light *= 2", null, "light\nlight*2F", "")]
    [InlineData("total <<= 2", null, "total\ntotal<<2", "")]
    [InlineData("isOpen &= total > 1", null, "isOpen\nisOpen&total>1", "")]
    [InlineData("text += total", null, "text\ntext+total", "")]
    [InlineData("some++", null, "some\nsome.get_HasValue()\nsome.get_Value()+1", "null")]
    public async Task RunAsync_WhenSomethingIsSet_ShouldGiveItAValueOfItsType(string expression, string? value, string texts, string constants)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression, value);

        // Assert
        read.AssertIs("readable");
        Assert.Equal("set", read.StepKinds[0]);
        Assert.Equal((texts, constants), (read.Texts, read.Constants));
    }

    /// <summary>Covers EXPREAD-022: a property and an element are set by a call, also by an assignment that calculates.</summary>
    [Theory]
    [InlineData("list[0]++", "list.set_Item(0,list[0]+1)")]
    [InlineData("basket.Label += total", "basket.set_Label(basket.Label+total)")]
    [InlineData("basket.Label = null", "basket.set_Label(" + Null + "<string>(null))")]
    public async Task RunAsync_WhenAPropertyIsChanged_ShouldCallItsMethodWithTheResult(string expression, string texts)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("readable");
        Assert.Equal(texts, read.Texts);
    }

    /// <summary>Covers EXPREAD-014 and EXPREAD-022: the debugger puts an object only into a variable whose object has the same type, and no <c>null</c> into every one.</summary>
    [Theory]
    [InlineData("thing", "5")]
    [InlineData("thing", "null")]
    [InlineData("shape", "circle")]
    [InlineData("numbers", "null")]
    public async Task RunAsync_WhenTheDebuggerWouldNotSetAValue_ShouldSayThatItCannotBeDone(string expression, string value)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression, value);

        // Assert
        read.AssertCannotDo("conversion");
    }

    /// <summary>Covers EXPREAD-013: calls inside of each other and long chains are planned in a time that does not double with each one.</summary>
    [Theory]
    [InlineData("basket.Take(", "1", ")", 100)]
    [InlineData("(some + ", "1", ")", 100)]
    [InlineData("(int)(long)(", "total", ")", 100)]
    [InlineData("", "total", " + 1", 400)]
    public async Task RunAsync_WhenOperationsAreInsideOfEachOther_ShouldAnswer(string before, string inside, string behind, int count)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(string.Concat(Enumerable.Repeat(before, count)) + inside + string.Concat(Enumerable.Repeat(behind, count)));

        // Assert
        Assert.Contains(read.Kind, new[] { "readable", "notEvaluable" });
    }
}
