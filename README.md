# Axle

Axle is a general-purpose programming language for backend development. Its
goals are very fast compilation, low runtime RAM and CPU usage, and native
binaries. The planned runtime model includes per-request memory arenas that
can be freed together after a response is sent.

## Status

Axle is an early prototype. The lexer, parser, type checker, structured IR, and
control-flow graph lowering are present; the CLI can parse, type-check, and
display these representations. Native code generation is not implemented yet.
The language definition lives in [`docs/spec.md`](docs/spec.md).

## Repository layout

- `axle-compiler/` — Rust workspace containing the compiler crates.
- `web/` — Next.js documentation website.
- `docs/` — Language specification and design notes.
- `examples/` — Sample `.axl` programs.
- `stdlib/` — Planned standard library.
- `tests/` — Planned language-level tests.
- `editor/` — Planned VS Code extension and syntax highlighting.

## Quick start

```sh
cd axle-compiler
cargo check
cargo test
cargo run -p axle_cli --bin axle -- --version
cargo run -p axle_cli --bin axle -- parse ../examples/hello.axl
cargo run -p axle_cli --bin axle -- check ../examples/factorial.axl
cargo run -p axle_cli --bin axle -- ir ../examples/hello.axl
cargo run -p axle_cli --bin axle -- cfg ../examples/fizzbuzz.axl
```

Run the documentation site with `cd web && npm run dev`.
