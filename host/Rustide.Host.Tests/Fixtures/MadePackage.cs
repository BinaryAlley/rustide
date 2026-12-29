using System.IO.Compression;
using System.Security.Cryptography;
using System.Text;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>One version of a package that a test makes, for a folder with packages, for a <see cref="PackageServer"/>, or already unpacked on this computer.</summary>
internal sealed record MadePackage(string Name, string Version = "1.0.0")
{
    /// <summary>The first eight bytes of every PNG file, and a few that say nothing.</summary>
    public static readonly byte[] Png = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];

    /// <summary>The start and the end of every JPEG file, and a few bytes between them.</summary>
    public static readonly byte[] Jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 16, 0x4A, 0x46, 0x49, 0x46, 0, 1, 0xFF, 0xD9];

    public string Description { get; init; } = "Still water.";

    public string Authors { get; init; } = "Ann, Ben";

    /// <summary>More elements of the package's own description, as XML.</summary>
    public string Metadata { get; init; } = "";

    /// <summary>The whole description of the package, or <see langword="null"/> for one made from the others.</summary>
    public string? Nuspec { get; init; }

    /// <summary>The files in the package besides its description.</summary>
    public IReadOnlyList<(string Path, byte[] Content)> Files { get; init; } = [];

    /// <summary>Whether a server says that the author has hidden this version.</summary>
    public bool IsHidden { get; init; }

    /// <summary>What a server says besides the name, the version, the authors and the description, as a JSON object, instead of its own if it names the same.</summary>
    public string Served { get; init; } = "{}";

    /// <summary>The archive itself, or <see langword="null"/> for one made from the others.</summary>
    public byte[]? Archive { get; init; }

    public string LowerName => Name.ToLowerInvariant();

    public string LowerVersion => Version.ToLowerInvariant();

    /// <summary>The package's own description as it lies in the package.</summary>
    public string NuspecText => Nuspec ?? $"""
        <?xml version="1.0" encoding="utf-8"?>
        <package xmlns="http://schemas.microsoft.com/packaging/2013/05/nuspec.xsd"><metadata><id>{Name}</id><version>{Version}</version><authors>{Authors}</authors><description>{Description}</description>{Metadata}</metadata></package>
        """;

    /// <summary>Returns a package with a README, a license and a picture that lie in it.</summary>
    public static MadePackage WithFiles(string name, string version, string readme = "# River", string license = "Do what you like.", byte[]? icon = null) => new(name, version)
    {
        Metadata = """<license type="file">LICENSE.txt</license><readme>docs/README.md</readme><icon>images/icon.png</icon>""",
        Files = [("docs/README.md", Encoding.UTF8.GetBytes(readme)), ("LICENSE.txt", Encoding.UTF8.GetBytes(license)), ("images/icon.png", icon ?? Png)],
    };

    /// <summary>Returns the same package, which needs others, in every framework that a test uses.</summary>
    /// <param name="packages">The others, each as its name, a slash and the version or the range.</param>
    public MadePackage Needing(params string[] packages)
    {
        IEnumerable<string> dependencies = packages.Select(package => $"""<dependency id="{package.Split('/')[0]}" version="{package.Split('/')[1]}" />""");
        return this with { Metadata = $"""{Metadata}<dependencies><group targetFramework="netstandard2.0">{string.Concat(dependencies)}</group></dependencies>""" };
    }

    /// <summary>Returns the package as a file.</summary>
    public byte[] ToArchive()
    {
        if (Archive is not null)
        {
            return Archive;
        }
        using MemoryStream stream = new();
        using (ZipArchive archive = new(stream, ZipArchiveMode.Create))
        {
            foreach ((string path, byte[] content) in Files.Prepend(($"{Name}.nuspec", Encoding.UTF8.GetBytes(NuspecText))))
            {
                using Stream entry = archive.CreateEntry(path).Open();
                entry.Write(content);
            }
        }
        return stream.ToArray();
    }

    /// <summary>Puts the package into <paramref name="folder"/>, a source of packages.</summary>
    public void WriteTo(string folder)
    {
        Directory.CreateDirectory(folder);
        File.WriteAllBytes(Path.Combine(folder, $"{Name}.{Version}.nupkg"), ToArchive());
    }

    /// <summary>Puts the package into <paramref name="folder"/>, where the unpacked packages of this computer lie, with everything that a restore leaves there.</summary>
    /// <returns>The folder of the package.</returns>
    public string UnpackTo(string folder)
    {
        string own = Directory.CreateDirectory(Path.Combine(folder, LowerName, LowerVersion)).FullName;
        byte[] archive = ToArchive();
        string hash = Convert.ToBase64String(SHA512.HashData(archive));
        File.WriteAllBytes(Path.Combine(own, $"{LowerName}.{LowerVersion}.nupkg"), archive);
        File.WriteAllText(Path.Combine(own, $"{LowerName}.{LowerVersion}.nupkg.sha512"), hash);
        File.WriteAllText(Path.Combine(own, $"{LowerName}.nuspec"), NuspecText);
        foreach ((string path, byte[] content) in Files)
        {
            string file = Path.Combine(own, path);
            Directory.CreateDirectory(Path.GetDirectoryName(file)!);
            File.WriteAllBytes(file, content);
        }
        // NuGet writes this file last, so a package without it counts as not there.
        File.WriteAllText(Path.Combine(own, ".nupkg.metadata"), $$"""{ "version": 2, "contentHash": "{{hash}}", "source": null }""");
        return own;
    }
}
