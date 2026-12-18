## Everyday commands

Run `axle --help` for the installed compiler's summary. `path` can be a source
file, package directory, or `axle.toml` where supported.

| Command | Description |
|---|---|
| `axle --version` | Print the compiler version |
| `axle parse <path>` | Parse a file or package |
| `axle lex <path>` | Print the token stream with line and column positions |
| `axle check <path>` | Parse and type-check without native code generation |
| `axle build <path> [-o output]` | Build and link a native executable |
| `axle debug-build <path> [-o output]` | Build a source-debuggable scalar executable |
| `axle fmt <file>` | Format an Axle source file in place |
| `axle init [path]` | Create a package manifest and starter source file |
| `axle lock [path]` | Generate `axle.lock` from direct and transitive local dependencies and validate version constraints |
| `axle fuzz <path> [iterations]` | Run deterministic full-pipeline mutations and report reached stages |
| `axle bench <path> [passes]` | Time repeated type-check passes and report timing statistics |
| `axle test [directory]` | Run `.axl` test cases in a directory |
| `axle lsp` | Start the JSON-RPC language server on standard I/O |

## Inspect compiler stages

These commands print intermediate representations or generated source:

```sh
axle ir examples/hello.axl
axle cfg examples/hello.axl
axle opt examples/hello.axl
axle qbe examples/hello.axl
axle c examples/hello.axl
```

`ir` prints typed intermediate representation. `cfg` prints the unoptimized
control-flow graph; `opt` prints the optimized graph. `qbe` emits optimized
QBE IL. `c` emits the scalar C backend (int, bool, string, control flow, and
recursive functions) and is not a replacement for the QBE-based build path for
every Axle feature.

Other development commands are:

```sh
axle fuzz examples/hello.axl
axle fuzz examples/hello.axl 5000
axle bench examples/hello.axl
axle bench examples/hello.axl 50
```

`fuzz` runs deterministic mutations through parsing, type checking, IR, CFG,
optimization, and QBE generation, reports counts for each reached stage, and
fails if a mutation panics. `bench` repeats check passes and reports total,
average, minimum, and maximum durations; it is a development aid, not a stable
performance benchmark.

## Build output

For a source file, the default executable is written beside that file using
its filename without `.axl`. For a package directory, the default output is
`target/<directory-name>`. Choose an explicit output with `-o`:

```sh
axle build src/main.axl -o ./build/my-service
./build/my-service
```

There is no `axle run` command in v0.1.0. Run the generated executable
directly. A successful build requires `qbe` and `cc` (or configured
alternatives).

Generated assembly is cached per source module by a hash of its QBE IL.
Package builds store cached units in `target/axle-cache`; standalone file
builds use a per-output cache directory under the system temp directory.
Changing a module recompiles only the affected unit, and `AXLE_NO_CACHE=1`
forces a full QBE compile.

## Test directories

`axle test` accepts a directory, not an individual `.axl` file. A test case
contains a `.axl` source file and optional expected-output sidecars:

```text
tests/cases/
├── hello.axl
├── hello.stdout
└── hello.exit
```

The runner compiles each case and compares standard output and exit status
with the sidecars. When QBE or a C compiler is unavailable, it can perform
static checks and report cases as `ok (static only)`.

## Build settings

| Setting | Meaning |
|---|---|
| `AXLE_QBE` | QBE executable; defaults to `qbe` |
| `AXLE_CC` | C compiler; defaults to `CC`, then `cc` |
| `CC` | C compiler fallback if `AXLE_CC` is unset |
| `AXLE_OPT` | Numeric optimization level passed to the C compiler |
| `AXLE_DEBUG` | Enables debug information for linked native output |
| `AXLE_TARGET` | Optional target selector; currently accepts `x86_64-linux` |
| `AXLE_NO_CACHE` | Bypass the per-module assembly cache and recompile with QBE |

`axle build <path> --debug` selects debug settings. `axle build <path>
--release` selects optimization level 2. These flags currently use the
default output path; use `debug-build <path> -o output` when an explicit
destination is needed for the source-debuggable scalar build.

## Common workflow

```sh
axle fmt src/main.axl
axle check .
axle test tests/cases
axle build . -o ./my-service
./my-service
```
