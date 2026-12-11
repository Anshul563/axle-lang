# Axle roadmap

This roadmap turns the "future features" list in [`spec.md`](spec.md) into
ordered phases. Each phase is delivered end-to-end (lexer, parser, types, IR,
CFG, optimizer, codegen, tests, docs) and only builds on features that already
work.

## Phase 1 — Data model

- **Structs** (done for flat records): named record types with field access,
  literals, assignment, copy semantics, deep equality, and value parameters and
  returns. Nested structs, printing, and arena-managed copies are deferred.
- **Arrays**: fixed-size stack arrays (`[int; 3]`) with literals, indexing,
  index assignment, copy semantics, and value parameters and returns are done.
  Growable arrays backed by the runtime allocator are next.
- **Richer strings**: concatenation with `+`, `len`, and byte indexing are done.
  Substring search and a standard string builder remain.

## Phase 2 — Modularity

- `import` declarations and multi-file compilation are done: paths resolve
  relative to the importing file, imports are transitive, and each file is
  included once.
- Public/private visibility, deterministic module initialization, and `mod`
  namespaces remain.
- A package layout so libraries can be compiled without the CLI knowing their
  internals remains.

## Phase 3 — Runtime and memory

- Per-request memory arenas: create, allocate from, reset/free.
- Ownership rules for values that escape a function (structs passed by value,
  arrays, strings).
- A minimal allocator interface that the standard library and services share.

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

- Struct fields may be `int`, `bool`, or `string` (no nested structs yet).
- Structs are values: assignment and `let` copy the fields.
- Structs work as locals, field reads, field writes, parameters, and returns.
  Parameters and returns copy the record.
- Struct printing is rejected with an explicit diagnostic. Struct equality is
  supported for matching field types.
- Arrays have a fixed length and elements of type `int`, `bool`, or `string`.
  Nested arrays, arrays of structs, and growable arrays are not supported yet.
- Array values are copied on assignment, parameter passing, and return. Indexes
  are bounds-checked at runtime.
- Array printing is rejected with an explicit diagnostic. Array equality is
  supported for matching fixed array types.
- Strings support concatenation, `len`, and single-byte indexing. The builtin
  `len` also works on fixed-size arrays. Indexes are bounds-checked at runtime.

## Current constraints (Phase 2, imports)

- Import paths are string literals resolved relative to the importing file.
- Every imported file is compiled into the same program; there are no
  namespaces, visibility modifiers, or separately compiled artifacts yet.
- A file imported through multiple paths is included once, and import cycles
  are tolerated rather than diagnosed.
