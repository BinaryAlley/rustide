using System.Text.Json;

namespace Rustide.Host.Building;

/// <summary>Finds out which .NET SDK a folder asks for, and explains why there is none for a solution.</summary>
internal static class RequestedSdk
{
    private const string FileName = "global.json";

    // What a `global.json` calls the place of the .NET that runs.
    private const string InstalledPlace = "$host$";

    private static readonly JsonDocumentOptions DocumentOptions = new() { CommentHandling = JsonCommentHandling.Skip, AllowTrailingCommas = true };

    /// <summary>Says which .NET SDK is missing for <paramref name="solutionFolder"/>, and how to get it.</summary>
    /// <param name="solutionFolder">The folder the SDK was looked for in.</param>
    /// <param name="hostFolder">The folder of the host, or <see langword="null"/> for that of this program.</param>
    /// <returns>The message for the user.</returns>
    public static string DescribeMissing(string solutionFolder, string? hostFolder = null)
    {
        if (FindFileAboveTheHost(hostFolder ?? AppContext.BaseDirectory) is { } above)
        {
            return DescribeFileAboveTheHost($"The file {above}");
        }
        return Find(solutionFolder) is (string file, string version)
            ? DescribeMissingVersion(version, file)
            : "No .NET SDK is installed. Install one from https://dotnet.microsoft.com/download to build this solution.";
    }

    /// <summary>
    /// Says the same for a solution that cannot be loaded (SYNTAX-082). Agents read this message in the state of the solution,
    /// so a file above the solution's folder is named by how far above it is, and never with its folder.
    /// </summary>
    /// <param name="solutionFolder">The folder the SDK was looked for in.</param>
    /// <param name="hostFolder">The folder of the host, or <see langword="null"/> for that of this program.</param>
    /// <returns>The message for the user.</returns>
    public static string DescribeMissingForLoading(string solutionFolder, string? hostFolder = null)
    {
        if (FindFileAboveTheHost(hostFolder ?? AppContext.BaseDirectory) is not null)
        {
            return DescribeFileAboveTheHost("A global.json");
        }
        if (Find(solutionFolder) is not (string file, string version))
        {
            return "No .NET SDK is installed. Install one from https://dotnet.microsoft.com/download and open the solution again.";
        }
        int levelCount = Path.GetRelativePath(solutionFolder, Path.GetDirectoryName(file)!).Split(Path.DirectorySeparatorChar).Count(part => part == "..");
        return DescribeMissingVersion(version, levelCount switch
        {
            0 => file,
            1 => "the global.json 1 folder above the solution's folder",
            _ => $"the global.json {levelCount} folders above the solution's folder",
        });
    }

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
            string file = Path.Combine(folder.FullName, FileName);
            if (File.Exists(file))
            {
                return file;
            }
        }
        return null;
    }

    /// <summary>
    /// Returns the absolute path of the <c>global.json</c> that counts for <paramref name="hostFolder"/> in place of the one that the host brings along, or
    /// <see langword="null"/> when it is that one or there is none. The .NET runtime takes the places of SDKs from it, whichever folder an SDK is looked for in, so
    /// while there is such a file no SDK may be looked for (NEWPROJ-115).
    /// </summary>
    /// <param name="hostFolder">The folder of the host.</param>
    public static string? FindFileAboveTheHost(string hostFolder)
    {
        string? file = FindFile(hostFolder);
        return file == Path.Combine(new DirectoryInfo(hostFolder).FullName, FileName) ? null : file;
    }

    /// <summary>
    /// Returns the absolute path of the <c>global.json</c> that counts for <paramref name="folder"/> when it names a place where SDKs are to be looked for, other
    /// than that of the installed .NET, or when it cannot be read as a whole, so that nobody can say what it names (NEWPROJ-114), and else <see langword="null"/>.
    /// </summary>
    /// <param name="folder">The folder the SDK is looked for in. It need not exist.</param>
    public static string? FindFileThatNamesPlaces(string folder)
    {
        if (FindFile(folder) is not { } file)
        {
            return null;
        }
        string content;
        try
        {
            content = File.ReadAllText(file);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            return file;
        }
        try
        {
            // For the .NET runtime a comment ends only with a line feed. The reader here lets it end with a carriage return too, behind which a file could hide its places.
            using JsonDocument document = JsonDocument.Parse(content.Replace('\r', ' '), DocumentOptions);
            // The .NET runtime takes the first of two properties with the same name and a lookup here the last, so all of them count.
            return Values(document.RootElement, "sdk").SelectMany(sdk => Values(sdk, "paths")).Any(NamesPlace) ? file : null;
        }
        catch (Exception exception) when (exception is JsonException or InvalidOperationException)
        {
            // The .NET runtime reads some files that are no JSON for the reader here, but nothing in a file without an object.
            return content.Contains('{', StringComparison.Ordinal) ? file : null;
        }
    }

    // What is no list of texts counts as a place, since nobody can say what it means.
    private static bool NamesPlace(JsonElement places) =>
        places.ValueKind != JsonValueKind.Array || places.EnumerateArray().Any(place => place.ValueKind != JsonValueKind.String || place.GetString() != InstalledPlace);

    private static IEnumerable<JsonElement> Values(JsonElement element, string name) =>
        element.ValueKind == JsonValueKind.Object ? element.EnumerateObject().Where(property => property.NameEquals(name)).Select(property => property.Value) : [];

    private static string DescribeFileAboveTheHost(string file) =>
        $"{file} lies above the folder of Rustide and can choose another .NET SDK than an installed one, so none was looked for. Install Rustide again, or remove that file.";

    private static string DescribeMissingVersion(string version, string file) =>
        $"The .NET SDK {version}, which {file} asks for, is not installed. Install it from https://dotnet.microsoft.com/download, or name another version in that file.";
}
