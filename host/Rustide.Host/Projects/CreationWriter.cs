namespace Rustide.Host.Projects;

/// <summary>
/// Writes what a <see cref="CreationPlan"/> names, and nothing else. Between the plan and the writing somebody else can put
/// something in the way, so each place is looked at again: nothing that is there is written over, and no link is followed.
/// </summary>
/// <param name="plan">The plan.</param>
internal sealed class CreationWriter(CreationPlan plan)
{
    /// <summary>Makes all folders and then all files.</summary>
    /// <param name="cancellationToken">Ends the writing before the next folder or file.</param>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled. Planned files can be there.</exception>
    /// <exception cref="IOException">Thrown when something cannot be written, or when something has come in the way. Planned files can be there.</exception>
    /// <exception cref="UnauthorizedAccessException">Thrown when writing is not allowed. Planned files can be there.</exception>
    public void Write(CancellationToken cancellationToken)
    {
        foreach (string folder in plan.Folders)
        {
            cancellationToken.ThrowIfCancellationRequested();
            CheckWay(folder);
            Directory.CreateDirectory(folder);
            // A link that has just come here counts as an existing folder.
            CheckPlace(folder);
        }
        foreach ((string path, byte[] content) in plan.Files)
        {
            cancellationToken.ThrowIfCancellationRequested();
            WriteFile(path, content);
        }
    }

    private void WriteFile(string path, byte[] content)
    {
        CheckWay(path);
        CheckPlace(path);
        // The system refuses to make a file where one is, in the same step in which it makes it.
        using FileStream file = new(path, FileMode.CreateNew, FileAccess.Write, FileShare.Read, bufferSize: 0);
        // If a link came between the look and the making, the file is empty and stays so.
        CheckWay(path);
        CheckPlace(path);
        file.Write(content);
    }

    private void CheckWay(string path)
    {
        if (!CreationPlan.IsInside(plan.ProjectFolder, path))
        {
            return;
        }
        foreach (string folder in CreationPlan.FoldersOnTheWay(plan.ProjectFolder, path))
        {
            CheckPlace(folder);
        }
    }

    private static void CheckPlace(string path)
    {
        if (CreationPlan.IsLink(path))
        {
            throw new IOException($"A link has come in the way while the project was created: {path}");
        }
    }
}
