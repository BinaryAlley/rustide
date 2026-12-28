using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A running language host with a loaded solution, which is asked to read expressions in the words of the protocol (EXPREAD-010). The types that
/// the expressions use are in <c>App/Types.cs</c>, which is never open; the program is paused in <c>App/Use.cs</c>, where <see cref="Pause"/> is.
/// <c>Old</c> refers to no framework and brings a small one of its own, which lacks what newer ones have (EXPREAD-023). Deleted on dispose.
/// </summary>
public sealed class ExpressionSolution : IAsyncLifetime
{
    /// <summary>Marks the beginning of the current statement in code.</summary>
    internal const string Pause = "$$";

    /// <summary>A method that is paused where variables of all kinds are in scope.</summary>
    internal static readonly string Standard = AmongMembers("""
        private int _width;

        private void Run(
            int total, double weight, long big, byte small, float light, decimal money, char letter, bool isOpen, string text, string other, int? some, int? none,
            int[] numbers, List<int> list, Dictionary<string, int> map, ReadOnlyCollection<int> fixedOnes, Color color, Access access, Basket basket, Basket same,
            Item item, Shape shape, Circle circle, INamed face, IQuiet quiet, Tag tag, object thing, Exception problem, Models.Vessel vessel,
            (int First, string Second) pair, (int, int, int, int, int, int, int, int Eighth) wide)
        {
            const int limit = 3;
            foreach (int each in numbers)
            {
                using (MemoryStream stream = new MemoryStream())
                {
                    $$Water();
                }
            }
        }
        """);

    /// <summary>A method of the project <c>Old</c>, paused.</summary>
    internal const string OldUse = """
        namespace Old
        {
            internal class Use
            {
                private static int Rename(string name) { return 1; }

                private void Run(int total, double weight, string text)
                {
                    $$Rename(text);
                }
            }
        }
        """;

    private static readonly string TargetFramework = $"net{Environment.Version.Major}.0";

    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["Sample.slnx"] = """
            <Solution>
              <Project Path="Models/Models.csproj" />
              <Project Path="App/App.csproj" />
              <Project Path="Old/Old.csproj" />
            </Solution>
            """,
        ["Models/Vessel.cs"] = "namespace Models;\n\npublic class Vessel\n{\n    public int Size;\n    public int Height;\n}\n",
        ["App/Types.cs"] = Types,
        ["App/Use.cs"] = Paused(Standard).Text,
        ["Old/Old.csproj"] = $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>{TargetFramework}</TargetFramework>
                <DisableImplicitFrameworkReferences>true</DisableImplicitFrameworkReferences>
                <NoStdLib>true</NoStdLib>
                <GenerateAssemblyInfo>false</GenerateAssemblyInfo>
                <GenerateTargetFrameworkAttribute>false</GenerateTargetFrameworkAttribute>
              </PropertyGroup>
            </Project>
            """,
        ["Old/Framework.cs"] = OldFramework,
        ["Old/Use.cs"] = Paused(OldUse).Text,
    });

    private readonly HashSet<string> _openPaths = [];
    private ulong _lastNumber;
    private bool _isRequestKnown;

    /// <summary>The conversation with the language host.</summary>
    internal HostConversation Host { get; } = new();

    /// <summary>The path of <c>App/Use.cs</c>, which holds <see cref="Standard"/> on disk.</summary>
    internal string UsePath => _solution.UseDocumentPath;

    /// <summary>The path of <c>App/Types.cs</c>.</summary>
    internal string TypesPath => _solution.PathOf("App/Types.cs");

    /// <summary>The path of <c>Old/Use.cs</c>, which holds <see cref="OldUse"/> on disk.</summary>
    internal string OldUsePath => _solution.PathOf("Old/Use.cs");

    // What the paused program is made of. The framework forms of the trial need the names in full, which is why they stand in two namespaces.
    private const string Types = """
        using System;
        using System.Threading.Tasks;

        namespace Shop
        {
            public enum Color { Red, Green, Blue }

            public enum Odd { Late = 5, Early = 1, AlsoEarly = 1, Below = -1 }

            [Flags]
            public enum Access { None = 0, Read = 1, Write = 2 }

            public interface INamed { string Title { get; } }

            public class Named : INamed
            {
                string INamed.Title => "explicit";
                public string Title => "own";
            }

            public interface IQuiet { string Tone { get; } }

            public class Quiet : IQuiet { public string Tone => "quiet"; }

            public class Shape
            {
                public int Id;
                public int Corners;
                public virtual string Name => "shape";
                public int Turn() => 1;
            }

            public class Circle : Shape
            {
                public new int Id;
                public override string Name => "circle";
                public new int Turn() => 2;
            }

            public class Jug : Models.Vessel { public new int Size; }

            public struct Point { public int X; public int Y; }

            public class Tag
            {
                public static bool operator ==(Tag left, Tag right) => true;
                public static bool operator !=(Tag left, Tag right) => false;
                public override bool Equals(object other) => true;
                public override int GetHashCode() => 1;
            }

            public class Item
            {
                public Item(string name) { Name = name; }
                public string Name { get; set; }
                public int Amount;
            }

            public class Basket
            {
                public const int Largest = 99;
                public const string Motto = "a \"b\"\n";
                public static int Made;
                public readonly int Size = 4;
                public int Amount;
                private int _secret = 1;
                public string Label { get; set; }
                public int Count => _secret;
                public int Locked { get; private set; }
                public Point Place { get; set; }
                public Basket Inner { get; set; }
                private int Hidden() => _secret;
                public int Add(int amount) => Amount += amount;
                public void Touch() { }
                public string Describe() => null;
                public Basket Next() => null;
                public int? Maybe() => null;
                public bool Ask(int number) => true;
                public Exception Failure() => null;
                public Item Get(int index) => null;
                public Color NextColor() => Color.Blue;
                public int Paint(Color color) => (int)color;
                public int PaintOdd(Odd odd) => (int)odd;
                public int Open(Access access) => (int)access;
                public int Pick(int count, int from = 7, bool isLast = false) => count;
                public int Take(int count) => count;
                public int TakeMaybe(int? count) => 1;
                public int Show(object shown) => 1;
                public int ShowShape(Shape shape) => 1;
                public int ShowQuiet(IQuiet quiet) => 1;
                public int Sum(params int[] numbers) => numbers.Length;
                public T Same<T>(T value) => value;
                public int Rename(string name) => 1;
                public bool TryTake(out int taken) { taken = 1; return true; }
                public Task<int> LaterAsync() => Task.FromResult(1);
            }

            public class Outer
            {
                public class Inside { public static int Twice(int number) => number * 2; }
            }
        }

        namespace Shop.Deep
        {
            public static class Extensions { public static int Doubled(this int number) => number * 2; }

            public static class Below { public static int Plus(int number) => number + 1; }

            public static class Loose { public static int Plainly(int number) => number; }
        }
        """;

    // The least that the compiler needs of a framework, without `Unsafe`, `Enum.GetValues<T>` and the generic mathematics.
    private const string OldFramework = """
        namespace System
        {
            public class Object { public virtual string ToString() { return null; } }
            public abstract class ValueType { }
            public abstract class Enum : ValueType { }
            public struct Void { }
            public struct Boolean { }
            public struct Char { }
            public struct SByte { }
            public struct Byte { }
            public struct Int16 { }
            public struct UInt16 { }
            public struct Int32 { }
            public struct UInt32 { }
            public struct Int64 { }
            public struct UInt64 { }
            public struct Single { }
            public struct Double { }
            public struct IntPtr { }
            public struct UIntPtr { }
            public struct Nullable<T> where T : struct { }
            public sealed class String { public int Length { get { return 0; } } public static bool Equals(string left, string right) { return true; } }
            public abstract class Array { }
            public abstract class Delegate { }
            public abstract class MulticastDelegate : Delegate { }
            public class Exception { }
            public class Type { }
            public abstract class Attribute { }
            public enum AttributeTargets { All = 32767 }
            public sealed class AttributeUsageAttribute : Attribute
            {
                public AttributeUsageAttribute(AttributeTargets validOn) { }
                public bool AllowMultiple { get { return false; } set { } }
                public bool Inherited { get { return false; } set { } }
            }
            public sealed class ParamArrayAttribute : Attribute { }
        }
        """;

    public async ValueTask InitializeAsync()
    {
        // A host that does not know the request says nothing, and a test would wait for the answer. A session whose input ends at once tells it.
        HostOutput output = new();
        await new HostSession(new StringReader(RequestLine(1, UsePath, null, 0, 0, "1", null)), output.Writer, TextWriter.Null).RunAsync();
        _isRequestKnown = output.MessageTypes.Contains("readExpressionResponse");
        if (_isRequestKnown)
        {
            await Host.SendAsync(JsonSerializer.Serialize(new { type = "openWorkspaceRequest", body = new { requestId = NextNumber(), solutionPath = _solution.SolutionPath } }));
            await Host.ReceiveAllAsync("languageKnowledgeChangedNotification", "openWorkspaceResponse");
        }
    }

    public async ValueTask DisposeAsync()
    {
        await Host.DisposeAsync();
        _solution.Dispose();
    }

    /// <summary>Returns a number that was not used before, for a request or for a version.</summary>
    internal ulong NextNumber() => Interlocked.Increment(ref _lastNumber);

    /// <summary>Fails at once, instead of waiting for an answer that never comes, when the host does not know the request.</summary>
    internal void AssertRequestIsKnown() => Assert.True(_isRequestKnown, "the language host does not answer a readExpressionRequest");

    /// <summary>Returns the text of a file with <paramref name="members"/> in the class <c>Shop.Use</c>.</summary>
    internal static string AmongMembers(string members) => $$"""
        using System;
        using System.Collections.Generic;
        using System.Collections.ObjectModel;
        using System.IO;
        using System.Linq;
        using System.Threading.Tasks;
        using Shop.Deep;
        using static Shop.Deep.Loose;
        using Deepest = Shop.Deep.Below;

        namespace Shop
        {
            internal class Use
            {
                private static void Water(params object[] things) { }

        {{members}}
            }
        }
        """;

    /// <summary>Returns the text of a file with <paramref name="body"/> in a method of the class <c>Shop.Use</c>.</summary>
    internal static string InMethod(string body) => AmongMembers("private void Go(int[] numbers, Basket basket)\n{\n" + body + "\n}");

    /// <summary>Takes <see cref="Pause"/> out of <paramref name="code"/>, and returns the text, and the line and the column, from 0, where it was.</summary>
    internal static (string Text, uint Line, uint Column) Paused(string code)
    {
        int position = code.IndexOf(Pause, StringComparison.Ordinal);
        Assert.True(position >= 0, "the code does not say where it is paused");
        string before = code[..position];
        return (before + code[(position + Pause.Length)..], (uint)before.Count(character => character == '\n'), (uint)(position - (before.LastIndexOf('\n') + 1)));
    }

    /// <summary>Opens <paramref name="text"/> as the document at <paramref name="path"/>, and returns its version.</summary>
    internal async Task<ulong> OpenAsync(string path, string text)
    {
        ulong version = NextNumber();
        _openPaths.Add(path);
        await Host.SendAsync(DiagnosticsSolution.OpenedLine(path, version, text)).ConfigureAwait(false);
        return version;
    }

    /// <summary>Closes every open document, so that the solution is as it is on disk.</summary>
    internal async Task CloseAllAsync()
    {
        foreach (string path in _openPaths)
        {
            await Host.SendAsync(JsonSerializer.Serialize(new { type = "documentClosedNotification", body = new { path } })).ConfigureAwait(false);
        }
        _openPaths.Clear();
    }

    /// <summary>Has <paramref name="expression"/> read where <see cref="Standard"/> is paused.</summary>
    internal Task<ReadExpression> ReadAsync(string expression, string? value = null) => ReadInAsync(Standard, expression, value);

    /// <summary>Opens <paramref name="code"/> in <c>App/Use.cs</c>, and has <paramref name="expression"/> read where it is paused.</summary>
    internal async Task<ReadExpression> ReadInAsync(string code, string expression, string? value = null)
    {
        (string text, uint line, uint column) = Paused(code);
        ulong version = await OpenAsync(UsePath, text).ConfigureAwait(false);
        return await AskAsync(UsePath, version, line, column, expression, value).ConfigureAwait(false);
    }

    /// <summary>Has an expression read, and returns the answer.</summary>
    internal async Task<ReadExpression> AskAsync(string path, ulong? version, uint line, uint column, string expression, string? value = null)
    {
        AssertRequestIsKnown();
        ulong requestId = NextNumber();
        await Host.SendAsync(RequestLine(requestId, path, version, line, column, expression, value)).ConfigureAwait(false);
        return new ReadExpression(expression, (await ReceiveUntilAnsweredAsync(requestId).ConfigureAwait(false))[^1].Outcome);
    }

    /// <summary>Waits until each of <paramref name="requestIds"/> is answered, and returns all answers that came, in order, those to other requests too.</summary>
    internal async Task<IReadOnlyList<(ulong RequestId, JsonNode Outcome)>> ReceiveUntilAnsweredAsync(params ulong[] requestIds)
    {
        AssertRequestIsKnown();
        HashSet<ulong> missing = [.. requestIds];
        List<(ulong RequestId, JsonNode Outcome)> answers = [];
        while (missing.Count > 0)
        {
            JsonNode body = await Host.ReceiveUntilAsync("readExpressionResponse").ConfigureAwait(false);
            Assert.Equal(["requestId", "outcome"], body.AsObject().Select(property => property.Key));
            Assert.NotNull(body["outcome"]);
            ulong requestId = body["requestId"]!.GetValue<ulong>();
            answers.Add((requestId, body["outcome"]!));
            missing.Remove(requestId);
        }
        return answers;
    }

    /// <summary>Returns the line that asks to read an expression.</summary>
    internal static string RequestLine(ulong requestId, string path, ulong? version, uint line, uint column, string expression, string? value) =>
        JsonSerializer.Serialize(new { type = "readExpressionRequest", body = new { requestId, path, version, line, column, expression, value } });
}
