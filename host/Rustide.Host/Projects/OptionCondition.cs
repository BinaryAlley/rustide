using System.Globalization;
using Microsoft.Extensions.Logging;
using Microsoft.TemplateEngine.Abstractions;
using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>
/// Turns the condition with which a kind says when an option has an effect, a formula such as <c>(Container == true)</c>,
/// into the combinations of values for which it holds. The engine itself answers for each combination, so the frontend
/// needs no reader for the formulas (NEWPROJ-082).
/// </summary>
/// <param name="generator">The part of the engine that reads formulas.</param>
/// <param name="logger">Where the engine writes what it does not understand.</param>
/// <param name="parameters">All parameters of the edition.</param>
/// <param name="offered">Those that the user can choose, the framework among them.</param>
internal sealed class OptionCondition(IGenerator generator, ILogger logger, IReadOnlyList<ITemplateParameter> parameters, IReadOnlyList<ITemplateParameter> offered)
{
    // How often the engine is asked at most for one condition.
    private const int MaximumQuestionCount = 4_096;

    private static readonly string[] YesAndNo = ["true", "false"];

    /// <summary>Returns with which values of other options <paramref name="option"/> has an effect.</summary>
    /// <param name="option">One of the options that the user can choose.</param>
    /// <returns>The combinations, or <see langword="null"/> when it always has an effect or when that cannot be told in combinations.</returns>
    public ProjectKindOptionUse? Read(ITemplateParameter option)
    {
        if (option.Precedence.IsEnabledCondition is not { } condition || string.IsNullOrWhiteSpace(condition))
        {
            return null;
        }
        // The engine names an option of the formula only when it looked at it, so more can show up with each value that is tried.
        List<ITemplateParameter> named = [];
        while (true)
        {
            HashSet<string> seen = new(StringComparer.Ordinal);
            if (Combinations(condition, named, seen) is not { } combinations)
            {
                return null;
            }
            List<ITemplateParameter> found = [.. offered.Where(parameter => seen.Contains(parameter.Name) && !named.Contains(parameter))];
            if (found.Any(parameter => parameter.Name == option.Name || ValuesOf(parameter) is null))
            {
                return null;
            }
            if (found.Count > 0)
            {
                named.AddRange(found);
                continue;
            }
            bool isAlways = combinations.Count == QuestionCount(named);
            return isAlways || combinations.Count > ProjectMessageLimits.ChoiceCount ? null : new ProjectKindOptionUse([.. named.Select(parameter => parameter.Name)], combinations);
        }
    }

    /// <summary>Returns whether the values of <paramref name="parameter"/> are <c>true</c> and <c>false</c>.</summary>
    public static bool IsYesNo(ITemplateParameter parameter) => HasType(parameter, "bool", "boolean");

    /// <summary>Returns whether <paramref name="parameter"/> is one of the engine's types whose names are <paramref name="types"/>.</summary>
    public static bool HasType(ITemplateParameter parameter, params ReadOnlySpan<string> types)
    {
        foreach (string type in types)
        {
            if (string.Equals(parameter.DataType, type, StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }
        }
        return false;
    }

    private static IReadOnlyList<string>? ValuesOf(ITemplateParameter parameter) =>
        HasType(parameter, "choice") ? [.. (parameter.Choices ?? new Dictionary<string, ParameterChoice>()).Keys] : IsYesNo(parameter) ? YesAndNo : null;

    // Returns how many combinations the values of `named` have, or more than the limit when they have more.
    private static int QuestionCount(IReadOnlyList<ITemplateParameter> named)
    {
        long count = 1;
        foreach (ITemplateParameter parameter in named)
        {
            count = Math.Min(count * (ValuesOf(parameter)?.Count ?? 0), MaximumQuestionCount + 1);
        }
        return (int)count;
    }

    // The value as the engine has it when it makes a project.
    private static object Typed(ITemplateParameter parameter, string? value)
    {
        if (IsYesNo(parameter))
        {
            return bool.TryParse(value, out bool isTrue) && isTrue;
        }
        if (HasType(parameter, "int", "integer") && long.TryParse(value, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out long number))
        {
            return number;
        }
        return value ?? "";
    }

    // Returns the combinations of the values of `named` for which the condition holds, or null when the engine cannot tell or there are too many to ask.
    private List<IReadOnlyList<string>>? Combinations(string condition, IReadOnlyList<ITemplateParameter> named, HashSet<string> seen)
    {
        int count = QuestionCount(named);
        if (count > MaximumQuestionCount)
        {
            return null;
        }
        List<IReadOnlyList<string>> result = [];
        for (int number = 0; number < count; number++)
        {
            string[] values = new string[named.Count];
            Dictionary<string, object> variables = parameters.ToDictionary(parameter => parameter.Name, parameter => Typed(parameter, parameter.DefaultValue), StringComparer.Ordinal);
            int rest = number;
            for (int index = named.Count - 1; index >= 0; index--)
            {
                IReadOnlyList<string> choices = ValuesOf(named[index]) ?? [];
                values[index] = choices[rest % choices.Count];
                rest /= choices.Count;
                variables[named[index].Name] = Typed(named[index], values[index]);
            }
            if (!generator.TryEvaluateFromString(logger, condition, variables, out bool isUsable, out _, seen))
            {
                return null;
            }
            if (isUsable)
            {
                result.Add(values);
            }
        }
        return result;
    }
}
