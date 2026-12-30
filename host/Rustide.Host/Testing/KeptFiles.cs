using System.Text.Json;

namespace Rustide.Host.Testing;

/// <summary>
/// The originals of built files that a collector may change while tests run (TESTEXP-100). They are copied into a folder of
/// their own, with a list that says where each belongs, before anything can change them. The list is complete as soon as it is
/// there, so whoever finds it after this process was ended by force can put everything back.
/// </summary>
internal sealed class KeptFiles
{
    /// <summary>The name of the list, which the protocol names.</summary>
    public const string ListName = "kept.json";

    private readonly string _folder;
    private readonly List<(string Path, string Copy)> _files;

    private KeptFiles(string folder, List<(string Path, string Copy)> files)
    {
        _folder = folder;
        _files = files;
    }

    /// <summary>Copies the assemblies called <paramref name="assemblyNames"/> that are beside a built file, with their symbol files.</summary>
    /// <param name="builtFolder">The folder of the built file.</param>
    /// <param name="assemblyNames">Their names, without an extension.</param>
    /// <param name="folder">The folder for the copies, which is created.</param>
    /// <returns>What was copied.</returns>
    /// <exception cref="IOException">Something cannot be copied, or a built file is a link, behind which nothing may be changed (COVERAGE-015).</exception>
    public static KeptFiles Keep(string builtFolder, IEnumerable<string> assemblyNames, string folder)
    {
        Directory.CreateDirectory(folder);
        List<(string Path, string Copy)> files = [];
        foreach (string path in assemblyNames.SelectMany(name => new[] { ".dll", ".exe", ".pdb" }, (name, extension) => Path.Combine(builtFolder, name + extension)).Where(File.Exists))
        {
            RefuseLink(path);
            string copy = $"{files.Count}{Path.GetExtension(path)}";
            // A copy has the time of the original.
            File.Copy(path, Path.Combine(folder, copy), overwrite: true);
            files.Add((path, copy));
        }
        string list = Path.Combine(folder, ListName);
        using (FileStream stream = new(list + ".new", FileMode.Create))
        {
            using (Utf8JsonWriter writer = new(stream))
            {
                writer.WriteStartObject();
                writer.WriteStartArray("files");
                foreach ((string path, string copy) in files)
                {
                    writer.WriteStartObject();
                    writer.WriteString("path", path);
                    writer.WriteString("copy", copy);
                    writer.WriteEndObject();
                }
                writer.WriteEndArray();
                writer.WriteEndObject();
            }
            stream.Flush(flushToDisk: true);
        }
        File.Move(list + ".new", list, overwrite: true);
        return new KeptFiles(folder, files);
    }

    /// <summary>
    /// Puts back every file that is another one than its original, and deletes the copies. When a file cannot be put back now,
    /// the copies and the list stay.
    /// </summary>
    /// <returns>Why some of them could not be put back, or <see langword="null"/> when all are as they were.</returns>
    public string? PutBack()
    {
        try
        {
            // The symbols go first: while their assembly is changed, whoever finds the list later puts back both (COVERAGE-015).
            foreach ((string path, string copy) in _files.AsEnumerable().Reverse())
            {
                RefuseLink(path);
                FileInfo original = new(Path.Combine(_folder, copy));
                FileInfo current = new(path);
                if (!current.Exists || current.Length != original.Length || current.LastWriteTimeUtc != original.LastWriteTimeUtc)
                {
                    original.CopyTo(path, overwrite: true);
                }
            }
            Directory.Delete(_folder, recursive: true);
            return null;
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            return exception.Message;
        }
    }

    /// <summary>Throws when there is a link at <paramref name="path"/>.</summary>
    private static void RefuseLink(string path)
    {
        if (new FileInfo(path).LinkTarget is not null)
        {
            throw new IOException($"{path} is a link, and nothing is changed behind one.");
        }
    }
}
