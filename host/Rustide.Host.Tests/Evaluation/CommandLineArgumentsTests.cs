using Rustide.Host.Evaluation;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>Tests of taking apart the arguments that a project writes as one text (STARTBAR-015).</summary>
public sealed class CommandLineArgumentsTests
{
    [Theory]
    [InlineData("", new string[0])]
    [InlineData("   \t ", new string[0])]
    [InlineData("exec", new[] { "exec" })]
    [InlineData("  one   two\tthree ", new[] { "one", "two", "three" })]
    [InlineData("exec \"C:\\My Projects\\App.dll\" --fast", new[] { "exec", "C:\\My Projects\\App.dll", "--fast" })]
    [InlineData("--name=\"two words\"", new[] { "--name=two words" })]
    [InlineData("\"\" after", new[] { "", "after" })]
    [InlineData("say \\\"hello\\\"", new[] { "say", "\"hello\"" })]
    [InlineData("\"not closed", new[] { "not closed" })]
    [InlineData("C:\\folder\\ next", new[] { "C:\\folder\\", "next" })]
    public void Split_WhenTextHoldsArguments_ShouldReturnEachArgumentOnce(string text, string[] expected)
    {
        // Act
        IReadOnlyList<string> arguments = CommandLineArguments.Split(text);

        // Assert
        Assert.Equal(expected, arguments);
    }
}
