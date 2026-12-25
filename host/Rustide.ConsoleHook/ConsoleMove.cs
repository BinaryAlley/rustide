using System;

namespace Rustide.ConsoleHook;

/// <summary>Moves this process into the console of another one and tells Rustide what became of it.</summary>
internal static class ConsoleMove
{
    private const int StandardInput = -10;
    private const int StandardOutput = -11;
    private const int StandardError = -12;

    /// <summary>The number that stands for the parent process where a process with a console is named.</summary>
    private const uint ParentProcess = uint.MaxValue;

    /// <summary>What Windows says when a process that has no console leaves it.</summary>
    private const int NoConsole = 87;

    /// <summary>
    /// Greets Rustide, moves this process, and says whether that worked. When nobody listens nothing is moved, because nobody would keep the window open.
    /// </summary>
    internal static void Follow(ConsoleInvitation invitation)
    {
        IntPtr pipe = MessagePipe.Open(invitation.Pipe);
        if (pipe == Kernel.InvalidHandle)
        {
            return;
        }
        try
        {
            if (!MessagePipe.WriteLine(pipe, "{\"type\":\"hello\",\"version\":1,\"secret\":\"" + invitation.Secret + "\"}"))
            {
                return;
            }
            string outcome;
            try
            {
                outcome = Move(invitation.HostProcess);
            }
            catch
            {
                outcome = NotMoved("other", 0);
            }
            MessagePipe.WriteLine(pipe, outcome);
        }
        finally
        {
            Kernel.CloseHandle(pipe);
        }
    }

    /// <summary>Moves this process into the console of <paramref name="hostProcess"/>, or leaves its streams as they are. Returns what Rustide is told.</summary>
    private static string Move(uint hostProcess)
    {
        // Joining a console can change the three, so they are put back when something fails.
        IntPtr[] before = { Kernel.GetStdHandle(StandardInput), Kernel.GetStdHandle(StandardOutput), Kernel.GetStdHandle(StandardError) };
        if (!Kernel.FreeConsole() && Kernel.LastError() is int leaveError && leaveError != NoConsole)
        {
            return NotMoved("leaveConsole", leaveError);
        }
        if (!Kernel.AttachConsole(hostProcess))
        {
            int joinError = Kernel.LastError();
            Return(before);
            return NotMoved("joinConsole", joinError);
        }
        IntPtr[] streams = { Kernel.InvalidHandle, Kernel.InvalidHandle, Kernel.InvalidHandle };
        for (int index = 0; index < streams.Length; index++)
        {
            streams[index] = Kernel.OpenConsoleStream(index == 0 ? "CONIN$" : "CONOUT$");
            if (streams[index] == Kernel.InvalidHandle)
            {
                return GiveUpStreams(streams, before);
            }
        }
        if (!SetStreams(streams))
        {
            return GiveUpStreams(streams, before);
        }
        // A debugger can start a program so that it ignores Ctrl+C. In a window of its own the program gets it, as in every console.
        Kernel.SetConsoleCtrlHandler(IntPtr.Zero, false);
        return "{\"type\":\"moved\"}";
    }

    /// <summary>Makes <paramref name="streams"/> the three standard streams, and returns whether that worked for all of them.</summary>
    private static bool SetStreams(IntPtr[] streams)
    {
        return Kernel.SetStdHandle(StandardInput, streams[0])
            && Kernel.SetStdHandle(StandardOutput, streams[1])
            && Kernel.SetStdHandle(StandardError, streams[2]);
    }

    /// <summary>Undoes the move because of the last error of Windows, and returns what Rustide is told.</summary>
    private static string GiveUpStreams(IntPtr[] streams, IntPtr[] before)
    {
        int error = Kernel.LastError();
        foreach (IntPtr stream in streams)
        {
            if (stream != Kernel.InvalidHandle)
            {
                Kernel.CloseHandle(stream);
            }
        }
        Kernel.FreeConsole();
        Return(before);
        return NotMoved("openStreams", error);
    }

    /// <summary>Brings this process back to the console that it most likely had, that of its parent, and to its three streams.</summary>
    private static void Return(IntPtr[] before)
    {
        Kernel.AttachConsole(ParentProcess);
        SetStreams(before);
    }

    /// <summary>Returns what Rustide is told when <paramref name="step"/> has failed with <paramref name="error"/>; 0 stands for no error of Windows.</summary>
    internal static string NotMoved(string step, int error)
    {
        return "{\"type\":\"notMoved\",\"step\":\"" + step + "\",\"systemError\":" + (error <= 0 ? "null" : TextOf(error)) + "}";
    }

    /// <summary>Returns <paramref name="number"/>, which is not negative, in digits. The formatter of .NET would load the user's culture.</summary>
    private static string TextOf(int number)
    {
        string text = string.Empty;
        do
        {
            text = (char)('0' + number % 10) + text;
            number /= 10;
        }
        while (number > 0);
        return text;
    }
}
