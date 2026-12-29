namespace Rustide.Host.Tests.Fixtures;

/// <summary>A request as it came to a <see cref="PackageServer"/>.</summary>
/// <param name="Head">The first line and the header lines, as they were sent.</param>
/// <param name="Key">The secret part of the server's address.</param>
internal sealed record SentRequest(string Head, string Key)
{
    /// <summary>The path and the query, as they were sent.</summary>
    public string Target => Head.Split(' ', 3)[1];

    /// <summary>The path behind the secret part, without the query.</summary>
    public string Path
    {
        get
        {
            string path = Target.Split('?')[0];
            string start = $"/{Key}/";
            return path.StartsWith(start, StringComparison.Ordinal) ? path[start.Length..] : path;
        }
    }

    /// <summary>Returns the header <paramref name="name"/>, or <see langword="null"/> without it.</summary>
    public string? Header(string name) => Head.Split("\r\n").Skip(1)
        .Where(line => line.StartsWith(name + ":", StringComparison.OrdinalIgnoreCase))
        .Select(line => line[(name.Length + 1)..].Trim())
        .FirstOrDefault();

    /// <summary>Returns the value of <paramref name="name"/> in the query, or <see langword="null"/> without it.</summary>
    public string? Query(string name) => Target.Split('?', 2).ElementAtOrDefault(1)?.Split('&')
        .Select(part => part.Split('=', 2))
        .Where(part => part[0].Equals(name, StringComparison.OrdinalIgnoreCase))
        .Select(part => Uri.UnescapeDataString((part.ElementAtOrDefault(1) ?? "").Replace('+', ' ')))
        .FirstOrDefault();
}
