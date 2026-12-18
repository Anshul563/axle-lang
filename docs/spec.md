# Axle language specification 0.1

Axle is a general-purpose language intended for backend services. This
specification defines the current core language, including values, control flow,
modules, and printing.

## Types and values

- `int` is a signed 64-bit integer. Integer literals are decimal digit sequences;
  a leading minus is the unary `-` operator.
- `bool` has the values `true` and `false`.
- `string` is a sequence of characters written between double quotes. Strings
  cannot contain a quote or a line break; this version has no escape sequences.
  Two strings are concatenated with `+`. Concatenation and substring allocate
  from the active arena. `len(text)` returns the
  length of a string in bytes, and `text[index]` reads a single UTF-8 byte as an
  `int`. Indexing is bounds-checked at runtime, and strings are immutable.
- A struct is a named record declared with `struct Name { ... }`. Fields may
  contain `int`, `bool`, `string`, structs, or fixed arrays. Struct values are
  copied on assignment and can be read and written field by field.
- An array has a fixed length and a spelled type: `[int; 3]` is an array of
  three `int` values. Elements may be `int`, `bool`, `string`, a struct, or
  another fixed array. Array values are copied on assignment, and indexing is
  bounds-checked at runtime.
- A growable vector has the type `vec<T>` and is created by `vec(value, ...)`.
  `push(vector, value)` appends a value, `pop(vector)` removes and returns the
  final value, and `len(vector)` returns the element count. Vector indexing is
  bounds-checked at runtime. Vector storage belongs to the active arena.
  Assigning a vector copies its handle, so mutations through either handle are
  visible through the other.

## Bindings and statements

`let name = expression;` creates a mutable local binding. Its type is inferred
from the initializer. `let name: type = expression;` declares the type
explicitly. Reassign an existing local with `name = expression;`, a struct field
with `name.field = expression;`, and an array or vector element with
`name[index] = expression;`. Field and index accesses can be chained to assign
through nested storage, for example `outer.inner.flags[1] = true;`,
`outer.cells[index].value = 7;`, or `rows[1][0] = 30;`. Statements end with
`;`, including `return` and `print`.

Functions are declared at the top level, have typed parameters and an explicit
return type, and use `{ ... }` blocks. `if` and `while` conditions are enclosed
in parentheses and must have type `bool`. An `else` block is optional.
`print(expression);` writes the value followed by a newline.

## Imports and modules

`mod name;` loads `name.axl` beside the current file, or `name/mod.axl` if the
flat file does not exist. `import "path.axl" as name;` loads an explicit
relative path; omitting `as name` derives the namespace from the path's file
name. A module is accessed through its namespace, for example
`text::join("a", "b")` or `geometry::Point`. `::` separates namespace segments.

Functions and structs are private to their source module unless declared with
`pub`. Private declarations can be used throughout their own module. A
different module can name only public functions and structs; all fields of a
public struct are accessible. Public signatures and public struct fields may
not expose private struct types.

Modules are loaded once, even when reached through multiple imports or through
an import cycle; each importing declaration binds its own namespace alias to
that source module. Native builds compile each source module to a separate QBE
unit and assembly file, then link the units into one executable.

An optional `fn init() -> int` in a module runs once before `main`. Modules
initialize in deterministic depth-first postorder: dependencies before their
importers, with imports visited in source order. A nonzero initializer result
stops initialization and becomes the process exit status. The language has no
other top-level executable declarations, so initializers are the only module
startup behavior.
An initializer must return `0` for success; any other value is returned as the
process exit status. Axle source code cannot call `init` directly.

An Axle package has an `axle.toml` manifest and uses `src/main.axl` as its
executable entry point or `src/lib.axl` as its library entry point. For example:

```toml
[package]
name = "service"
version = "0.1.0"

[dependencies]
text = { path = "../axle-text", version = "^0.1.0" }
```

Dependencies are local paths to package directories containing `src/lib.axl`.
They are imported by dependency name, such as `import "text";`. A string path
such as `text = "../axle-text"` is shorthand for a dependency without a version
constraint. The alternative table form `[dependencies.text]` accepts `path` and
`version` keys. Package versions use `major.minor.patch` semantic versions.
Version constraints support caret and bare versions (`^1.2.3` or `1.2.3`),
tilde (`~1.2.3`), exact (`=1.2.3`), comparisons (`>`, `>=`, `<`, `<=`),
comma-separated conjunctions, and wildcards (`*`, `1.*`, `1.2.*`). Constraints
are validated when a package is resolved and when `axle.lock` is generated.
Resolution follows dependencies transitively: each dependency's own manifest
contributes further dependencies, cycles are tolerated, and a package reached
through multiple paths is resolved once while every incoming version constraint
is still checked. Registry downloads are not implemented. The current manifest
reader accepts the
`[package]` name/version and `[dependencies]` subset shown above; it is not a
general TOML implementation.

## Runtime memory and ownership

Each executable's generated `$main` wrapper creates an arena before module
initialization and `main`, then destroys it when initialization fails or
`main` returns. A library host creates its own arena before calling Axle
functions. Strings, vectors, and aggregate storage allocated by generated code
use this arena.
Arena blocks are reused after reset; growing vectors allocate a new buffer
inside the same arena, leaving old buffers valid until that arena is reset or
destroyed.

The C runtime exposes `axle_arena_create`, `axle_arena_alloc`,
`axle_arena_reset`, `axle_arena_destroy`, `axle_arena_enter`, and
`axle_arena_leave`. An embedding host can create one arena per request, enter it
before calling Axle code, then leave and reset or destroy it after the response
has been fully written. `axle_alloc` and `axle_realloc` allocate from the
thread's active arena; `axle_free` is intentionally a no-op. Reset and destroy
invalidate every value allocated in that arena, so they are only valid after
the request has finished using those values. Arenas are not safe to share
between threads; each concurrent request must have its own arena.

Axle values can be returned between functions while their caller's arena stays
active. Values must not be retained by an embedding host beyond that arena's
lifetime. The current language has no global variables or explicit arena
handles, so the host boundary is the only supported way to retain a value
beyond a call. No tracing garbage collector or per-object free is used; static
escape checking for future foreign-function interfaces is not implemented.

Comments start with `//` and continue to the end of the line.

## Asynchronous functions

An asynchronous function is declared with `async fn` and returns a `task<T>`.
Calling an async function creates a task value; it does not run the function
until the task is spawned or run. `await task` resumes the function only after
the awaited task is ready. `await` is allowed only inside an async function.

`spawn(task)` adds a task to the cooperative scheduler. `run(task)` runs
scheduling until the task completes and returns its result. `sleep(milliseconds)`
creates an asynchronous timer task. Tasks are allocated in the active arena and
queued tasks owned by an arena are discarded when that arena is reset or
destroyed.
Async functions may return scalar or aggregate values. Aggregate task results
are copied from task storage before the task result is consumed.

## Backend service builtins

`log(level, message)`, `time_monotonic_ms()`, `time_unix_ms()`, and
`time_sleep_ms(milliseconds)` provide logging and time operations.

Opaque `Json`, `Map`, and `Set` values support `json_parse`,
`json_serialize`, JSON constructors and accessors, and string-keyed map/set
operations. JSON and collection values are owned by the active runtime host;
Axle does not expose an explicit free operation.

HTTP values use `HttpRequest`, `HttpResponse`, `HttpRouter`, and `HttpServer`
types. `http_router_new()`, `http_router_add(router, method, path, handler)`,
and `http_serve(router, address, port)` build and run a bounded IPv4
HTTP/1.1 server. The fourth route argument is a named function with signature
`fn handler(request: HttpRequest, response: HttpResponse) -> int`.

## Ecosystem commands

`axle init [path]` creates a package manifest and entry point.
`axle lex <path>` prints the token stream with line and column positions.
`axle lock [path]` validates direct and transitive local dependency version
constraints and writes `axle.lock` with deterministic paths, resolved versions,
and manifest hashes. Direct dependencies use their manifest key; transitive
dependencies use a quoted slash-separated path from the root package, such as
`"util/math"`.
`axle fmt <path>` formats an Axle source file.
`axle lsp` runs the JSON-RPC language server over standard I/O.
`axle c <path>` emits C from the own scalar native backend, covering int, bool,
and string values, string operations, control flow, and recursive functions.
Aggregate, async, and service lowering remain QBE-only.
`axle fuzz <path> [iterations]` runs bounded deterministic mutations through
the full compiler pipeline and reports parsed, type-checked, and validated
counts (default 1000 iterations).
`axle bench <path> [passes]` times repeated check passes and reports total,
average, minimum, and maximum durations (default 20 passes).

## Basic type rules

The `axle check` command verifies types before later compiler stages run.
Bindings infer their type from the initializer. Locals are scoped to a block;
nested blocks may shadow outer locals, but a block cannot declare the same
local name twice.

- `+` adds `int` values or concatenates two `string` values. `-`, `*`, `/`, and
  `%` operate on `int` values. Integer arithmetic uses 64-bit two's-complement
  wrapping: overflow does not trap and does not change the integer type.
  Division and remainder reject a zero divisor at compile time or runtime.
- `<`, `<=`, `>`, and `>=` compare `int` values.
- `==` and `!=` compare two values of the same type. String equality compares
  their UTF-8 byte sequences.
- `&&`, `||`, and `!` operate on `bool` values. `if` and `while` conditions
  must be `bool`.
- Function arguments must match the declared parameter types and count.
  Returned values must match the function's declared return type.
- A struct literal must name every field exactly once; each value must match the
  declared field type. Reading an unknown field is an error.
- An array literal must contain at least one value; all values must have the
  same element type. The declared length must match the literal length. Indexes
  must be `int` values.
- `len(value)` accepts a string or a fixed-size array and returns its length in
  bytes or elements as an `int`; it also accepts a growable vector. A user-defined function named `len` takes
  precedence over the builtin.
- `substring(text, start, length)` creates a bounded copy of a string segment.
  Negative indexes and ranges outside the string are runtime errors.
- `index_of(text, needle)` returns the byte offset of the first occurrence of
  `needle` inside `text`, or `-1` when it is absent. An empty needle matches at
  offset 0. The search is byte-based, like string indexing.
- `builder_new()` creates a `StringBuilder`. `builder_append(builder, text)`
  appends bytes and returns the same builder so calls can chain.
  `builder_to_string(builder)` copies the accumulated bytes into a new string.
  Builder storage is allocated from the active arena, and assigning a builder
  copies its handle.
- Struct, array, and vector values support deep `==` and `!=` comparisons when
  their types match. Struct fields and array and vector elements are compared
  recursively, including nested structs, arrays, and vectors. `print` also
  accepts structs, fixed arrays, and vectors: a struct prints as `{ value, ... }`,
  a fixed array or vector as `[value, ...]`, recursively, with nested strings
  quoted. Each `print` statement ends with a newline.
- Structs and arrays are passed to functions by value: the callee receives its
  own copy, and mutations do not affect the caller. Returning a struct or array
  produces a fresh copy. Nested struct and array storage is copied recursively
  by assignment, literal construction, field and index writes, parameter
  passing, returns, and vector insertion, so a copied value never aliases its
  source. Their storage is reclaimed together when the active arena is reset or
  destroyed.
- Every function must return a value on every path. An `if` is guaranteed to
  return only when it has an `else` and both branches return. A `while` loop
  does not guarantee a return.

## Grammar

The grammar below is EBNF. Terminals in quotes are literal text; `IDENT`,
`INT_LITERAL`, and `STRING_LITERAL` are lexical tokens. Whitespace and comments
may appear between tokens. Function calls are restricted to a named function,
including a qualified name. After a qualified name, one token of lookahead
distinguishes a call (`(`), struct literal (`{`), or variable reference. At the
start of a statement, an `IDENT` followed by `=` or a chain of `.field` and
`[index]` accesses ending in `=` is an assignment; otherwise it starts an
expression statement. These distinctions use bounded lookahead and no token
rewind.

```ebnf
program          = { import_declaration | module_declaration
                   | struct_declaration | function } ;
import_declaration = "import", STRING_LITERAL, [ "as", IDENT ], ";" ;
module_declaration = "mod", IDENT, ";" ;
struct_declaration = [ "pub" ], "struct", IDENT, "{", [ struct_fields ], "}" ;
struct_fields    = struct_field, { ",", struct_field }, [ "," ] ;
struct_field     = IDENT, ":", type ;
function          = [ "pub" ], "fn", IDENT, "(", [ parameters ], ")", "->", type, block ;
parameters       = parameter, { ",", parameter } ;
parameter        = IDENT, ":", type ;
type             = "int" | "bool" | "string" | qualified_name
                 | "[", type, ";", INT_LITERAL, "]"
                 | "vec", "<", type, ">" ;

block            = "{", { statement }, "}" ;
statement        = let_statement
                 | assignment
                 | lvalue_assignment
                 | print_statement
                 | if_statement
                 | while_statement
                 | return_statement
                 | expression_statement ;
let_statement    = "let", IDENT, [ ":", type ], "=", expression, ";" ;
assignment       = IDENT, "=", expression, ";" ;
lvalue_assignment = IDENT, lvalue_access, { lvalue_access }, "=", expression, ";" ;
lvalue_access    = ".", IDENT | "[", expression, "]" ;
print_statement  = "print", "(", expression, ")", ";" ;
if_statement     = "if", "(", expression, ")", block,
                   [ "else", block ] ;
while_statement  = "while", "(", expression, ")", block ;
return_statement = "return", expression, ";" ;
expression_statement = expression, ";" ;

expression       = logical_or ;
logical_or       = logical_and, { "||", logical_and } ;
logical_and      = equality, { "&&", equality } ;
equality         = comparison, { ( "==" | "!=" ), comparison } ;
comparison       = additive, { ( "<" | "<=" | ">" | ">=" ), additive } ;
additive         = multiplicative, { ( "+" | "-" ), multiplicative } ;
multiplicative   = unary, { ( "*" | "/" | "%" ), unary } ;
unary            = ( "!" | "-" ), unary | primary ;
primary          = atom, { ( ".", IDENT ) | ( "[", expression, "]" ) } ;
atom             = INT_LITERAL
                 | STRING_LITERAL
                 | "true"
                 | "false"
                 | qualified_name, [ "(", [ arguments ], ")" ]
                 | qualified_name, "{", [ struct_initializers ], "}"
                 | "[", [ array_elements ], "]"
                 | "(", expression, ")" ;
struct_initializers = struct_initializer, { ",", struct_initializer }, [ "," ] ;
struct_initializer  = IDENT, ":", expression ;
array_elements   = expression, { ",", expression }, [ "," ] ;
arguments        = expression, { ",", expression } ;
qualified_name   = IDENT, { "::", IDENT } ;
```

## Keywords and operators

Keywords: `fn`, `struct`, `import`, `mod`, `pub`, `as`, `let`, `if`, `else`, `while`, `return`, `print`,
`int`, `bool`, `string`, `true`, `false`.

Operators: `+`, `-`, `*`, `/`, `%`, `!`, `=`, `==`, `!=`, `<`, `<=`, `>`, `>=`,
`&&`, `||`, `->`.

Punctuation: `(`, `)`, `{`, `}`, `[`, `]`, `,`, `.`, `:`, `::`, `;`.

## Operator precedence

Rows are ordered from highest to lowest precedence. Operators in each row are
left-associative, except unary operators, which associate right-to-left.
Assignment is a statement, not an expression.

| Precedence | Operators |
|---|---|
| 1 | `!`, unary `-` |
| 2 | `*`, `/`, `%` |
| 3 | `+`, `-` |
| 4 | `<`, `<=`, `>`, `>=` |
| 5 | `==`, `!=` |
| 6 | `&&` |
| 7 | `||` |

## Example programs

### Hello world

```axl
fn main() -> int {
    print("Hello, world!");
    return 0;
}
```

### Factorial

```axl
fn factorial(n: int) -> int {
    if (n <= 1) {
        return 1;
    } else {
        return n * factorial(n - 1);
    }
}

fn main() -> int {
    print(factorial(5));
    return 0;
}
```

### FizzBuzz

```axl
fn main() -> int {
    let n = 1;
    while (n <= 15) {
        if (n % 15 == 0) {
            print("FizzBuzz");
        } else {
            if (n % 3 == 0) {
                print("Fizz");
            } else {
                if (n % 5 == 0) {
                    print("Buzz");
                } else {
                    print(n);
                }
            }
        }
        n = n + 1;
    }
    return 0;
}
```

### A function calling another

```axl
fn double(value: int) -> int {
    return value * 2;
}

fn show_double(value: int) -> int {
    print(double(value));
    return 0;
}
```

### A loop

```axl
fn main() -> int {
    let count = 3;
    while (count > 0) {
        print(count);
        count = count - 1;
    }
    return 0;
}
```

### Structs

```axl
struct Point {
    x: int,
    y: int,
}

fn main() -> int {
    let p = Point { x: 1, y: 2 };
    p.x = p.x + 10;
    let copy = p;
    copy.y = 99;
    print(p.x);
    print(p.y);
    print(copy.y);
    return 0;
}
```

### Arrays

```axl
fn main() -> int {
    let values: [int; 3] = [10, 20, 30];
    values[1] = values[0] + values[2];
    let copy = values;
    copy[0] = 99;
    print(values[0]);
    print(copy[0]);

    let names = ["Axle", "Lang"];
    print(names[1]);
    return 0;
}
```

### String operations

```axl
fn count_letter(text: string, letter: int) -> int {
    let index = 0;
    let count = 0;
    while (index < len(text)) {
        if (text[index] == letter) {
            count = count + 1;
        }
        index = index + 1;
    }
    return count;
}

fn main() -> int {
    print(len("Axle"));
    print("Axle"[0]);
    print(count_letter("banana", 97));
    return 0;
}
```

### Imports

```axl
// lib/math.axl
fn double(value: int) -> int {
    return value * 2;
}
```

```axl
// main.axl
import "lib/math.axl";

fn main() -> int {
    print(double(21));
    return 0;
}
```

## Future features

Registry package downloads, additional native targets, and static escape
checking are not specified here.
The implemented language, package, arena, async, and HTTP behavior described
above is part of the current prototype, but remains subject to change.