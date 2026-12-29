using System.Buffers;
using System.Buffers.Binary;
using System.Text;

namespace Rustide.Host.Dumps;

/// <summary>Collects numbers and texts as they stand in the file of a heap: the lowest byte first, and texts in UTF-16 with a zero at the end.</summary>
internal sealed class RecordBlock
{
    private readonly ArrayBufferWriter<byte> _bytes = new();

    /// <summary>How many bytes were collected.</summary>
    public int Length => _bytes.WrittenCount;

    /// <summary>The bytes.</summary>
    public ReadOnlySpan<byte> Bytes => _bytes.WrittenSpan;

    /// <summary>How many entries were begun.</summary>
    public uint EntryCount { get; set; }

    /// <summary>Adds a number of one byte.</summary>
    /// <param name="value">The number.</param>
    public void AddByte(byte value)
    {
        _bytes.GetSpan(1)[0] = value;
        _bytes.Advance(1);
    }

    /// <summary>Adds a number of two bytes.</summary>
    /// <param name="value">The number.</param>
    public void AddShort(ushort value)
    {
        BinaryPrimitives.WriteUInt16LittleEndian(_bytes.GetSpan(sizeof(ushort)), value);
        _bytes.Advance(sizeof(ushort));
    }

    /// <summary>Adds a number of four bytes.</summary>
    /// <param name="value">The number.</param>
    public void AddNumber(uint value)
    {
        BinaryPrimitives.WriteUInt32LittleEndian(_bytes.GetSpan(sizeof(uint)), value);
        _bytes.Advance(sizeof(uint));
    }

    /// <summary>Adds a number of eight bytes.</summary>
    /// <param name="value">The number.</param>
    public void AddLong(ulong value)
    {
        BinaryPrimitives.WriteUInt64LittleEndian(_bytes.GetSpan(sizeof(ulong)), value);
        _bytes.Advance(sizeof(ulong));
    }

    /// <summary>Adds bytes as they are.</summary>
    /// <param name="bytes">The bytes.</param>
    public void AddBytes(ReadOnlySpan<byte> bytes) => _bytes.Write(bytes);

    /// <summary>Adds a text that ends at its first zero, if it has one.</summary>
    /// <param name="text">The text.</param>
    public void AddText(string text)
    {
        int end = text.IndexOf('\0', StringComparison.Ordinal);
        _bytes.Write(Encoding.Unicode.GetBytes(end < 0 ? text : text[..end]));
        AddShort(0);
    }

    /// <summary>Forgets everything.</summary>
    public void Clear()
    {
        _bytes.ResetWrittenCount();
        EntryCount = 0;
    }
}
