using Rustide.Host.Protocol;
using Rustide.Host.Testing;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The built files of a test project in a new folder, and a collector that may change them. Nothing in it is a real
/// program. Disposing it deletes everything.
/// </summary>
internal sealed class CollectedBuild : IDisposable
{
    /// <summary>What the built assembly holds before a test changes it.</summary>
    public static readonly byte[] Original = SampleAssembly.Create("Shop.Core", "Built");

    private readonly string _root = Directory.CreateTempSubdirectory("rustide-collector-tests-").FullName;

    /// <summary>Makes the built files <c>Shop.Core.dll</c> and <c>Shop.Core.pdb</c>, and another one that no collector may change.</summary>
    public CollectedBuild()
    {
        Directory.CreateDirectory(BuiltFolder);
        File.WriteAllBytes(AssemblyPath, Original);
        File.WriteAllText(Path.Combine(BuiltFolder, "Shop.Core.pdb"), "its symbols");
        File.WriteAllText(Path.Combine(BuiltFolder, "Other.dll"), "a package");
    }

    /// <summary>The folder of the built files.</summary>
    public string BuiltFolder => Path.Combine(_root, "bin");

    /// <summary>The assembly that the collector may change.</summary>
    public string AssemblyPath => Path.Combine(BuiltFolder, "Shop.Core.dll");

    /// <summary>The folder for the originals.</summary>
    public string KeptFolder => Path.Combine(_root, "kept");

    /// <summary>The folder for the files that the collector leaves.</summary>
    public string FilesFolder => Path.Combine(_root, "files");

    /// <summary>The test project of these files.</summary>
    /// <param name="isForDotNetFramework">Whether its tests are for the .NET Framework.</param>
    /// <returns>The target.</returns>
    public TestTarget Target(bool isForDotNetFramework = false) =>
        new("C:/Shop/Shop.Tests/Shop.Tests.csproj", "net11.0", Path.Combine(BuiltFolder, "Shop.Tests.dll"), IsTestingPlatformApplication: false, isForDotNetFramework);

    /// <summary>A collector whose assembly is that of these tests, so that there is one with a name.</summary>
    /// <param name="settings">Its settings.</param>
    /// <returns>The collector. It cannot take part in tests of the .NET Framework.</returns>
    public TestCollector Collector(params TestCollectorSetting[] settings) =>
        new("Counter", "Counting.InProcess", typeof(CollectedBuild).Assembly.Location, null, settings, FilesFolder, KeptFolder, ["Shop.Core", "Not.Built"]);

    /// <summary>Changes the assembly as a collector does.</summary>
    public void ChangeAssembly() => File.WriteAllBytes(AssemblyPath, SampleAssembly.CreateChanged("Shop.Core"));

    public void Dispose() => Directory.Delete(_root, recursive: true);
}
