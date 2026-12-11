## Create a source file

Create `hello.axl` with a `main` function:

```axl
fn main() -> int {
    print("Hello from Axle!");
    return 0;
}
```

Axle functions declare parameter and return types. An executable needs a
top-level `fn main() -> int`. `print` writes a value followed by a newline.

## Check, build, and run

From the directory containing `hello.axl`, first type-check it, then compile it:

```sh
axle check hello.axl
axle build hello.axl -o ./hello
./hello
```

You should see:

```text
Hello from Axle!
```

`axle build` requires QBE and a C compiler. See
[Install Axle](/docs/installation) if those tools are not installed.

There is no `axle run` command in v0.1.0. Build an executable with `axle build`,
then run the output path yourself. The `axle test` command is for a directory
of test cases, not for launching one `.axl` file.

## Add a function

Functions can call other functions and return typed values:

```axl
fn add(left: int, right: int) -> int {
    return left + right;
}

fn main() -> int {
    let answer = add(20, 22);
    print(answer);
    return 0;
}
```

Use `axle check hello.axl` to find syntax and type errors before trying a native
build. The compiler reports errors with source locations.

## Try the included examples

The repository includes runnable programs under `examples/`:

```sh
axle check examples/factorial.axl
axle build examples/factorial.axl -o /tmp/factorial
/tmp/factorial
```

Other examples demonstrate loops, asynchronous tasks, and backend service
builtins. The [language reference](/docs/language) describes the supported
syntax and behavior.
