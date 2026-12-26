using System.Diagnostics;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>Makes links to folders, for tests of what must not be written behind one.</summary>
internal static class FolderLink
{
    /// <summary>Makes <paramref name="link"/> lead to the folder <paramref name="target"/>, which need not exist.</summary>
    public static void Make(string link, string target)
    {
        if (!OperatingSystem.IsWindows())
        {
            Directory.CreateSymbolicLink(link, target);
            return;
        }
        // A junction needs no special right, as other links of Windows do.
        ProcessStartInfo start = new("cmd", ["/c", "mklink", "/J", link, target]) { CreateNoWindow = true, RedirectStandardOutput = true };
        using Process process = Process.Start(start)!;
        process.StandardOutput.ReadToEnd();
        process.WaitForExit();
        Assert.Equal(0, process.ExitCode);
    }
}
