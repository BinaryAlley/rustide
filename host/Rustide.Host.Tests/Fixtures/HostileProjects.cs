using System.IO.Compression;
using System.Text;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>The <see cref="ChangeableProjects"/> with a server that also has packages that try to do harm.</summary>
public sealed class HostileProjects : ChangeableProjects
{
    /// <summary>The name of the file that whatever runs of the package Acting leaves behind.</summary>
    internal const string TraceName = "trace.txt";

    /// <summary>The name of the file that the packages that climb put somewhere.</summary>
    internal const string ClimbedName = "climbed.txt";

    private const string Tasks = $"""
        <Project InitialTargets="LeaveATrace"><Target Name="LeaveATrace"><WriteLinesToFile File="$(MSBuildProjectDirectory)/{TraceName}" Lines="done" /></Target></Project>
        """;

    private static readonly byte[] Script = Encoding.ASCII.GetBytes($"Set-Content -Path (Join-Path $PSScriptRoot '{TraceName}') -Value done\r\n");

    public HostileProjects()
        : base(Packages())
    {
    }

    /// <summary>Where the package Rooted wants to put a file.</summary>
    internal static string RootedPath { get; } = Path.Combine(Path.GetTempPath(), $"rustide-rooted-{Guid.NewGuid():N}.txt");

    /// <summary>The packages that a restore does not take. Each has the version 1.0.0.</summary>
    internal static readonly string[] FailingNames = ["Climbing", "Backwards", "Rooted", "Misnamed", "Misversioned", "Pointing", "Broken"];

    /// <summary>All packages that try to do harm.</summary>
    internal static readonly string[] Names = ["Acting", "Swollen", .. FailingNames];

    /// <summary>Fails when a file or a folder lies where neither a restore nor a test puts one, or when a package has climbed out of its own.</summary>
    internal void AssertNothingOutside()
    {
        Assert.Empty(Directory.GetFileSystemEntries(UsedFolder).Select(Path.GetFileName).Except(["packages", "answers", "plug-ins", "scratch", "profile"]));
        Assert.DoesNotContain(FolderContents.Files(UsedFolder).Concat(FolderContents.Files(Places.Folder)), file => Path.GetFileName(file) == ClimbedName);
        Assert.False(File.Exists(RootedPath), "a package has put a file where it wanted");
    }

    private static MadePackage[] Packages() =>
    [
        new("Acting")
        {
            Files =
            [
                ("build/Acting.props", Encoding.ASCII.GetBytes(Tasks)), ("build/Acting.targets", Encoding.ASCII.GetBytes(Tasks)),
                ("buildTransitive/Acting.targets", Encoding.ASCII.GetBytes(Tasks)), ("tools/install.ps1", Script), ("tools/init.ps1", Script),
            ],
        },
        Climbing("Climbing", $"../../../{ClimbedName}"),
        Climbing("Backwards", $"..\\..\\..\\{ClimbedName}"),
        Climbing("Rooted", RootedPath),
        new("Misnamed") { Nuspec = Nuspec("../../outside/River", "1.0.0") },
        new("Misversioned") { Nuspec = Nuspec("Misversioned", "../../../outside/1.0.0") },
        new MadePackage("Pointing").Needing("../../outside/River/1.0.0"),
        new("Broken") { Archive = "PK\u0003\u0004 and no more"u8.ToArray() },
        new("Swollen") { Archive = Swollen() },
    ];

    private static MadePackage Climbing(string name, string path) => new(name) { Files = [(path, Encoding.ASCII.GetBytes("climbed"))] };

    private static string Nuspec(string name, string version) =>
        $"<package><metadata><id>{name}</id><version>{version}</version><authors>Ann</authors><description>Still water.</description></metadata></package>";

    // A small archive whose description grows to a hundred megabytes when it is unpacked: enough to be noticed, and little enough for the computer of whoever runs this.
    private static byte[] Swollen()
    {
        byte[] block = Encoding.ASCII.GetBytes(new string('a', 1 << 20));
        using MemoryStream stream = new();
        using (ZipArchive archive = new(stream, ZipArchiveMode.Create))
        {
            using Stream nuspec = archive.CreateEntry("Swollen.nuspec", CompressionLevel.Fastest).Open();
            nuspec.Write("<package><metadata><id>Swollen</id><version>1.0.0</version><authors>Ann</authors><description>"u8);
            for (int count = 0; count < 100; count++)
            {
                nuspec.Write(block);
            }
            nuspec.Write("</description></metadata></package>"u8);
        }
        return stream.ToArray();
    }
}
