# Reading an expression before it is evaluated

Sources: the C# language specification for what an expression means; trials with the pinned debugger and a program of our
own on Windows (.NET 11, Debug build), 2026-12-28, for what the debugger does with it. Everything here is a decision of
2026-12-28, unless it says "tried".

## Why

The debugger evaluates only a part of C#. Some of what it does evaluate has another result than C#, without an error (tried):
a constant of an enum as an argument arrives as a meaningless number, `null` and an empty text are equal, and `&&`, `||`, `??`
and `?.` run the side that C# skips. Its messages often name a wrong reason. So the C# language service reads what the user
typed first. It gives the compiler's own message for what is wrong, and for the rest a plan of what to ask the debugger.

## Requirements

- **EXPREAD-001** — **Who uses it.** Watch, Quick Watch and values typed into a row (VARIABLES-080 to VARIABLES-123) from the start; the
  Immediate window after them. A condition of a breakpoint that the debugger checks itself goes to it as typed (BREAKPOINT-083).
  DEBUGRUN-151 stays in force for every text that a plan sends.
- **EXPREAD-002** — **What the user sees.** The expression stays as it was typed, everywhere. Neither the plan nor a form made for the
  debugger is shown, copied, stored or told in a state.
- **EXPREAD-003** — **Same meaning.** A plan gives the value that C# gives, runs what C# runs, once and in its order, and skips what C#
  skips. An expression for which the host knows no such plan is not sent: the row says that the debugger cannot evaluate it, and names
  what it is that cannot be done (EXPREAD-014).
- **EXPREAD-004** — **Without the language service.** When it does not know the place, has stopped, or has not answered after 2 seconds, the
  expression goes to the debugger as it was typed, provided that the syntax shows only names, members, elements, literals and arithmetic
  or comparisons of these. Anything else says that the language service is needed for it and is not there. Rows are read again when it is back.
  Two things need it although their syntax is plain: a comparison by `==` or `!=` with `null` or with a text, because the debugger takes an empty text for
  `null` (EXPREAD-003), and a value that is to be set, because the debugger would convert it in its own way. A solution that is still being loaded counts as a
  service that does not answer, at once and without the 2 seconds. An answer that comes after them is kept, and rows are read again then too. A plan
  beyond the limits, and an expression that the host could not read because of a defect, are told and never sent as typed.
- **EXPREAD-005** — **When it is read again**: when the expression, the method or the statement of the current frame, or the text of its file changes. Up
  to 1,000 answers are kept for a session, so that a pause at the same statement asks nothing. The host stays the only one who judges: the
  frontend never repairs a plan.

### The message

- **EXPREAD-010** — `readExpressionRequest` has `requestId`; `path` of the source file of the frame, and `version`, which is `null` when the file is not
  open; `line` and `column` of the current statement, counted from 0, the column in UTF-16 code units; `expression`, of at most 4,096 code
  units; and `value`, `null`, or the text of a value that is to be set to the expression, of the same length at most. A longer text is `failed`. It is read as if it stood directly before that
  statement, so that all variables of the frame are known that are in scope there.
- **EXPREAD-011** — `readExpressionResponse` has `requestId` and an `outcome`, whose `kind` is one of:
  - `readable`, with `symbol`, `type`, `hasEffects`, `canBeSet` and `plan`;
  - `notEvaluable`, with `symbol`, `type`, `hasEffects`, `canBeSet` and `construct` (EXPREAD-014);
  - `wrong`, with `message` and `code`, such as `CS0103`, of the first error of the compiler, and `start` and `end` in the text; `isInValue` tells
    whether that is the `value` or the `expression`;
  - `unknownPlace`: the host does not know the file, whatever the version, or the line is outside of it;
  - `cancelled`, also for a version that the host does not have, which `null` is for an open file;
  - `failed`, with a `message`.
- **EXPREAD-012** — `symbol` is `variable`, `property`, `field`, `method`, `type` or `calculation`, by the outermost operation, and gives the row its icon (VARIABLES-086). `type`
  is the type as C# writes it in short, `null` for none. `hasEffects` is true for a call, an assignment, `++`, `--`, `await` and the creation of an object, wherever they stand (VARIABLES-115); reading
  a property and indexing are none. `canBeSet` is true for a variable, a field, a property with a setter that is accessible there, and an element that can be set; not for a constant, a `readonly` field
  or a variable of `foreach` or `using`.
  Brackets count for nothing. `this` and the element of an array are a `variable`, any other element a `property`. The name of a type alone is `notEvaluable` with the symbol `type`. The type of a call without a result is `void`.
  That a variable may not have a value yet (CS0165) is no error here: the paused program has something in it.
- **EXPREAD-013** — A **plan** is a tree of steps, at most 100 deep and with at most 500 steps. Each has a `kind`:
  - `ask`: has the debugger evaluate a text. `parts` is a list whose entries are a `text`, or a `step` whose result stands there as a literal: a number, a truth value, a
    character, a text or `null`; in the message such an entry is an object with either `text` or `step`. `mayBeException` is true when the value can rightly be an exception. If it is false and one comes, it was thrown, since the
    debugger tells that as a success (tried): the row then shows the type and the message of the exception as an error;
  - `constant`: `value`, a literal as C# writes it, in a string, and `type`, which is `null` for `null`. Nothing is asked;
  - `isNull`: whether the result of `step` is `null`, as a truth value;
  - `length`: the number of elements of the array that is the result of `step`, which the debugger tells with the value;
  - `choose`: `condition`, a step with a truth value, `whenTrue` and `whenFalse`. Only the chosen one runs. With it are made `?:`, `&&`, `||`, `??`, `?.` and what has a nullable value in it;
  - `set`: `target`, a text, and `value`, a step. Only at the root. The text of an `ask` there is not asked first: it goes to the debugger as the new value, so that an object can be set too. Any other step runs first, and its literal is the value. The row reads its expression again afterwards and shows that; the answer of the debugger is never shown, because it
    can be the old value, or say that something was set that was not (tried).

  No step keeps a result for a second use. What C# runs once and a plan would have to run twice, such as the call in `basket.Next()?.Label`, is `notEvaluable` with `other`. Reading a property twice is allowed, as it counts as without effects.
  A plan can be about 300 levels of JSON deep, which both sides must be able to read.

  A step in `parts` whose result is no such literal fails, and the row says that the debugger cannot evaluate this. An answer with a plan beyond the limits, with a `set` elsewhere, or with a `condition` that is no truth value, is refused as a whole.
- **EXPREAD-014** — `construct` names what cannot be done: `lambda`, `query`, `creation`, `await`, `pattern`, `typeTest`, `conversion`, `argument` (one whose type the debugger does not take, such as for an interface, a
  base class or `object`), `parameterArray`, `referenceComparison`, `hiddenMember`, `range`, `assignment` (in the middle of an expression), `declaration` or `other`. A call of a structure's own method inside of it is `other`; a compound assignment whose target has a call is `assignment`. The frontend has a sentence in our own words for each. An expression that contains several names the first.

### How the host makes a plan

- **EXPREAD-020** — **Forms** (tried, 2026-12-28; all names of types in full with their namespace, so that the `using` lines of the file count):
  | C# | Plan |
  |---|---|
  | `text.Length`, `text[0]` | `get_Length()`, `get_Chars(0)` |
  | length of an array | `length` |
  | `Value`, `HasValue` of a nullable value | `get_Value()`, `get_HasValue()` |
  | calculation or comparison with a nullable value | `choose` by `get_HasValue()` |
  | name of an element of a tuple | `Item1` and so on, through `Rest` from the eighth |
  | `==` and `!=` between texts | `isNull` of each side, and `System.String.Equals` when none is |
  | `== null`, `is null`, `is not null` | `isNull`; `get_HasValue()` for a nullable value; a type's own operator is called instead where C# calls it |
  | comparison and calculation with enums | `value__`, and constants as numbers |
  | constants, `nameof`, `default` of a simple type | `constant` |
  | casts between numbers | `+ 0L`, `* 1.0` and the like where nothing is lost; `CreateTruncating`, or `CreateChecked` in `checked`, otherwise; for a `decimal` its own `op_Explicit`, which throws where C# does |
  | arguments left out or with names | written out, if this keeps the order in which those with effects run |
  | extension methods, type arguments that were left out | static call; written out |
  | text with `$` | texts joined with `+`, with `ToString` and its format |
  | the result of a step in a text that is a `double` or a `float`, which the debugger shows with too few digits | its bits, `DoubleToInt64Bits` or `SingleToUInt32Bits`, and `Int64BitsToDouble` or `UInt32BitsToSingle` around the step (tried, also for a zero with a sign) |
  | the same for `byte`, `sbyte`, `short` and `ushort`, which have no literals | the step as an `int`, and `CreateTruncating<int>` around it (tried) |
  | the same for an enum that is built on `int` | the step as `value__`, and `Unsafe.BitCast<int, T>` around it, in front of a member and to be set only (EXPREAD-021, tried) |
  | the same for a nullable value | none: it is `notEvaluable` with `other`, unless it can be taken apart by `get_HasValue()` |
  | `null` as an argument, or to be set | `System.Runtime.CompilerServices.Unsafe.As<T>(null)` |
- **EXPREAD-021** — **Arguments.** Each must have exactly the type of its parameter. Where C# converts a number to a wider one, the argument gets the form of that cast (EXPREAD-020); any other conversion makes the call an `argument` that cannot be done. A constant of an enum, the result of a method that is an enum, and a value in an
  `object` are never given as arguments in any form but one that arrives rightly: `System.Enum.GetValues<T>()[n]` for a constant.
- **EXPREAD-022** — **Setting.** A property is set by calling its `set_` method, which tells when it throws; an element of a list or a dictionary by `set_Item`; everything else is a `set`. The value is converted as C# converts it
  in an assignment: `2.5` for a `decimal` is `wrong`, and `null` and constants of enums get their form. An expression that is itself an assignment, `total = 5`, `total += 2` or `total++`, is read as setting that, and its row shows the new
  value; a target with a call in it is not done for a compound one, since it would run twice.
- **EXPREAD-023** — **The framework of the program.** A form is used only if its method is in the framework that the project refers to, which the host can see.
- **EXPREAD-024** — **Private members** of any type can be read and called, as in the product's Watch: the host reads the expression without looking at accessibility.
- **EXPREAD-025** — **Hidden members.** The debugger looks for a member in the type of the object, not of the variable (tried). Where a type of the solution that derives from that of the variable hides the member, or an interface's member is
  implemented explicitly, it is a `hiddenMember` that cannot be done.
- **EXPREAD-026** — Reading takes place in the background, runs no code of the solution, not even analyzers, changes no document, and ends at once when it is cancelled. It takes less than 100 ms in a file of 10,000 lines once the file is known.
  The first reading of a session takes about 2 seconds, most of it for the compilation. So that no user waits for it, the frontend sends one request without a use for its answer when the
  program pauses for the first time in a session, before the first expression is needed, when a window with expressions is open (decision, 2026-12-28).
- **EXPREAD-027** — **After an edit in the pause.** The debugger tells the statement in the text that the file had when the program paused. The place is followed through every edit made since, and `line` and
  `column` of a request are those of the statement in the text of `version`, also when the text changes while the expression is being read. When nothing is left of the
  statement, no other place is guessed and the language service is not asked: what EXPREAD-004 lets the debugger evaluate as typed is evaluated that way, and
  everything else says that the statement is not in the text any more (decision, 2026-12-29).

## Not possible with the pinned debugger

Lambdas and LINQ; creating objects with arguments; `is` and `as` with a type; comparing two objects by reference; arguments for a
parameter of an interface, a base class or `object`; a member of an object that `?:` or `??` chose; `?.` and `??` behind a call that returns
an object; calls of a structure's own methods inside of it. Each says so (EXPREAD-014).
