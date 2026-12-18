# Axle roadmap

This roadmap turns the "future features" list in [`spec.md`](spec.md) into
ordered phases. Each phase is delivered end-to-end (lexer, parser, types, IR,
CFG, optimizer, codegen, tests, docs) and only builds on features that already
work.

## Phase 1 — Data model

- **Structs**: nested flat and aggregate fields, field access, literals,
  assignment, nested field/index lvalue assignment, copy semantics, deep
  equality, printing, and value parameters and returns are done. Nested
  aggregate storage is deep-copied, so copied values never alias their source.
- **Arrays**: fixed-size arrays, arrays of structs, arrays of fixed arrays,
  indexing, copy semantics, and value parameters and returns are done.
  Growable `vec<T>` values are backed by the runtime allocator.
- **Printing**: structs, fixed arrays, and vectors print recursively in a
  consistent value format. Deep equality covers structs, arrays, and vectors,
  including nested aggregate elements.
- **Richer strings**: concatenation with `+`, `len`, byte indexing,
  `substring(text, start, length)`, `index_of(text, needle)`, and an
  arena-backed `StringBuilder` (`builder_new`, `builder_append`,
  `builder_to_string`) are done.

## Phase 2 — Modularity

- `mod name;`, aliased `import`, qualified `::` names, and transitive module
  resolution are implemented. Module cycles are supported and each canonical
  source file is loaded once.
- Functions and structs are private by default; `pub` exposes declarations.
  Public APIs cannot leak private struct types.
- Optional `fn init() -> int` hooks run dependency-first in stable import order.
- Packages use `axle.toml`, `src/main.axl`, and `src/lib.axl`. Local path
  dependencies resolve by package name and may declare semantic version
  constraints, which are validated during resolution and locking.
- Native builds emit a QBE unit and assembly file per source module, then link
  them. Generated assembly is cached by module IL and reused across builds.
  Registry dependencies remain future package-manager work.

## Phase 3 — Runtime and memory

- Reusable, max-aligned arena blocks and a C runtime API for create, allocate,
  enter, leave, reset, and destroy are implemented. Native executable entry
  points activate one arena across module initialization and `main`; embedding
  hosts can provide a separate arena per request.
- Generated string, vector, and aggregate allocations use the active arena.
  Vector growth allocates a replacement buffer in the same arena, retaining
  old buffers until reset or destruction.
- Ownership is region-based: values are valid until their arena is reset or
  destroyed; vector handles alias their storage; `axle_free` is a no-op.
  Hosts must not retain values beyond the arena lifetime. There is no tracing
  garbage collector or per-object deallocation.
- Static escape checking for future foreign-function interfaces remains
  future work; the current language has no globals or explicit arena handles.

## Phase 4 — Services

- **Async**: `async fn`, `await`, `task<T>`, `spawn`, `run`, and `sleep` are
  implemented through typed task lowering and a single-thread cooperative C
  scheduler. Scalar and aggregate task results are supported.
- **HTTP runtime**: A bounded POSIX HTTP/1.1 parser, request/response API,
  method-and-path router, and nonblocking IPv4 server are implemented in C.
  Axle builtins expose routing, named handler functions, request access, and
  response construction.
- **Standard-library runtime**: C APIs for logging, JSON, string-keyed map/set
  containers, and monotonic/unix time are implemented and exposed to Axle
  through typed builtins.

## Phase 5 — Toolchain and ecosystem

- Package initialization, local dependency lockfiles, semantic version
  constraints, and transitive dependency validation/locking are implemented.
  Registry publishing/download remains.
- Release distribution includes a checksum-verifying installer with a
  `zenity`/`kdialog` graphical wizard, terminal fallback, automatic Linux
  x86_64 detection, and shell PATH setup. A download page detects the
  visitor's OS/architecture and links the matching release assets, while
  explicitly reporting unsupported platforms.
- A JSON-RPC language server skeleton and document formatter are implemented.
  VS Code syntax highlighting and language configuration are provided.
- Debug symbols, `-g`, optimization levels (`AXLE_OPT`, `--debug`,
  `--release`), and target validation are provided. Additional cross-target
  code generation remains.
- The own native C backend is implemented for int, bool, and string scalar
  values, string operations, control flow including phi edges, and recursive
  function programs; aggregate/async/service lowering remains QBE.
- Deterministic mutation fuzzing runs bounded mutations through the full
  compiler pipeline and catches panics, with configurable iteration counts.
  Repeated check benchmarks report total, average, minimum, and maximum timing
  over a configurable pass count. Broader property-test infrastructure remains
  future work.

## Current constraints (Phase 1, structs and arrays)

The first struct and array slices are deliberately small so the rest of the
pipeline stays sound:

- Struct fields may be `int`, `bool`, `string`, structs, or fixed arrays.
- Structs are values: assignment and `let` copy the fields.
- Structs work as locals, field reads, field writes, parameters, and returns.
  Parameters and returns copy the record.
- Assignments can chain field and index accesses through nested structs, fixed
  arrays, and vectors (`a.b.c = v`, `a.b[i].c = v`, `rows[i][j] = v`). The
  final store uses the same bounds checks and aggregate deep-copy semantics as
  single-step field and index assignment.
- Nested struct and array storage is deep-copied on assignment, literal
  construction, field and index writes, parameter passing, returns, and vector
  insertion.
- Struct printing renders `{ value, ... }` recursively, quoting string fields.
  Struct equality is supported for matching field types.
- Arrays have a fixed length and may contain `int`, `bool`, `string`, structs,
  or fixed arrays. Growable `vec<T>` values are runtime-backed.
- Array values are copied on assignment, parameter passing, and return. Indexes
  are bounds-checked at runtime.
- Array printing renders `[value, ...]` recursively, quoting string elements.
  Array equality is supported for matching fixed array types.
- Vector printing renders `[value, ...]` recursively, quoting string elements,
  and handles nested vectors, structs, and fixed arrays. Empty vectors print as
  `[]`.
- Vector equality compares length and elements recursively, supporting vectors
  of ints, bools, strings, structs, fixed arrays, and nested vectors.
- Strings support concatenation, `len`, single-byte indexing, bounded
  `substring` copies, `index_of` byte search, and an arena-backed
  `StringBuilder`. The builtin `len` also works on fixed-size arrays and
  growable vectors. Indexes are bounds-checked at runtime.

## Current constraints (Phase 2, packages)

- Package dependencies are local filesystem paths with optional semantic
  version constraints; there is no registry or package download command.
  Lockfiles record direct dependency paths, resolved versions, and manifest
  hashes.
- Separate compilation emits per-module QBE and assembly units. Package builds
  cache generated assembly under `target/axle-cache` by module IL hash, and
  standalone builds use a per-output directory under the system temp directory.
  Set `AXLE_NO_CACHE` to bypass the cache.
- Package entry points are conventional: `src/main.axl` for executables and
  `src/lib.axl` for libraries.
