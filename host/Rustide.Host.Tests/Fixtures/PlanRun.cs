using System.Globalization;
using System.Text.Json.Nodes;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// Carries out a plan as the frontend does (EXPREAD-013), with answers of a test in place of a debugger, so that a test can say what is asked, in
/// which order and what comes out, whatever form the host has chosen for the plan.
/// </summary>
internal sealed class PlanRun
{
    /// <summary>The result of a question for which the test has no answer.</summary>
    private const string Unknown = "?";

    private readonly List<(string Key, bool IsFragment, string Answer)> _answers = [];
    private readonly List<string> _asked = [];

    /// <summary>
    /// Carries out the plan of <paramref name="read"/>. An answer is <c>text => value</c>, or <c>*fragment => value</c> for every text that holds
    /// the fragment; several are separated by <c>;</c>. A value is a literal, or stands in braces when it is an object, as in <c>{int[4]}</c>.
    /// </summary>
    public PlanRun(ReadExpression read, string answers)
    {
        foreach (string answer in answers.Split(';', StringSplitOptions.RemoveEmptyEntries))
        {
            string[] sides = answer.Split("=>");
            Assert.True(sides.Length == 2, $"{answer} is no answer");
            string key = ReadExpression.WithoutSpaces(sides[0]);
            _answers.Add((key.TrimStart('*'), key.StartsWith('*'), sides[1].Trim()));
        }
        Result = Run(read.Plan);
    }

    /// <summary>What comes out: a literal, an object in braces, or <c>?</c> when the test did not say.</summary>
    public string Result { get; }

    /// <summary>What the debugger is asked, in order, one question on each line and without white space.</summary>
    public string Asked => string.Join('\n', _asked);

    /// <summary>Returns how often <paramref name="fragment"/> is in what the debugger is asked.</summary>
    public int CountOf(string fragment) => Asked.Split(ReadExpression.WithoutSpaces(fragment)).Length - 1;

    private string Run(JsonNode step)
    {
        switch (step["kind"]!.GetValue<string>())
        {
            case "ask":
                string text = string.Concat(step["parts"]!.AsArray().Select(part => part!["text"] is { } written ? written.GetValue<string>() : LiteralOf(part["step"]!)));
                _asked.Add(ReadExpression.WithoutSpaces(text));
                return AnswerTo(SyntaxFactory.ParseExpression(text));
            case "constant":
                return step["value"]!.GetValue<string>();
            case "isNull":
                string looked = Run(step["step"]!);
                Assert.True(looked != Unknown, $"the test does not say what is looked at for null, asked\n{Asked}");
                return looked == "null" ? "true" : "false";
            case "length":
                string array = Run(step["step"]!);
                Assert.True(array.StartsWith('{') && array.EndsWith("]}", StringComparison.Ordinal), $"the length of {array} is asked");
                return array[(array.LastIndexOf('[') + 1)..^2];
            case "choose":
                string condition = Run(step["condition"]!);
                Assert.True(condition is "true" or "false", $"a condition is {condition}, asked\n{Asked}");
                return Run(step[condition == "true" ? "whenTrue" : "whenFalse"]!);
            default:
                Assert.Fail($"{step.ToJsonString()} is not carried out here");
                return Unknown;
        }
    }

    private string LiteralOf(JsonNode step)
    {
        string result = Run(step);
        Assert.False(result.StartsWith('{'), $"{result} is no literal and cannot stand in a text");
        return result;
    }

    // The answer of the test comes first. The logic of truth values is worked out, so that a test need not know how a comparison is turned around.
    private string AnswerTo(ExpressionSyntax asked)
    {
        string text = ReadExpression.WithoutSpaces(asked.ToString());
        if (_answers.Find(answer => !answer.IsFragment && answer.Key == text) is { Answer: not null } exact)
        {
            return exact.Answer;
        }
        string workedOut = asked switch
        {
            ParenthesizedExpressionSyntax inner => AnswerTo(inner.Expression),
            LiteralExpressionSyntax => text,
            PrefixUnaryExpressionSyntax sign when sign.IsKind(SyntaxKind.LogicalNotExpression) => AnswerTo(sign.Operand) switch
            {
                "true" => "false",
                "false" => "true",
                _ => Unknown,
            },
            BinaryExpressionSyntax both => WorkedOut(both.Kind(), AnswerTo(both.Left), AnswerTo(both.Right)),
            _ => Unknown,
        };
        return workedOut != Unknown ? workedOut
            : _answers.Find(answer => answer.IsFragment && text.Contains(answer.Key, StringComparison.Ordinal)) is { Answer: not null } found ? found.Answer
            : Unknown;
    }

    private static string WorkedOut(SyntaxKind kind, string left, string right) => kind switch
    {
        SyntaxKind.LogicalAndExpression when left is "true" or "false" && right is "true" or "false" => Written(left == "true" && right == "true"),
        SyntaxKind.LogicalOrExpression when left is "true" or "false" && right is "true" or "false" => Written(left == "true" || right == "true"),
        SyntaxKind.EqualsExpression when IsSimple(left) && IsSimple(right) => Written(left == right),
        SyntaxKind.NotEqualsExpression when IsSimple(left) && IsSimple(right) => Written(left != right),
        _ when long.TryParse(left, CultureInfo.InvariantCulture, out long first) && long.TryParse(right, CultureInfo.InvariantCulture, out long second) => kind switch
        {
            SyntaxKind.AddExpression => (first + second).ToString(CultureInfo.InvariantCulture),
            SyntaxKind.GreaterThanExpression => Written(first > second),
            SyntaxKind.LessThanExpression => Written(first < second),
            _ => Unknown,
        },
        _ => Unknown,
    };

    private static bool IsSimple(string value) => value is "true" or "false" || long.TryParse(value, CultureInfo.InvariantCulture, out _);

    private static string Written(bool value) => value ? "true" : "false";
}
