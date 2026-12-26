using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>
/// Says which conditions of a kind are given to the engine at all (NEWPROJ-082). The engine reads a formula by calling
/// itself for each level in it, so one that is nested deeply enough ends the process, which nothing can catch.
/// </summary>
internal static class ConditionLimit
{
    /// <summary>How many levels a condition can have.</summary>
    public const int LevelCount = 100;

    /// <summary>Returns whether <paramref name="condition"/> can be given to the engine.</summary>
    /// <param name="condition">The formula, or <see langword="null"/> when there is none.</param>
    public static bool Allows(string? condition)
    {
        if (condition is null)
        {
            return true;
        }
        // Whatever the count below does not see, such as a parenthesis in a text, takes characters too, and so few of them do no harm.
        if (ProjectText.Length(condition) > ProjectMessageLimits.TextLength)
        {
            return false;
        }
        Stack<int> open = new();
        int level = 0;
        int negationCount = 0;
        foreach (char character in condition.Where(character => !char.IsWhiteSpace(character)))
        {
            if (character == '!')
            {
                negationCount++;
            }
            else if (character == '(')
            {
                // The negations before a parenthesis last as long as it does.
                open.Push(negationCount + 1);
                level += negationCount + 1;
                negationCount = 0;
            }
            else
            {
                negationCount = 0;
                level -= character == ')' && open.TryPop(out int closed) ? closed : 0;
            }
            if (level + negationCount > LevelCount)
            {
                return false;
            }
        }
        return true;
    }
}
