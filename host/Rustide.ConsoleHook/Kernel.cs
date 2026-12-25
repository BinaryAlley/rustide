using System;
using System.Reflection;
using System.Runtime.InteropServices;

namespace Rustide.ConsoleHook;

/// <summary>
/// The functions of Windows that the hook calls. It uses them also for what .NET could do, because this assembly may need no library but the one that every
/// program needs, System.Runtime.
/// </summary>
internal static class Kernel
{
    /// <summary>What a function returns that could not open something.</summary>
    internal static readonly IntPtr InvalidHandle = new IntPtr(-1);

    /// <summary>The longest value that a variable can have, with the zero behind it.</summary>
    private const int LongestVariable = 32_768;

    private const uint ReadAndWrite = 0xC0000000;
    private const uint ShareReadAndWrite = 3;
    private const uint OpenExisting = 3;

    /// <summary>Who has rights to something that is opened, and whether the programs that this one starts get it too.</summary>
    [StructLayout(LayoutKind.Sequential)]
    private struct SecurityAttributes
    {
        internal uint Length;
        internal IntPtr Descriptor;
        internal int IsInheritable;
    }

    /// <summary>Returns the value of the variable <paramref name="name"/>, or null when there is none or an empty one.</summary>
    internal static string? ReadVariable(string name)
    {
        char[] value = new char[LongestVariable];
        uint length = GetEnvironmentVariableW(name, value, (uint)value.Length);
        return length == 0 || length >= value.Length ? null : new string(value, 0, (int)length);
    }

    /// <summary>Opens <paramref name="name"/> of the console, so that the programs that this one starts can use it as their stream too.</summary>
    internal static IntPtr OpenConsoleStream(string name)
    {
        // The size is written down, because the type that tells it is in another library. The first two parts take up 8 bytes each in a process of 64 bits.
        SecurityAttributes attributes = new SecurityAttributes { Length = IntPtr.Size == 8 ? 24u : 12u, IsInheritable = 1 };
        return CreateFileW(name, ReadAndWrite, ShareReadAndWrite, ref attributes, OpenExisting, 0, IntPtr.Zero);
    }

    /// <summary>
    /// Returns the error of the last function here that has failed. .NET keeps it in a type of another library, which is reached through the core library
    /// instead.
    /// </summary>
    internal static int LastError()
    {
        MethodInfo? method = typeof(object).Assembly.GetType("System.Runtime.InteropServices.Marshal")?.GetMethod("GetLastWin32Error");
        return method?.Invoke(null, null) is int error ? error : 0;
    }

    [DllImport("kernel32", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern uint GetEnvironmentVariableW(string name, [Out] char[] value, uint size);

    [DllImport("kernel32", CharSet = CharSet.Unicode, ExactSpelling = true)]
    internal static extern bool SetEnvironmentVariableW(string name, string? value);

    [DllImport("kernel32", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    private static extern IntPtr CreateFileW(string name, uint access, uint share, ref SecurityAttributes security, uint how, uint flags, IntPtr template);

    [DllImport("kernel32", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    internal static extern IntPtr CreateFileW(string name, uint access, uint share, IntPtr security, uint how, uint flags, IntPtr template);

    [DllImport("kernel32", ExactSpelling = true, SetLastError = true)]
    internal static extern bool WriteFile(IntPtr file, byte[] bytes, uint length, out uint count, IntPtr overlapped);

    [DllImport("kernel32", ExactSpelling = true)]
    internal static extern bool CloseHandle(IntPtr handle);

    [DllImport("kernel32", ExactSpelling = true)]
    internal static extern void Sleep(uint milliseconds);

    [DllImport("kernel32", ExactSpelling = true)]
    internal static extern ulong GetTickCount64();

    [DllImport("kernel32", ExactSpelling = true, SetLastError = true)]
    internal static extern bool FreeConsole();

    [DllImport("kernel32", ExactSpelling = true, SetLastError = true)]
    internal static extern bool AttachConsole(uint process);

    [DllImport("kernel32", ExactSpelling = true)]
    internal static extern IntPtr GetStdHandle(int which);

    [DllImport("kernel32", ExactSpelling = true, SetLastError = true)]
    internal static extern bool SetStdHandle(int which, IntPtr handle);

    [DllImport("kernel32", ExactSpelling = true)]
    internal static extern bool SetConsoleCtrlHandler(IntPtr handler, bool isAdded);
}
