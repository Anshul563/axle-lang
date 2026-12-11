# Axle roadmap

This roadmap turns the "future features" list in [`spec.md`](spec.md) into
ordered phases. Each phase is delivered end-to-end (lexer, parser, types, IR,
CFG, optimizer, codegen, tests, docs) and only builds on features that already
work.

## Phase 1 — Data model

- **Structs** (done for flat records): named record types with field access,
  literals, assignment, and copy semantics. Struct parameters/returns, nested
  structs, printing, and equality are deferred until the calling convention and
  runtime representation are designed.
- **Arrays**: fixed-size stack arrays (`[int; 3]`) with literals, indexing,
  index assignment, and copy semantics are done. Growable arrays backed by the
  runtime allocator are next.
- **Richer strings**: concatenation with `+` is done. Indexing, substring
  search, and a standard string builder remain.

## Phase 2 — Modularity

- `import`/`mod` declarations and multi-file compilation.
- Public/private visibility, deterministic module initialization.
- A package layout so libraries can be compiled without the CLI knowing their
  internals.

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
- Structs work as locals, field reads, and field writes.
- Struct parameters, struct returns, struct printing, and struct equality are
  rejected with explicit diagnostics until the calling convention and runtime
  representation are designed in Phase 3.
- Arrays have a fixed length and elements of type `int`, `bool`, or `string`.
  Nested arrays, arrays of structs, and growable arrays are not supported yet.
- Array values are copied on assignment. Indexes are not bounds-checked.
- Array parameters, returns, printing, and equality are rejected like their
  struct counterparts.
