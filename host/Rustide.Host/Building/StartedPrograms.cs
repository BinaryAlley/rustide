using System.Collections.Concurrent;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using Microsoft.Win32.SafeHandles;

namespace Rustide.Host.Building;

/// <summary>
/// Every program that this process starts, directly or through others, also when the one in between has ended. The
/// operating system keeps them together: a job object on Windows, a process group on Linux and macOS.
/// </summary>
internal sealed class StartedPrograms
{
    // A job of Windows ends this process with the others when it is closed. So it stays open until this process ends by itself, also when nothing asks for it any
    // more: otherwise the garbage collector would close it, perhaps before the last answer was written.
    private static readonly ConcurrentBag<IJob> HeldJobs = [];

    private readonly IJob _job;

    private StartedPrograms(IJob job)
    {
        _job = job;
        HeldJobs.Add(job);
    }

    /// <summary>
    /// Begins to keep the programs together. On Windows they also end whenever this process does, however it ends.
    /// </summary>
    /// <returns>The programs that are started from now on.</returns>
    /// <exception cref="Win32Exception">Thrown when the operating system refuses.</exception>
    public static StartedPrograms Track() => new(OperatingSystem.IsWindows() ? new WindowsJob() : new UnixGroup());

    /// <summary>Ends all the programs by force and waits until they are gone. Nothing happens to this process.</summary>
    public void EndAll() => _job.EndAll();

    // What the operating systems do differently.
    private interface IJob
    {
        void EndAll();
    }

    [SupportedOSPlatform("windows")]
    private sealed class WindowsJob : IJob
    {
        private const int BasicProcessIdList = 3;
        private const int ExtendedLimitInformation = 9;
        private const uint LimitKillOnJobClose = 0x2000;
        private const int ErrorMoreData = 234;

        // A program that does not end even by force, such as one the operating system is still writing for, is given up on.
        private static readonly TimeSpan EndLimit = TimeSpan.FromSeconds(5);

        private readonly SafeJobHandle _handle;

        public WindowsJob()
        {
            _handle = CreateJobObjectW(0, null);
            if (_handle.IsInvalid)
            {
                throw new Win32Exception();
            }
            JobLimits limits = new() { LimitFlags = LimitKillOnJobClose };
            if (!SetInformationJobObject(_handle, ExtendedLimitInformation, ref limits, Marshal.SizeOf<JobLimits>()))
            {
                throw new Win32Exception();
            }
            using Process self = Process.GetCurrentProcess();
            if (!AssignProcessToJobObject(_handle, self.SafeHandle))
            {
                throw new Win32Exception();
            }
        }

        public void EndAll()
        {
            long deadline = Environment.TickCount64 + (long)EndLimit.TotalMilliseconds;
            // A program may start another one just before it ends, so this goes on until nobody is left.
            while (OtherProcessIds() is { Length: > 0 } ids && Environment.TickCount64 < deadline)
            {
                foreach (int id in ids)
                {
                    End(id, deadline);
                }
            }
        }

        private void End(int id, long deadline)
        {
            try
            {
                using Process process = Process.GetProcessById(id);
                // The id may belong to another program by now; the handle keeps the one that was checked.
                if (IsProcessInJob(process.SafeHandle, _handle, out bool isInJob) && isInJob)
                {
                    process.Kill();
                    process.WaitForExit((int)Math.Max(0, deadline - Environment.TickCount64));
                }
            }
            catch (Exception exception) when (exception is ArgumentException or InvalidOperationException or Win32Exception)
            {
                // It has ended by itself.
            }
        }

        private int[] OtherProcessIds()
        {
            // The list starts with two 32-bit numbers, the ids assigned and the ids listed, which the ids follow.
            const int HeaderSize = 2 * sizeof(int);
            for (int capacity = 64; ; capacity *= 2)
            {
                int size = HeaderSize + (capacity * nint.Size);
                nint list = Marshal.AllocHGlobal(size);
                try
                {
                    if (QueryInformationJobObject(_handle, BasicProcessIdList, list, size, 0))
                    {
                        int count = Marshal.ReadInt32(list, sizeof(int));
                        return [.. Enumerable.Range(0, count).Select(index => (int)Marshal.ReadIntPtr(list, HeaderSize + (index * nint.Size))).Where(id => id != Environment.ProcessId)];
                    }
                    if (Marshal.GetLastPInvokeError() != ErrorMoreData)
                    {
                        throw new Win32Exception();
                    }
                }
                finally
                {
                    Marshal.FreeHGlobal(list);
                }
            }
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern SafeJobHandle CreateJobObjectW(nint attributes, string? name);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool SetInformationJobObject(SafeJobHandle job, int informationClass, ref JobLimits information, int size);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool QueryInformationJobObject(SafeJobHandle job, int informationClass, nint information, int size, nint returnedSize);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool AssignProcessToJobObject(SafeJobHandle job, SafeProcessHandle process);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool IsProcessInJob(SafeProcessHandle process, SafeJobHandle job, out bool result);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool CloseHandle(nint handle);

        private sealed class SafeJobHandle() : SafeHandleZeroOrMinusOneIsInvalid(ownsHandle: true)
        {
            protected override bool ReleaseHandle() => CloseHandle(handle);
        }

        // JOBOBJECT_EXTENDED_LIMIT_INFORMATION, as documented. Only the flags are set.
        [StructLayout(LayoutKind.Sequential)]
        private struct JobLimits
        {
            public long PerProcessUserTimeLimit;
            public long PerJobUserTimeLimit;
            public uint LimitFlags;
            public nuint MinimumWorkingSetSize;
            public nuint MaximumWorkingSetSize;
            public uint ActiveProcessLimit;
            public nuint Affinity;
            public uint PriorityClass;
            public uint SchedulingClass;
            public ulong ReadOperationCount;
            public ulong WriteOperationCount;
            public ulong OtherOperationCount;
            public ulong ReadTransferCount;
            public ulong WriteTransferCount;
            public ulong OtherTransferCount;
            public nuint ProcessMemoryLimit;
            public nuint JobMemoryLimit;
            public nuint PeakProcessMemoryUsed;
            public nuint PeakJobMemoryUsed;
        }
    }

    [UnsupportedOSPlatform("windows")]
    private sealed class UnixGroup : IJob
    {
        private const int SignalKill = 9;

        private readonly int _group;

        public UnixGroup()
        {
            // The frontend may have made this process the first of its group already; then nothing changes.
            if (setpgid(0, 0) != 0)
            {
                throw new Win32Exception();
            }
            _group = Environment.ProcessId;
        }

        public void EndAll()
        {
            // This process leaves the group for the frontend's, so that the signal does not reach it. When the frontend is gone,
            // there may be none to go to, but then nobody needs this process any more either.
            if (getpgrp() == _group && setpgid(0, getpgid(getppid())) != 0 && getppid() != 1)
            {
                throw new Win32Exception();
            }
            // Signal 0 only asks whether somebody is left. The wait is short, because who has ended stays in the group until its
            // parent asks how, which in a container may be never.
            for (int attempt = 0; attempt < 50 && kill(-_group, attempt == 0 ? SignalKill : 0) == 0; attempt++)
            {
                Thread.Sleep(20);
            }
        }

        [DllImport("libc", SetLastError = true)]
        private static extern int setpgid(int process, int group);

        [DllImport("libc")]
        private static extern int getpgrp();

        [DllImport("libc")]
        private static extern int getpgid(int process);

        [DllImport("libc")]
        private static extern int getppid();

        [DllImport("libc")]
        private static extern int kill(int process, int signal);
    }
}
