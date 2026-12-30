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
    /// <exception cref="IOException">Something cannot be copied, or a built file or its folder is a link, behind which nothing may be changed (COVERAGE-015).</exception>
    public static KeptFiles Keep(string builtFolder, IEnumerable<string> assemblyNames, string folder)
    {
        Directory.CreateDirectory(folder);
        List<(string Path, string Copy)> files = [];
        foreach (string path in assemblyNames.SelectMany(name => new[] { ".dll", ".exe", ".pdb" }, (name, extension) => Path.Combine(builtFolder, name + extension)).Where(File.Exists))
        {
            RefuseLinks(path);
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
    /// Puts back every assembly that a collector has changed, with its symbols, and deletes the copies. A file that is not known to be the changed one of its
    /// original stays as it is (COVERAGE-015). When a file that is changed cannot be put back now, the copies and the list stay.
    /// </summary>
    /// <returns>Sentences that name the files that are not as they were and say why, or <see langword="null"/> when there are none.</returns>
    public string? PutBack()
    {
        List<string> sentences = [];
        bool isDone = true;
        foreach ((string path, string copy) in _files.Where(file => !IsSymbols(file.Path)))
        {
            try
            {
                if (LookAt(path, copy) is not { } reasonToLeave)
                {
                    continue;
                }
                sentences.Add($"{path} stays as it is, because {reasonToLeave}.");
            }
            catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
            {
                isDone = false;
                sentences.Add($"{path} stays as the run has left it: {exception.Message}");
            }
        }
        if (isDone)
        {
            try
            {
                Directory.Delete(_folder, recursive: true);
            }
            catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
            {
                sentences.Add(exception.Message);
            }
        }
        return sentences.Count == 0 ? null : string.Join(' ', sentences);
    }

    /// <summary>Puts the assembly at <paramref name="path"/> back when a collector has changed it.</summary>
    /// <returns>Why it is left as it is for good, or <see langword="null"/> when it is as it was.</returns>
    /// <exception cref="IOException">It is changed or may be, and cannot be put back.</exception>
    private string? LookAt(string path, string copy)
    {
        if (!File.Exists(path))
        {
            return "it is not there any more";
        }
        RefuseLinks(path);
        byte[] now = File.ReadAllBytes(path);
        byte[] original = File.ReadAllBytes(Path.Combine(_folder, copy));
        BuiltFile kept = BuiltFile.Read(original);
        if (now.AsSpan().SequenceEqual(original))
        {
            return kept.IsChanged ? throw new IOException("What was kept is changed too.") : null;
        }
        BuiltFile current = BuiltFile.Read(now);
        if (current.Kind == BuiltFileKind.Other)
        {
            return "it is no assembly";
        }
        if (current is { Kind: BuiltFileKind.Whole, IsChanged: false })
        {
            return "it was built again since";
        }
        if (kept.Kind != BuiltFileKind.Whole || kept.AssemblyName is null)
        {
            throw new IOException("What was kept is no assembly.");
        }
        if (kept.IsChanged)
        {
            throw new IOException("What was kept is changed too.");
        }
        if (current.Kind == BuiltFileKind.Whole && current.AssemblyName != kept.AssemblyName)
        {
            throw new IOException("What was kept is another assembly.");
        }
        // The symbols go first: while their assembly is changed, whoever finds the list later puts back both.
        foreach ((string symbolsPath, string symbolsCopy) in SymbolsOf(path).Where(symbols => File.Exists(symbols.Path)))
        {
            Replace(symbolsPath, symbolsCopy);
        }
        Replace(path, copy);
        return null;
    }

    /// <summary>Returns the symbols that belong to the assembly at <paramref name="path"/>: to a library before a program of the same name.</summary>
    private IEnumerable<(string Path, string Copy)> SymbolsOf(string path)
    {
        string symbols = Path.ChangeExtension(path, ".pdb");
        string first = _files.First(file => !IsSymbols(file.Path) && Path.ChangeExtension(file.Path, ".pdb") == symbols).Path;
        return first == path ? _files.Where(file => file.Path == symbols) : [];
    }

    /// <summary>Puts the original in the place of a file, with its time. Whoever reads the file meanwhile finds the old or the new one, and never a part.</summary>
    private void Replace(string path, string copy)
    {
        RefuseLinks(path);
        string beside = $"{path}.{Environment.ProcessId}.put-back";
        try
        {
            File.Copy(Path.Combine(_folder, copy), beside, overwrite: true);
            File.Move(beside, path, overwrite: true);
        }
        finally
        {
            File.Delete(beside);
        }
    }

    private static bool IsSymbols(string path) => Path.GetExtension(path) == ".pdb";

    /// <summary>Throws when the file at <paramref name="path"/>, or the folder that it is in, is a link.</summary>
    private static void RefuseLinks(string path)
    {
        if (new FileInfo(path).LinkTarget is not null)
        {
            throw new IOException($"{path} is a link, and nothing is changed behind one.");
        }
        if (Path.GetDirectoryName(path) is { } folder && new DirectoryInfo(folder).LinkTarget is not null)
        {
            throw new IOException($"{folder} is a link, and nothing is changed behind one.");
        }
    }
}
