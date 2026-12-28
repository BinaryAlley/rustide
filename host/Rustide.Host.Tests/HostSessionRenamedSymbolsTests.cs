using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for what <see cref="HostSession"/> renames in one document: which symbols, at which places, and which not (RENAME-002, RENAME-003,
/// RENAME-008, RENAME-009, RENAME-014, RENAME-027, RENAME-029 and RENAME-031). In the code of a test, <c>$</c> stands for the position asked
/// about, and the marks of <see cref="MarkedRename"/> for the places.
/// </summary>
public sealed class HostSessionRenamedSymbolsTests(RenameSolution solution) : IClassFixture<RenameSolution>, IAsyncLifetime
{
    private const string NoName = """{"kind":"notRenamable","reason":"noName","name":null}""";

    private const string Overloads = "class Sum\n{\n    void «A$dd»(int a) { }\n    void Add(string a) { }\n    void Run() { «Add»(1); Add(\"\"); }\n}\n";
    private const string AllOverloads = "class Sum\n{\n    void «A$dd»(int a) { }\n    void «Add»(string a) { }\n    void Run() { «Add»(1); «Add»(\"\"); }\n}\n";
    private const string NameOfOverloads = "class Sum\n{\n    void «Add»(int a) { }\n    void «Add»(string a) { }\n    string Name => nameof(«A$dd»);\n}\n";

    private const string Marks =
        "/// <summary>«c|Basket» <see cref=\"«Basket»\"/></summary>\nclass «Bas$ket»\n{\n"
        + "    /* «c|Basket» */\n    const string Kind = \"a «s|Basket», basket\"; const string Path = @\"«s|Basket»\\Baskets\";\n}\n// a «c|Basket» and «c|Basket», basket, Baskets\n";

    public ValueTask InitializeAsync() => new(solution.CloseAllAsync());

    public ValueTask DisposeAsync() => ValueTask.CompletedTask;

    /// <summary>
    /// Covers RENAME-002, RENAME-027, RENAME-029 and RENAME-031: every kind of symbol that is declared in source, from a declaration and from
    /// a use, with as many edits as places.
    /// </summary>
    [Theory]
    [InlineData("a local variable", "class A { int M() { int «co$unt» = 1; return «count» + 1; } }")]
    [InlineData("a parameter, also where it is named", "class A { static int M(int «count») => «co$unt»; int N() => M(«count»: 1); }")]
    [InlineData("a variable of a query", "using System.Linq; class A { object M(int[] n) => from «ea$ch» in n where «each» > 1 select «each»; }")]
    [InlineData("a method", "class A { void «Run»() { } void Go() { «Ru$n»(); this.«Run»(); System.Action a = «Run»; } }")]
    [InlineData("a property, also in an initializer", "class A { public int «Si$ze» { get; set; } static A M() => new A { «Size» = 2 }; }")]
    [InlineData("a field", "class A { int «si$ze»; int M() => «size» + this.«size»; }")]
    [InlineData("an event", "class A { event System.Action «Do$ne»; void M() { «Done» += M; «Done»?.Invoke(); } }")]
    [InlineData("a constant", "class A { const int «Lim$it» = 1; int M(int a = «Limit») => A.«Limit»; }")]
    [InlineData("a member of an enumeration", "enum Shade { «Li$ght», Dark } class A { Shade M() => Shade.«Light»; }")]
    [InlineData("a type parameter", "class A<«TFr$uit»> { «TFruit» M(«TFruit» a) => a; }")]
    [InlineData("a local function", "class A { int M() { return «He$lp»(); int «Help»() => 1; } }")]
    [InlineData("a label", "class A { void M() { goto «e$nd»; «end»: return; } }")]
    [InlineData("an alias", "using «Ba$g» = System.String; class A { «Bag» b; }")]
    [InlineData("an interface", "interface «IB$in» { } class A : «IBin» { «IBin» b; }")]
    [InlineData("a struct", "struct «Sp$ot» { } class A { «Spot» s; }")]
    [InlineData("an enumeration", "enum «Sha$de» { Light } class A { «Shade» s = «Shade».Light; }")]
    [InlineData("a record", "record «App$le»; class A { «Apple» M(«Apple» a) => a with { }; }")]
    [InlineData("a parameter of a record and its property", "record Apple(int «Wei$ght») { int Twice => «Weight» * 2; static int M(Apple a) => a.«Weight» + new Apple(«Weight»: 1).«Weight»; }")]
    [InlineData("a delegate", "delegate void «Not$ify»(); class A { «Notify» n; }")]
    [InlineData("a class with its constructors and finalizer", "class «Bas$ket» { public «Basket»() { } static «Basket»() { } ~«Basket»() { } object M() => new «Basket»(); }")]
    [InlineData("a constructor", "class «Basket» { public «Bas$ket»() { } object M() => new «Basket»(); }")]
    [InlineData("where it is made", "class «Basket» { public «Basket»() { } object M() => new «Bas$ket»(); }")]
    [InlineData("a class that is partial", "partial class «Bas$ket» { } partial class «Basket» { «Basket»[] a; global::«Basket» b; }")]
    [InlineData("a part of a namespace", "namespace Orchard.«Ap$p» { class X { } } namespace U { using Orchard.«App»; class Y { Orchard.«App».X x; } }")]
    [InlineData("the first part of a namespace", "namespace «Orc$hard».App { class X { } } namespace U { using «Orchard».App; class Y { «Orchard».App.X x; } }")]
    [InlineData("members that belong together", "interface I { void «Dr$aw»(); } class A : I { public virtual void «Draw»() { } } class B : A { public override void «Draw»() => base.«Draw»(); } class C { void Draw() { } }")]
    [InlineData("members that belong together, from an override", "interface I { void «Draw»(); } class A : I { public virtual void «Draw»() { } } class B : A { public override void «Dr$aw»() => base.«Draw»(); }")]
    [InlineData("a name that a comment refers to", "/// <summary>Basket <see cref=\"«Basket»\"/></summary>\nclass «Bas$ket» { } // Basket")]
    [InlineData("a class whose variables say var", "class «She$lf» { } class A { void M() { var s = new «Shelf»(); } }")]
    [InlineData("in code with errors", "class «Bas$ket» { Missing gone; «Basket» M( { }")]
    [InlineData("the caret before the name", "class A { int «$count»; int M() => «count»; }")]
    [InlineData("the caret behind the name", "class A { int «count»; int M() => «count$»; }")]
    [InlineData("behind characters of two units", "class A { string s = \"𝄞𝄞\"; int «co$unt»; int M() => «count»; }")]
    public async Task RunAsync_WhenASymbolIsDeclaredInSource_ShouldRenameAllItsPlaces(string testCase, string marked)
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse(marked);
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode found = await solution.AskForPlacesAsync(solution.UsePath, version, code.Position);
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "Zucchini");

        // Assert
        (string path, JsonNode places) = Assert.Single(RenameSolution.FoundFilesOf(found));
        (string editedPath, JsonNode edits) = Assert.Single(RenameSolution.RenamedFilesOf(renamed));
        Assert.Equal(solution.UsePath, path);
        Assert.Equal(solution.UsePath, editedPath);
        RenameSolution.AssertIsOpen(places, version);
        RenameSolution.AssertIsOpen(edits, version);
        RenameSolution.AssertRenames(testCase, code, places, edits, code.WithName("Zucchini"));
        AssertAsked(testCase, code, code.TextOf(code.Asked), found);
        Assert.Empty(RenameSolution.ConflictsOf(renamed));
        Assert.False(renamed["hasMoreConflicts"]!.GetValue<bool>());
    }

    /// <summary>Covers RENAME-003, RENAME-027, RENAME-029 and RENAME-031: where there is no name to rename, both requests say so.</summary>
    [Theory]
    [InlineData("an empty text", "$")]
    [InlineData("a keyword", "cla$ss A { }")]
    [InlineData("a keyword that names a type", "class A { in$t a; }")]
    [InlineData("var", "class Shelf { } class A { void M() { v$ar s = new Shelf(); } }")]
    [InlineData("white space", "class A  $  { }")]
    [InlineData("a number", "class A { int a = 12$34; }")]
    [InlineData("a comment", "class A { } // about $A here")]
    [InlineData("a string", "class A { string a = \"about A$ here\"; }")]
    [InlineData("a name that means nothing known", "class A { Mis$sing gone; }")]
    [InlineData("an element of a tuple", "class A { int M() { (int Si$ze, int Other) t = (1, 2); return t.Size; } }")]
    [InlineData("a use of an element of a tuple", "class A { int M() { (int Size, int Other) t = (1, 2); return t.Si$ze; } }")]
    [InlineData("an operator", "class A { public static A operator $+(A a, A b) => a; }")]
    [InlineData("an indexer", "class A { int th$is[int a] => a; }")]
    [InlineData("an external alias", "extern alias Ba$g; class A { }")]
    [InlineData("the value of a setter", "class A { int a; int P { set { a = val$ue; } } }")]
    [InlineData("a discard", "class A { void M(object a) { $_ = a; } }")]
    [InlineData("code that is left out", "#if NEVER\nclass Hid$den { }\n#endif\n")]
    public async Task RunAsync_WhenThereIsNoNameToRename_ShouldSaySo(string testCase, string marked)
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse(marked);
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode places = await solution.AskForPlacesAsync(solution.UsePath, version, code.Position);
        JsonNode edits = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "Zucchini");

        // Assert
        Assert.True(places.ToJsonString() == NoName, $"{testCase}: {places.ToJsonString()}");
        Assert.True(edits.ToJsonString() == NoName, $"{testCase}: {edits.ToJsonString()}");
    }

    /// <summary>Covers RENAME-002, RENAME-003 and RENAME-031: a symbol of a library, and a member that belongs together with one, keep their names.</summary>
    [Theory]
    [InlineData("a method", "class A { string a = \"\".Tr$im(); }", "Trim")]
    [InlineData("a type", "class A { System.Collections.Generic.Li$st<int> a; }", "List")]
    [InlineData("a namespace", "using Sys$tem; class A { }", "System")]
    [InlineData("an override", "class A { public override string ToS$tring() => \"\"; }", "ToString")]
    [InlineData("a call of an override", "class A { public override string ToString() => \"\"; string M() => this.ToS$tring(); }", "ToString")]
    [InlineData("an implementation", "class A : System.IDisposable { public void Disp$ose() { } }", "Dispose")]
    [InlineData("a member that has one below it", "interface I { void Dis$pose(); } class A : System.IDisposable, I { public void Dispose() { } }", "Dispose")]
    public async Task RunAsync_WhenTheSymbolComesFromALibrary_ShouldNameIt(string testCase, string marked, string name)
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse(marked);
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode places = await solution.AskForPlacesAsync(solution.UsePath, version, code.Position);
        JsonNode edits = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "Zucchini");

        // Assert
        string expected = "{\"kind\":\"notRenamable\",\"reason\":\"library\",\"name\":\"" + name + "\"}";
        Assert.True(places.ToJsonString() == expected, $"{testCase}: {places.ToJsonString()}");
        Assert.True(edits.ToJsonString() == expected, $"{testCase}: {edits.ToJsonString()}");
    }

    /// <summary>Covers RENAME-008, RENAME-009 and RENAME-027: the other methods of the name, only when they are asked for or cannot be left out.</summary>
    [Theory]
    [InlineData("a method alone", "class Sum { void «A$dd»(int a) { «Add»(1); } }", false, "none")]
    [InlineData("a method alone, with the box on", "class Sum { void «A$dd»(int a) { «Add»(1); } }", true, "none")]
    [InlineData("a method of the same name in another type", "class Sum { void «A$dd»(int a) { } } class Other { void Add(string a) { } }", true, "none")]
    [InlineData("a property", "class Sum { int «Tot$al» => 1; }", true, "none")]
    [InlineData("overloads that are left out", Overloads, false, "optional")]
    [InlineData("overloads that are included", AllOverloads, true, "optional")]
    [InlineData("a name that stands for all of them", NameOfOverloads, false, "always")]
    [InlineData("a name that stands for all of them, with the box on", NameOfOverloads, true, "always")]
    public async Task RunAsync_WhenAMethodHasOverloads_ShouldRenameThemAsAsked(string testCase, string marked, bool overloads, string expected)
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse(marked);
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode found = await solution.AskForPlacesAsync(solution.UsePath, version, code.Position, overloads: overloads);
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "Zucchini", overloads: overloads);

        // Assert
        RenameSolution.AssertRenames(
            testCase,
            code,
            Assert.Single(RenameSolution.FoundFilesOf(found)).Value,
            Assert.Single(RenameSolution.RenamedFilesOf(renamed)).Value,
            code.WithName("Zucchini"));
        Assert.True(found["overloads"]?.GetValue<string>() == expected, $"{testCase}: {found["overloads"]}");
    }

    /// <summary>Covers RENAME-008 and RENAME-027: whole words of the same letters in comments and strings, only when they are asked for, each a place of its own.</summary>
    [Theory]
    [InlineData(false, false)]
    [InlineData(true, false)]
    [InlineData(false, true)]
    [InlineData(true, true)]
    public async Task RunAsync_WhenCommentsAndStringsHaveTheName_ShouldRenameThemAsAsked(bool comments, bool strings)
    {
        // Arrange
        string[] kinds = [.. new[] { "code", comments ? "comment" : "", strings ? "string" : "" }.Where(kind => kind.Length > 0)];
        MarkedRename code = MarkedRename.Parse(Marks).Only(kinds);
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode found = await solution.AskForPlacesAsync(solution.UsePath, version, code.Position, comments: comments, strings: strings);
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, "Zucchini", comments: comments, strings: strings);

        // Assert
        RenameSolution.AssertRenames(
            string.Join(", ", kinds),
            code,
            Assert.Single(RenameSolution.FoundFilesOf(found)).Value,
            Assert.Single(RenameSolution.RenamedFilesOf(renamed)).Value,
            code.WithName("Zucchini"));
    }

    /// <summary>Covers RENAME-008, RENAME-021 and RENAME-027: whether a type has the name of the file asked about, which is <c>Use.cs</c>.</summary>
    [Theory]
    [InlineData("a type of that name", "class U$se { }", "same")]
    [InlineData("its constructor", "class Use { public U$se() { } }", "same")]
    [InlineData("a type beside others", "class Other2 { } class U$se { }", "same")]
    [InlineData("a type of another name", "class Bas$ket { }", "different")]
    [InlineData("a delegate", "delegate void Not$ify();", "different")]
    [InlineData("a type that another file declares", "class A { Models.Bas$ket a; }", "different")]
    [InlineData("a method of that name", "class A { void U$se() { } }", null)]
    [InlineData("a type parameter of that name", "class A<U$se> { }", null)]
    [InlineData("an alias of that name", "using U$se = System.String; class A { }", null)]
    [InlineData("a namespace of that name", "namespace U$se { class A { } }", null)]
    public async Task RunAsync_WhenPlacesAreFound_ShouldCompareATypeWithItsFile(string testCase, string marked, string? expected)
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse(marked);
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode found = await solution.AskForPlacesAsync(solution.UsePath, version, code.Position);

        // Assert
        RenameSolution.FoundFilesOf(found);
        Assert.True(found["typeFile"]?.GetValue<string>() == expected, $"{testCase}: {found["typeFile"]}");
    }

    /// <summary>Covers RENAME-014, RENAME-027 and RENAME-029: names with the sign that makes a keyword a name, and the two forms of an attribute's name.</summary>
    [Theory]
    [InlineData("to a keyword", "class A { void M(int «co$unt») { «count»++; } }", "count", "class", "class A { void M(int @class) { @class++; } }")]
    [InlineData("from a keyword", "class A { void M(int «@cl$ass») { «@class»++; } }", "class", "count", "class A { void M(int count) { count++; } }")]
    [InlineData("from a keyword, asked at its sign", "class A { void M(int «$@class») { «@class»++; } }", "class", "int", "class A { void M(int @int) { @int++; } }")]
    [InlineData(
        "an attribute",
        "[«Mark»] class A { [«MarkAttribute»] void M() { } }\nclass «Mark$Attribute» : System.Attribute { }",
        "MarkAttribute",
        "NoteAttribute",
        "[Note] class A { [NoteAttribute] void M() { } }\nclass NoteAttribute : System.Attribute { }")]
    [InlineData(
        "an attribute at its short form",
        "[«Ma$rk»] class A { [«MarkAttribute»] void M() { } }\nclass «MarkAttribute» : System.Attribute { }",
        "MarkAttribute",
        "NoteAttribute",
        "[Note] class A { [NoteAttribute] void M() { } }\nclass NoteAttribute : System.Attribute { }")]
    [InlineData(
        "an attribute to a name without the ending",
        "[«Mark»] class A { [«MarkAttribute»] void M() { } }\nclass «Mark$Attribute» : System.Attribute { }",
        "MarkAttribute",
        "Note",
        "[Note] class A { [Note] void M() { } }\nclass Note : System.Attribute { }")]
    public async Task RunAsync_WhenANameIsWrittenInAnotherWay_ShouldTellTheEditsComplete(string testCase, string marked, string name, string newName, string expected)
    {
        // Arrange
        MarkedRename code = MarkedRename.Parse(marked);
        ulong version = await solution.OpenAsync(solution.UsePath, code.Text);

        // Act
        JsonNode found = await solution.AskForPlacesAsync(solution.UsePath, version, code.Position);
        JsonNode renamed = await solution.AskForEditsAsync(solution.UsePath, version, code.Position, newName);

        // Assert
        RenameSolution.AssertRenames(
            testCase,
            code,
            Assert.Single(RenameSolution.FoundFilesOf(found)).Value,
            Assert.Single(RenameSolution.RenamedFilesOf(renamed)).Value,
            expected);
        AssertAsked(testCase, code, name, found);
        Assert.Empty(RenameSolution.ConflictsOf(renamed));
    }

    // Checks the name, and that it is told where it stands at the position asked about.
    private static void AssertAsked(string testCase, MarkedRename code, string name, JsonNode found)
    {
        Assert.True(found["name"]?.GetValue<string>() == name, $"{testCase}: the name is {found["name"]}");
        RenamedPlace asked = new(found["start"]!.GetValue<uint>(), found["end"]!.GetValue<uint>(), "code");
        Assert.True(asked == code.Asked, $"{testCase}: the place asked about is {code.Describe([asked])}");
    }
}
