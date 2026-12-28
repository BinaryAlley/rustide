using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests that the plans of <see cref="HostSession"/> run what C# runs, once and in its order, and skip what C# skips (EXPREAD-003 and the step
/// <c>choose</c> of EXPREAD-013). Each plan is carried out with answers in place of a debugger, see <see cref="PlanRun"/>.
/// </summary>
public sealed class HostSessionExpressionChoicesTests(ExpressionSolution solution) : IClassFixture<ExpressionSolution>
{
    /// <summary>Covers EXPREAD-003 and EXPREAD-013: every operator that skips a side, once each way.</summary>
    [Theory]
    [InlineData("isOpen && basket.Ask(1)", "isOpen => false", "false", "isOpen", "basket.Ask")]
    [InlineData("isOpen && basket.Ask(1)", "isOpen => true; *basket.Ask(1) => true", "true", "isOpen ¦ basket.Ask(1)", "")]
    [InlineData("isOpen || basket.Ask(1)", "isOpen => true", "true", "isOpen", "basket.Ask")]
    [InlineData("isOpen || basket.Ask(1)", "isOpen => false; *basket.Ask(1) => true", "true", "isOpen ¦ basket.Ask(1)", "")]
    [InlineData("isOpen ? basket.Add(1) : basket.Add(2)", "isOpen => true; *basket.Add(1) => 11; *basket.Add(2) => 12", "11", "basket.Add(1)", "basket.Add(2)")]
    [InlineData("isOpen ? basket.Add(1) : basket.Add(2)", "isOpen => false; *basket.Add(1) => 11; *basket.Add(2) => 12", "12", "basket.Add(2)", "basket.Add(1)")]
    [InlineData("text ?? basket.Describe()", "text => \"a\"", "\"a\"", "text", "basket.Describe")]
    [InlineData("text ?? basket.Describe()", "text => null; *basket.Describe() => \"b\"", "\"b\"", "basket.Describe()", "")]
    [InlineData("none ?? basket.Add(1)", "none.get_HasValue() => true; *none.get_Value() => 4; *none.GetValueOrDefault => 4", "4", "none", "basket.Add")]
    [InlineData("none ?? basket.Add(1)", "none.get_HasValue() => false; *basket.Add(1) => 11", "11", "basket.Add(1)", "")]
    [InlineData("basket?.Label", "basket => null", "null", "basket", "Label")]
    [InlineData("basket?.Label", "basket => {Shop.Basket}; *basket.Label => \"a\"", "\"a\"", "basket.Label", "?")]
    [InlineData("basket?.Add(same.Add(1))", "basket => null", "null", "basket", "Add")]
    [InlineData("basket?.Inner.Label", "basket => null", "null", "basket", "Inner")]
    [InlineData("basket?.Label ?? text", "basket => null; text => \"b\"", "\"b\"", "text", "Label")]
    [InlineData("numbers?.Length", "numbers => null", "null", "numbers", "Length")]
    [InlineData("numbers?.Length", "numbers => {int[4]}", "4", "numbers", "Length")]
    [InlineData("basket != null && basket.Ask(1)", "basket => null", "false", "basket", "Ask")]
    [InlineData("!isOpen && (total > 3 || basket.Ask(1))", "isOpen => false; total => 5", "true", "total", "basket.Ask")]
    public async Task RunAsync_WhenCSharpSkipsASide_ShouldNotAskIt(string expression, string answers, string result, string asked, string skipped)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        Assert.Contains("choose", read.StepKinds);
        PlanRun run = new(read, answers);
        Assert.True(run.Result == result, $"{read}\ngives {run.Result}, asked\n{run.Asked}");
        Assert.All(ReadExpression.FragmentsOf(asked), fragment => Assert.True(run.CountOf(fragment) > 0, $"{read}\ndoes not ask {fragment}, only\n{run.Asked}"));
        Assert.All(ReadExpression.FragmentsOf(skipped), fragment => Assert.True(run.CountOf(fragment) == 0, $"{read}\nasks {fragment} in\n{run.Asked}"));
    }

    /// <summary>
    /// Covers EXPREAD-003: a call whose result is needed twice, to look for <c>null</c> and to go on with, runs once all the same. When there is no
    /// plan that does so, the answer says that it cannot be done.
    /// </summary>
    [Theory]
    [InlineData("basket.Describe() ?? text", "*basket.Describe() => \"a\"; text => \"b\"", "basket.Describe()")]
    [InlineData("basket.Describe() == text", "*basket.Describe() => \"a\"; text => \"b\"", "basket.Describe()")]
    [InlineData("basket.Next()?.Label", "*basket.Next() => {Shop.Basket}", "basket.Next()")]
    [InlineData("basket.Maybe() + 1", "*basket.Maybe().get_HasValue() => true; *basket.Maybe() => 4", "basket.Maybe()")]
    [InlineData("basket.Maybe() ?? 3", "*basket.Maybe().get_HasValue() => true; *basket.Maybe() => 4", "basket.Maybe()")]
    [InlineData("$\"{basket.Next()}\"", "*basket.Next() => {Shop.Basket}", "basket.Next()")]
    public async Task RunAsync_WhenTheResultOfACallIsNeededTwice_ShouldNotRunItTwice(string expression, string answers, string call)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        Assert.True(read.HasEffects, $"{read} has effects");
        if (read.Kind != "notEvaluable")
        {
            PlanRun run = new(read, answers);
            Assert.True(run.CountOf(call) == 1, $"{read}\nruns the call {run.CountOf(call)} times:\n{run.Asked}");
        }
    }

    /// <summary>
    /// Covers EXPREAD-003 and EXPREAD-020: arguments with effects run in the order in which they are written, or the answer says that it cannot be done.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenNamedArgumentsHaveEffects_ShouldKeepTheirOrder()
    {
        // Act
        ReadExpression read = await solution.ReadAsync("basket.Pick(from: basket.Add(1), count: basket.Add(2))");

        // Assert
        if (read.Kind != "notEvaluable")
        {
            string asked = new PlanRun(read, "*basket.Pick => 3; *basket.Add(1) => 11; *basket.Add(2) => 12").Asked;
            int first = asked.IndexOf("basket.Add(1)", StringComparison.Ordinal);
            Assert.True(first >= 0 && first < asked.IndexOf("basket.Add(2)", StringComparison.Ordinal), $"{read}\nasks\n{asked}");
        }
    }

    /// <summary>Covers EXPREAD-013: the types of a choice are those of C#, not of the side that is taken.</summary>
    [Theory]
    [InlineData("basket?.Count", "int?")]
    [InlineData("basket?.Label", "string")]
    [InlineData("isOpen ? 1 : 2.5", "double")]
    [InlineData("none ?? 3", "int")]
    public async Task RunAsync_WhenAPlanChooses_ShouldTellTheTypeOfTheWhole(string expression, string type)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("readable");
        Assert.Equal(type, read.Type);
    }
}
