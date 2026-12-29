using System.Text;
using Microsoft.Diagnostics.Runtime;
using Rustide.Host.Protocol;

namespace Rustide.Host.Dumps;

/// <summary>
/// Writes where the fields of each type are in the bytes that <see cref="ObjectContents"/> copies (MEMPROF-084). The entry of a type has its number (8 bytes), its
/// shape (1), where the first element or character is (4), how many bytes an element has (4), and how many fields follow (4). A field has its place (4), its kind
/// (1), and the length (2) and the UTF-8 of its name. The fields of an array are those of an element. A field whose type is a structure is told as the fields in it.
/// </summary>
/// <param name="file">The file.</param>
/// <param name="addressLength">How many bytes an address has.</param>
internal sealed class TypeLayouts(NewFile file, int addressLength)
{
    /// <summary>The shape of a type whose objects only have fields.</summary>
    public const byte Plain = 0;

    /// <summary>The shape of the type of strings.</summary>
    public const byte Text = 1;

    /// <summary>The shape of a type of arrays.</summary>
    public const byte Array = 2;

    /// <summary>The kind of a field that refers to an object.</summary>
    public const byte Reference = 1;

    /// <summary>The kind of a field that Rustide cannot read.</summary>
    public const byte Unknown = 0;

    private const int MaximumDepth = 16;
    private const int MaximumFieldCount = 4_096;
    private const long MaximumFieldCountOfAll = 4_000_000;

    private long _fieldCount;

    /// <summary>Writes the entry of a type.</summary>
    /// <param name="type">The type.</param>
    public void Add(ClrType type)
    {
        List<(int Place, byte Kind, string Name)> fields = [];
        (byte shape, int first, int elementLength) = (Plain, 0, 0);
        if (type.IsString)
        {
            // The count of characters comes first, and the characters follow at once.
            (shape, first, elementLength) = (Text, sizeof(int), sizeof(char));
        }
        else if (type.IsArray)
        {
            // The size of an array without elements ends where the elements begin.
            (shape, first, elementLength) = (Array, Math.Max(type.StaticSize - (2 * addressLength), 0), type.ComponentSize);
            AddElement(type.ComponentType, elementLength, fields);
        }
        else
        {
            AddFields(type, 0, string.Empty, 0, fields);
        }
        _fieldCount += fields.Count;
        if (_fieldCount > MaximumFieldCountOfAll)
        {
            throw new DumpRefusedException(new DumpRefusal.TooLarge(DumpLimit.Fields));
        }
        Write(type.MethodTable, shape, first, elementLength, fields);
    }

    /// <summary>Returns the kind of a value.</summary>
    /// <param name="type">What the runtime calls it.</param>
    /// <returns>The kind, or <see cref="Unknown"/>.</returns>
    public static byte KindOf(ClrElementType type) => type switch
    {
        ClrElementType.Boolean => 2,
        ClrElementType.Char => 3,
        ClrElementType.Int8 => 4,
        ClrElementType.UInt8 => 5,
        ClrElementType.Int16 => 6,
        ClrElementType.UInt16 => 7,
        ClrElementType.Int32 => 8,
        ClrElementType.UInt32 => 9,
        ClrElementType.Int64 => 10,
        ClrElementType.UInt64 => 11,
        ClrElementType.Float => 12,
        ClrElementType.Double => 13,
        ClrElementType.NativeInt => 14,
        ClrElementType.NativeUInt or ClrElementType.Pointer or ClrElementType.FunctionPointer => 15,
        ClrElementType.String or ClrElementType.Class or ClrElementType.Array or ClrElementType.SZArray or ClrElementType.Object => Reference,
        _ => Unknown,
    };

    /// <summary>Returns the name of a field as a person has written it. The compiler gives the field of a property a name with the property in brackets.</summary>
    /// <param name="name">The name that the program has.</param>
    /// <returns>The name.</returns>
    public static string ShownName(string name)
    {
        const string End = ">k__BackingField";
        return name.StartsWith('<') && name.EndsWith(End, StringComparison.Ordinal) && name.Length > End.Length + 1 ? name[1..^End.Length] : name;
    }

    private static void AddElement(ClrType? element, int length, List<(int Place, byte Kind, string Name)> fields)
    {
        if (element is null || length <= 0)
        {
            return;
        }
        byte kind = element.IsObjectReference ? Reference : KindOf(element.ElementType);
        if (kind == Unknown && element.IsValueType)
        {
            AddFields(element, 0, string.Empty, 1, fields);
        }
        else
        {
            fields.Add((0, kind, string.Empty));
        }
    }

    private static void AddFields(ClrType type, int start, string before, int depth, List<(int Place, byte Kind, string Name)> fields)
    {
        foreach (ClrInstanceField field in type.Fields)
        {
            if (fields.Count >= MaximumFieldCount)
            {
                return;
            }
            long place = (long)start + field.Offset;
            if (field.Offset < 0 || place > int.MaxValue)
            {
                continue;
            }
            string name = before + ShownName(field.Name ?? string.Empty);
            byte kind = field.IsObjectReference ? Reference : KindOf(field.ElementType);
            if (kind == Unknown && depth < MaximumDepth && field.IsValueType && field.Type is { } inner && !inner.Fields.IsEmpty)
            {
                AddFields(inner, (int)place, name + ".", depth + 1, fields);
            }
            else
            {
                fields.Add(((int)place, kind, name));
            }
        }
    }

    private void Write(ulong type, byte shape, int first, int elementLength, List<(int Place, byte Kind, string Name)> fields)
    {
        RecordBlock entry = new();
        entry.AddLong(type);
        entry.AddByte(shape);
        entry.AddNumber((uint)first);
        entry.AddNumber((uint)Math.Max(elementLength, 0));
        entry.AddNumber((uint)fields.Count);
        foreach ((int place, byte kind, string name) in fields)
        {
            string cut = name.Length > HeapRecords.MaximumNameLength ? name[..HeapRecords.MaximumNameLength] : name;
            byte[] written = Encoding.UTF8.GetBytes(cut);
            entry.AddNumber((uint)place);
            entry.AddByte(kind);
            entry.AddShort((ushort)written.Length);
            entry.AddBytes(written);
        }
        file.Write(entry.Bytes);
    }
}
