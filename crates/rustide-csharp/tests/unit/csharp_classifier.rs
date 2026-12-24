//! Unit tests for [`CSharpClassifier`].

use std::{iter, ops::Range};

use rustide_syntax::{Classification, ClassificationUpdate, Classifier};
use rustide_text::{ByteOffset, TextBuffer, TextChange, TextEdit, TextSnapshot, TextVersion};

use crate::CSharpClassifier;

/// Declarations with the keywords of SYNTAX-010 that declare and modify.
const DECLARATION_KEYWORDS_SAMPLE: &str = "using System;
using static System.Math;
using Alias = System.Text;
namespace Orchard;

public abstract partial class Basket<T> : object where T : notnull
{
    private static readonly int count = 0;
    private const long limit = 10;
    internal event System.Action changed;
    public required string Name { get; set; }
    public decimal Price { get; init; }
    protected abstract double Weight();
    public override bool Equals(object other) => other is Basket<T> basket && basket != null;
    public static implicit operator float(Basket<T> basket) => 1.5f;
    unsafe void Fill(ref char letter, out int total, in short size, params byte[] rest) { total = sizeof(int); }
    async void Wait() { }
    void Constrain<TItem>() where TItem : unmanaged { }
}
sealed class Lid { }
file struct Spot { }
record Pair(int First);
interface IShape { }
enum Shade { Light }
delegate void Notify();
";

/// Expressions and members with the keywords of SYNTAX-010 that are not declaration keywords.
const EXPRESSION_KEYWORDS_SAMPLE: &str = "class Tools
{
    Tools() : this(1) { }
    Tools(int seed) : base() { }
    object Make(object item, Pair pair)
    {
        Tools made = new Tools();
        bool flag = true || false;
        int zero = default;
        int other = default(int);
        System.Type kind = typeof(Tools);
        string text = item as string;
        bool middle = zero is > 1 and < 5 or 9;
        bool missing = item is not null;
        int sum = checked(zero + 1);
        int wrapped = unchecked(zero + 1);
        global::System.Console.WriteLine(base.ToString());
        return this;
    }
    unsafe void Pin(int[] values)
    {
        fixed (int* first = values) { }
        int* buffer = stackalloc int[4];
    }
}
record Pair(int First);
";

/// The contextual keywords of SYNTAX-010 where they act as keywords, and one where it does not.
const CONTEXTUAL_KEYWORDS_SAMPLE: &str = r#"class Tools
{
    int count;
    int Size { get { return count; } set { count = value; } }
    int Weight { get; init; }
    event System.Action Changed { add { } remove { } }
    [return: Mark] int Score() => 0;
    System.ReadOnlySpan<byte> Bytes => "abc"u8;
    void Constrain<TItem, TOther>() where TItem : notnull where TOther : unmanaged { }
    object Make(object item, Pair pair)
    {
        _ = item;
        Pair moved = pair with { First = 2 };
        global::System.Console.WriteLine(moved);
        int value = 2;
        return Make(value, pair);
    }
}
record Pair(int First);
"#;

/// A query expression with every query keyword of SYNTAX-010.
const QUERY_KEYWORDS_SAMPLE: &str = "class Catalog
{
    object Find(string[] items, string[] others)
    {
        return from item in items
               let size = item.Length
               where size > 1
               join other in others on item equals other
               orderby size ascending, item descending
               group item by size into sized
               select sized;
    }
}
";

/// Statements with the control keywords of SYNTAX-011, and the statements that it says are plain keywords.
const CONTROL_KEYWORDS_SAMPLE: &str = "class Flow
{
    async System.Collections.Generic.IAsyncEnumerable<int> Run(int number, object gate, int[] values)
    {
        if (number > 0) { number--; } else { number++; }
        switch (number) { case 1: break; default: break; }
        int size = number switch { 1 => 2, _ => 3 };
        for (int index = 0; index < 3; index++) { continue; }
        foreach (int item in values) { }
        while (number > 9) { }
        do { number++; } while (number < 0);
        goto done;
    done:
        try { throw new System.Exception(); } catch (System.Exception error) when (number > 0) { } finally { }
        switch (gate) { case int count when count > 1: break; }
        await System.Threading.Tasks.Task.Delay(1);
        yield return size;
        using (gate as System.IDisposable) { }
        lock (gate) { }
        checked { number++; }
    }

    int Stop() { return 0; }
}
";

/// Operators of SYNTAX-015 in their positions.
const OPERATORS_SAMPLE: &str = r#"namespace Orchard.Roots;

class Gauge
{
    int? maybe;
    unsafe int* pointer;
    ~Gauge() { }
    void Run(int left, string text, Gauge other)
    {
        int total = left;
        total += 2;
        total = left * 3 - 1 / 2 % 5;
        bool more = left > 1 && left <= 4 || left != 2 == true;
        total++;
        --total;
        total = -left;
        System.Func<int, int> twice = item => item * 2;
        int? length = text?.Length;
        string name = text ?? "none";
        global::System.Console.WriteLine(name);
        int size = other.maybe ?? 0;
        int band = left switch { 1 => 10, _ => 20 };
    }
    int Twice(int value) => value * 2;
}
"#;

/// Punctuation of SYNTAX-016 in its positions.
const PUNCTUATION_SAMPLE: &str = r#"class Crate<TItem> : Base where TItem : struct
{
    Crate(int size) : base(size) { }
    int[] items = { 1, 2 };
    void Run((int first, int second) pair)
    {
        switch (pair.first) { case 1: break; }
        Run(pair: (first: 1, second: 2));
        Crate<int> other = null;
    }
    [return: Mark] int Score() => items[0];
    string Show(int amount) => $"{amount,5:D3}";
}
"#;

/// Numeric literals of SYNTAX-020.
const NUMBERS_SAMPLE: &str = "class Numbers
{
    int hex = 0x1F;
    int binary = 0b1010_0101;
    int grouped = 1_000_000;
    double pi = 3.14;
    double small = 1.5e-3;
    long big = 10L;
    decimal money = 2.5m;
    float ratio = 0.5f;
    ulong huge = 42UL;
}
";

/// String and character literals of SYNTAX-021.
const STRINGS_SAMPLE: &str = r#"class Texts
{
    int count;
    string plain = "oak";
    string verbatim = @"C:\shelf";
    string interpolated = $"count {count} done";
    string both = $@"path {count} end";
    string raw = """
        raw text
        """;
    string rawInterpolated = $$"""{{count}} items""";
    char letter = 'x';
    System.ReadOnlySpan<byte> bytes = "utf8"u8;
}
"#;

/// Escapes of SYNTAX-022 in strings and a character literal.
const ESCAPES_SAMPLE: &str = r#"class Escapes
{
    string tab = "a\t";
    char line = '\n';
    string quote = @"say ""hi"" there";
    string braces = $"{{literal}}";
}
"#;

/// Interpolation holes of SYNTAX-023, with an alignment and a format specifier, and in a `$$` raw string.
const INTERPOLATION_SAMPLE: &str = r#"class Holes
{
    int Count(int value) => value;
    string Show(int left) => $"total {Count(left) + 1,-5:D3} shown";
    string Raw(int left) => $$"""value {{left}} end""";
}
"#;

/// Comments of SYNTAX-030.
const COMMENTS_SAMPLE: &str = "class Notes
{
    // A line comment.
    int count; /* A block comment. */
    /* A block
       over two lines. */
    int total;
}
";

/// A documentation comment with the markup of SYNTAX-031, SYNTAX-032 and SYNTAX-034.
const DOCUMENTATION_COMMENT_SAMPLE: &str = r#"class Shelf
{
    /// <summary>Adds &amp; counts <see cref="Shelf"/> items.</summary>
    /// <remarks><code lang="csharp"><![CDATA[a < b]]></code> <!-- note --></remarks>
    /// <param name="size">The size.</param>
    void Fill(int size) { }
}
"#;

/// Names of symbols in a documentation comment, SYNTAX-033.
const DOCUMENTATION_NAMES_SAMPLE: &str = r#"class Shelf<T>
{
    /// <summary><see cref="Shelf{T}"/> <see cref = 'Missing'/> <see langword="null"/></summary>
    /// <typeparam name="TItem">One item.</typeparam>
    /// <param name="size">The <paramref name="count"/> of <typeparamref name="TOther"/>.</param>
    /// <list name="plain"></list> <see cref=""/> <see cref="https://example.com/a"/>
    void Fill<TItem>(int size) { }
}
"#;

/// Uses of the native integers, SYNTAX-010.
const NATIVE_INTEGERS_SAMPLE: &str = "class Sizes
{
    nint field;
    nuint Measure(nint first)
    {
        nuint local = (nuint)first;
        return local;
    }
}
";

/// Preprocessor directives of SYNTAX-040.
const PREPROCESSOR_SAMPLE: &str = "#define TRACE
#undef VERBOSE
#region Shelves area
#nullable enable
#pragma warning disable CS0168
#warning Check this
class Shelf { }
#endregion
#if TRACE
class Traced { }
#endif
";

/// Type declarations of SYNTAX-050 to SYNTAX-057.
const TYPE_DECLARATIONS_SAMPLE: &str = "class Shelf<TItem> where TItem : notnull { }
static class Tools { }
abstract class Base { }
sealed partial class Lid { }
file class Hidden { }
class MarkAttribute : System.Attribute { }
record Pair(int First);
record class Couple(int Left);
delegate void Notify(int code);
struct Spot { }
ref struct Window { }
record struct Point(int X);
interface IShape { }
enum Shade { Light }
class Holder
{
    T Pick<T>(T item) => item;
}
";

/// Method and local function declarations of SYNTAX-060.
const METHOD_DECLARATIONS_SAMPLE: &str = r#"class Shelf
{
    void Fill() { }
    static int Count() => 0;
    public override string ToString() => "";
    async System.Threading.Tasks.Task Load() { }
    T Pick<T>(T item) => item;
    void Outer() { int Inner() => 1; }
}
static class Extensions
{
    public static int Twice(this int number) => number * 2;
}
"#;

/// Parameter declarations of SYNTAX-061.
const PARAMETER_DECLARATIONS_SAMPLE: &str = r#"class Shelf
{
    Shelf(int capacity) { }
    void Fill(int size, ref int total, int @event, string name = "x", params int[] rest) { }
    public static Shelf operator +(Shelf left, Shelf right) => left;
    int this[int index] => index;
}
"#;

/// Local declarations of SYNTAX-062, a verbatim identifier of SYNTAX-013, and a local constant.
const LOCAL_DECLARATIONS_SAMPLE: &str = "class Shelf
{
    unsafe void Fill(int[] values, string[] words)
    {
        int count = 1;
        var total = 2;
        int @if = 3;
        for (int index = 0; index < 3; index++) { }
        foreach (string word in words) { }
        using (var stream = new System.IO.MemoryStream()) { }
        fixed (int* first = values) { }
        try { } catch (System.Exception error) { }
        const int limit = 5;
    }
}
";

/// Declarations of the names of SYNTAX-063, which have no color of their own in the Dark theme.
const PLAIN_NAMES_SAMPLE: &str = "class Shelf
{
    int count;
    const int Limit = 5;
    string Name { get; set; }
    event System.Action Changed;
    (int first, int second) pair;
    object Fill(int[] items)
    {
    done:
        return from item in items select item;
    }
}
enum Shade { Light, Dark }
";

/// Uses of names, which SYNTAX-003 and SYNTAX-006 leave to the semantic pass.
const NAME_USES_SAMPLE: &str = "class Shelf : System.Attribute
{
    int count;
    void Fill(int size)
    {
        int total = size + count;
        Fill(total);
        Shelf other = new Shelf();
        other.Fill(1);
        Missing.Call(total);
    }
}
";

/// Links of SYNTAX-069 in comments, a documentation comment and a string.
const LINKS_SAMPLE: &str = r#"class Shelf
{
    // See https://example.com/docs?id=1 for more.
    /* Also http://example.org/a here */
    /// <see href="https://example.com/guide"/> and https://example.net/page text
    string site = "visit https://example.com/shop now";
}
"#;

/// A string without its closing quote, SYNTAX-080.
const UNTERMINATED_STRING_SAMPLE: &str = r#"class Shelf
{
    string name = "never closed;
    int count = 1;
}
"#;

/// A class whose lines an opened block comment covers, SYNTAX-081.
const OPEN_COMMENT_SAMPLE: &str = r#"class Shelf
{
    int count = 1;
    string name = "oak";
}
"#;

/// A method a statement is typed into, SYNTAX-004.
const TYPING_SAMPLE: &str = "class Shelf
{
    void Fill(int count)
    {
        Fill(count);
    }
}
";

/// Returns the classification `update` gives each byte of a text of `length` bytes.
fn classification_of_each_byte(length: usize, update: &ClassificationUpdate) -> Vec<Option<Classification>> {
    let mut bytes = vec![None; length];
    for span in &update.spans {
        for byte in bytes.iter_mut().take(span.range.end.get()).skip(span.range.start.get()) {
            *byte = Some(span.classification);
        }
    }
    bytes
}

/// Returns the classification of each byte after `change` turned a text whose bytes were classified `earlier` into a
/// text of `length` bytes and `update` was applied over it, as the editor does: the earlier classifications outside the
/// changed range move with the text, and the update replaces everything in its range.
fn classification_after_update(
    earlier: &[Option<Classification>],
    change: TextChange,
    length: usize,
    update: &ClassificationUpdate,
) -> Vec<Option<Classification>> {
    let inserted = change.new_end.get() - change.start.get();
    let mut bytes: Vec<Option<Classification>> = earlier.iter().take(change.start.get()).copied().collect();
    bytes.extend(iter::repeat_n(None, inserted));
    bytes.extend(earlier.iter().skip(change.old_end.get()).copied());
    bytes.resize(length, None);
    for byte in bytes.iter_mut().take(update.range.end.get()).skip(update.range.start.get()) {
        *byte = None;
    }
    for span in &update.spans {
        for byte in bytes.iter_mut().take(span.range.end.get()).skip(span.range.start.get()) {
            *byte = Some(span.classification);
        }
    }
    bytes
}

/// Returns whether `character` can be part of a C# identifier.
fn is_identifier_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Returns the bytes of the first appearance of `needle` inside the one appearance of `context` in `text`, where
/// `needle` is a whole token: a needle that starts or ends with a letter, a digit or `_` is not part of a longer word.
fn needle_range(text: &str, context: &str, needle: &str) -> Result<Range<usize>, String> {
    let mut contexts = text.match_indices(context).map(|(start, _)| start);
    let context_start = contexts.next().ok_or_else(|| format!("`{context}` is not in the sample"))?;
    if contexts.next().is_some() {
        return Err(format!("`{context}` is in the sample more than once"));
    }
    let starts_word = needle.chars().next().is_some_and(is_identifier_character);
    let ends_word = needle.chars().next_back().is_some_and(is_identifier_character);
    context
        .match_indices(needle)
        .map(|(start, _)| context_start + start)
        .find(|start| {
            let before = text.get(..*start).and_then(|before| before.chars().next_back());
            let after = text.get(*start + needle.len()..).and_then(|after| after.chars().next());
            let is_inside_a_word = (starts_word && before.is_some_and(is_identifier_character)) || (ends_word && after.is_some_and(is_identifier_character));
            !is_inside_a_word
        })
        .map(|start| start..start + needle.len())
        .ok_or_else(|| format!("`{needle}` is not a whole token in `{context}`"))
}

/// Returns the classifications that `bytes`, the classification of each byte of `text`, gives the visible characters
/// of `needle` inside `context` (see [`needle_range`]), in order and without repeats: one entry when the whole needle
/// has one classification. Whitespace is skipped, since its color cannot be seen.
fn classifications_of(text: &str, bytes: &[Option<Classification>], context: &str, needle: &str) -> Result<Vec<Option<Classification>>, String> {
    let range = needle_range(text, context, needle)?;
    let characters = text.as_bytes().get(range.clone()).unwrap_or_default();
    let classifications = bytes.get(range).unwrap_or_default();
    let mut found: Vec<Option<Classification>> = Vec::new();
    for (character, classification) in characters.iter().zip(classifications) {
        if !character.is_ascii_whitespace() && found.last() != Some(classification) {
            found.push(*classification);
        }
    }
    Ok(found)
}

#[test]
fn new_when_called_should_load_the_grammar_and_the_query() {
    // Act
    let result = CSharpClassifier::new().map(|_| ());

    // Assert
    assert_eq!(result, Ok(()));
}

/// Covers SYNTAX-002.
#[test]
fn classify_when_first_called_should_classify_the_whole_text() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(DECLARATION_KEYWORDS_SAMPLE, TextVersion::default());

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    assert_eq!(update.range, ByteOffset::new(0)..snapshot.length());
    assert!(update.spans.first().is_some_and(|span| span.range.start == ByteOffset::new(0)), "the first `using` is classified: {:?}", update.spans.first());
    assert!(update.spans.last().is_some_and(|span| span.range.end > ByteOffset::new(DECLARATION_KEYWORDS_SAMPLE.len() - 3)), "the last `;` is classified");
}

/// Covers SYNTAX-010.
#[test]
fn classify_when_declarations_have_keywords_should_classify_them_as_keywords() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(DECLARATION_KEYWORDS_SAMPLE, TextVersion::default());
    let cases: [(&str, &[&str]); 31] = [
        ("using System;", &["using"]),
        ("using static", &["using", "static"]),
        ("using Alias", &["using"]),
        ("namespace Orchard", &["namespace"]),
        ("public abstract partial class", &["public", "abstract", "partial", "class"]),
        (": object where", &["object"]),
        ("where T : notnull", &["where"]),
        ("private static readonly int count", &["private", "static", "readonly", "int"]),
        ("private const long", &["const", "long"]),
        ("internal event", &["internal", "event"]),
        ("public required string Name", &["required", "string"]),
        ("public decimal Price", &["decimal"]),
        ("protected abstract double", &["protected", "double"]),
        ("public override bool", &["override", "bool"]),
        ("(object other)", &["object"]),
        ("other is Basket", &["is"]),
        ("!= null", &["null"]),
        ("static implicit operator float", &["implicit", "operator", "float"]),
        ("unsafe void Fill", &["unsafe", "void"]),
        ("ref char letter", &["ref", "char"]),
        ("out int total", &["out"]),
        ("in short size", &["in", "short"]),
        ("params byte[]", &["params", "byte"]),
        ("sizeof(int)", &["sizeof"]),
        ("async void Wait", &["async"]),
        ("sealed class Lid", &["sealed"]),
        ("file struct Spot", &["file", "struct"]),
        ("record Pair", &["record"]),
        ("interface IShape", &["interface"]),
        ("enum Shade", &["enum"]),
        ("delegate void Notify", &["delegate"]),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(DECLARATION_KEYWORDS_SAMPLE.len(), &update);
    for (context, needles) in cases {
        for needle in needles {
            assert_eq!(
                classifications_of(DECLARATION_KEYWORDS_SAMPLE, &bytes, context, needle),
                Ok(vec![Some(Classification::KEYWORD)]),
                "case: `{needle}` in `{context}`"
            );
        }
    }
}

/// Covers SYNTAX-010.
#[test]
fn classify_when_expressions_have_keywords_should_classify_them_as_keywords() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(EXPRESSION_KEYWORDS_SAMPLE, TextVersion::default());
    let cases = [
        (": this(1)", "this"),
        (": base()", "base"),
        ("new Tools()", "new"),
        ("true ||", "true"),
        ("|| false", "false"),
        ("zero = default;", "default"),
        ("default(int)", "default"),
        ("default(int)", "int"),
        ("typeof(Tools)", "typeof"),
        ("item as string", "as"),
        ("zero is >", "is"),
        ("> 1 and", "and"),
        ("< 5 or", "or"),
        ("is not null", "not"),
        ("is not null", "null"),
        ("= checked(zero", "checked"),
        ("unchecked(zero", "unchecked"),
        ("base.ToString", "base"),
        ("return this", "this"),
        ("fixed (int*", "fixed"),
        ("stackalloc int", "stackalloc"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(EXPRESSION_KEYWORDS_SAMPLE.len(), &update);
    for (context, needle) in cases {
        assert_eq!(
            classifications_of(EXPRESSION_KEYWORDS_SAMPLE, &bytes, context, needle),
            Ok(vec![Some(Classification::KEYWORD)]),
            "case: `{needle}` in `{context}`"
        );
    }
}

/// Covers SYNTAX-010.
#[test]
fn classify_when_contextual_keywords_act_as_keywords_should_classify_them_as_keywords() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(CONTEXTUAL_KEYWORDS_SAMPLE, TextVersion::default());
    let cases = [
        ("{ get { return", "get"),
        ("} set { count", "set"),
        ("{ get; init; }", "get"),
        ("{ get; init; }", "init"),
        ("= value;", "value"),
        ("{ add { }", "add"),
        ("remove { }", "remove"),
        ("[return:", "return"),
        ("\"abc\"u8", "u8"),
        ("where TItem", "where"),
        ("where TOther", "where"),
        ("TItem : notnull", "notnull"),
        ("TOther : unmanaged", "unmanaged"),
        ("_ = item", "_"),
        ("pair with", "with"),
        ("global::", "global"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(CONTEXTUAL_KEYWORDS_SAMPLE.len(), &update);
    for (context, needle) in cases {
        assert_eq!(
            classifications_of(CONTEXTUAL_KEYWORDS_SAMPLE, &bytes, context, needle),
            Ok(vec![Some(Classification::KEYWORD)]),
            "case: `{needle}` in `{context}`"
        );
    }
}

/// Covers SYNTAX-010 and SYNTAX-062.
#[test]
fn classify_when_a_contextual_keyword_names_a_local_should_classify_it_as_a_name() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(CONTEXTUAL_KEYWORDS_SAMPLE, TextVersion::default());

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(CONTEXTUAL_KEYWORDS_SAMPLE.len(), &update);
    assert_eq!(
        classifications_of(CONTEXTUAL_KEYWORDS_SAMPLE, &bytes, "int value = 2", "value"),
        Ok(vec![Some(Classification::VARIABLE_LOCAL)]),
        "the declaration"
    );
    assert_eq!(classifications_of(CONTEXTUAL_KEYWORDS_SAMPLE, &bytes, "Make(value,", "value"), Ok(vec![None]), "a use, left to the semantic pass");
}

/// Covers SYNTAX-010 and SYNTAX-011.
#[test]
fn classify_when_a_query_has_query_keywords_should_classify_them_as_plain_keywords() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(QUERY_KEYWORDS_SAMPLE, TextVersion::default());
    let cases = [
        ("from item", "from"),
        ("item in items", "in"),
        ("let size", "let"),
        ("where size", "where"),
        ("join other", "join"),
        ("other in others", "in"),
        ("on item", "on"),
        ("equals other", "equals"),
        ("orderby size", "orderby"),
        ("size ascending", "ascending"),
        ("item descending", "descending"),
        ("group item", "group"),
        ("item by size", "by"),
        ("into sized", "into"),
        ("select sized", "select"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(QUERY_KEYWORDS_SAMPLE.len(), &update);
    for (context, needle) in cases {
        assert_eq!(
            classifications_of(QUERY_KEYWORDS_SAMPLE, &bytes, context, needle),
            Ok(vec![Some(Classification::KEYWORD)]),
            "case: `{needle}` in `{context}`"
        );
    }
}

/// Covers SYNTAX-011.
#[test]
fn classify_when_statements_branch_loop_jump_or_handle_exceptions_should_classify_their_keywords_as_control_keywords() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(CONTROL_KEYWORDS_SAMPLE, TextVersion::default());
    let cases = [
        ("if (number", "if"),
        ("} else {", "else"),
        ("switch (number)", "switch"),
        ("case 1:", "case"),
        ("break; default", "break"),
        ("default: break", "default"),
        ("number switch {", "switch"),
        ("for (int index", "for"),
        ("{ continue; }", "continue"),
        ("foreach (int", "foreach"),
        ("item in values", "in"),
        ("while (number > 9)", "while"),
        ("do { number++", "do"),
        ("} while (number < 0)", "while"),
        ("goto done", "goto"),
        ("try {", "try"),
        ("throw new", "throw"),
        ("catch (System", "catch"),
        ("when (number > 0)", "when"),
        ("finally {", "finally"),
        ("case int count when", "when"),
        ("await System", "await"),
        ("yield return", "yield"),
        ("yield return", "return"),
        ("{ return 0; }", "return"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(CONTROL_KEYWORDS_SAMPLE.len(), &update);
    for (context, needle) in cases {
        assert_eq!(
            classifications_of(CONTROL_KEYWORDS_SAMPLE, &bytes, context, needle),
            Ok(vec![Some(Classification::KEYWORD_CONTROL)]),
            "case: `{needle}` in `{context}`"
        );
    }
}

/// Covers SYNTAX-011.
#[test]
fn classify_when_using_lock_and_checked_are_statements_should_classify_them_as_plain_keywords() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(CONTROL_KEYWORDS_SAMPLE, TextVersion::default());
    let cases = [("using (gate", "using"), ("lock (gate)", "lock"), ("checked {", "checked")];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(CONTROL_KEYWORDS_SAMPLE.len(), &update);
    for (context, needle) in cases {
        assert_eq!(
            classifications_of(CONTROL_KEYWORDS_SAMPLE, &bytes, context, needle),
            Ok(vec![Some(Classification::KEYWORD)]),
            "case: `{needle}` in `{context}`"
        );
    }
}

/// Covers SYNTAX-015 and SYNTAX-058.
#[test]
fn classify_when_code_has_operators_should_classify_them_as_operators() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(OPERATORS_SAMPLE, TextVersion::default());
    let cases = [
        ("Orchard.Roots", "."),
        ("int total = left", "="),
        ("total += 2", "+="),
        ("left * 3", "*"),
        ("3 - 1", "-"),
        ("1 / 2", "/"),
        ("2 % 5", "%"),
        ("left > 1", ">"),
        ("1 && left", "&&"),
        ("left <= 4", "<="),
        ("4 || left", "||"),
        ("left != 2", "!="),
        ("2 == true", "=="),
        ("total++", "++"),
        ("--total", "--"),
        ("= -left", "-"),
        ("item => item", "=>"),
        (") => value", "=>"),
        ("1 => 10", "=>"),
        ("text?.Length", "?."),
        ("text ?? \"none\"", "??"),
        ("global::System", "::"),
        ("other.maybe", "."),
        ("int? maybe", "?"),
        ("int* pointer", "*"),
        ("~Gauge", "~"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(OPERATORS_SAMPLE.len(), &update);
    for (context, needle) in cases {
        assert_eq!(classifications_of(OPERATORS_SAMPLE, &bytes, context, needle), Ok(vec![Some(Classification::OPERATOR)]), "case: `{needle}` in `{context}`");
    }
}

/// Covers SYNTAX-016.
#[test]
fn classify_when_code_has_punctuation_should_classify_it_as_punctuation() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(PUNCTUATION_SAMPLE, TextVersion::default());
    let cases = [
        ("= null;", ";"),
        ("{ 1, 2 }", ","),
        ("{ 1, 2 }", "{"),
        ("2 };", "}"),
        ("(pair.first)", "("),
        ("(pair.first)", ")"),
        ("items[0]", "["),
        ("[0]", "]"),
        ("Crate<TItem>", "<"),
        ("<TItem>", ">"),
        ("Crate<int>", "<"),
        ("<int>", ">"),
        (": Base", ":"),
        ("TItem : struct", ":"),
        (") : base", ":"),
        ("case 1:", ":"),
        ("pair: (", ":"),
        ("first: 1", ":"),
        ("return:", ":"),
        ("amount,5", ","),
        ("5:D3", ":"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(PUNCTUATION_SAMPLE.len(), &update);
    for (context, needle) in cases {
        assert_eq!(
            classifications_of(PUNCTUATION_SAMPLE, &bytes, context, needle),
            Ok(vec![Some(Classification::PUNCTUATION)]),
            "case: `{needle}` in `{context}`"
        );
    }
}

/// Covers SYNTAX-020.
#[test]
fn classify_when_code_has_numeric_literals_should_classify_each_whole_literal_as_a_number() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(NUMBERS_SAMPLE, TextVersion::default());
    let cases = ["0x1F", "0b1010_0101", "1_000_000", "3.14", "1.5e-3", "10L", "2.5m", "0.5f", "42UL"];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(NUMBERS_SAMPLE.len(), &update);
    for literal in cases {
        assert_eq!(classifications_of(NUMBERS_SAMPLE, &bytes, literal, literal), Ok(vec![Some(Classification::NUMBER)]), "case: `{literal}`");
    }
}

/// Covers SYNTAX-021.
#[test]
fn classify_when_code_has_string_and_character_literals_should_classify_them_as_strings() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(STRINGS_SAMPLE, TextVersion::default());
    let cases = [
        ("a regular string", "\"oak\"", "\"oak\""),
        ("an interpolated string's prefix, quote and text", "$\"count {", "$\"count"),
        ("an interpolated string's text and closing quote", "} done\"", "done\""),
        ("a raw string's opening delimiter", "raw = \"\"\"", "\"\"\""),
        ("a raw string's content", "raw text", "raw text"),
        ("a raw string's closing delimiter", "\"\"\";\n    string rawInterpolated", "\"\"\""),
        ("a `$$` raw string's prefix and delimiter", "$$\"\"\"", "$$\"\"\""),
        ("a `$$` raw string's text and closing delimiter", " items\"\"\"", "items\"\"\""),
        ("a character literal", "'x'", "'x'"),
        ("the quoted part of a UTF-8 string", "\"utf8\"", "\"utf8\""),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(STRINGS_SAMPLE.len(), &update);
    for (case, context, needle) in cases {
        assert_eq!(classifications_of(STRINGS_SAMPLE, &bytes, context, needle), Ok(vec![Some(Classification::STRING)]), "case: {case}");
    }
}

/// Covers SYNTAX-021.
#[test]
fn classify_when_code_has_verbatim_strings_should_classify_them_as_strings_with_their_prefix() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(STRINGS_SAMPLE, TextVersion::default());
    let cases = [
        ("a verbatim string with its `@`", "@\"C:\\shelf\"", "@\"C:\\shelf\""),
        ("an interpolated verbatim string's prefix, quote and text", "$@\"path {", "$@\"path"),
        ("an interpolated verbatim string's text and closing quote", "} end\"", "end\""),
    ];
    // A verbatim string is a string (THEMEDARK-073); it may also be classified as the more particular kind.
    let acceptable = [Some(Classification::STRING), Some(Classification::STRING_VERBATIM)];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(STRINGS_SAMPLE.len(), &update);
    for (case, context, needle) in cases {
        let found = classifications_of(STRINGS_SAMPLE, &bytes, context, needle).expect("the case names a token of the sample");
        assert!(found.iter().all(|classification| acceptable.contains(classification)), "case: {case}: classified as {found:?}");
    }
}

/// Covers SYNTAX-010 and SYNTAX-021.
#[test]
fn classify_when_a_string_has_the_utf8_suffix_should_classify_the_suffix_as_a_keyword() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(STRINGS_SAMPLE, TextVersion::default());

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(STRINGS_SAMPLE.len(), &update);
    assert_eq!(classifications_of(STRINGS_SAMPLE, &bytes, "\"utf8\"u8", "u8"), Ok(vec![Some(Classification::KEYWORD)]));
}

/// Covers SYNTAX-022.
#[test]
fn classify_when_strings_have_escapes_should_leave_them_in_the_string_color_for_the_semantic_pass() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(ESCAPES_SAMPLE, TextVersion::default());
    let cases = [
        ("an escape in a regular string", "\"a\\t\"", "\\t"),
        ("an escape in a character literal", "'\\n'", "\\n"),
        ("a doubled quote in a verbatim string", "say \"\"hi", "\"\""),
        ("a doubled brace in an interpolated string", "$\"{{literal", "{{"),
        ("a doubled closing brace in an interpolated string", "literal}}", "}}"),
    ];
    let acceptable = [Some(Classification::STRING), Some(Classification::STRING_VERBATIM)];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(ESCAPES_SAMPLE.len(), &update);
    for (case, context, needle) in cases {
        let found = classifications_of(ESCAPES_SAMPLE, &bytes, context, needle).expect("the case names a token of the sample");
        assert!(found.iter().all(|classification| acceptable.contains(classification)), "case: {case}: classified as {found:?}");
    }
}

/// Covers SYNTAX-023.
#[test]
fn classify_when_a_string_has_interpolation_holes_should_classify_the_holes_like_code() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(INTERPOLATION_SAMPLE, TextVersion::default());
    let cases = [
        ("the string's prefix and text", "$\"total", "$\"total", Classification::STRING),
        ("the brace that opens a hole", "{Count(", "{", Classification::PUNCTUATION),
        ("a parenthesis inside a hole", "Count(left)", "(", Classification::PUNCTUATION),
        ("an operator inside a hole", ") + 1", "+", Classification::OPERATOR),
        ("a number inside a hole", "+ 1,", "1", Classification::NUMBER),
        ("the alignment's comma", "1,-5", ",", Classification::PUNCTUATION),
        ("the minus sign of the alignment", ",-5", "-", Classification::OPERATOR),
        ("the alignment's number", "-5:", "5", Classification::NUMBER),
        ("the format separator", "5:D3", ":", Classification::PUNCTUATION),
        ("the format specifier", ":D3", "D3", Classification::STRING),
        ("the brace that closes a hole", "D3}", "}", Classification::PUNCTUATION),
        ("the string's text after the hole", "} shown\"", "shown\"", Classification::STRING),
        ("the doubled braces that open a hole in a `$$` raw string", "value {{left", "{{", Classification::PUNCTUATION),
        ("the doubled braces that close a hole in a `$$` raw string", "left}} end", "}}", Classification::PUNCTUATION),
        ("the text of a `$$` raw string", "$$\"\"\"value", "value", Classification::STRING),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(INTERPOLATION_SAMPLE.len(), &update);
    for (case, context, needle, expected) in cases {
        assert_eq!(classifications_of(INTERPOLATION_SAMPLE, &bytes, context, needle), Ok(vec![Some(expected)]), "case: {case}");
    }
}

/// Covers SYNTAX-030.
#[test]
fn classify_when_code_has_comments_should_classify_them_with_their_delimiters_as_comments() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(COMMENTS_SAMPLE, TextVersion::default());
    let cases = [
        ("a line comment", "// A line comment.", "// A line comment.", Classification::COMMENT),
        ("a block comment", "/* A block comment. */", "/* A block comment. */", Classification::COMMENT),
        ("a block comment over two lines", "/* A block\n       over two lines. */", "/* A block\n       over two lines. */", Classification::COMMENT),
        ("code after a block comment", "int total;", "int", Classification::KEYWORD),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(COMMENTS_SAMPLE.len(), &update);
    for (case, context, needle, expected) in cases {
        assert_eq!(classifications_of(COMMENTS_SAMPLE, &bytes, context, needle), Ok(vec![Some(expected)]), "case: {case}");
    }
}

/// Covers SYNTAX-031, SYNTAX-032 and SYNTAX-034.
#[test]
fn classify_when_code_has_a_documentation_comment_should_classify_its_markup_attributes_and_cdata() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(DOCUMENTATION_COMMENT_SAMPLE, TextVersion::default());
    let documentation = Classification::COMMENT_DOCUMENTATION;
    let attribute = Classification::COMMENT_DOCUMENTATION_ATTRIBUTE;
    let cases = [
        ("SYNTAX-031 the `///` marker", "/// <summary>", "///", documentation),
        ("SYNTAX-031 an opening tag", "<summary>", "<summary>", documentation),
        ("SYNTAX-031 text between tags", "Adds", "Adds", documentation),
        ("SYNTAX-031 an entity reference", "&amp;", "&amp;", documentation),
        ("SYNTAX-031 an empty element's start", "<see", "<see", documentation),
        ("SYNTAX-031 an empty element's end", "Shelf\"/>", "/>", documentation),
        ("SYNTAX-031 text before a closing tag", "items.</summary>", "items.", documentation),
        ("SYNTAX-031 a closing tag", "</summary>", "</summary>", documentation),
        ("SYNTAX-031 a tag with an attribute", "<code", "<code", documentation),
        ("SYNTAX-031 the `=` between an attribute's name and value", "lang=", "=", documentation),
        ("SYNTAX-031 the CDATA start marker", "<![CDATA[", "<![CDATA[", documentation),
        ("SYNTAX-031 the CDATA end marker", "]]>", "]]>", documentation),
        ("SYNTAX-031 an XML comment", "<!-- note -->", "<!-- note -->", documentation),
        ("SYNTAX-031 text inside a param tag", "The size.", "The size.", documentation),
        ("SYNTAX-031 a param tag's end", "</param>", "</param>", documentation),
        ("SYNTAX-032 an attribute's name", "cref=", "cref", attribute),
        ("SYNTAX-032 an attribute's opening quote", "cref=\"", "\"", attribute),
        ("SYNTAX-032 an attribute's closing quote", "Shelf\"/>", "\"", attribute),
        ("SYNTAX-032 a value that names no symbol, with its quotes", "\"csharp\"", "\"csharp\"", attribute),
        ("SYNTAX-032 another attribute's name", "lang=", "lang", attribute),
        ("SYNTAX-032 the name attribute's name", "name=", "name", attribute),
        ("SYNTAX-032 the name attribute's opening quote", "name=\"", "\"", attribute),
        ("SYNTAX-034 CDATA content", "a < b", "a < b", Classification::COMMENT_DOCUMENTATION_CDATA),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(DOCUMENTATION_COMMENT_SAMPLE.len(), &update);
    for (case, context, needle, expected) in cases {
        assert_eq!(classifications_of(DOCUMENTATION_COMMENT_SAMPLE, &bytes, context, needle), Ok(vec![Some(expected)]), "case: {case}");
    }
}

/// Covers SYNTAX-033.
#[test]
fn classify_when_a_documentation_comment_names_symbols_should_leave_the_names_plain_between_colored_quotes() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(DOCUMENTATION_NAMES_SAMPLE, TextVersion::default());
    let attribute = Some(Classification::COMMENT_DOCUMENTATION_ATTRIBUTE);
    let documentation = Some(Classification::COMMENT_DOCUMENTATION);
    let cases = [
        ("a `cref` value", "\"Shelf{T}\"/>", "\"Shelf{T}\"", vec![attribute, None, attribute]),
        ("the tag's end after it", "Shelf{T}\"/>", "/>", vec![documentation]),
        ("a `cref` value in single quotes", "'Missing'", "'Missing'", vec![attribute, None, attribute]),
        ("the `name` of a type parameter", "\"TItem\"", "\"TItem\"", vec![attribute, None, attribute]),
        ("the `name` of a parameter", "\"size\"", "\"size\"", vec![attribute, None, attribute]),
        ("the `name` of a parameter reference", "\"count\"", "\"count\"", vec![attribute, None, attribute]),
        ("the `name` of a type parameter reference", "\"TOther\"", "\"TOther\"", vec![attribute, None, attribute]),
        ("a value that names no symbol", "\"null\"", "\"null\"", vec![attribute]),
        ("the `name` of another tag", "\"plain\"", "\"plain\"", vec![attribute]),
        ("an empty `cref` value", "cref=\"\"", "\"\"", vec![attribute]),
        ("a `cref` value that is a web address", "https://example.com/a", "https://example.com/a", vec![Some(Classification::LINK)]),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(DOCUMENTATION_NAMES_SAMPLE.len(), &update);
    for (case, context, needle, expected) in cases {
        assert_eq!(classifications_of(DOCUMENTATION_NAMES_SAMPLE, &bytes, context, needle), Ok(expected), "case: {case}");
    }
}

/// Covers SYNTAX-010.
#[test]
fn classify_when_code_uses_native_integers_should_classify_them_as_keywords() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(NATIVE_INTEGERS_SAMPLE, TextVersion::default());
    let cases = [
        ("a field's type", "nint field", "nint"),
        ("a method's type", "nuint Measure", "nuint"),
        ("a parameter's type", "nint first", "nint"),
        ("a local's type", "nuint local", "nuint"),
        ("a cast", "(nuint)", "nuint"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(NATIVE_INTEGERS_SAMPLE.len(), &update);
    for (case, context, needle) in cases {
        assert_eq!(classifications_of(NATIVE_INTEGERS_SAMPLE, &bytes, context, needle), Ok(vec![Some(Classification::KEYWORD)]), "case: {case}");
    }
}

/// Covers SYNTAX-040.
#[test]
fn classify_when_code_has_preprocessor_directives_should_classify_their_keywords_and_leave_the_rest_plain() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(PREPROCESSOR_SAMPLE, TextVersion::default());
    let keywords = [
        ("#define", "#define"),
        ("#undef", "#undef"),
        ("#region", "#region"),
        ("#nullable", "#nullable"),
        ("#nullable enable", "enable"),
        ("#pragma", "#pragma"),
        ("warning disable", "warning"),
        ("warning disable", "disable"),
        ("#warning", "#warning"),
        ("#endregion", "#endregion"),
        ("#if TRACE", "#if"),
        ("#endif", "#endif"),
    ];
    let plain_texts = [
        ("#define TRACE", "TRACE"),
        ("#undef VERBOSE", "VERBOSE"),
        ("Shelves area", "Shelves area"),
        ("CS0168", "CS0168"),
        ("Check this", "Check this"),
        ("#if TRACE", "TRACE"),
    ];
    // The rest of a directive's line is plain code text: no classification, or the preprocessor text one.
    let plain = [None, Some(Classification::PREPROCESSOR_TEXT)];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(PREPROCESSOR_SAMPLE.len(), &update);
    for (context, needle) in keywords {
        assert_eq!(
            classifications_of(PREPROCESSOR_SAMPLE, &bytes, context, needle),
            Ok(vec![Some(Classification::PREPROCESSOR_KEYWORD)]),
            "case: `{needle}` in `{context}`"
        );
    }
    for (context, needle) in plain_texts {
        let found = classifications_of(PREPROCESSOR_SAMPLE, &bytes, context, needle).expect("the case names a token of the sample");
        assert!(found.iter().all(|classification| plain.contains(classification)), "case: `{needle}` in `{context}`: classified as {found:?}");
    }
}

/// Covers SYNTAX-041.
#[test]
fn classify_when_conditional_compilation_excludes_lines_should_classify_them_as_inactive() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let cases = [
        (
            "the `#else` branch of a symbol defined in the file",
            "#define TRACE\nclass Shelf\n{\n#if TRACE\n    int active = 1;\n#else\n    int skipped = 2; // gone\n#endif\n}\n",
            vec!["int skipped = 2; // gone"],
            vec![("int active", "int", Classification::KEYWORD), ("= 1;", "1", Classification::NUMBER)],
        ),
        (
            "the `#if` branch of a symbol nothing defines",
            "class Shelf\n{\n#if SHELF_FEATURE\n    string name = \"never\";\n#endif\n    int count = 3;\n}\n",
            vec!["string name = \"never\";"],
            vec![("int count", "int", Classification::KEYWORD)],
        ),
        (
            "the `#if` branch of a symbol undefined after its definition",
            "#define TRACE\n#undef TRACE\nclass Shelf\n{\n#if TRACE\n    int traced = 1;\n#endif\n}\n",
            vec!["int traced = 1;"],
            vec![("class Shelf", "class", Classification::KEYWORD)],
        ),
        (
            "the `#if` branch of a negated defined symbol",
            "#define TRACE\nclass Shelf\n{\n#if !TRACE\n    int untraced = 1;\n#endif\n}\n",
            vec!["int untraced = 1;"],
            vec![("class Shelf", "class", Classification::KEYWORD)],
        ),
        (
            "the `#if` and `#else` branches when the `#elif` branch is taken",
            "#define TRACE\nclass Shelf\n{\n#if SHELF_FEATURE\n    int first = 1;\n#elif TRACE\n    int second = 2;\n#else\n    int third = 3;\n#endif\n}\n",
            vec!["int first = 1;", "int third = 3;"],
            vec![("int second", "int", Classification::KEYWORD), ("= 2;", "2", Classification::NUMBER)],
        ),
        (
            "the `#if` branch when the `#else` branch is taken",
            "class Shelf\n{\n#if SHELF_FEATURE\n    int first = 1;\n#else\n    int second = 2;\n#endif\n}\n",
            vec!["int first = 1;"],
            vec![("int second", "int", Classification::KEYWORD), ("= 2;", "2", Classification::NUMBER)],
        ),
    ];

    for (case, text, inactive_lines, active_tokens) in cases {
        let mut document = classifier.start_document();
        let snapshot = TextSnapshot::new(text, TextVersion::default());

        // Act
        let update = document.classify(&snapshot, None);

        // Assert
        let bytes = classification_of_each_byte(text.len(), &update);
        for line in inactive_lines {
            assert_eq!(classifications_of(text, &bytes, line, line), Ok(vec![Some(Classification::INACTIVE)]), "case: {case}: `{line}`");
        }
        for (context, needle, expected) in active_tokens {
            assert_eq!(classifications_of(text, &bytes, context, needle), Ok(vec![Some(expected)]), "case: {case}: `{needle}` in `{context}`");
        }
        for directive_line in text.lines().filter(|line| line.starts_with('#')) {
            let directive = directive_line.split_whitespace().next().unwrap_or(directive_line);
            assert_eq!(
                classifications_of(text, &bytes, directive_line, directive),
                Ok(vec![Some(Classification::PREPROCESSOR_KEYWORD)]),
                "case: {case}: `{directive_line}`"
            );
        }
    }
}

/// Covers SYNTAX-050, SYNTAX-051, SYNTAX-052, SYNTAX-053, SYNTAX-054, SYNTAX-055, SYNTAX-056 and SYNTAX-057.
#[test]
fn classify_when_types_are_declared_should_classify_each_declared_name_by_its_kind() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(TYPE_DECLARATIONS_SAMPLE, TextVersion::default());
    let cases = [
        ("SYNTAX-050 a generic class", "class Shelf", "Shelf", Classification::TYPE_CLASS),
        ("SYNTAX-050 a static class", "class Tools", "Tools", Classification::TYPE_CLASS),
        ("SYNTAX-050 an abstract class", "class Base", "Base", Classification::TYPE_CLASS),
        ("SYNTAX-050 a sealed partial class", "class Lid", "Lid", Classification::TYPE_CLASS),
        ("SYNTAX-050 a file class", "class Hidden", "Hidden", Classification::TYPE_CLASS),
        ("SYNTAX-050 an attribute class", "class MarkAttribute", "MarkAttribute", Classification::TYPE_CLASS),
        ("SYNTAX-051 a record", "record Pair", "Pair", Classification::TYPE_RECORD),
        ("SYNTAX-051 a record class", "record class Couple", "Couple", Classification::TYPE_RECORD),
        ("SYNTAX-052 a delegate", "void Notify", "Notify", Classification::TYPE_DELEGATE),
        ("SYNTAX-053 a struct", "struct Spot", "Spot", Classification::TYPE_STRUCT),
        ("SYNTAX-053 a ref struct", "ref struct Window", "Window", Classification::TYPE_STRUCT),
        ("SYNTAX-054 a record struct", "record struct Point", "Point", Classification::TYPE_RECORD_STRUCT),
        ("SYNTAX-055 an interface", "interface IShape", "IShape", Classification::TYPE_INTERFACE),
        ("SYNTAX-056 an enum", "enum Shade", "Shade", Classification::TYPE_ENUM),
        ("SYNTAX-057 a type's type parameter", "Shelf<TItem>", "TItem", Classification::TYPE_PARAMETER),
        ("SYNTAX-057 a method's type parameter", "Pick<T>", "T", Classification::TYPE_PARAMETER),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(TYPE_DECLARATIONS_SAMPLE.len(), &update);
    for (case, context, needle, expected) in cases {
        assert_eq!(classifications_of(TYPE_DECLARATIONS_SAMPLE, &bytes, context, needle), Ok(vec![Some(expected)]), "case: {case}");
    }
}

/// Covers SYNTAX-060.
#[test]
fn classify_when_methods_and_local_functions_are_declared_should_classify_their_names_as_methods() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(METHOD_DECLARATIONS_SAMPLE, TextVersion::default());
    let cases = [
        ("an instance method", "void Fill", "Fill"),
        ("a static method", "int Count", "Count"),
        ("an override", "string ToString", "ToString"),
        ("an async method", "Task Load", "Load"),
        ("a generic method", "T Pick<T>", "Pick"),
        ("a local function", "int Inner", "Inner"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(METHOD_DECLARATIONS_SAMPLE.len(), &update);
    for (case, context, needle) in cases {
        assert_eq!(classifications_of(METHOD_DECLARATIONS_SAMPLE, &bytes, context, needle), Ok(vec![Some(Classification::METHOD)]), "case: {case}");
    }
}

/// Covers SYNTAX-060.
#[test]
fn classify_when_an_extension_method_is_declared_should_classify_its_name_as_a_method() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(METHOD_DECLARATIONS_SAMPLE, TextVersion::default());
    // An extension method has the method color (THEMEDARK-084), as a method or as the more particular kind.
    let acceptable = [vec![Some(Classification::METHOD)], vec![Some(Classification::METHOD_EXTENSION)]];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(METHOD_DECLARATIONS_SAMPLE.len(), &update);
    let found = classifications_of(METHOD_DECLARATIONS_SAMPLE, &bytes, "int Twice", "Twice").expect("the sample declares `Twice`");
    assert!(acceptable.contains(&found), "classified as {found:?}");
}

/// Covers SYNTAX-013 and SYNTAX-061.
#[test]
fn classify_when_parameters_are_declared_should_classify_their_names_as_parameters() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(PARAMETER_DECLARATIONS_SAMPLE, TextVersion::default());
    let cases = [
        ("a constructor's parameter", "int capacity", "capacity"),
        ("a method's parameter", "int size", "size"),
        ("a `ref` parameter", "ref int total", "total"),
        ("a verbatim identifier, with its `@`", "int @event", "@event"),
        ("a parameter with a default value", "string name", "name"),
        ("a `params` parameter", "int[] rest", "rest"),
        ("an operator's first parameter", "Shelf left,", "left"),
        ("an operator's second parameter", "Shelf right", "right"),
        ("an indexer's parameter", "[int index]", "index"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(PARAMETER_DECLARATIONS_SAMPLE.len(), &update);
    for (case, context, needle) in cases {
        assert_eq!(
            classifications_of(PARAMETER_DECLARATIONS_SAMPLE, &bytes, context, needle),
            Ok(vec![Some(Classification::VARIABLE_PARAMETER)]),
            "case: {case}"
        );
    }
}

/// Covers SYNTAX-013 and SYNTAX-062.
#[test]
fn classify_when_locals_are_declared_should_classify_their_names_as_locals() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(LOCAL_DECLARATIONS_SAMPLE, TextVersion::default());
    let cases = [
        ("a local with a type", "int count", "count"),
        ("a local declared with `var`", "var total", "total"),
        ("a verbatim identifier, with its `@`", "int @if", "@if"),
        ("a `for` loop's variable", "int index = 0", "index"),
        ("a `foreach` loop's variable", "string word", "word"),
        ("a `using` statement's variable", "var stream", "stream"),
        ("a `fixed` statement's variable", "int* first", "first"),
        ("a `catch` variable", "Exception error", "error"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(LOCAL_DECLARATIONS_SAMPLE.len(), &update);
    for (case, context, needle) in cases {
        assert_eq!(classifications_of(LOCAL_DECLARATIONS_SAMPLE, &bytes, context, needle), Ok(vec![Some(Classification::VARIABLE_LOCAL)]), "case: {case}");
    }
}

/// Covers SYNTAX-062 and SYNTAX-063.
#[test]
fn classify_when_a_local_constant_is_declared_should_not_classify_it_as_a_local() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(LOCAL_DECLARATIONS_SAMPLE, TextVersion::default());
    let acceptable = [vec![None], vec![Some(Classification::CONSTANT)]];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(LOCAL_DECLARATIONS_SAMPLE.len(), &update);
    let found = classifications_of(LOCAL_DECLARATIONS_SAMPLE, &bytes, "int limit", "limit").expect("the sample declares `limit`");
    assert!(acceptable.contains(&found), "classified as {found:?}");
}

/// Covers SYNTAX-063.
#[test]
fn classify_when_names_without_a_color_of_their_own_are_declared_should_give_them_only_their_own_kind() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(PLAIN_NAMES_SAMPLE, TextVersion::default());
    let cases = [
        ("a field", "int count", "count", vec![Classification::FIELD]),
        ("a constant field", "int Limit", "Limit", vec![Classification::FIELD, Classification::CONSTANT]),
        ("a property", "string Name", "Name", vec![Classification::PROPERTY]),
        ("an event", "Action Changed", "Changed", vec![Classification::EVENT]),
        ("a tuple element", "int first", "first", vec![Classification::TUPLE_ELEMENT]),
        ("a label", "done:", "done", vec![Classification::LABEL]),
        ("a query range variable", "from item", "item", vec![Classification::VARIABLE_RANGE]),
        ("an enum member", "{ Light", "Light", vec![Classification::ENUM_MEMBER]),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(PLAIN_NAMES_SAMPLE.len(), &update);
    for (case, context, needle, own_kinds) in cases {
        let found = classifications_of(PLAIN_NAMES_SAMPLE, &bytes, context, needle).expect("the case names a token of the sample");
        let is_plain_or_own_kind = found.iter().all(|classification| classification.is_none_or(|classification| own_kinds.contains(&classification)));
        assert!(is_plain_or_own_kind, "case: {case}: classified as {found:?}");
    }
}

/// Covers SYNTAX-003 and SYNTAX-006.
#[test]
fn classify_when_names_are_used_should_leave_them_plain_for_the_semantic_pass() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(NAME_USES_SAMPLE, TextVersion::default());
    let cases = [
        ("a base type", ": System.Attribute", "Attribute"),
        ("a parameter's use", "size + count", "size"),
        ("a field's use", "size + count", "count"),
        ("a method call", "Fill(total)", "Fill"),
        ("a local's use", "Fill(total)", "total"),
        ("a type in a local declaration", "Shelf other", "Shelf"),
        ("a type after `new`", "new Shelf()", "Shelf"),
        ("a member access's target", "other.Fill", "other"),
        ("a method called through a member access", "other.Fill", "Fill"),
        ("a name that does not resolve", "Missing.Call", "Missing"),
        ("a member of a name that does not resolve", "Missing.Call", "Call"),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(NAME_USES_SAMPLE.len(), &update);
    for (case, context, needle) in cases {
        assert_eq!(classifications_of(NAME_USES_SAMPLE, &bytes, context, needle), Ok(vec![None]), "case: {case}");
    }
}

/// Covers SYNTAX-069.
#[test]
fn classify_when_comments_and_strings_have_web_addresses_should_classify_only_the_addresses_as_links() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(LINKS_SAMPLE, TextVersion::default());
    let cases = [
        ("an address in a line comment", "https://example.com/docs?id=1", "https://example.com/docs?id=1", Classification::LINK),
        ("a line comment before an address", "// See", "// See", Classification::COMMENT),
        ("a line comment after an address", " for more.", "for more.", Classification::COMMENT),
        ("an address in a block comment", "http://example.org/a", "http://example.org/a", Classification::LINK),
        ("a block comment before an address", "/* Also", "/* Also", Classification::COMMENT),
        ("a block comment after an address", "here */", "here */", Classification::COMMENT),
        ("an address as an `href` value", "\"https://example.com/guide\"", "https://example.com/guide", Classification::LINK),
        ("an `href` value's opening quote", "href=\"", "\"", Classification::COMMENT_DOCUMENTATION_ATTRIBUTE),
        ("an `href` value's closing quote", "guide\"", "\"", Classification::COMMENT_DOCUMENTATION_ATTRIBUTE),
        ("an address in a documentation comment's text", "https://example.net/page", "https://example.net/page", Classification::LINK),
        ("a documentation comment's text after an address", "page text", "text", Classification::COMMENT_DOCUMENTATION),
        ("an address in a string", "https://example.com/shop", "https://example.com/shop", Classification::LINK),
        ("a string before an address", "\"visit", "\"visit", Classification::STRING),
        ("a string after an address", "now\"", "now\"", Classification::STRING),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(LINKS_SAMPLE.len(), &update);
    for (case, context, needle, expected) in cases {
        assert_eq!(classifications_of(LINKS_SAMPLE, &bytes, context, needle), Ok(vec![Some(expected)]), "case: {case}");
    }
}

/// Covers SYNTAX-080.
#[test]
fn classify_when_a_string_is_not_closed_should_classify_it_to_the_line_end_only() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let snapshot = TextSnapshot::new(UNTERMINATED_STRING_SAMPLE, TextVersion::default());
    let cases = [
        ("the string to the end of its line", "\"never closed;", "\"never closed;", Classification::STRING),
        ("a keyword on the next line", "int count", "int", Classification::KEYWORD),
        ("a number on the next line", "= 1;", "1", Classification::NUMBER),
        ("punctuation on the next line", "1;", ";", Classification::PUNCTUATION),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(UNTERMINATED_STRING_SAMPLE.len(), &update);
    for (case, context, needle, expected) in cases {
        assert_eq!(classifications_of(UNTERMINATED_STRING_SAMPLE, &bytes, context, needle), Ok(vec![Some(expected)]), "case: {case}");
    }
}

/// Covers SYNTAX-004 and SYNTAX-081.
#[test]
fn classify_when_an_edit_opens_a_block_comment_should_classify_the_rest_of_the_document_as_a_comment() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let mut buffer = TextBuffer::new(OPEN_COMMENT_SAMPLE);
    let before = buffer.snapshot();
    let earlier = classification_of_each_byte(OPEN_COMMENT_SAMPLE.len(), &document.classify(&before, None));
    let opening = OPEN_COMMENT_SAMPLE.find("int count").expect("the sample declares `count`");
    let edited = buffer.apply(&[TextEdit::insert(ByteOffset::new(opening), "/*")]).expect("inserting inside the text is valid");
    let change = buffer.changed_since(before.version()).expect("the version is the buffer's own").expect("the text was edited");

    // Act
    let update = document.classify(&edited, Some(change));

    // Assert
    let text = edited.to_text();
    let bytes = classification_after_update(&earlier, change, text.len(), &update);
    let rest = text.get(opening..).expect("the comment opens inside the text");
    assert_eq!(classifications_of(&text, &bytes, rest, rest), Ok(vec![Some(Classification::COMMENT)]));
}

/// Covers SYNTAX-004 and SYNTAX-081.
#[test]
fn classify_when_an_edit_closes_or_removes_an_open_block_comment_should_restore_the_colors_after_it() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let commented = OPEN_COMMENT_SAMPLE.replace("int count", "/*int count");
    let opening = commented.find("/*").expect("the comment opens in the text");
    let statement_end = commented.find("1;").expect("the text has the count's value") + 2;
    let cases = [
        ("the comment is closed", TextEdit::insert(ByteOffset::new(statement_end), "*/")),
        ("the comment's opening is deleted", TextEdit::delete(ByteOffset::new(opening)..ByteOffset::new(opening + 2))),
    ];

    for (case, edit) in cases {
        let mut document = classifier.start_document();
        let mut buffer = TextBuffer::new(&commented);
        let before = buffer.snapshot();
        let earlier = classification_of_each_byte(commented.len(), &document.classify(&before, None));
        let edited = buffer.apply(&[edit]).expect("the edit is inside the text");
        let change = buffer.changed_since(before.version()).expect("the version is the buffer's own").expect("the text was edited");

        // Act
        let update = document.classify(&edited, Some(change));

        // Assert
        let text = edited.to_text();
        let bytes = classification_after_update(&earlier, change, text.len(), &update);
        assert_eq!(classifications_of(&text, &bytes, "string name", "string"), Ok(vec![Some(Classification::KEYWORD)]), "case: {case}");
        assert_eq!(classifications_of(&text, &bytes, "\"oak\"", "\"oak\""), Ok(vec![Some(Classification::STRING)]), "case: {case}");
        assert_eq!(classifications_of(&text, &bytes, "\"oak\";", ";"), Ok(vec![Some(Classification::PUNCTUATION)]), "case: {case}");
    }
}

/// Covers SYNTAX-004.
#[test]
fn classify_when_a_statement_is_typed_should_classify_the_typed_text() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let mut buffer = TextBuffer::new(TYPING_SAMPLE);
    let before = buffer.snapshot();
    let earlier = classification_of_each_byte(TYPING_SAMPLE.len(), &document.classify(&before, None));
    let statement = TYPING_SAMPLE.find("Fill(count);").expect("the sample calls `Fill`");
    let edited = buffer.apply(&[TextEdit::insert(ByteOffset::new(statement), "if (count > 0) ")]).expect("inserting inside the text is valid");
    let change = buffer.changed_since(before.version()).expect("the version is the buffer's own").expect("the text was edited");
    let cases = [
        ("if (count", "if", Classification::KEYWORD_CONTROL),
        ("if (count", "(", Classification::PUNCTUATION),
        ("count > 0", ">", Classification::OPERATOR),
        ("> 0)", "0", Classification::NUMBER),
        ("0) Fill", ")", Classification::PUNCTUATION),
        ("void Fill", "void", Classification::KEYWORD),
        ("Fill(count);", ";", Classification::PUNCTUATION),
    ];

    // Act
    let update = document.classify(&edited, Some(change));

    // Assert
    let text = edited.to_text();
    let bytes = classification_after_update(&earlier, change, text.len(), &update);
    for (context, needle, expected) in cases {
        assert_eq!(classifications_of(&text, &bytes, context, needle), Ok(vec![Some(expected)]), "case: `{needle}` in `{context}`");
    }
}

/// Covers SYNTAX-005.
#[test]
fn classify_when_a_line_has_thousands_of_characters_should_classify_it_to_its_end() {
    // Arrange
    let classifier = CSharpClassifier::new().expect("the C# grammar and query load");
    let mut document = classifier.start_document();
    let text = format!("class Shelf\n{{\n    void Fill()\n    {{\n        string text = \"{}\"; int last = 42; // end\n    }}\n}}\n", "word ".repeat(1_000));
    let snapshot = TextSnapshot::new(&text, TextVersion::default());
    let cases = [
        ("int last", "int", Classification::KEYWORD),
        ("int last", "last", Classification::VARIABLE_LOCAL),
        ("42", "42", Classification::NUMBER),
        ("42;", ";", Classification::PUNCTUATION),
        ("// end", "// end", Classification::COMMENT),
    ];

    // Act
    let update = document.classify(&snapshot, None);

    // Assert
    let bytes = classification_of_each_byte(text.len(), &update);
    assert!(text.lines().any(|line| line.chars().count() > 4_000), "the sample has a line of several thousand characters");
    for (context, needle, expected) in cases {
        assert_eq!(classifications_of(&text, &bytes, context, needle), Ok(vec![Some(expected)]), "case: `{needle}` in `{context}`");
    }
}
