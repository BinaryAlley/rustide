using System.IO.Compression;
using System.Xml;
using System.Xml.Linq;
using NuGet.Packaging;

namespace Rustide.Host.Packages;

/// <summary>
/// The files of a package, unpacked or in its archive. Anybody can make a package, so its description is read without anything it refers to and only up to a
/// limit, and a file it names has to lie in it.
/// </summary>
internal abstract class PackageFiles : IDisposable
{
    // Those of the largest packages have a few hundred kilobytes.
    private const long MaximumDescriptionLength = 8 << 20;

    private PackageFiles()
    {
    }

    /// <summary>Returns the files of an unpacked package.</summary>
    /// <param name="folder">The absolute path of its folder.</param>
    /// <param name="descriptionPath">The absolute path of its own description.</param>
    public static PackageFiles OfFolder(string folder, string descriptionPath) => new Unpacked(Path.GetFullPath(folder), descriptionPath);

    /// <summary>Opens the archive of a package.</summary>
    /// <param name="path">The absolute path of the archive.</param>
    /// <exception cref="InvalidDataException">Thrown when the file is no archive.</exception>
    public static PackageFiles OfArchive(string path) => new Packed(ZipFile.OpenRead(path));

    /// <summary>Reads what the package says about itself.</summary>
    /// <exception cref="XmlException">Thrown when the description is broken, declares something of its own, or is too long.</exception>
    /// <exception cref="FileNotFoundException">Thrown when there is none.</exception>
    public NuspecReader ReadDescription()
    {
        using Stream stream = OpenDescription() ?? throw new FileNotFoundException("The package has no description of its own.");
        using XmlReader reader = XmlReader.Create(
            stream, new XmlReaderSettings { DtdProcessing = DtdProcessing.Prohibit, XmlResolver = null, MaxCharactersInDocument = MaximumDescriptionLength });
        return new NuspecReader(XDocument.Load(reader));
    }

    /// <summary>Opens the file <paramref name="path"/> of the package.</summary>
    /// <param name="path">The path within the package, as its description names it.</param>
    /// <returns>The contents, or <see langword="null"/> when no such file lies in the package.</returns>
    public abstract Stream? Open(string path);

    /// <inheritdoc/>
    public virtual void Dispose()
    {
    }

    /// <summary>Opens the description.</summary>
    protected abstract Stream? OpenDescription();

    private sealed class Unpacked(string folder, string descriptionPath) : PackageFiles
    {
        public override Stream? Open(string path)
        {
            string file = Path.GetFullPath(Path.Combine(folder, path.Replace('\\', '/')));
            return file.StartsWith(Path.TrimEndingDirectorySeparator(folder) + Path.DirectorySeparatorChar, StringComparison.Ordinal) ? OpenFile(file) : null;
        }

        protected override Stream? OpenDescription() => OpenFile(descriptionPath);

        private static FileStream? OpenFile(string file) => File.Exists(file) ? new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.Read | FileShare.Delete) : null;
    }

    private sealed class Packed(ZipArchive archive) : PackageFiles
    {
        public override Stream? Open(string path)
        {
            string name = path.Replace('\\', '/').TrimStart('/');
            name = name.StartsWith("./", StringComparison.Ordinal) ? name[2..] : name;
            // The names in an archive are written like those in addresses.
            return (Find(StringComparison.Ordinal) ?? Find(StringComparison.OrdinalIgnoreCase))?.Open();

            ZipArchiveEntry? Find(StringComparison comparison) =>
                archive.Entries.FirstOrDefault(entry => entry.FullName.Equals(name, comparison) || Uri.UnescapeDataString(entry.FullName).Equals(name, comparison));
        }

        public override void Dispose() => archive.Dispose();

        protected override Stream? OpenDescription() =>
            archive.Entries.FirstOrDefault(entry => !entry.FullName.Contains('/') && entry.FullName.EndsWith(".nuspec", StringComparison.OrdinalIgnoreCase))?.Open();
    }
}
