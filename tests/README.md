# Language tests

These are end-to-end `.axl` programs. `axle test` runs every case through the
whole compiler pipeline (lexer, parser, type checker, IR, CFG, optimizer, QBE
codegen) and, when `qbe` and a C compiler are available, builds a native
binary, executes it, and checks its output.

## Running

From `axle-compiler/`:

```sh
cargo run -p axle_cli --bin axle -- test ../tests/cases
```

Or from the repository root with a built binary:

```sh
axle-compiler/target/debug/axle test tests/cases
```

If `qbe` is not on `PATH`, every case still goes through all compiler stages
and is reported as `ok (static only)`. This lets contributors without QBE keep
the front end honest. Set `AXLE_QBE` to point at a specific `qbe` binary.

## Case format

A case is a `<name>.axl` file plus optional companion files:

| File | Required | Meaning |
|---|---|---|
| `<name>.axl` | yes | The program to compile. |
| `<name>.stdout` | no | Exact expected standard output, compared byte-for-byte. Defaults to empty. |
| `<name>.exit` | no | Expected process exit code. Defaults to `0`. |

The C runtime is embedded in the `axle` binary, so cases do not need to locate
`runtime/axle_runtime.c` themselves.

## Adding a case

1. Add `tests/cases/<name>.axl`.
2. Run `axle test` to see the actual output.
3. Save the expected output to `tests/cases/<name>.stdout` (and `<name>.exit`
   if it is not zero).
4. Re-run `axle test`; all cases should pass.

Compile-time error diagnostics are covered by Rust unit tests in each crate,
so this directory intentionally contains only runnable programs.
