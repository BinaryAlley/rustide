using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A <see cref="LanguageWorkspace"/> with <see cref="SampleSolution"/> loaded, shared by the tests of one class because
/// restoring and loading a solution takes seconds. The tests open their text as <see cref="DocumentPath"/>, a document
/// of the <c>App</c> project, so the framework and the <c>Models</c> project are referenced. Each opening gets a new
/// version, so one test never answers with another test's text.
/// </summary>
public sealed class CompletionSolution : IAsyncLifetime
{
    private readonly SampleSolution _solution = new();
    private ulong _lastVersion;

    internal LanguageWorkspace Workspace { get; } = new();

    /// <summary>The path of the document the tests open: <c>App/Use.cs</c>.</summary>
    internal string DocumentPath => _solution.UseDocumentPath;

    /// <summary>
    /// The path of <c>Models/Shelf.cs</c>, a document of another project that references the same framework. A text opened
    /// there must declare <c>Models.Shelf</c>, which other tests use.
    /// </summary>
    internal string OtherDocumentPath => _solution.PathOf("Models/Shelf.cs");

    public async ValueTask InitializeAsync()
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.SolutionFolder, out string? failure), failure);
        EvaluationCompletion completion = await Workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken);
        Assert.IsType<EvaluationCompletion.Completed>(completion);
    }

    public ValueTask DisposeAsync()
    {
        Workspace.Dispose();
        _solution.Dispose();
        return ValueTask.CompletedTask;
    }

    /// <summary>Opens <paramref name="marked"/>, without its caret mark, as the document's text at a new version.</summary>
    /// <param name="marked">The text, with <see cref="CompletionCode.Caret"/> exactly once.</param>
    /// <returns>The version, the text and the caret's position in it.</returns>
    internal OpenedText Open(string marked)
    {
        (string text, uint position) = CompletionCode.WithoutCaret(marked);
        ulong version = Interlocked.Increment(ref _lastVersion);
        Workspace.OpenDocument(DocumentPath, version, text);
        return new OpenedText(version, text, position);
    }

    /// <summary>Applies <paramref name="changes"/> to the document, making a new version.</summary>
    /// <param name="changes">The changes, in the offsets of the current text.</param>
    /// <returns>The new version.</returns>
    internal ulong Change(params DocumentChange[] changes)
    {
        ulong version = Interlocked.Increment(ref _lastVersion);
        Assert.True(Workspace.ChangeDocument(DocumentPath, version, changes), "the change does not fit the document");
        return version;
    }

    /// <summary>
    /// Turns the document's text into <paramref name="later"/> with one change, which covers all that differs, making a new
    /// version. Does nothing when the texts are the same.
    /// </summary>
    /// <param name="current">The document's current text.</param>
    /// <param name="later">The text it gets.</param>
    internal void ChangeTo(string current, string later)
    {
        if (current == later)
        {
            return;
        }
        int shorter = Math.Min(current.Length, later.Length);
        int start = 0;
        while (start < shorter && current[start] == later[start])
        {
            start++;
        }
        int same = 0;
        while (same < shorter - start && current[^(same + 1)] == later[^(same + 1)])
        {
            same++;
        }
        Change(new DocumentChange((uint)start, (uint)(current.Length - same), later[start..^same]));
    }
}

/// <summary>A text the tests opened.</summary>
/// <param name="Version">Its version.</param>
/// <param name="Text">The text, without the caret mark.</param>
/// <param name="Position">Where the caret mark was, in UTF-16 code units.</param>
internal sealed record OpenedText(ulong Version, string Text, uint Position);
