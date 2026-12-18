namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// C# texts the completion tests open in the <c>App</c> project of <see cref="SampleSolution"/>, where the framework
/// and the <c>Models</c> project are referenced. <see cref="Garden"/> declares a name of every kind the completion list
/// offers; a test puts its own code, with the caret written as <see cref="Caret"/>, at one of the places marked in it.
/// </summary>
internal static class CompletionCode
{
    /// <summary>Where the caret is in a marked text. It is removed from the text the document gets.</summary>
    public const string Caret = "$$";

    /// <summary>
    /// Imports <c>System</c>, <c>System.Collections.Generic</c> and <c>System.Threading</c>, not <c>System.Text</c> or
    /// <c>Models</c>, and declares one name of each kind: an attribute class, an enum with an explicit value, a
    /// delegate, an interface, a structure, a record class, a record structure, an extension method, and a class with a
    /// constant, fields of each accessibility, a property, an event, three overloads of a documented method, a private
    /// static method and a static method with parameters.
    /// </summary>
    public const string Garden = """
        using System;
        using System.Collections.Generic;
        using System.Threading;

        namespace App;

        [AttributeUsage(AttributeTargets.Class)]
        public sealed class MarkerAttribute : Attribute;

        public enum Season
        {
            Spring,
            Summer,
            Autumn = 2,
            Winter,
        }

        public delegate void Watered(int liters);

        public interface IBed;

        public struct Spot;

        public record Crop(string Name);

        public record struct Pair(int Left, int Right);

        public static class BedExtensions
        {
            public static int Area(this Bed bed) => bed.Width;
        }

        public class Bed : IBed
        {
            public const int Depth = 3;

            private int _width;

            protected int Guard;

            internal int Row;

            public int Width => _width;

            public event Watered Soaked;

            /// <summary>Gives the bed water.</summary>
            public void Water()
            {
            }

            public void Water(int liters)
            {
            }

            public void Water(int liters, Season season)
            {
            }

            private static int Secret() => 1;

            public static Bed Plant(int width, Season season) => new Bed();

            // MEMBER

            public Spot Locate()
            {
                // RETURN
            }

            public void Tend(int amount, Season season, int[] counts)
            {
                // BODY
            }
        }

        """;

    /// <summary>Returns <see cref="Garden"/> with <paramref name="statements"/> as the body of <c>Bed.Tend</c>.</summary>
    /// <param name="statements">Whole lines, indented as a method body is.</param>
    public static string InBody(string statements) => Replace("        // BODY", statements);

    /// <summary>Returns <see cref="Garden"/> with <paramref name="statements"/> as the body of <c>Bed.Locate</c>, which returns a <c>Spot</c>.</summary>
    /// <param name="statements">Whole lines, indented as a method body is.</param>
    public static string InLocate(string statements) => Replace("        // RETURN", statements);

    /// <summary>Returns <see cref="Garden"/> with <paramref name="members"/> among the members of <c>Bed</c>.</summary>
    /// <param name="members">Whole lines, indented as members are.</param>
    public static string AmongMembers(string members) => Replace("    // MEMBER", members);

    /// <summary>Returns <see cref="Garden"/> with <paramref name="line"/> as its first line.</summary>
    /// <param name="line">A line, without its line feed.</param>
    public static string BeforeUsings(string line) => line + "\n" + Garden;

    /// <summary>Returns <paramref name="marked"/> without its caret mark, and where the mark was, in UTF-16 code units.</summary>
    /// <param name="marked">A text with <see cref="Caret"/> exactly once.</param>
    public static (string Text, uint Position) WithoutCaret(string marked)
    {
        int position = marked.IndexOf(Caret, StringComparison.Ordinal);
        Assert.True(position >= 0, "the text has no caret mark");
        Assert.True(position == marked.LastIndexOf(Caret, StringComparison.Ordinal), "the text has more than one caret mark");
        return (marked.Remove(position, Caret.Length), (uint)position);
    }

    private static string Replace(string placeholder, string replacement)
    {
        Assert.True(Garden.Contains(placeholder, StringComparison.Ordinal), $"`{placeholder}` is not in the sample");
        return Garden.Replace(placeholder, replacement, StringComparison.Ordinal);
    }
}
