using System.Text;

namespace Rustide.Host.Evaluation;

/// <summary>Takes apart the arguments that a project writes as one text, such as the run arguments of the .NET SDK.</summary>
internal static class CommandLineArguments
{
    /// <summary>
    /// Returns the arguments in <paramref name="text"/>, in order. White space separates them, double quotes keep the white space
    /// between them in one argument, and a backslash before a double quote makes it part of the argument.
    /// </summary>
    /// <param name="text">The arguments as one text.</param>
    /// <returns>Each argument without its quotes; none for a text that holds only white space.</returns>
    public static IReadOnlyList<string> Split(string text)
    {
        List<string> arguments = [];
        StringBuilder current = new();
        bool isQuoted = false;
        bool hasArgument = false;
        for (int index = 0; index < text.Length; index++)
        {
            char character = text[index];
            if (character == '\\' && index + 1 < text.Length && text[index + 1] == '"')
            {
                current.Append('"');
                hasArgument = true;
                index++;
            }
            else if (character == '"')
            {
                isQuoted = !isQuoted;
                hasArgument = true;
            }
            else if (char.IsWhiteSpace(character) && !isQuoted)
            {
                if (hasArgument)
                {
                    arguments.Add(current.ToString());
                    current.Clear();
                    hasArgument = false;
                }
            }
            else
            {
                current.Append(character);
                hasArgument = true;
            }
        }
        if (hasArgument)
        {
            arguments.Add(current.ToString());
        }
        return arguments;
    }
}
