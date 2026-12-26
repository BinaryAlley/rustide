using System.Text.Json;

namespace Rustide.Host.Building;

/// <summary>Finds out which .NET SDK a folder asks for, and explains why there is none to build a solution with.</summary>
internal static class RequestedSdk
{
    private static readonly JsonDocumentOptions DocumentOptions = new() { CommentHandling = JsonCommentHandling.Skip, AllowTrailingCommas = true };

    /// <summary>Says which .NET SDK is missing for <paramref name="solutionFolder"/>, and how to get it.</summary>
    /// <param name="solutionFolder">The folder the SDK was looked for in.</param>
    /// <returns>The message for the user.</returns>
    public static string DescribeMissing(string solutionFolder) => Find(solutionFolder) is (string file, string version)
        ? $"The .NET SDK {version}, which {file} asks for, is not installed. Install it from https://dotnet.microsoft.com/download, or name another version in that file."
        : "No .NET SDK is installed. Install one from https://dotnet.microsoft.com/download to build this solution.";

    /// <summary>Returns which <c>global.json</c> asks for a .NET SDK, and which version it asks for.</summary>
    /// <param name="solutionFolder">The folder the SDK is looked for in. It need not exist.</param>
    /// <returns>The absolute path of the first <c>global.json</c> in the folder or above it with its version, or <see langword="null"/> when that one asks for none or there is none.</returns>
    public static (string File, string Version)? Find(string solutionFolder)
    {
        if (FindFile(solutionFolder) is not { } file)
        {
            return null;
        }
        try
        {
            using JsonDocument document = JsonDocument.Parse(File.ReadAllText(file), DocumentOptions);
            return document.RootElement.TryGetProperty("sdk", out JsonElement sdk) && sdk.TryGetProperty("version", out JsonElement version) && version.GetString() is { } text
                ? (file, text)
                : null;
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or JsonException or InvalidOperationException)
        {
            return null;
        }
    }

    /// <summary>Returns the absolute path of the first <c>global.json</c> in <paramref name="solutionFolder"/> or above it, whatever it contains, or <see langword="null"/> when there is none.</summary>
    /// <param name="solutionFolder">The folder the SDK is looked for in. It need not exist.</param>
    public static string? FindFile(string solutionFolder)
    {
        for (DirectoryInfo? folder = new(solutionFolder); folder is not null; folder = folder.Parent)
        {
            string file = Path.Combine(folder.FullName, "global.json");
            if (File.Exists(file))
            {
                return file;
            }
        }
        return null;
    }
}
