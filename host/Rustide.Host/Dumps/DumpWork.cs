using System.Runtime.InteropServices;
using Microsoft.Diagnostics.Runtime;
using Rustide.Host.Protocol;

namespace Rustide.Host.Dumps;

/// <summary>Reads one dump for a request (MEMPROF-104, MEMPROF-113, MEMPROF-114).</summary>
/// <param name="request">What is asked for.</param>
/// <param name="output">Where the progress goes.</param>
/// <param name="diagnostics">Where a line about a failure goes, without anything that the dump holds.</param>
internal sealed class DumpWork(ReadDumpRequest request, MessageWriter output, TextWriter diagnostics)
{
    /// <summary>Reads the dump into the three files.</summary>
    /// <param name="cancellation">Ends the work.</param>
    /// <returns>How that has ended. The dump and the files are closed.</returns>
    public ReadDumpOutcome Read(CancellationToken cancellation)
    {
        try
        {
            return ReadOrThrow(cancellation);
        }
        catch (DumpRefusedException exception)
        {
            return new ReadDumpOutcome.Refused(exception.Refusal);
        }
        catch (OperationCanceledException)
        {
            return new ReadDumpOutcome.Cancelled();
        }
        catch (Exception exception)
        {
            // Whatever a broken dump makes the reader do ends here. The message can quote the dump, so only the kind of the failure is told.
            diagnostics.WriteLine($"The dump cannot be read: {exception.GetType().Name}");
            return cancellation.IsCancellationRequested ? new ReadDumpOutcome.Cancelled() : new ReadDumpOutcome.Refused(new DumpRefusal.Unreadable());
        }
    }

    private ReadDumpOutcome.Read ReadOrThrow(CancellationToken cancellation)
    {
        DataTargetOptions options = new() { FileLocator = new NoFileLocator() };
        using DataTarget target = DataTarget.LoadDump(request.DumpPath, options);
        CheckComputer(target.DataReader);
        if (target.ClrVersions.IsEmpty)
        {
            throw new DumpRefusedException(new DumpRefusal.NoRuntime());
        }
        using ClrRuntime runtime = RuntimePart.CreateRuntime(target.ClrVersions[0], cancellation);
        if (!runtime.Heap.CanWalkHeap)
        {
            throw new DumpRefusedException(new DumpRefusal.NoHeap());
        }
        using NewFile heapFile = new(request.HeapPath, request.MinimumFreeBytes);
        using NewFile contentsFile = new(request.ContentsPath, request.MinimumFreeBytes);
        using NewFile layoutsFile = new(request.LayoutsPath, request.MinimumFreeBytes);
        HeapRecords records = new(heapFile, target.DataReader.PointerSize);
        ObjectContents contents = new(contentsFile, target.DataReader, (ulong)new FileInfo(request.DumpPath).Length);
        HeapTelling telling = new(runtime, records, contents, new TypeLayouts(layoutsFile, target.DataReader.PointerSize), cancellation)
        {
            Progress = count => output.Write(new DumpReadProgressNotification(request.RequestId, count)),
        };
        telling.TellEverything();
        records.Flush();
        heapFile.Finish();
        contentsFile.Finish();
        layoutsFile.Finish();
        return new ReadDumpOutcome.Read(
            (uint)target.DataReader.PointerSize, records.ObjectCount, records.ReferenceCount, heapFile.Length, contentsFile.Length, layoutsFile.Length, contents.MissingByteCount);
    }

    /// <summary>Checks that the dump is from a computer like this one, because its runtime explains itself only there.</summary>
    private static void CheckComputer(IDataReader reader)
    {
        if (reader.Architecture == RuntimeInformation.ProcessArchitecture && RuntimeInformation.IsOSPlatform(reader.TargetPlatform))
        {
            return;
        }
        string system = $"{reader.TargetPlatform} {reader.Architecture}".ToLowerInvariant();
        throw new DumpRefusedException(new DumpRefusal.OtherComputer(system));
    }
}
