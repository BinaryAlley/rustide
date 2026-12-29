using Microsoft.Diagnostics.Runtime;
using Rustide.Host.Dumps;

namespace Rustide.Host.Tests.Dumps;

/// <summary>Tests for <see cref="TypeLayouts"/> (MEMPROF-084).</summary>
public sealed class TypeLayoutsTests
{
    /// <summary>Covers MEMPROF-084: every kind of value has its own number, which the Rust side knows.</summary>
    [Fact]
    public void KindOf_WhenTypeIsAValue_ShouldReturnItsNumber()
    {
        // Arrange
        ClrElementType[] types =
        [
            ClrElementType.Struct, ClrElementType.Class, ClrElementType.Boolean, ClrElementType.Char, ClrElementType.Int8, ClrElementType.UInt8,
            ClrElementType.Int16, ClrElementType.UInt16, ClrElementType.Int32, ClrElementType.UInt32, ClrElementType.Int64, ClrElementType.UInt64,
            ClrElementType.Float, ClrElementType.Double, ClrElementType.NativeInt, ClrElementType.NativeUInt,
        ];

        // Act and assert
        Assert.Equal(Enumerable.Range(0, 16).Select(number => (byte)number), types.Select(TypeLayouts.KindOf));
    }

    /// <summary>Covers MEMPROF-084: the field of a property has the name of the property.</summary>
    [Theory]
    [InlineData("<Customer>k__BackingField", "Customer")]
    [InlineData("_customer", "_customer")]
    [InlineData("<>k__BackingField", "<>k__BackingField")]
    [InlineData("<Run>b__0", "<Run>b__0")]
    [InlineData("", "")]
    public void ShownName_WhenCalled_ShouldReturnWhatAPersonHasWritten(string name, string expected) => Assert.Equal(expected, TypeLayouts.ShownName(name));
}
