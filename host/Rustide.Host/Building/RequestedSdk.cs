using System.Text.Json;

namespace Rustide.Host.Building;

/// <summary>Explains why there is no .NET SDK to build a solution with.</summary>
internal static class RequestedSdk
{
    private static readonly JsonDocumentOptions DocumentOptions = new() { CommentHandling = JsonCommentHandling.Skip, AllowTrailingCommas = true };

    /// <summary>Says which .NET SDK is missing for <paramref name="solutionFolder"/>, and how to get it.</summary>
    /// <param name="solutionFolder">The folder the SDK was looked for in.</param>
    /// <returns>The message for the user.</returns>
    public static string DescribeMissing(string solutionFolder) => Find(solutionFolder) is (string file, string version)
        ? $"The .NET SDK {version}, which {file} asks for, is not installed. Install it from https://dotnet.microsoft.com/download, or name another version in that file."
        : "No .NET SDK is installed. Install one from https://dotnet.microsoft.com/download to build this solution.";

    // The `global.json` that applies is the first one in the folder or above it, whatever it contains.
    private static (string File, string Version)? Find(string solutionFolder)
    {
        for (DirectoryInfo? folder = new(solutionFolder); folder is not null; folder = folder.Parent)
        {
            string file = Path.Combine(folder.FullName, "global.json");
            if (!File.Exists(file))
            {
                continue;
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
        return null;
    }
}
