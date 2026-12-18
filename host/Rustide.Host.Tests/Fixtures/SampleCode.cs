namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// C# texts the tests open as documents. Like the samples of specs/editor/syntax-coloring.md, they declare every kind of
/// name they use, so each kind resolves in a loose file, and use one library name, which does not.
/// </summary>
internal static class SampleCode
{
    /// <summary>A path for a loose document: no file is there, and no solution holds it.</summary>
    public static readonly string LoosePath = Path.Combine(Path.GetTempPath(), "rustide-host-tests-loose", "Orchard.cs");

    /// <summary>Declares a type of every kind and uses each one, with strings, embedded languages and inactive code.</summary>
    public const string Orchard = """
        namespace Orchard;

        /// <summary>Holds <see cref="Apple"/> items.</summary>
        public class Shelf
        {
            /// <param name="left">The first shelf.</param>
            public static Shelf operator +(Shelf left, Shelf right) => left;
        }

        public record Apple(int Weight);

        public struct Spot;

        public record struct Mark(int Value);

        public interface IBin;

        public enum Shade
        {
            Light,
        }

        public delegate void Notify();

        public static class Tools
        {
            public const int Limit = 3;

            public static int Max<T>(T first, int second) => second;
        }

        public class Garden<TFruit>
        {
            private Shelf _shelf = new Shelf();

            public int Count { get; set; }

            public event Notify Changed;

            public TFruit Pick(TFruit fruit, Spot spot, Mark mark, IBin bin, Apple apple)
            {
                const int Few = 2;
                var shelf = new Shelf();
                dynamic loose = fruit;
                Shelf sum = shelf + _shelf;
                Shade shade = Shade.Light;
                int total = Tools.Max<int>(Count, second: Few);
                int limit = Tools.Limit;
                Notify notify = Changed;
                string name = nameof(fruit);
                string text = "tab\there";
                char end = '\n';
                // lang=regex
                string pattern = @"^(?<word>[a-z]+)\d$";
                // lang=json
                string json = @"{""name"": true}";
                System.Console.WriteLine(text);
                Orchard.Shelf qualified = sum;
                return fruit;
            }
        }

        #if NEVER
        class Hidden;
        #endif

        """;

    /// <summary>Declares a class and uses it once, as a field's type.</summary>
    public const string ShelfAndUse = "class Shelf;\nclass Use { Shelf s; }\n";
}
