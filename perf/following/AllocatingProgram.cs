// A program that allocates a lot, for measuring what following its objects costs it (MEMPROF-132). How to use it is described in perf/README.md.

using System.Diagnostics;

const int RoundCount = 12;
const int KeptCount = 1_000_000;
TimeSpan roundLength = TimeSpan.FromSeconds(10);

Node?[] kept = new Node?[KeptCount];
Random random = new(1);
Console.WriteLine($"process {Environment.ProcessId}");
for (int round = 1; round <= RoundCount; round++)
{
    long allocated = 0;
    int collectionsBefore = GC.CollectionCount(0);
    TimeSpan pauseBefore = GC.GetTotalPauseDuration();
    Stopwatch watch = Stopwatch.StartNew();
    while (watch.Elapsed < roundLength)
    {
        for (int step = 0; step < 10_000; step++)
        {
            // One of ten objects lives on until another one takes its place.
            Node node = new(allocated++);
            if (step % 10 == 0)
            {
                kept[random.Next(KeptCount)] = node;
            }
        }
    }

    double millions = allocated / watch.Elapsed.TotalSeconds / 1_000_000;
    TimeSpan pause = GC.GetTotalPauseDuration() - pauseBefore;
    Console.WriteLine($"round {round}: {millions:F1} million objects a second, {GC.CollectionCount(0) - collectionsBefore} collections, {pause.TotalMilliseconds:F0} ms paused");
}

GC.KeepAlive(kept);

/// <summary>An object of the program.</summary>
internal sealed class Node(long number)
{
    /// <summary>Gets the number of the object.</summary>
    public long Number { get; } = number;
}
