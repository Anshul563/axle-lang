# Axle

Axle is a general-purpose programming language for backend development. Its
goals are very fast compilation, low runtime RAM and CPU usage, and native
binaries. The runtime supports per-request memory arenas so allocations can be
released together after a response is sent.

## Status

Axle is an early prototype. The lexer, parser, type checker, structured IR,
control-flow graph lowering, and a CFG optimizer are present. The language
supports `int`, `bool`, `string`, string operations, functions, control flow,
nested structs and arrays, and namespaced multi-file modules with visibility
rules. Local-path packages can be built with per-module QBE/assembly units and
module initialization hooks. Structs and arrays can cross function boundaries
by value and print recursively. The optimizer folds constants, propagates constant locals, removes
unreachable blocks and dead stores, and eliminates unused values. The CLI can
build native executables for 64-bit Linux (amd64 SysV) and run the language
test suite. The language definition lives in
[`docs/spec.md`](docs/spec.md) and the long-term plan in
[`docs/roadmap.md`](docs/roadmap.md).
Generated allocations use the active arena; native executable entry points
manage an arena for the full program run, and embedding hosts can activate one
arena per request.

## Repository layout

- `axle-compiler/` — Rust workspace containing the compiler crates.
- `web/` — Next.js documentation website.
- `docs/` — Language specification and design notes.
- `examples/` — Sample `.axl` programs.
- `stdlib/` — Planned standard library.
- `tests/` — Language-level `.axl` cases run by `axle test`.
- `install/` — Linux release installer scripts and tests.
- `editor/` — Planned VS Code extension and syntax highlighting.

## Quick start

```sh
cd axle-compiler
cargo check
cargo test
cargo run -p axle_cli --bin axle -- --version
cargo run -p axle_cli --bin axle -- parse ../examples/hello.axl
cargo run -p axle_cli --bin axle -- lex ../examples/hello.axl
cargo run -p axle_cli --bin axle -- check ../examples/factorial.axl
cargo run -p axle_cli --bin axle -- ir ../examples/hello.axl
cargo run -p axle_cli --bin axle -- cfg ../examples/fizzbuzz.axl
cargo run -p axle_cli --bin axle -- opt ../examples/fizzbuzz.axl
cargo run -p axle_cli --bin axle -- qbe ../examples/hello.axl > /tmp/hello.ssa
cargo run -p axle_cli --bin axle -- build ../examples/hello.axl -o /tmp/hello
/tmp/hello
cargo run -p axle_cli --bin axle -- test ../tests/cases
```

An executable package can be checked or built by passing its directory or
manifest path:

```sh
cargo run -p axle_cli --bin axle -- check ../my-service
cargo run -p axle_cli --bin axle -- build ../my-service -o /tmp/my-service
```

The build command requires QBE and a C compiler. Set `AXLE_QBE` to a custom
QBE executable path or `CC`/`AXLE_CC` to a custom C compiler; it defaults to
`qbe` and `cc`. Without `-o`, a source file builds beside that file using its
stem; a package builds to `target/<directory-name>` within the package.

Prebuilt compiler releases are provided for Linux x86_64 (GNU/Linux). Visit
the [download page](https://axle-lang.vercel.app/download) or use the release
installer (`install/axle-installer.sh`, published with each release) to detect
the platform, verify the release checksum, install `axle` to `~/.local/bin`,
and configure your shell PATH through a graphical wizard or terminal prompts.
The compiler itself requires no QBE to run, but `axle build` needs QBE and a C
compiler. Windows and macOS installers and binaries are not supported yet.

```sh
chmod +x axle-installer.sh
./axle-installer.sh --gui
```

Packages use `axle.toml`, `src/main.axl` (or `src/lib.axl` for a library), and
local path dependencies with optional semantic version constraints, resolved
transitively for builds and lockfiles. Package registry resolution is not
implemented yet; see [`docs/spec.md`](docs/spec.md).

`axle test` walks `tests/cases`, runs every `.axl` file through the entire
pipeline, and compares the native program's standard output and exit code with
`<name>.stdout` and `<name>.exit`. If QBE is not installed it still runs every
compiler stage and reports the case as `ok (static only)`. The optimizer
(`axle opt`) folds constants, propagates constant locals, folds constant
branches, removes unreachable blocks, and eliminates dead stores and unused
values before code generation.

The underlying toolchain can also be invoked directly:

```sh
qbe -t amd64_sysv -o /tmp/hello.s /tmp/hello.ssa
cc /tmp/hello.s runtime/axle_runtime.c -o /tmp/hello
/tmp/hello
```

`axle_codegen` writes string literals as byte arrays plus lengths so printing
and string equality work for UTF-8 data without relying on NUL termination.
Run the documentation site with `cd web && npm run dev`.
