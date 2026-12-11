# Axle

Axle is a general-purpose programming language for backend development. Its
goals are very fast compilation, low runtime RAM and CPU usage, and native
binaries. The planned runtime model includes per-request memory arenas that
can be freed together after a response is sent.

## Status

Axle is an early prototype. The lexer, parser, type checker, structured IR, and
control-flow graph lowering are present. The CLI can emit QBE IL and build
native executables for 64-bit Linux (amd64 SysV).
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
cargo run -p axle_cli --bin axle -- qbe ../examples/hello.axl > /tmp/hello.ssa
cargo run -p axle_cli --bin axle -- build ../examples/hello.axl -o /tmp/hello
/tmp/hello
```

The build command requires QBE and a C compiler. Set `AXLE_QBE` to a custom
QBE executable path or `CC` to a custom C compiler; it defaults to `qbe` and
`cc`. Without `-o`, the executable is written beside the source file using the
source filename stem.

```sh
qbe -t amd64_sysv -o /tmp/hello.s /tmp/hello.ssa
cc /tmp/hello.s runtime/axle_runtime.c -o /tmp/hello
/tmp/hello
```

`axle_codegen` writes string literals as byte arrays plus lengths so printing
and string equality work for UTF-8 data without relying on NUL termination.
Run the documentation site with `cd web && npm run dev`.
