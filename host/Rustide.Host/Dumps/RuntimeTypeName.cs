using System.Text;

namespace Rustide.Host.Dumps;

/// <summary>
/// Writes the names that ClrMD gives to types, such as <c>System.Collections.Generic.List&lt;Shop.Order&gt;</c>, as the events of a runtime have them, such as
/// <c>System.Collections.Generic.List`1[Shop.Order]</c>, so that both kinds of snapshots name a type alike (MEMPROF-053). The program chose the name, so that
/// one that makes no sense stays as it is.
/// </summary>
internal static class RuntimeTypeName
{
    // No program that a person has written comes near it.
    private const int MaximumDepth = 64;

    /// <summary>Returns <paramref name="name"/> in the runtime's way of writing.</summary>
    /// <param name="name">The name as ClrMD has it.</param>
    /// <returns>The name.</returns>
    public static string From(string name)
    {
        if (!name.Contains('<', StringComparison.Ordinal))
        {
            return name;
        }
        int position = 0;
        StringBuilder written = new(name.Length);
        return TryConvert(name, ref position, 0, written) && position == name.Length ? written.ToString() : name;
    }

    private static bool TryConvert(string name, ref int position, int depth, StringBuilder written)
    {
        if (depth > MaximumDepth)
        {
            return false;
        }
        List<string> arguments = [];
        bool isAtStart = true;
        while (position < name.Length)
        {
            char character = name[position];
            if (character is ',' or '>' or '[' or '*' or '&')
            {
                break;
            }
            if (character == '<' && !isAtStart)
            {
                position++;
                int before = arguments.Count;
                if (!TryReadArguments(name, ref position, depth, arguments))
                {
                    return false;
                }
                written.Append('`').Append(arguments.Count - before);
                continue;
            }
            if (character == '<')
            {
                // The compiler puts such names into angle brackets, as in `<Run>d__3`.
                if (!TryCopyBrackets(name, ref position, written))
                {
                    return false;
                }
                isAtStart = false;
                continue;
            }
            isAtStart = character is '.' or '+';
            written.Append(character);
            position++;
        }
        if (arguments.Count > 0)
        {
            written.Append('[').AppendJoin(',', arguments).Append(']');
        }
        return TryCopySuffixes(name, ref position, written);
    }

    private static bool TryReadArguments(string name, ref int position, int depth, List<string> arguments)
    {
        while (true)
        {
            StringBuilder argument = new();
            if (!TryConvert(name, ref position, depth + 1, argument) || argument.Length == 0 || position >= name.Length)
            {
                return false;
            }
            arguments.Add(argument.ToString());
            char end = name[position++];
            if (end == '>')
            {
                return true;
            }
            if (end != ',')
            {
                return false;
            }
            while (position < name.Length && name[position] == ' ')
            {
                position++;
            }
        }
    }

    private static bool TryCopyBrackets(string name, ref int position, StringBuilder written)
    {
        int open = 0;
        do
        {
            char character = name[position++];
            open += character switch { '<' => 1, '>' => -1, _ => 0 };
            written.Append(character);
        }
        while (open > 0 && position < name.Length);
        return open == 0;
    }

    private static bool TryCopySuffixes(string name, ref int position, StringBuilder written)
    {
        while (position < name.Length && name[position] is '[' or '*' or '&')
        {
            bool isArray = name[position] == '[';
            written.Append(name[position++]);
            while (isArray)
            {
                if (position >= name.Length || name[position] is not (']' or ',' or '*'))
                {
                    return false;
                }
                isArray = name[position] != ']';
                written.Append(name[position++]);
            }
        }
        return true;
    }
}
