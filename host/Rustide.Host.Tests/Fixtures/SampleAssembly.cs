using System.Reflection;
using System.Reflection.Emit;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>Whole assemblies with one empty class, for tests that look into built files. Nothing in them could run.</summary>
internal static class SampleAssembly
{
    /// <summary>The name that the collector writes into every assembly that it changes.</summary>
    private const string MarkOfCollector = "Coverlet.Core.Instrumentation.Tracker";

    /// <summary>Makes an assembly as a build leaves it.</summary>
    /// <param name="name">Its name.</param>
    /// <param name="className">The name of its class, which tells one build from another.</param>
    /// <returns>The bytes of its file.</returns>
    public static byte[] Create(string name, string className)
    {
        PersistedAssemblyBuilder assembly = new(new AssemblyName(name), typeof(object).Assembly);
        assembly.DefineDynamicModule(name).DefineType(className, TypeAttributes.Public).CreateType();
        using MemoryStream file = new();
        assembly.Save(file);
        return file.ToArray();
    }

    /// <summary>Makes an assembly as the collector leaves it, with its mark.</summary>
    /// <param name="name">Its name.</param>
    /// <returns>The bytes of its file.</returns>
    public static byte[] CreateChanged(string name) => Create(name, $"{MarkOfCollector}.{name}_1");
}
