using System.Runtime.InteropServices;
using Microsoft.Diagnostics.Runtime;
using Rustide.Host.Protocol;

namespace Rustide.Host.Dumps;

/// <summary>
/// Finds the part of a runtime that explains the memory of its programs. It is native code that runs in this process, so it is only taken from the places where
/// runtimes are installed on this computer: never from a path that the dump names, and never from the net (MEMPROF-114).
/// </summary>
internal static class RuntimePart
{
    private const string FrameworkFolder = "Microsoft.NETCore.App";

    /// <summary>Returns the runtime of a dump, explained by the installed part that belongs to it.</summary>
    /// <param name="version">What the dump says about its runtime.</param>
    /// <param name="cancellation">Ends the search.</param>
    /// <returns>The runtime.</returns>
    /// <exception cref="DumpRefusedException">Thrown when no installed part belongs to it.</exception>
    public static ClrRuntime CreateRuntime(ClrInfo version, CancellationToken cancellation)
    {
        foreach (string path in Candidates(version))
        {
            cancellation.ThrowIfCancellationRequested();
            try
            {
                return version.CreateRuntime(path, ignoreMismatch: false);
            }
            catch (Exception exception) when (exception is ClrDiagnosticsException or IOException or UnauthorizedAccessException or BadImageFormatException or DllNotFoundException)
            {
                // It belongs to another build of the runtime, or is damaged. The next one can fit.
            }
        }
        throw new DumpRefusedException(new DumpRefusal.MissingRuntimePart(NameOf(version.Version, IsFramework(version))));
    }

    /// <summary>Returns the version as it is known to people. The files of .NET count their patches in hundreds: 8.0.724 is 8.0.7.</summary>
    /// <param name="version">The version of the runtime's file.</param>
    /// <param name="isFramework">Whether it is a .NET Framework.</param>
    /// <returns>The version, such as <c>8.0.7</c>.</returns>
    public static string NameOf(Version version, bool isFramework) =>
        isFramework || version.Build < 100 ? version.ToString() : $"{version.Major}.{version.Minor}.{version.Build / 100}";

    /// <summary>Returns the folders of the versions in <paramref name="root"/>, a folder with a <c>dotnet</c>, that can belong to a runtime, the newest first.</summary>
    /// <param name="root">The folder.</param>
    /// <param name="version">The version of the runtime.</param>
    /// <returns>The absolute paths.</returns>
    public static IReadOnlyList<string> VersionFolders(string root, Version version)
    {
        string shared = Path.Combine(root, "shared", FrameworkFolder);
        if (!Directory.Exists(shared))
        {
            return [];
        }
        string start = $"{version.Major}.{version.Minor}.";
        string[] folders = Directory.GetDirectories(shared);
        return [.. folders.Where(folder => Path.GetFileName(folder).StartsWith(start, StringComparison.Ordinal)).OrderByDescending(PatchOf).ThenByDescending(folder => folder, StringComparer.Ordinal)];
    }

    private static int PatchOf(string folder)
    {
        string patch = Path.GetFileName(folder).Split('.', 3)[^1];
        return int.TryParse(patch.Split('-')[0], out int number) ? number : -1;
    }

    private static bool IsFramework(ClrInfo version) => version.Flavor == ClrFlavor.Desktop;

    private static IEnumerable<string> Candidates(ClrInfo version)
    {
        if (IsFramework(version))
        {
            string windows = Environment.GetFolderPath(Environment.SpecialFolder.Windows);
            string framework = Environment.Is64BitProcess ? "Framework64" : "Framework";
            return OperatingSystem.IsWindows() ? [Path.Combine(windows, "Microsoft.NET", framework, "v4.0.30319", "mscordacwks.dll")] : [];
        }
        string name = OperatingSystem.IsWindows() ? "mscordaccore.dll" : OperatingSystem.IsMacOS() ? "libmscordaccore.dylib" : "libmscordaccore.so";
        return Roots().Distinct().SelectMany(root => VersionFolders(root, version.Version)).Select(folder => Path.Combine(folder, name)).Where(File.Exists);
    }

    private static IEnumerable<string> Roots()
    {
        // This process runs on `<root>/shared/Microsoft.NETCore.App/<version>/`.
        string own = Path.TrimEndingDirectorySeparator(RuntimeEnvironment.GetRuntimeDirectory());
        if (Path.GetDirectoryName(Path.GetDirectoryName(Path.GetDirectoryName(own))) is { } root)
        {
            yield return root;
        }
        if (OperatingSystem.IsWindows())
        {
            yield return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "dotnet");
            yield break;
        }
        const string Noted = "/etc/dotnet/install_location";
        if (File.Exists(Noted) && File.ReadLines(Noted).FirstOrDefault() is { } noted && Path.IsPathFullyQualified(noted))
        {
            yield return Path.TrimEndingDirectorySeparator(noted);
        }
        yield return "/usr/share/dotnet";
        yield return "/usr/lib/dotnet";
        yield return "/usr/local/share/dotnet";
    }
}
