using System;

namespace Rustide.ConsoleHook;

/// <summary>The connection to Rustide, used without the types of .NET for it, which would load further libraries into the program.</summary>
internal static class MessagePipe
{
    private const uint ReadAndWrite = 0xC0000000;
    private const uint OpenExisting = 3;

    /// <summary>Lets the other side learn who the user is, but not act as them.</summary>
    private const uint IdentifyOnly = 0x00110000;

    /// <summary>What Windows says while the other side has no room for another connection.</summary>
    private const int Busy = 231;

    /// <summary>For how many milliseconds a side that has no room is asked again.</summary>
    private const ulong Patience = 5_000;

    /// <summary>For how many milliseconds nothing is done between two times of asking.</summary>
    private const uint Pause = 10;

    /// <summary>Connects to <paramref name="path"/>, or returns <see cref="Kernel.InvalidHandle"/> when that is not possible within five seconds.</summary>
    internal static IntPtr Open(string path)
    {
        ulong begin = Kernel.GetTickCount64();
        while (true)
        {
            IntPtr pipe = Kernel.CreateFileW(path, ReadAndWrite, 0, IntPtr.Zero, OpenExisting, IdentifyOnly, IntPtr.Zero);
            if (pipe != Kernel.InvalidHandle || Kernel.LastError() != Busy || Kernel.GetTickCount64() - begin > Patience)
            {
                return pipe;
            }
            Kernel.Sleep(Pause);
        }
    }

    /// <summary>Writes <paramref name="line"/>, which has only characters of ASCII, and returns whether all of it was taken.</summary>
    internal static bool WriteLine(IntPtr pipe, string line)
    {
        byte[] bytes = new byte[line.Length + 1];
        for (int index = 0; index < line.Length; index++)
        {
            bytes[index] = (byte)line[index];
        }
        bytes[line.Length] = (byte)'\n';
        return Kernel.WriteFile(pipe, bytes, (uint)bytes.Length, out uint count, IntPtr.Zero) && count == bytes.Length;
    }
}
