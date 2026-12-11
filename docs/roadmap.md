# Axle roadmap

This roadmap turns the "future features" list in [`spec.md`](spec.md) into
ordered phases. Each phase is delivered end-to-end (lexer, parser, types, IR,
CFG, optimizer, codegen, tests, docs) and only builds on features that already
work.

## Phase 1 — Data model

- **Structs**: nested flat and aggregate fields, field access, literals,
  assignment, copy semantics, deep equality, and value parameters and returns
  are done. Struct printing and arena-managed copies remain.
- **Arrays**: fixed-size arrays, arrays of structs, arrays of fixed arrays,
  indexing, copy semantics, and value parameters and returns are done.
  Growable `vec<T>` values are backed by the runtime allocator.
- **Richer strings**: concatenation with `+`, `len`, byte indexing, and
  `substring(text, start, length)` are done. Substring search and a full string
  builder API remain.

## Phase 2 — Modularity

- `import` declarations and multi-file compilation are done: paths resolve
  relative to the importing file, imports are transitive, and each file is
  included once.
- Public/private visibility, deterministic module initialization, and `mod`
  namespaces remain.
- A package layout so libraries can be compiled without the CLI knowing their
  internals remains.

## Phase 3 — Runtime and memory

- Per-request memory arenas: runtime create, allocate, reset, and destroy
  primitives exist. Automatic per-request lifetime integration remains.
- Value ownership: structs and fixed arrays use copy semantics; strings and
  vectors currently pass heap pointers and require explicit lifetime ownership
  work. Escape analysis is a compiler diagnostic pass planned before arenas.
- A minimal allocator interface exists in the C runtime; Axle source calls it
  indirectly for string and aggregate allocations.

## Phase 4 — Services

- `async`/`await` with cooperative tasks and an event loop.
- HTTP request/response types, routing, and a server entry point.
- Standard library: collections, text, JSON, time, and logging.

## Phase 5 — Toolchain and ecosystem

- Package manager and lockfiles.
- Language server, formatter, and editor integration.
- Debug information, optimization levels, and additional targets.
- Fuzzing, property tests, and performance benchmarks.

## Current constraints (Phase 1, structs and arrays)

The first struct and array slices are deliberately small so the rest of the
pipeline stays sound:

- Struct fields may be `int`, `bool`, `string`, structs, or fixed arrays.
- Structs are values: assignment and `let` copy the fields.
- Structs work as locals, field reads, field writes, parameters, and returns.
  Parameters and returns copy the record.
- Struct printing is rejected with an explicit diagnostic. Struct equality is
  supported for matching field types.
- Arrays have a fixed length and may contain `int`, `bool`, `string`, structs,
  or fixed arrays. Growable `vec<T>` values are runtime-backed.
- Array values are copied on assignment, parameter passing, and return. Indexes
  are bounds-checked at runtime.
- Array printing is rejected with an explicit diagnostic. Array equality is
  supported for matching fixed array types.
- Strings support concatenation, `len`, single-byte indexing, and bounded
  `substring` copies. The builtin `len` also works on fixed-size arrays and
  growable vectors. Indexes are bounds-checked at runtime.

## Current constraints (Phase 2, imports)

- Import paths are string literals resolved relative to the importing file.
- Every imported file is compiled into the same program; there are no
  namespaces, visibility modifiers, or separately compiled artifacts yet.
- A file imported through multiple paths is included once, and import cycles
  are tolerated rather than diagnosed.
