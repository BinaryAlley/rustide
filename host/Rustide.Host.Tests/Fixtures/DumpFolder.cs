namespace Rustide.Host.Tests.Fixtures;

/// <summary>A new folder for a dump and what is read from it. Disposing it deletes everything in it.</summary>
internal sealed class DumpFolder : IDisposable
{
    /// <summary>The absolute path.</summary>
    public string Path { get; } = Directory.CreateTempSubdirectory("rustide-dump-tests-").FullName;

    /// <summary>Returns the path of <paramref name="name"/> in the folder.</summary>
    public string PathOf(string name) => System.IO.Path.Combine(Path, name);

    public void Dispose() => Directory.Delete(Path, recursive: true);
}
