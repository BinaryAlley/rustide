using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The answer to a request to read an expression. Making one fails when the answer does not have the fields and the order of the protocol, or when its
/// plan breaks a rule that holds for every plan (EXPREAD-011 to EXPREAD-013). White space is taken out of the texts of a plan, since it means nothing.
/// </summary>
internal sealed class ReadExpression
{
    private const string BetweenFragments = "¦";

    private static readonly string[] Symbols = ["variable", "property", "field", "method", "type", "calculation"];

    private readonly JsonNode _outcome;
    private readonly string _expression;
    private readonly List<(JsonNode Step, string Kind)> _steps = [];

    /// <summary>Reads the <c>outcome</c> of an answer.</summary>
    public ReadExpression(string expression, JsonNode outcome)
    {
        _expression = expression;
        _outcome = outcome;
        Kind = outcome["kind"]?.GetValue<string>() ?? "";
        string[]? fields = Kind switch
        {
            "readable" => ["kind", "symbol", "type", "hasEffects", "canBeSet", "plan"],
            "notEvaluable" => ["kind", "symbol", "type", "hasEffects", "canBeSet", "construct"],
            "wrong" => ["kind", "message", "code", "start", "end", "isInValue"],
            "unknownPlace" or "cancelled" => ["kind"],
            "failed" => ["kind", "message"],
            _ => null,
        };
        Assert.True(fields is not null, $"the outcome is of no kind of the protocol: {this}");
        Assert.Equal(fields, outcome.AsObject().Select(property => property.Key));
        if (Kind is "readable" or "notEvaluable")
        {
            Assert.Contains(Symbol, Symbols);
        }
        if (Kind == "readable")
        {
            AddSteps(outcome["plan"], 1);
            Assert.True(_steps.Count <= 500, $"the plan has {_steps.Count} steps");
        }
    }

    /// <summary>How the request ended.</summary>
    public string Kind { get; }

    /// <summary>What the outermost operation is.</summary>
    public string? Symbol => _outcome["symbol"]?.GetValue<string>();

    /// <summary>The type of the expression.</summary>
    public string? Type => _outcome["type"]?.GetValue<string>();

    /// <summary>Whether evaluating the expression counts as having effects.</summary>
    public bool? HasEffects => _outcome["hasEffects"]?.GetValue<bool>();

    /// <summary>Whether the expression can be set.</summary>
    public bool? CanBeSet => _outcome["canBeSet"]?.GetValue<bool>();

    /// <summary>What cannot be done.</summary>
    public string? Construct => _outcome["construct"]?.GetValue<string>();

    /// <summary>The number of the compiler's error.</summary>
    public string? Code => _outcome["code"]?.GetValue<string>();

    /// <summary>The message of the compiler's error, or of a failure.</summary>
    public string? Message => _outcome["message"]?.GetValue<string>();

    /// <summary>Where the compiler's error is.</summary>
    public (uint? Start, uint? End) Place => (_outcome["start"]?.GetValue<uint>(), _outcome["end"]?.GetValue<uint>());

    /// <summary>Whether the compiler's error is in the value.</summary>
    public bool? IsInValue => _outcome["isInValue"]?.GetValue<bool>();

    /// <summary>The root of the plan, failing when there is none.</summary>
    public JsonNode Plan
    {
        get
        {
            AssertIs("readable");
            return _outcome["plan"]!;
        }
    }

    /// <summary>The kinds of all steps of the plan, a step before those in it.</summary>
    public IReadOnlyList<string> StepKinds => [.. _steps.Select(step => step.Kind)];

    /// <summary>Whether the value can rightly be an exception, for each question of the plan.</summary>
    public IReadOnlyList<bool> MayBeException => [.. _steps.Where(step => step.Kind == "ask").Select(step => step.Step["mayBeException"]!.GetValue<bool>())];

    /// <summary>All texts that the debugger gets, those of targets included, one on each line. <c>…</c> stands for the result of a step.</summary>
    public string Texts => string.Join('\n', _steps.Select(step => step.Kind switch
    {
        "ask" => string.Concat(step.Step["parts"]!.AsArray().Select(part => part!["text"] is { } text ? WithoutSpaces(text.GetValue<string>()) : "…")),
        "set" => WithoutSpaces(step.Step["target"]!.GetValue<string>()),
        _ => "",
    }).Where(text => text.Length > 0));

    /// <summary>The values of all constants of the plan, one on each line.</summary>
    public string Constants => string.Join('\n', _steps.Where(step => step.Kind == "constant").Select(step => step.Step["value"]!.GetValue<string>()));

    /// <summary>Takes the white space out of <paramref name="text"/>.</summary>
    public static string WithoutSpaces(string text) => string.Concat(text.Where(character => !char.IsWhiteSpace(character)));

    /// <summary>Fails unless the request ended as <paramref name="kind"/>.</summary>
    public void AssertIs(string kind) => Assert.True(Kind == kind, $"{this} is not {kind}");

    /// <summary>Fails unless the debugger cannot do the expression because of <paramref name="construct"/>.</summary>
    public void AssertCannotDo(string construct)
    {
        AssertIs("notEvaluable");
        Assert.True(Construct == construct, $"{this} does not name {construct}");
    }

    /// <summary>
    /// Fails unless the texts for the debugger hold each fragment of <paramref name="held"/> and none of <paramref name="lacking"/>. The fragments of
    /// each are separated by <c>¦</c>.
    /// </summary>
    public void AssertAsks(string held, string lacking = "")
    {
        AssertIs("readable");
        string texts = Texts;
        foreach (string fragment in FragmentsOf(held))
        {
            Assert.True(texts.Contains(fragment, StringComparison.Ordinal), $"{this} does not ask for {fragment}");
        }
        foreach (string fragment in FragmentsOf(lacking))
        {
            Assert.False(texts.Contains(fragment, StringComparison.Ordinal), $"{this} asks for {fragment}");
        }
    }

    /// <summary>Returns the parts of a list of fragments, without white space.</summary>
    public static IEnumerable<string> FragmentsOf(string fragments) => fragments.Split(BetweenFragments).Select(WithoutSpaces).Where(fragment => fragment.Length > 0);

    public override string ToString() => $"`{(_expression.Length > 200 ? _expression[..200] : _expression)}` was read as {_outcome.ToJsonString(new() { MaxDepth = 1_000 })}";

    // Adds a step and those in it, checking what holds for every plan.
    private void AddSteps(JsonNode? step, int depth)
    {
        Assert.NotNull(step);
        Assert.True(depth <= 100, "the plan is more than 100 steps deep");
        string kind = step["kind"]?.GetValue<string>() ?? "";
        _steps.Add((step, kind));
        string[]? fields = kind switch
        {
            "ask" => ["kind", "parts", "mayBeException"],
            "constant" => ["kind", "value", "type"],
            "isNull" or "length" => ["kind", "step"],
            "choose" => ["kind", "condition", "whenTrue", "whenFalse"],
            "set" => ["kind", "target", "value"],
            _ => null,
        };
        Assert.True(fields is not null, $"a step is of no kind of the protocol: {step.ToJsonString()}");
        Assert.Equal(fields, step.AsObject().Select(property => property.Key));
        Assert.True(kind != "set" || depth == 1, $"something is set below the root: {this}");
        switch (kind)
        {
            case "ask":
                JsonArray parts = step["parts"]!.AsArray();
                Assert.NotEmpty(parts);
                foreach (JsonNode? part in parts)
                {
                    string field = Assert.Single(part!.AsObject()).Key;
                    Assert.Contains(field, new[] { "text", "step" });
                    if (field == "step")
                    {
                        AddSteps(part["step"], depth + 1);
                    }
                }
                break;
            case "isNull" or "length":
                AddSteps(step["step"], depth + 1);
                break;
            case "choose":
                AddSteps(step["condition"], depth + 1);
                AddSteps(step["whenTrue"], depth + 1);
                AddSteps(step["whenFalse"], depth + 1);
                break;
            case "set":
                AddSteps(step["value"], depth + 1);
                break;
        }
    }
}
