using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for how <see cref="DeclaredNames"/> finds the types and members of a file (GOTOALL-022).</summary>
public sealed class DeclaredNamesTests
{
    /// <summary>Covers GOTOALL-009 and GOTOALL-022: every kind of type and member, as <c>icon container.name signature</c>.</summary>
    [Theory]
    [InlineData("a class in a namespace", "namespace Shop { class Shelf<T> { } }", "class .Shelf <T>")]
    [InlineData("a structure", "struct Size;", "structure .Size ")]
    [InlineData("an interface", "interface IShelf;", "interface .IShelf ")]
    [InlineData("a delegate", "delegate void Added(string label);", "delegate .Added (string)")]
    [InlineData("an enum", "enum Kind { Small, Large }", "enum .Kind |enumMember Kind.Small |enumMember Kind.Large ")]
    [InlineData("a record", "record Item(string Label);", "class .Item |property Item.Label ")]
    [InlineData("a type in a type", "class A { class B { int count; } }", "class .A |class A.B |field A.B.count ")]
    [InlineData("overloads", "class A { void Add(int  a) { } void Add(string a, out int b) => b = 1; }", "class .A |method A.Add (int)|method A.Add (string, int)")]
    [InlineData("a generic method", "class A { T Get<T>(System.Collections.Generic.List<T> from) => default; }", "class .A |method A.Get <T>(System.Collections.Generic.List<T>)")]
    [InlineData("an extension method", "static class A { static void Go(this int a) { } }", "class .A |extensionMethod A.Go (int)")]
    [InlineData("a constructor and a finalizer", "class A { A(int a) { } ~A() { } }", "class .A |method A.A (int)|method A.~A ")]
    [InlineData("fields", "class A { const int One = 1; int a, b; event System.Action C; }", "class .A |constant A.One |field A.a |field A.b |event A.C ")]
    [InlineData("properties", "class A { int B { get; } int this[int at] => at; }", "class .A |property A.B |property A.this [int]")]
    [InlineData("operators", "class A { public static A operator +(A a, A b) => a; }", "class .A |method A.operator + (A, A)")]
    [InlineData("a name with an at sign", "class @class { }", "class .class ")]
    [InlineData("code outside of types", "int count = 1; void Local() { }", "")]
    [InlineData("a name that is not written yet", "class { }", "")]
    public void Of_WhenCodeDeclaresSomething_ShouldReturnItWithItsPlace(string declared, string code, string expected)
    {
        // Act
        IReadOnlyList<Declaration> names = NamesIn(code);

        // Assert
        Assert.True(expected == string.Join("|", names.Select(name => $"{name.Icon} {name.Container}.{name.Name} {name.Signature}")), $"{declared}: {string.Join("|", names)}");
        Assert.All(names.Where(name => !name.Name.Contains(' ')), name => Assert.StartsWith(name.Name, code[((int)name.Column - 1)..], StringComparison.Ordinal));
    }

    /// <summary>Covers GOTOALL-022.</summary>
    [Fact]
    public void Of_WhenDeclarationIsOnALaterLine_ShouldCountLinesAndColumnsFromOne()
    {
        // Act
        IReadOnlyList<Declaration> names = NamesIn("class A\n{\n    int b;\n}\n");

        // Assert
        Assert.Equal([(1u, 7u), (3u, 9u)], names.Select(name => (name.Line, name.Column)));
    }

    /// <summary>Covers GOTOALL-022: code that a program made up does not stop the list.</summary>
    [Fact]
    public void Of_WhenTypesAreNestedVeryDeeply_ShouldReturnTheOuterOnes()
    {
        // Arrange
        CancellationToken cancellationToken = TestContext.Current.CancellationToken;
        string code = string.Concat(Enumerable.Range(0, 2_000).Select(number => $"class A{number} {{ "));
        SyntaxNode? root = null;
        // On a thread of the usual size Roslyn gives up such a text as a whole, and there would be nothing nested to go through.
        Thread parsing = new(() => root = CSharpSyntaxTree.ParseText(code, cancellationToken: cancellationToken).GetRoot(cancellationToken), maxStackSize: 256 * 1024 * 1024);
        parsing.Start();
        parsing.Join();

        // Act
        IReadOnlyList<Declaration> names = DeclaredNames.Of(root!, cancellationToken);

        // Assert
        Assert.Equal("A0", names[0].Name);
    }

    private static IReadOnlyList<Declaration> NamesIn(string code)
    {
        CancellationToken cancellationToken = TestContext.Current.CancellationToken;
        return DeclaredNames.Of(CSharpSyntaxTree.ParseText(code, cancellationToken: cancellationToken).GetCompilationUnitRoot(cancellationToken), cancellationToken);
    }
}
