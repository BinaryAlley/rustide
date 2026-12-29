# C# code coloring

Observed in: Visual Studio 2022 Community (version not recorded), Windows, Dark theme, default editor font and colors
Observer: agent session, 2026-12-18; revised by an agent session, 2026-12-18, from the capture of the options page and
the operator's decision on the defaults (SYNTAX-073)
Sources: our own sample C# files, opened in the product as loose files (not part of any project) and captured with
only the product's window in the picture (captures not kept in the repository)

## Summary

The text editor draws C# code in colors that tell the reader what each piece of text is: a keyword, a string, a
comment, the name of a class, of a method, of a local variable, and so on. A programmer relies on these colors all the
time, to read code quickly and to notice mistakes (a name that stays uncolored did not resolve; a string that runs on
colors everything after it). This spec lists every kind of C# text that gets a color of its own, says which colors
come from the text alone and which need the program to be understood, and covers what happens while typing. Rustide
colors in two passes (AGENTS.md rule 4): a syntax pass in the frontend at once, then a semantic pass when the language
host's classification arrives. The colors themselves are Dark theme tokens in
[../theme/dark.md](../theme/dark.md) (THEMEDARK-066 to THEMEDARK-091); this spec names a kind and its token, never a
literal color, so that other themes and other languages can reuse the same kinds.

Each requirement names its source: **observed** (seen in the product with our own sample files) or **inferred** (a
reading of the evidence that the operator should confirm).

**How the sample was set up.** The samples were loose files. The product resolved every name declared in the same file
and gave it its semantic color, but it had no framework references, so names from the .NET libraries (such as
`Console`, `List<T>` or `Attribute`) stayed plain text, as every name that does not resolve does (SYNTAX-006). The
samples therefore declared their own class, record, struct, ref struct, record struct, interface, enum, delegate,
attribute class, static class with an extension method, event, constant, generic type and so on, so each kind was
seen. In a project the name of a library's symbol has the color of its kind, as a name declared in the file does
(observed 2026-12-24, question 1). Code analysis does not run on loose files, so fading of unnecessary code was seen in a
project (SYNTAX-085).

**Names used below.** Each kind has a short name of our own, used in the requirements and as the theme token's role.
The product's own labels for these kinds in its options were not recorded.

## Requirements

### Two passes

- **SYNTAX-001** — Coloring changes only the color of the text. No kind is drawn bold or italic, and the font, size and
  position of every character are the same as in uncolored text (EDITOR-027) (observed). Two decorations come on top,
  which change none of this: the underline of a link (SYNTAX-069) (observed) and the line through an obsolete name
  (SYNTAX-073).
- **SYNTAX-002** — The first frame that shows a newly opened C# document is already colored by the syntax pass: every
  kind marked "syntax pass" in the requirements below has its color in that frame (observed: a capture taken about a
  quarter of a second after the file was opened, before the semantic colors arrived, showed them all).
- **SYNTAX-003** — The kinds marked "semantic pass" below get their color when the language host's classification
  arrives. Until then their text is drawn as the syntax pass left it, which for a name is plain code text
  (THEMEDARK-070). When the classification arrives, the visible text changes to its new colors with no other visible
  change: nothing moves and no other text changes (observed: all the semantic colors appeared together between one
  capture and the next, a quarter of a second apart, between a quarter and half a second after opening a file of about
  200 lines; this timing is recorded for reference and is not a requirement). That the change is drawn in a single
  frame, without fading in, is inferred from those captures.
- **SYNTAX-004** — Editing recolors the edited text in the first frame after the keystroke, by the syntax pass. The
  semantic colors of the edited text follow when the language host's new classification arrives (observed: typing
  `/*` turned the rest of the file into comment color within a tenth of a second; a parameter name typed into a line
  had its parameter color a few seconds later, the earliest moment captured).
  *Revised (2026-12-24; before, what the edited line shows in the meantime was open):* until the new classification
  arrives, names keep the semantic colors they had, on the edited line too, moved along with their text (observed,
  question 6).
  - A name that is edited keeps its color as a whole, with the letters typed into its middle (observed), at its start or at
    its end, as long as what stands there is still one name. A character that splits it leaves both parts their color
    (decision).
  - Where the syntax pass now says something else than a name, its color shows at once: in a comment, a string, a
    keyword or a number that the edit has made, on every line it reaches (SYNTAX-080, SYNTAX-081) (decision).
  - Text that is new and does not touch a colored name has the color of the syntax pass only. Undo, redo and Replace All
    follow the same rule as typing (decision). A whole name that an undo or redo brings back may have its earlier color at
    once or be plain until the classification arrives (decision).
  - A color that gave way to a comment or a string is there again when what began it is taken back (decision).
  - Nothing of this waits for the language host, and a classification for an older version never takes the place of what
    a newer one said (AGENTS.md rules 24 and 25).
- **SYNTAX-005** — Colors apply over the whole length of a line, however long. A line of about 4,300 characters was
  colored by both passes up to its last character (observed).
- **SYNTAX-006** — A name the language host cannot resolve, such as an undeclared name or a member of an unresolved
  type, stays plain code text (THEMEDARK-070) after the semantic pass. It is never given a guessed kind (observed).
- **SYNTAX-082** — **When the colors by meaning do not come**, the user learns it (decision, 2026-12-19; AGENTS.md
  rules 26 and 30). If the language host cannot be started, cannot load the solution, or cannot load a project of it,
  the status bar says once for each opening of the solution what does not work and why, with the way out when it is known:
  "Colors by meaning and completion are off, because no .NET SDK was found. Install one from
  https://dotnet.microsoft.com/download and open the solution again." When a `global.json` asks for a version that is not
  installed, the reason names the version and the file. A file above the solution's folder is named without its folder,
  such as "the global.json 2 folders above the solution's folder", because agents read the reason too (decision,
  2026-12-26). For projects: "3 projects could not be loaded, so
  colors by meaning and completion are missing there.", with the reasons in the Output window. Agents read the same in
  the state of the solution. What Rustide itself can color stays.
- **SYNTAX-083** — **The colors by meaning follow what Rustide knows** (operator, 2026-12-19: files that were opened
  before the solution was loaded stayed without them until they were opened again). Whenever the language services know
  more or something else than before, above all when the solution has been loaded, when a project was loaded again,
  after packages were restored (RESTORE-012) and after Rustide changed files that are not open (DIAG-015),
  every open document gets its new colors by itself: those on screen at once, the others when they are shown. Until the new colors are there the old ones stay, so nothing flickers. Text,
  carets, selections, scroll position and the steps of Undo do not change. A completion list that is open stays.
  A request that fails does not count as answered: the lines are asked for again, at the earliest one second later. For a
  document on screen Rustide does so by itself after that second, also when nothing else happens; a hidden one is asked
  for when it is shown. After
  three failures in a row they are asked for again only once the text, what the language host knows or the host itself has
  changed, so that a host that always fails is not asked with every frame. A request that Rustide cancelled itself is no
  failure and is asked again as soon as it is needed (decision, 2026-12-19).
- **SYNTAX-084** — **What is on screen comes first** (decision, 2026-12-19). While a solution is being loaded for the
  language services, the projects of the open documents and what they need are loaded before all others, those of the
  documents on screen first. Their colors and completion come as soon as that is done, not only when the whole solution
  is there (measured with 77 small projects on a busy computer: 2 to 12 seconds against 18 to 35). A document that is
  opened meanwhile moves its project to the front. At the end everything is as if it had been loaded at once.
- **SYNTAX-093** — **An opened file gets its colors by meaning without a pause** (operator, 2026-12-29: coloring and the
  numbers of references felt slow when a file was opened). Waiting until the text and the view stay still is for typing and
  scrolling. For the text as it was opened Rustide asks at once, and once more at once when the editor has its size and
  shows other lines than those asked about. The language host loads what it needs for coloring while it loads the first
  solution, so that the first file does not wait for that (decision, 2026-12-29).
- **SYNTAX-094** — **Opening or closing a file changes nothing that is known** (decision, 2026-12-29). When the text of an
  opened document is that of the file as the host knows it, and when the file of a closed document has the text the
  document had, the host goes on with everything it has worked out, for this project and for all that need it.
- **SYNTAX-007** — Text keeps its colors on the caret's line, inside the selection (the selection fill,
  THEMEDARK-056, is drawn behind it; EDITOR-034) and inside the highlight that marks other references to the name at
  the caret (observed: colors measured inside a selection were unchanged).
- **SYNTAX-008** — The semantic pass colors the whole document, not only the lines in view (operator, 2026-12-18:
  the product colors a file once, when it is opened). When a document opens, its whole text is classified by meaning;
  text scrolled into view after the classification arrived is drawn with its semantic colors in the first frame that
  shows it, with no request made for it. After an edit, the whole text is classified again, since an edit can change
  the meaning of names elsewhere in the file. Rustide asks for the lines in view first and the rest of the text after
  them, so the visible text gets its colors as early as before (inferred: Rustide's own order). While the text is still
  being classified, scrolling makes the lines then in view come next (inferred). Scrolling alone never asks the
  language host for anything once the current text has been classified (inferred).

### Keywords

- **SYNTAX-010** — **Keyword** (THEMEDARK-066), syntax pass. Every C# keyword not listed in SYNTAX-011, including
  (observed): the built-in type keywords (`int`, `long`, `double`, `decimal`, `float`, `char`, `bool`, `string`,
  `object`, `void`); modifiers (`public`, `private`, `static`, `readonly`, `const`, `sealed`, `abstract`, `override`,
  `partial`, `required`, `async`, `ref`, `out`, `in` and `params` on parameters, `file`, `unsafe`, `implicit`);
  `namespace`, `using` (as a directive, in `using static`, and as a statement), `class`, `struct`, `record`,
  `interface`, `enum`, `delegate`, `event`, `operator`; `new`, `this`, `base`, `null`, `true`, `false`, `default` as
  a value (`default` and `default(int)`), `typeof`, `sizeof`, `nameof`, `is`, `as`, `and`, `or`, `not`, `with`,
  `lock`, `checked`, `unchecked`, `fixed`, `stackalloc`; and these contextual keywords where they act as keywords:
  `var`, `dynamic`, `get`, `set`, `init`, `add`, `remove`, `value` inside an accessor, `where` and `notnull` and
  `unmanaged` in constraints, `global` before `::`, the discard `_`, `return` as an attribute target (`[return: X]`),
  the `u8` suffix of a UTF-8 string, and the query keywords `from`, `in`, `let`, `where`, `join`, `on`, `equals`,
  `orderby`, `ascending`, `descending`, `group`, `by`, `into` and `select`. In a project `nint` and `nuint` are keywords
  too (observed 2026-12-24); the syntax pass colors them at once, since their text alone nearly always decides it
  (decision).
- **SYNTAX-011** — **Control keyword** (THEMEDARK-067), syntax pass: `if`, `else`, `switch` (statement and
  expression), `case`, `default` as a switch label, `for`, `foreach`, `in` inside a `foreach`, `while`, `do`, `break`,
  `continue`, `goto`, `return`, `try`, `catch`, `finally`, `throw`, `yield`, `await`, and `when` (in a `catch` filter
  and in a switch case guard) (observed). `using`, `lock` and `checked` statements, and `in` inside a query, are plain
  keywords, not control keywords (observed).
- **SYNTAX-012** — `var` and `dynamic` are keyword-colored only once the semantic pass confirms they name the
  inferred or dynamic type; until then the syntax pass may leave them plain (observed: `dynamic` in a local
  declaration and `var` in a `foreach` changed from plain to keyword when the semantic colors arrived, while `var` in a
  local declaration with an initializer was keyword-colored in the first frame). `nameof` is also colored by the
  semantic pass (observed). Whether Rustide's syntax pass should color them at once is question 4.
- **SYNTAX-013** — A verbatim identifier such as `@if` is colored as the kind of name it is, the `@` included
  (observed: a local named `@if` in local color).

### Operators and punctuation

- **SYNTAX-015** — **Operator** (THEMEDARK-068), syntax pass: assignment and compound assignment (`=`, `+=`), the
  arithmetic, comparison, increment and decrement operators, unary minus, `=>` (in lambdas, expression bodies and
  switch arms), `?.`, `??`, `::`, the member access dot, the `?` of a nullable type, the `*` of a pointer type, and the
  `~` of a finalizer (observed).
- **SYNTAX-016** — **Punctuation** (THEMEDARK-069), syntax pass: `;`, `,`, `(`, `)`, `[`, `]`, `{`, `}`, the angle
  brackets around type parameters and type arguments, and `:` wherever it is not part of an operator (base list,
  constraint, constructor initializer, case label, named argument, tuple element, attribute target, the alignment
  and format separators of an interpolation hole) (observed).
- **SYNTAX-017** — **User-defined operator use**, semantic pass: in an expression that calls a user-defined operator
  (for example `a + b` where `+` is declared by `a`'s type), the operator token has the method color
  (THEMEDARK-084). The operator symbol in the declaration `operator +(...)` stays an operator (THEMEDARK-068), and
  `operator` itself is a keyword (observed).

### Numbers, strings and characters

- **SYNTAX-020** — **Number** (THEMEDARK-072), syntax pass: the whole numeric literal, including a `0x` or `0b`
  prefix, digit separators, the decimal point, an exponent and a type suffix (`L`, `m`, `f`) (observed).
- **SYNTAX-021** — **String** (THEMEDARK-073), syntax pass: the whole of a regular string, a verbatim string with its
  `@`, an interpolated string's `$`, `$@` or `$$` prefix, its quotes and its literal text, a raw string with its
  `"""` delimiters and content, a character literal with its quotes, and the quoted part of a UTF-8 string (its `u8`
  suffix is a keyword, SYNTAX-010) (observed).
- **SYNTAX-022** — **String escape** (THEMEDARK-074), semantic pass: in a regular string or character literal, the
  backslash and the characters it escapes (`\t`, `\n`, `\"`); in a verbatim string, each doubled quote `""`; in an
  interpolated string, each doubled brace `{{` and `}}`. A backslash in a verbatim string is ordinary string text, and
  a single brace inside a `$$` raw string is ordinary string text (observed). The escapes appeared only with the
  semantic colors; before that they were string color (observed). Whether Rustide's syntax pass should color them at
  once is question 4.
- **SYNTAX-023** — **Interpolation hole**: the braces that open and close a hole (including the `{{` and `}}` of a
  `$$` raw string) are punctuation, and the expression inside is colored like any other code by both passes; the
  alignment's comma and `:` are punctuation, its number is a number and a minus sign before it an operator; the
  format specifier after the `:` (for example `D3`) is string color (observed).
- **SYNTAX-024** — **Raw string indentation guide**: on each content line of a multi-line raw string, a vertical line
  1 px wide at 100% zoom (THEMEDARK-087) is drawn through the middle of the character cell just left of the column
  where the closing `"""` starts, which is the indentation the compiler removes. It covers each content line's height,
  starting a little below the top of the first content line and ending at the top of the closing line, and is not
  drawn on the opening or closing line (observed, one content line: at 200% zoom the line was 2 px wide and started
  6 px below the content line's top).

### Comments

- **SYNTAX-030** — **Comment** (THEMEDARK-075), syntax pass: `//` and `/* */` comments, their delimiters included
  (observed).
- **SYNTAX-031** — **Documentation comment** (THEMEDARK-076), syntax pass: in a `///` comment, the `///` marker, the
  `<`, `>`, `/` and names of tags, the text between tags, entity references such as `&amp;`, XML comments `<!-- -->`,
  the `<![CDATA[` and `]]>` markers, and the `=` between an attribute's name and value (observed). Text and markup
  share the one color.
- **SYNTAX-032** — **Documentation comment attribute** (THEMEDARK-077): an attribute's name and its quotes, and a
  value that names no symbol (such as a `lang` value) (observed).
- **SYNTAX-033** — The value of a `cref` attribute, and of the `name` attribute of `param` and `typeparam` tags, is
  colored by the semantic pass as the symbol it names: a class name in class color, a type parameter in type parameter
  color, and plain code text when it names nothing that resolves. The quotes stay attribute color (observed). Until the
  semantic colors arrive the values are plain code text too, between quotes that have the attribute color from the start
  (observed 2026-12-24), so a value that names nothing never changes its color. The `name` of `paramref` and
  `typeparamref`, which names the same symbols, is colored in the same way (decision).
- **SYNTAX-034** — **Documentation comment CDATA content** (THEMEDARK-078): the text between `<![CDATA[` and `]]>`
  (observed).

### Preprocessor directives and inactive code

- **SYNTAX-040** — **Preprocessor keyword** (THEMEDARK-079), syntax pass: the `#`, the directive's name (`define`,
  `undef`, `if`, `else`, `endif`, `region`, `endregion`, `nullable`, `pragma`, `warning`) and keyword arguments such as
  `enable` after `#nullable` and `warning disable` after `#pragma`. The rest of the line (a symbol name, a warning
  code, a region's name, the message of `#warning`) is plain code text (THEMEDARK-070) (observed).
- **SYNTAX-041** — **Inactive code** (THEMEDARK-080), syntax pass: every line that conditional compilation excludes
  (for example the `#else` branch when the `#if` symbol is defined by a `#define` in the file) is drawn entirely in
  this one color, without any other kind's color. The directive lines themselves follow SYNTAX-040 (observed).
- **SYNTAX-042** — A collapsed region's box shows its text in the uniform gray of EDITOR-089 (THEMEDARK-058), without
  code colors (observed, as EDITOR-089 already says).

### Names of types and namespaces

Type names get their color wherever they appear: in their declaration, as a base type, in a constraint, as a type
argument, after `new`, in `typeof`, in a `catch`, in a cast or pattern, as the left side of a static member access
(`Tools.Max`, `Shade.Light`), in an attribute (`[Mark]` for a class named `MarkAttribute`), as a `using static`
target, as a `using` alias's name and wherever the alias is used, and as the name of a constructor or finalizer. The
name in a type's own declaration is colored by the syntax pass; every other occurrence, including the name of a `using`
alias in its own directive, by the semantic pass (observed). For constructor and finalizer names the first frame was
not captured.

- **SYNTAX-050** — **Class name** (THEMEDARK-081): classes, including static, abstract, sealed, partial, `file` and
  attribute classes (observed).
- **SYNTAX-051** — **Record class name** (THEMEDARK-081): `record` and `record class` types (observed for `record`).
- **SYNTAX-052** — **Delegate name** (THEMEDARK-081) (observed).
- **SYNTAX-053** — **Struct name** (THEMEDARK-082): structs, including `ref struct` (observed).
- **SYNTAX-054** — **Record struct name** (THEMEDARK-082) (observed).
- **SYNTAX-055** — **Interface name** (THEMEDARK-083) (observed).
- **SYNTAX-056** — **Enum name** (THEMEDARK-083) (observed).
- **SYNTAX-057** — **Type parameter name** (THEMEDARK-083): in the declaration's angle brackets, in constraints, in
  member signatures and bodies (observed).
- **SYNTAX-058** — **Namespace name** (THEMEDARK-071): in `namespace` declarations, `using` directives, qualified
  names and after `global::` (observed). Each part of a dotted name is a namespace name; the dots are operators.

### Names of members, locals and parameters

- **SYNTAX-060** — **Method name** (THEMEDARK-084): method declarations (syntax pass) and calls (semantic pass),
  whether static, instance, `override` or `async`, including generic calls (`Pick<int>(1)`), local functions, and the
  invocation of a delegate's method (`Invoke`) (observed). **Extension method name** (THEMEDARK-084): an extension
  method, in its declaration and when called through instance syntax (observed).
- **SYNTAX-061** — **Parameter name** (THEMEDARK-085): parameters of methods, constructors, operators, indexers,
  lambdas and record primary constructors, and the name of a named argument (`k: 3`) (observed). A method's
  parameters are colored in their declaration by the syntax pass and in every use by the semantic pass (observed);
  for lambda parameters the captures did not show which occurrence the syntax pass colors.
- **SYNTAX-062** — **Local name** (THEMEDARK-085): local variables, including those declared with `var`, in `for`,
  `foreach`, `using` and `fixed` statements, `catch` variables and pattern variables (`int n`, `Spot spot`)
  (observed). A local declaration's name is colored by the syntax pass and every use by the semantic pass (observed);
  for pattern variables the captures did not show which occurrence the syntax pass colors. A local *constant* is a
  constant, not a local (SYNTAX-063) (observed).
- **SYNTAX-063** — Names that have no color of their own in the Dark theme, each still its own kind and token
  (THEMEDARK-071): **field name** (including static, readonly and constant fields), **property name** (including
  properties set in an object initializer or a `with` expression, and a record's positional properties), **event
  name**, **constant name** (constant fields and local constants), **enum member name**, **label name** (at the label
  and after `goto`), **query range variable name** (`from x in`, `let y`, `into g`, `join b`) and **tuple element
  name** (observed).
- **SYNTAX-064** — Static members and static classes have no color different from instance members and other classes
  (observed for a static field, static method, static property and static class).

### Links and embedded languages

- **SYNTAX-069** — **Link** (THEMEDARK-086): an `http` or `https` URL inside a comment, a documentation comment
  (including an `href` value) or a string literal is drawn in the link color with an underline of the same color. The
  underline is 1 px thick at 100% zoom (2 px at 200%, the lower one fainter) and sits just below the text's baseline,
  about four fifths of the way down the line. The link color and underline cover only the URL; the text around it
  keeps its kind's color (observed). What a click or Ctrl+click on a link does is out of scope.
- **SYNTAX-070** — A string literal that is a regular expression is colored as one:
  **regex anchor and quantifier** (`^`, `$`, `+`, `*`; THEMEDARK-088), **regex character class and escape** (`[`,
  `]`, the `-` of a range, `\d`, `\s`; THEMEDARK-089), **regex group** (the parentheses, `?<` and `>` and the group's
  name, and the `|` between alternatives; THEMEDARK-090); the remaining characters (literal characters such as the `a`
  and `z` of `[a-z]`) and the string's own quotes and `@` keep string color (observed). A string literal is one
  - on the line after a `// lang=regex` comment (observed); or
  - when it is the pattern given to a regular expression API, such as `Regex.IsMatch`, `Regex.Replace` or `new Regex`,
    without any comment (observed 2026-12-24). That is so for a parameter that its library marks as a regular expression
    with .NET's public `StringSyntax` attribute, and for the `pattern` of the methods and constructors of .NET's `Regex`
    class also where an older library has no such mark (decision).

  Any other string keeps string color: a replacement text, and a pattern that is only assigned to a variable (observed
  2026-12-24).
- **SYNTAX-071** — A string literal that is JSON is colored as JSON: **JSON property
  name** with its quotes (THEMEDARK-091), `true` (and, inferred, `false` and `null`) as keywords, numbers as numbers,
  and `{`, `}`, `[`, `]`, `:` and `,` as punctuation; the string's own delimiters keep string color (observed). A string
  literal is JSON
  - on the line after a `// lang=json` comment (observed); or
  - without a comment when its text looks like JSON, wherever the string stands (observed 2026-12-24 for a string with
    one object, assigned to a variable). It looks like JSON when the whole text is valid JSON and is an object with at
    least one property, or an array that holds such an object (decision). Formats such as `"{0:D3} {1}"` and
    `"yyyy-MM-dd"` do not, and stay string color (observed 2026-12-24).

  The quotes of a property name have its color also where the string has to escape them (`\"a\"`; observed 2026-12-24).
  In general a part of a regular expression or of JSON has its own color rather than that of an escape it is written
  with (inferred).
- **SYNTAX-072** — Regular expression and JSON coloring belong to the semantic pass (inferred: they come from the
  language host, like the string escapes of SYNTAX-022; they were not seen before the semantic colors arrived). Each can
  be switched off (SYNTAX-091).
- **SYNTAX-073** — **Obsolete names are struck out** (capture: the options page has "Strike out obsolete symbols", on).
  The name of a type or member that is marked as obsolete is drawn with a line through it wherever the code names it.
  Only the name is struck, not the dots or type arguments around it; it keeps the color of its kind, and the line has
  that color (decision). Whether it is struck at its declaration too follows what the language service reports
  (decision).
  - The line is 1 px thick at 100% zoom, grows with the zoom like the underline of SYNTAX-069, and runs through the
    middle of the lower-case letters (decision; not captured).
  - It belongs to the semantic pass, because only the language service knows what is obsolete (inferred). It is an
    addition to a name's kind, not a kind of its own. Until the language host reports it, nothing is struck, and the
    option is in the not-implemented red (AGENTS.md rule 30).
  - It is the setting `csharp.strike-out-obsolete-symbols`, on by default (operator, 2026-12-18), which agents may
    change. Off, the names look like any other.

### Unnecessary code

- **SYNTAX-085** — **Unnecessary code is faded**, semantic pass (observed 2026-12-24, in a project). Each piece of it keeps
  the color of its kind, but darker, as if it were partly see-through. The step is the same for every kind of text;
  the fading itself strikes and underlines nothing. Measured in the Dark theme:

  | Text | Usual | Faded |
  |---|---|---|
  | keyword | #569CD6 | #3A6A9B |
  | plain text and punctuation | #DCDCDC | #A1A1A1 |
  | class name | #4EC9B0 | #35907A |
  | method name | #DCDCAA | #A1A175 |
  | parameter name | #9CDCFE | #6AA1C1 |

  Faded are:
  - an unused `using` directive, from `using` to its `;`;
  - a redundant cast: both brackets and the type, not the value;
  - an unneeded `this.`: only the word `this`, not the dot;
  - a statement that can never run, such as one after a `return`: all of it.

  Like an obsolete name (SYNTAX-073), it is an addition to a kind, not a kind of its own. Until the language host reports
  it, nothing is faded.
- **SYNTAX-086** — **What counts as unnecessary** (decisions, 2026-12-24, where nothing else is said). Only code of which
  the language host is sure is faded, and only in a file of a project; in a file outside a project nothing is (inferred:
  the analysis did not run on loose files).
  - **Unused `using`**: also one that gives another name to a type or namespace, and a `using static`, each up to its `;`
    and without a comment after it. A directive is used when anything in the file needs it: code, an attribute, or the
    `cref` of a documentation comment. A `global using` is never faded, because other files may need it.
  - **Redundant cast**: one without which the program does exactly the same. A cast that changes the value or its type,
    or that decides which method is called, is not faded. Of casts that need each other, as in `(object)a == (object)b`,
    where one could go but not both, none is.
  - **Unneeded `this`**: one without which the name means the same member. It is needed where a parameter or a local
    variable has the member's name, before an extension method, and where it is the object itself.
  - **Statement that can never run**: one after a `return`, `throw`, `break` or `continue`, or below a condition that is
    always false. Every such statement is a piece of its own, from its first character to its last. The braces of the block
    around it stay as they are, and so do comments between statements. A statement inside another one that can never
    run is no piece of its own. A local function after a `return` can still be called and is not faded; nor is a
    statement with a label that a `goto` reaches.
  - Errors in the file do not switch the fading off: what is sure in the rest of the file is still faded.
- **SYNTAX-087** — **Fading is asked for on its own** (decision, 2026-12-24). To find unnecessary code the whole document has
  to be analyzed, so it is a request of its own to the language host, for one document in one version. Colors never wait
  for it, in the frontend or in the language host (AGENTS.md rule 24). It is asked for when a document is shown, and again
  when its text has changed or the language services know something else than before (SYNTAX-083). A request whose answer
  is no longer needed is cancelled: when the text has changed, when the document is closed, and when a newer request takes
  its place (AGENTS.md rule 26). A request that fails is repeated by the rules of SYNTAX-083 and changes no color. If the
  language host is slow, hangs or has ended, the document is colored and edited as usual, only without new fading.
  When a peek view shows the document too, only the editor of the document asks, as DIAG-012 says (decision, 2026-12-25).
- **SYNTAX-088** — **Fading moves with its text** (decision, 2026-12-24). An edit removes the fading of every piece that it
  touches, at once; the other pieces move along with their text. An edit touches a piece when it changes something inside it
  or directly at one of its ends. An answer for an older version is moved forward to the current one by the same rule, or
  dropped when that cannot be done (AGENTS.md rule 25); it never takes the place of an answer for a newer version. When a
  new answer comes, it replaces all fading of the document in one frame.
- **SYNTAX-089** — **Settings of fading** (decision, 2026-12-24), both on by default (operator's values), which agents may
  change:
  - `csharp.fade-out-unused-usings` for unused `using` directives;
  - `csharp.fade-out-unreachable-code` for statements that can never run.

  Redundant casts and unneeded `this` have no setting and are always faded. Every piece comes with what it is, so a
  changed setting shows at once in all open documents, without a new request. A cast inside a statement that can never run
  is a piece of its own too, so that it stays faded when the setting for the statement is off. The option "Fade out
  unused members" is in the not-implemented red (AGENTS.md rule 30), because its behavior was not observed.
- **SYNTAX-090** — **Fading is one step** (decision, 2026-12-24): the text is drawn see-through, by the one theme token
  THEMEDARK-550, over the color that it has anyway, whatever its kind. Text in two pieces, such as a cast in a statement
  that can never run, is faded once. Backgrounds, the selection, marks and squiggles are not faded. Agents read in the state of
  the document which text is faded and why.
- **SYNTAX-091** — **Regular expressions and JSON can be left uncolored** (decision, 2026-12-24). Two settings, both on by
  default (operator's values), which agents may change:
  - `csharp.colorize-regular-expressions` for SYNTAX-070;
  - `csharp.colorize-json-strings` for SYNTAX-071.

  With a setting off, such a string is a string like any other, its escapes included (SYNTAX-022), also below a `lang=`
  comment. Each setting is independent of the other. When one changes, all open documents get their new colors by the rules
  of SYNTAX-083: at once on screen, the others when they are shown, and the old colors stay until then.
- **SYNTAX-092** — **Messages to the language host** (decision, 2026-12-24; AGENTS.md rule 26). They come with version 16 of
  the protocol.
  - The request for colors says whether to color regular expressions and whether to color JSON. Both must be given.
  - The request for unnecessary code names the document and the version. The answer is either the pieces, or cancelled, or
    failed with the reason, as for colors: a version that the language host does not have, or a document that is not
    open, is answered as cancelled.
  - Each piece has its place and its kind: unused `using`, redundant cast, unneeded `this`, or unreachable statement. The
    pieces come in the order of the text; of two that begin at the same place the longer one is first. A piece may lie
    inside another, but no two overlap only in part, and none is empty. The frontend leaves out a piece that does not fit
    the text of its version, such as one that ends past it or inside a character, and keeps the others.
  - Every request is answered exactly once, a cancelled one too.

### Typing

- **SYNTAX-080** — While a regular string has no closing quote, the string color runs from the opening quote to the
  end of the line, and the following lines keep their own colors (observed). Typing the opening quote normally inserts
  the closing one too (the editor's automatic closing of quotes, not part of this spec); the case arises when the
  closing quote is deleted.
- **SYNTAX-081** — Typing `/*` without a closing `*/` turns everything from the `/*` to the end of the document into
  comment color in the first frame after the keystroke; closing the comment or deleting the `/*` restores the colors
  below it (observed for the first; the second inferred). The product also gave the open comment's line an expander
  glyph, making the multi-line block comment a collapsible region; regions belong to
  [text-editor.md](text-editor.md), which does not yet list block comments among them (observed).

## Measurements

| Item | Value | How measured |
|---|---|---|
| All code colors | THEMEDARK-066 to THEMEDARK-091 | most common color inside each token's glyphs at 200% zoom, our own captures; see [../theme/dark.md](../theme/dark.md) |
| Selection fill behind colored code | #264F78 (THEMEDARK-056); glyph colors inside it unchanged | same method, a four-line selection over keywords, a local, a comment and embedded regular expression and JSON |
| Delay from opening a file to semantic colors | 0.25–0.5 s for a 200-line loose file | captures every quarter of a second after opening; for reference only (AGENTS.md rule 41) |
| Link underline | 1 px at 100% (2 px at 200%), at 27 of 34 px from the line's top at 200% zoom | pixel rows of our own capture |
| Raw string indentation guide | 1 px at 100% (2 px at 200%), centered in the cell left of the closing delimiter's column | pixel columns of our own capture |
| Caret color, noted in passing | #DCDCDC, 1 px at 100% (2 px at 200%) | pixel columns at 200% zoom; THEMEDARK-057 gives a lighter estimate from a 90% capture |

## Edge cases

- **A type name used as an expression** (`Tools.Max(1, 2)`, `Shade.Light`, `global::Orchard.Roots.Tools.Max`): the
  type has its type color, the member its member color, the namespace parts are plain, the dots and `::` are
  operators (observed).
- **Generic type arguments** (`Crate<Apple>`, `Pick<int>`): each argument has its own color (a class name, a keyword);
  the angle brackets are punctuation (observed).
- **`this`, `base`, `default`, `null`, `true`, `false`**: keywords in every position, including `: this(1)` and
  `base.ToString()` (observed). `default` as a switch label is a control keyword (SYNTAX-011).
- **Code inside an interpolation hole**: colored like code outside a string (SYNTAX-023).
- **A very long line**: colored to its end by both passes (SYNTAX-005).
- **An unterminated string or comment**: SYNTAX-080 and SYNTAX-081.
- **Names that do not resolve**: plain code text (SYNTAX-006). In a loose file the library names (`Console`,
  `Attribute`, `object`'s members) stayed plain for this reason (question 1).
- **`nint` and `nuint`**: drawn as plain code text in the loose files, where the library they need was missing; in a
  project they are keywords (SYNTAX-010).
- **A documentation comment `name` that matches nothing** (a `param` tag on a class): plain code text (observed).

## Out of scope

- The highlight that marks other references to the name at the caret, the highlight of a matching brace
  ([brackets.md](brackets.md)) and of a matching `#region`/`#endregion` pair, and squiggles for errors and warnings.
  They change backgrounds and add marks, but never the text's colors (SYNTAX-007).

- Inline hints (parameter names, types) and reference hints above members.
- Code colors in other themes, and the options page where a user changes them.
- Coloring of languages other than C#. The kinds above are meant to be reused by other languages where they fit.
- The automatic closing of quotes and brackets while typing.

## Open questions

1. In a C# file that belongs to a project, do library names get the color of their kind like names declared in the
   file: `Console` and `List<T>` (class color), `DateTime` and `Span<T>` (struct color), `IEnumerable<T>` and
   `ConsoleColor` (interface and enum color), `EventHandler` and `Action` (delegate color), `ConsoleColor.Red` (enum
   member, plain), `Console.WriteLine` (method color), `string.Length` (property, plain)? A capture at 200% zoom of
   such lines would settle it.
   **Observed 2026-12-24:** Yes, each name the color of its kind, measured at 200% zoom in a file of a project:

   | Name | Color | Kind |
   |---|---|---|
   | `Console`, `List<T>`, `Regex` | #4EC9B0 | class |
   | `EventHandler`, `Action` | #4EC9B0 | delegate |
   | `DateTime`, `Span<T>`, `KeyValuePair<,>` | #86C691 | struct |
   | `IEnumerable<T>` | #B8D7A3 | interface |
   | `ConsoleColor` | #B8D7A3 | enum |
   | `Red` of `ConsoleColor.Red` | #DCDCDC | enum member, plain |
   | `WriteLine` | #DCDCAA | method |
   | `Length` of a string, `System` in a `using` | #DCDCDC | property, namespace, plain |

   These are the values of THEMEDARK-071 and THEMEDARK-081 to THEMEDARK-084. Capture 2026-12-24-00-33-33.png.
2. In a project, how is unnecessary code drawn: an unused `using` directive, a redundant cast such as `(int)42`, an
   unneeded `this.`? Please capture each at 200% or 400% zoom, so the faded color can be measured, and say whether the
   fading is the same for every kind of text in the faded span.
   **Observed 2026-12-24:** Each piece keeps the color of its kind, but darker, as if it were partly see-through; nothing
   is struck or underlined by the fading itself. Measured at 200% zoom, the color most pixels of the letters have:

   | Text | Usual | Faded |
   |---|---|---|
   | keyword (`using`, `int`, `string`, `this`) | #569CD6 | #3A6A9B |
   | plain text and punctuation (`System`, `Text`, `;`, `(`, `)`) | #DCDCDC | #A1A1A1 |
   | class name | #4EC9B0 | #35907A |
   | method name | #DCDCAA | #A1A175 |
   | parameter | #9CDCFE | #6AA1C1 |

   So the fading is one and the same step for every kind of text in the span. What is faded:
   - an unused `using`: the whole line from `using` to the `;`;
   - a redundant cast, `(int)42` and `(string)"b"`: both brackets and the type, not the value;
   - an unneeded `this.`: only the word `this`; the dot kept its operator color #B4B4B4;
   - a statement after a `return`, which can never run: the whole statement, each part in its own faded color, here with a
     green wavy line below its first name besides.
   Captures 2026-12-24-00-33-33.png and 2026-12-24-00-34-23.png (the unreachable statement, line 47).
3. In a project, are `nint` and `nuint` keyword-colored?
   **Observed 2026-12-24:** Yes, both: #569CD6. Capture 2026-12-24-00-33-33.png, line 21.
4. The product colors string escapes, `var` and `dynamic` in some positions, and `nameof` only in the semantic pass,
   although the text alone decides them. Should Rustide's syntax pass color them at once (tree-sitter can), or wait
   for the language host as the product does?
5. Is a string passed to a regular expression API (for example the pattern argument of `Regex.IsMatch`) colored as a
   regular expression without a `// lang=regex` comment, and are other embedded languages (dates, times, format
   strings) colored? A capture in a project would show it.
   **Observed 2026-12-24:** Yes for regular expressions, and JSON is recognized without a comment too:
   - The pattern given to `Regex.IsMatch`, to `Regex.Replace` and to `new Regex(...)` was colored as a regular expression,
     with the colors of SYNTAX-070: `^`, `$`, `+`, `*` in #F979AE, `[`, `]`, `-`, `\d` in #2EABFE, `(`, `)`, `?<n>` in
     #05C3BA. The `|` between two alternatives, which SYNTAX-070 does not name, looks the same green-blue as the brackets
     of a group. The replacement text (`"$1x"`) stayed string color.
   - The same pattern in a string that is only assigned to a variable stayed string color.
   - The string `"{ \"a\": 1 }"`, only assigned to a variable and without any comment, was colored as JSON: braces and `:`
     plain, `\"a\"` with its escaped quotes in #DCDCAA, `1` in number color. That the look of the text decides this is
     inferred.
   - Formats for dates and numbers were not colored: `"yyyy-MM-dd HH:mm"` given to `ToString`, `"{0:D3} {1}"` given to
     `string.Format` with its braces and numbers, and the part after the `:` in an interpolation hole were all string color.
   Capture 2026-12-24-00-33-59.png, lines 30 to 37.
   SYNTAX-070 and SYNTAX-071 follow this.
6. While typing in a line that had semantic colors, do its names keep their old semantic colors until the new
   classification arrives, or fall back to plain until then? A capture taken right after typing one character into
   the middle of a method call would show it.
   **Observed 2026-12-24:** They keep their old colors until the new classification arrives, the edited name too. A `q`
   typed into the middle of `Describe` in `plot.Describe();`: in the capture taken about 60 ms after the key, the whole
   word `Desqcribe`, the new letter included, still had the method color, and `plot` its local color; 1.5 s later the
   word, which no longer resolves, was plain and `plot` unchanged. Nothing fell back to plain in between, as far as the
   two captures tell. Captures 2026-12-24-00-35-18.png and 2026-12-24-00-35-20.png.
7. Before the semantic pass, what color are the values of `cref` and `name` attributes in a documentation comment?
   **Observed 2026-12-24:** Plain code text, #DCDCDC, for `cref` values and for the `name` values of `param` and
   `typeparam` alike; the quotes around them have the attribute color #C8C8C8 from the start. A moment later (less than 1 s)
   `Plot` turned to the class color, `number` to the parameter color and `T` to the type parameter color; a `cref` that
   names nothing stayed plain. Captures 2026-12-24-00-34-43.png (just opened) and 2026-12-24-00-34-44.png.
8. Which short labels does the product use for these kinds in its options page (Tools > Options > Environment >
   Fonts and Colors)? Not recorded; our own names are used throughout.
   **Observed 2026-12-24:** Read from the list on that page, for the kinds of this spec: Keyword; Keyword - Control;
   Operator; Operator - Overloaded; Punctuation; Identifier; Number; String; String - Verbatim; String - Escape Character;
   Comment; Excluded Code; Preprocessor Keyword; Preprocessor Text; URL Hyperlink; Unnecessary Code Diagnostics (what fades,
   answer 2); User Types - Classes, Records, Structures, Record Structs, Interfaces, Enums, Delegates, Modules, Type
   Parameters; User Members - Methods, Extension Methods, Fields, Constants, Enum Members, Properties, Events, Locals,
   Parameters, Labels, Namespaces; Symbol - Static; Regex - Alternation, Anchor, Character Class, Comment, Grouping, Other
   Escape, Quantifier, Self Escaped Character, Text; JSON in string literal - Array, Comment, Constructor Name, Keyword,
   Number, Object, Operator, Property Name, Punctuation, String, Text. The labels of the parts of a documentation comment
   were not on the pages looked at. No capture is kept, because the list also shows what is installed here.
