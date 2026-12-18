namespace Rustide.Host.Building;

/// <summary>
/// The order in which the projects of a build may start, given which ones each of them needs. Projects are numbered from 0.
/// The work grows with the number of projects and of needs, not with their product.
/// <para>
/// Projects that need each other in a circle cannot wait for each other. They are tried all the same, one after the other,
/// so that MSBuild says what is wrong.
/// </para>
/// </summary>
internal sealed class BuildOrder
{
    private readonly List<int>[] _neededBy;
    private readonly int[] _circles;
    private readonly int[] _nextInCircle;
    private readonly int[] _awaitedCounts;
    private readonly bool[] _hasStarted;
    private readonly Queue<int> _ready = new();

    /// <summary>Works out the order.</summary>
    /// <param name="needs">For each project the projects it needs, each once.</param>
    public BuildOrder(IReadOnlyList<IReadOnlyCollection<int>> needs)
    {
        int count = needs.Count;
        _neededBy = new List<int>[count];
        _awaitedCounts = new int[count];
        _hasStarted = new bool[count];
        _nextInCircle = new int[count];
        Array.Fill(_nextInCircle, -1);
        IsInCircle = new bool[count];
        _circles = FindCircles(needs);

        for (int project = 0; project < count; project++)
        {
            _neededBy[project] = [];
        }
        Dictionary<int, int> lastOfCircle = [];
        for (int project = 0; project < count; project++)
        {
            foreach (int needed in needs[project])
            {
                _neededBy[needed].Add(project);
                if (_circles[needed] == _circles[project])
                {
                    IsInCircle[project] = true;
                }
                else
                {
                    _awaitedCounts[project]++;
                }
            }
            if (lastOfCircle.TryGetValue(_circles[project], out int previous))
            {
                _nextInCircle[previous] = project;
                _awaitedCounts[project]++;
            }
            lastOfCircle[_circles[project]] = project;
        }
        for (int project = 0; project < count; project++)
        {
            if (_awaitedCounts[project] == 0)
            {
                _ready.Enqueue(project);
            }
        }
    }

    /// <summary>For each project, whether it needs itself, through others or directly.</summary>
    public bool[] IsInCircle { get; }

    /// <summary>Takes a project that may start now.</summary>
    /// <param name="project">The project.</param>
    /// <returns>Whether there is one. There may be one later, once a project that runs has ended.</returns>
    public bool TryStart(out int project)
    {
        while (_ready.TryDequeue(out project))
        {
            if (!_hasStarted[project])
            {
                _hasStarted[project] = true;
                return true;
            }
        }
        return false;
    }

    /// <summary>Takes note that a project was built, so that those that waited for it may start.</summary>
    /// <param name="project">The project.</param>
    public void Succeed(int project)
    {
        foreach (int dependent in _neededBy[project])
        {
            if (_circles[dependent] != _circles[project])
            {
                StopWaiting(dependent);
            }
        }
        ContinueCircle(project);
    }

    /// <summary>Takes note that a project failed, so that those that need it, directly or through others, never start.</summary>
    /// <param name="project">The project.</param>
    /// <returns>The projects that can no longer start.</returns>
    public IReadOnlyList<int> Fail(int project)
    {
        List<int> skipped = [];
        Skip(_neededBy[project].Where(dependent => _circles[dependent] != _circles[project]));
        for (int index = 0; index < skipped.Count; index++)
        {
            Skip(_neededBy[skipped[index]]);
        }
        ContinueCircle(project);
        return skipped;

        void Skip(IEnumerable<int> dependents)
        {
            foreach (int dependent in dependents.Where(dependent => !_hasStarted[dependent]))
            {
                _hasStarted[dependent] = true;
                skipped.Add(dependent);
            }
        }
    }

    /// <summary>Returns, for each project, whether it needs one of <paramref name="projects"/>, directly or through others, or is one of them.</summary>
    /// <param name="projects">For each project, whether it is one of those asked about.</param>
    /// <returns>The answer for each project.</returns>
    public bool[] WithDependents(IReadOnlyList<bool> projects)
    {
        bool[] reached = [.. projects];
        Queue<int> following = new(Enumerable.Range(0, reached.Length).Where(project => reached[project]));
        while (following.TryDequeue(out int project))
        {
            foreach (int dependent in _neededBy[project].Where(dependent => !reached[dependent]))
            {
                reached[dependent] = true;
                following.Enqueue(dependent);
            }
        }
        return reached;
    }

    private void ContinueCircle(int project)
    {
        if (_nextInCircle[project] >= 0)
        {
            StopWaiting(_nextInCircle[project]);
        }
    }

    private void StopWaiting(int project)
    {
        _awaitedCounts[project]--;
        if (_awaitedCounts[project] == 0)
        {
            _ready.Enqueue(project);
        }
    }

    /// <summary>
    /// Gives two projects the same number exactly when each needs the other: Tarjan's algorithm for strongly connected
    /// components, with a stack of its own, since a long chain of projects would be too deep for recursion.
    /// </summary>
    private static int[] FindCircles(IReadOnlyList<IReadOnlyCollection<int>> needs)
    {
        const int Unassigned = -1;
        int[] circles = new int[needs.Count];
        int[] visitOrder = new int[needs.Count];
        int[] earliestReached = new int[needs.Count];
        Array.Fill(circles, Unassigned);
        Array.Fill(visitOrder, Unassigned);
        Stack<int> unassigned = new();
        Stack<(int Project, IEnumerator<int> Needs)> path = new();
        int visitedCount = 0;
        int circleCount = 0;

        for (int start = 0; start < needs.Count; start++)
        {
            if (visitOrder[start] == Unassigned)
            {
                Visit(start);
            }
            while (path.TryPeek(out (int Project, IEnumerator<int> Needs) current))
            {
                int project = current.Project;
                if (current.Needs.MoveNext())
                {
                    int needed = current.Needs.Current;
                    if (visitOrder[needed] == Unassigned)
                    {
                        Visit(needed);
                    }
                    else if (circles[needed] == Unassigned)
                    {
                        earliestReached[project] = Math.Min(earliestReached[project], visitOrder[needed]);
                    }
                    continue;
                }
                path.Pop();
                if (path.TryPeek(out (int Project, IEnumerator<int> Needs) parent))
                {
                    earliestReached[parent.Project] = Math.Min(earliestReached[parent.Project], earliestReached[project]);
                }
                if (earliestReached[project] == visitOrder[project])
                {
                    int member;
                    do
                    {
                        member = unassigned.Pop();
                        circles[member] = circleCount;
                    }
                    while (member != project);
                    circleCount++;
                }
            }
        }
        return circles;

        void Visit(int project)
        {
            visitOrder[project] = visitedCount;
            earliestReached[project] = visitedCount;
            visitedCount++;
            unassigned.Push(project);
            path.Push((project, needs[project].GetEnumerator()));
        }
    }
}
