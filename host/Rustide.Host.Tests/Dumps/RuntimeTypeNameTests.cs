using Rustide.Host.Dumps;

namespace Rustide.Host.Tests.Dumps;

/// <summary>Tests for <see cref="RuntimeTypeName"/> (MEMPROF-053).</summary>
public sealed class RuntimeTypeNameTests
{
    /// <summary>Covers MEMPROF-053: a type has the same name in a dump as in the events of the runtime.</summary>
    [Theory]
    [InlineData("System.String", "System.String")]
    [InlineData("Shop.Order[]", "Shop.Order[]")]
    [InlineData("System.Collections.Generic.List<Shop.Order>", "System.Collections.Generic.List`1[Shop.Order]")]
    [InlineData("A.Map<System.String, System.Int32>[]", "A.Map`2[System.String,System.Int32][]")]
    [InlineData("A.Map<System.String, System.Int32>+Entry[,]", "A.Map`2+Entry[System.String,System.Int32][,]")]
    [InlineData("A.List<A.List<System.Byte[]>>", "A.List`1[A.List`1[System.Byte[]]]")]
    [InlineData("Shop.Program+<>c", "Shop.Program+<>c")]
    [InlineData("Shop.Program+<Run>d__3<System.Int32>", "Shop.Program+<Run>d__3`1[System.Int32]")]
    [InlineData("Shop.Program+<<Main>$>g__Local|0_0", "Shop.Program+<<Main>$>g__Local|0_0")]
    public void From_WhenNameIsThatOfAType_ShouldWriteItAsTheRuntimeDoes(string name, string expected) => Assert.Equal(expected, RuntimeTypeName.From(name));

    /// <summary>Covers MEMPROF-124 and MEMPROF-148: a name that a program made up stays as it is.</summary>
    [Theory]
    [InlineData("A<")]
    [InlineData("A<B")]
    [InlineData("A<B>>")]
    [InlineData("A<,>")]
    [InlineData("<")]
    [InlineData("A<B[>")]
    public void From_WhenNameMakesNoSense_ShouldReturnIt(string name) => Assert.Equal(name, RuntimeTypeName.From(name));

    /// <summary>Covers MEMPROF-124: arguments without an end cannot make the reader run out of stack.</summary>
    [Fact]
    public void From_WhenArgumentsLieTooDeep_ShouldReturnTheName()
    {
        // Arrange
        string name = string.Concat(Enumerable.Repeat("A<", 100_000)) + "A" + new string('>', 100_000);

        // Act and assert
        Assert.Equal(name, RuntimeTypeName.From(name));
    }
}
