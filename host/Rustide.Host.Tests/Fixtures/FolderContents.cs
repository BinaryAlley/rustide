using System.Security.Cryptography;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>What is in a folder at one moment, to compare it with another moment or with a plan.</summary>
internal static class FolderContents
{
    // Links are named but not followed: what is behind one is somewhere else.
    private static readonly EnumerationOptions Everything = new() { AttributesToSkip = 0, IgnoreInaccessible = false };

    /// <summary>Returns the absolute paths of all files below <paramref name="folder"/>, in order; none when it does not exist.</summary>
    public static IReadOnlyList<string> Files(string folder) =>
        [.. Entries(folder).Where(entry => entry is FileInfo).Select(entry => entry.FullName).Order(StringComparer.Ordinal)];

    /// <summary>Returns the absolute paths of all folders and links to folders below <paramref name="folder"/>, in order; none when it does not exist.</summary>
    public static IReadOnlyList<string> Folders(string folder) =>
        [.. Entries(folder).Where(entry => entry is DirectoryInfo).Select(entry => entry.FullName).Order(StringComparer.Ordinal)];

    /// <summary>Returns a line for each entry below <paramref name="folder"/>, with the hash of each file's content.</summary>
    public static IReadOnlyList<string> Describe(string folder) =>
    [
        .. Entries(folder)
            .Select(entry => entry is FileInfo ? $"{entry.FullName} {Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(entry.FullName)))}" : $"{entry.FullName} {entry.LinkTarget}")
            .Order(StringComparer.Ordinal),
    ];

    private static IEnumerable<FileSystemInfo> Entries(string folder)
    {
        DirectoryInfo directory = new(folder);
        if (!directory.Exists)
        {
            yield break;
        }
        foreach (FileSystemInfo entry in directory.EnumerateFileSystemInfos("*", Everything))
        {
            yield return entry;
            if (entry is DirectoryInfo && entry.LinkTarget is null)
            {
                foreach (FileSystemInfo inner in Entries(entry.FullName))
                {
                    yield return inner;
                }
            }
        }
    }
}
