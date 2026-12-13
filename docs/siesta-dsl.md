# Siesta keyword methods: a method that reads like a statement

Status: proposal, item S16-11 in [`plan-2.md`](plan-2.md). The language is
[`siesta.md`](siesta.md); the trailing lambda this builds on is
[`siesta-apps.md`](siesta-apps.md) section 2. Nothing here is decided until
the owner confirms it.

A keyword method is an ordinary method that a caller writes like a
statement of the language: `unless (done) { ... }`, `repeat(3) { ... }`,
`attempt("SAVE") { ... }`, or a builder whose block needs no `m ->` and no
`m.`. Groovy gets there with closures, a run-time delegate and dynamic
dispatch. Siesta gets most of it from one existing feature and two small
rules, all resolved at compile time and lowered to plain calls and lambdas.

## 1. What works today

A keyword method needs no declaration syntax: any method whose last
parameter is a functional interface is one, because a call may be followed
by a lambda body in braces. Top-level methods are visible by bare name in
every file compiled together (siesta.md section 5), and `import static`
brings in a library's.

```siesta
void unless(boolean c, Runnable body) { if (!c) body.run(); }
void repeat(int n, IntConsumer body) { for (int i = 0; i < n; i++) body.accept(i); }

unless (args.length > 3) { System.out.println("few"); };
repeat(3) { i -> System.out.println(i); };
```

This compiles with `siestac` at `733c5ea` (`siestac check`, with
`import java.util.function.*;`). The Writer port already uses the
pattern: `attempt("SAVE", p, "Could not save") { ... };` and
`tableStep { editor.deleteTable(); };` (`samples/siesta/writer`).

## 2. What is missing

Probed on the same build with `siestac check` (compile only: no `lazyvm`
was built for this note), each of these is a compile error today, so the
syntax is free to take. The counts are from a script over the 42 `.sie`
files of `samples/siesta`, `tests/siesta` and `bench/siesta`, and are
approximate:

| Written | Today | Why it matters |
|---|---|---|
| `unless (x) { ... }` with no `;` | ``` `;` expected ``` on the next line | the `};` is what gives away that `unless` is not a keyword. About 28 expression statements end `};` |
| `build { append("x"); }` where `build` takes a `Consumer<StringBuilder>` | ``no `build` takes (a lambda of 0)`` | a builder block names its parameter and repeats it on each line: `{ m -> m.item(..); m.separator(); }`. Of 19 one-parameter blocks, 7 call methods on the parameter, 26 calls in all; the other 12 pass it on as a value and gain nothing |
| `say "hello";` | ``` `;` expected ``` | Groovy's command calls. Left out, section 4 |

## 3. The proposal

### 3.1 Block statements

An expression statement that ends with the `}` of a trailing block needs no
`;`. The statement goes on only if the next token is `.`, `..`, `[`, `;`,
`{` or `async {` (a method chain, a cascade, an index, the old spelling, or
a second block), which are the ways such an expression can continue today;
anything else starts the next statement.

```siesta
unless (saved) {
    status.text("Unsaved changes");
}
editor.focus();
```

- Every program that compiles today still does, with the same meaning: the
  `;` stays legal, and a chain after a block (`push("Indent") { ... }.width(ICON)`)
  still continues.
- `[` has to stay a continuation, because `rows { ... }[0] = 2;` compiles
  today. So a statement that begins with a list literal, or a bare block
  statement `{ ... }`, directly after a block statement is read as part of
  it, as it is today, and fails to type-check. Those two messages gain a
  hint to put a `;` between the statements.
- A declaration or an assignment still ends with `;`:
  `var t = timed("load") { return load(); };` is a value, not a statement.

### 3.2 Receiver blocks

A trailing block written with no parameter list, given to a functional
interface whose method takes one parameter, is a receiver block. The
parameter exists, is called `it`, and a call with no receiver inside the
block is tried on `it` first.

```siesta
Ui.popup(pageButton) {
    radio("A4", page.paper == Paper.A4) { setPaper(Paper.A4); }
    radio("Letter", page.paper == Paper.LETTER) { setPaper(Paper.LETTER); }
    separator();
    check("Landscape", page.landscape) { on -> setLandscape(on); }
}
```

The rules, chosen so that nothing is decided at run time and nothing
changes meaning silently:

1. **Structural, at the call site.** No annotation and no keyword marks the
   method, so it works on `lazy.ui`, on a Java library and on
   `Consumer<T>` alike, and Siesta still has no runtime library.
2. **Zero parameters wins.** The receiver form is tried only when no
   overload accepts a lambda of no parameters, so `submit { ... }` on
   `Runnable` means what it means today.
3. **Methods only.** `name(args)` and `name { ... }` are looked up on `it`;
   fields and locals are not, so reading a variable never changes.
   Methods of `Object` (`toString`, `equals`, `hashCode`) are never taken
   from `it`.
4. **A clash is an error, not a preference.** The test is by name alone,
   before arguments are looked at, so a new overload cannot change the
   answer. If the name is a method of
   `it`'s type and also of the enclosing class, a top-level method or an
   `import static`, the call is refused with both candidates named; the
   programmer writes `it.separator()` or qualifies the other one. Adding a
   method to a library therefore cannot quietly redirect a call. The price:
   top-level methods of every file are in scope, so an app with a helper
   called `item` must write `it.item(..)` in its menu blocks.
5. **Only the nearest receiver.** In nested receiver blocks, bare calls
   reach the innermost `it` only. An outer one is reached by naming its
   parameter (`{ m -> ... }`), which is the existing syntax. A block with no
   `it` of its own (a `Runnable` inside a receiver block) still sees the
   enclosing one.
6. **The type must be known.** `it`'s type comes from the target interface
   as a lambda parameter's does (siesta.md section 6). If inference has not
   pinned it when the block is checked, the error asks for a named, typed
   parameter.
7. `async { ... }` may be a receiver block too.

## 4. Considered and left out

| Idea | Why not |
|---|---|
| paren-less arguments, `say "hello"`, `dep "a:b:1"` | parentheses already do the job (siesta.md goal 2). Without them `a b` is a declaration, `a [x]` is indexing and `a -b` is a subtraction. The only safe form is a statement that starts `Ident` then a string or number literal, about 80 lines, and it would be the one place where Siesta stops looking like the Javadoc. Open question 3 |
| `return`, `break` and `continue` that act on the enclosing method | a block is a lambda: `return` leaves the block (probed: `int g() { twice { return 1; }; return 5; }` compiles). Acting on the caller needs the keyword method's body inlined at each call, which needs its source or bytecode rewriting across jars. `break` and `continue` in a block are already refused when no loop is inside it; that message will name the block |
| a condition evaluated more than once, `until (x > 3) { }` | arguments are values, evaluated once. A method that must ask again takes a lambda: `until(() -> x > 3) { ... }` |
| a second block as `else`, `attempt { } otherwise { }` | a chained call already says it: `attempt { ... }.otherwise { e -> ... }` |
| `@Receiver` on the parameter, or a `keyword` modifier | needs a class in some jar (against "no runtime library") and cannot mark interfaces of the Java API (shared rule 2). The structural rule covers every existing API |
| a run-time delegate, `methodMissing`, builders that invent method names | dynamic dispatch: no types, no completion, slow on an interpreter, and a class per call site. This is the weight Groovy carries and Siesta does not |
| `with (x) { }` initialiser blocks | turned down in siesta-apps.md section 2, and still out: cascades cover setters on one object. Receiver blocks are for the other case, a callback that is handed the builder, which cascades cannot nest |

## 5. Grammar and lowering

```ebnf
exprStmt  = expr ";" | blockCall ;          (* blockCall: an expr whose last token closes a trailing block *)
trailing  = [ "async" ] "{" [ Ident { "," Ident } "->" ] { stmt } "}" ;   (* unchanged *)
```

No new token and no new reserved word. `it` is an ordinary identifier that
a receiver block declares. Where a variable named `it` is already in scope
the block is an error that asks for a named parameter, so `it` never
changes meaning inside a block; this check is new, since Siesta lets a
named lambda parameter shadow a variable today.

| Siesta | Class file |
|---|---|
| `unless (x) { ... }` | as `unless(x, () -> { ... });` today |
| a receiver block | a lambda of one parameter; each bare call found on `it` is `aload` of that parameter, then `invokevirtual` or `invokeinterface` |

Java sees nothing new: the method takes a functional interface, and Java
calls it with a lambda.

## 6. Ledger rows

Estimates, in the manner of siesta.md section 3; neither has been written.
A release `siestac` at `733c5ea` is 1,500,672 bytes on Windows; the musl
build the budget is about was not measured for this note.

| Feature | In | Lines | Why |
|---|---|---|---|
| block statements (no `;` after a trailing block) | yes | 40 | a keyword method reads as a keyword; parser only |
| receiver blocks | yes | 150 | builders and menus without `m ->` and `m.`: one more applicability case in overload resolution, an implicit parameter, and one more scope in unqualified call lookup with the clash check |
| paren-less arguments | no | 80 | section 4 |
| non-local `return` from a block | no | 600+ | section 4 |

`siestac` must stay under its 2,000,000 bytes (`python tools/size.py --siestac`).

## 7. Before and after

The Insert table menu of `samples/siesta/writer/tables.sie`, as it is:

```siesta
.enabledWhen(() -> cursor == null) { m -> m.submenu("Insert table", "Table") { sizes ->
    for (var n : [2, 3, 4, 5]) sizes.item("${n} x ${n}") { tableStep { editor.insertTable(n, n); }; };
}; }
```

With both rules:

```siesta
.enabledWhen(() -> cursor == null) {
    submenu("Insert table", "Table") {
        for (var n : [2, 3, 4, 5]) item("${n} x ${n}") { tableStep { editor.insertTable(n, n); } }
    }
}
```

`tableStep` is a top-level method of the app and `item` a method of the
submenu. Rule 4 has nothing to refuse here: none of `lazy.ui.Menu`'s eight
public method names (`check`, `close`, `enabledWhen`, `item`, `radio`,
`separator`, `show`, `submenu`) is among the Writer's 50 top-level methods.
The rewrite itself has not been compiled, since the feature does not exist.

## 8. Testing

`tests/siesta/words/`, run by `tools/siesta_test.py` on LazyVM and on the
oracle with `-Xverify:all`:

- `BlockStatements` and `ReceiverBlocks`, each with a Java mirror that
  writes the lambdas out, so the `.out` is blessed on the oracle.
- `bad/`: a clash (rule 4), an unknown `it` type (rule 6), a local named
  `it`, a bare block after a block statement, and `break` in a block, each
  with its `.err`.
- Every existing `.sie` in the repo compiles unchanged and prints the same,
  which is the evidence that the two rules only take syntax that was an
  error.
- The fuzz target keeps running over the parser and checker.

## 9. Open questions for the owner

1. Block statements: accept that a `;` is optional after a trailing block?
2. Receiver blocks: are 7 blocks and 26 calls in today's code enough to
   pay 150 lines (siesta.md goal 2)? They are the larger and less certain
   half of this proposal, and section 3.1 stands without them. If yes,
   accept `it` and the clash-is-an-error rule? The
   alternative that prefers `it` silently is shorter to explain and is what
   Groovy and Kotlin do, at the price of rule 4's guarantee.
3. Paren-less arguments are left out. Keep them out?
4. Should the Writer sample be rewritten with both rules as the measure, as
   S16-08 did for trailing lambdas?
