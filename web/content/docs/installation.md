## What you need

Axle v0.1.0 is a **Linux x86_64 (GNU/Linux)** release. The compiler can parse
and type-check programs without the native build tools. To build and run native
executables, install:

- **QBE**, which translates Axle's generated intermediate code to assembly.
- A **C compiler** available as `cc`; the compiler links in Axle's C runtime.

On Ubuntu or Debian:

```sh
sudo apt update
sudo apt install qbe build-essential
```

Other Linux distributions may package QBE and a C compiler separately.

## Download the compiler

Download `axle-0.1.0-linux-x86_64-gnu.tar.gz` from the
[v0.1.0 release page](https://github.com/Anshul563/axle-lang/releases/tag/v0.1.0),
then extract it:

```sh
tar -xzf axle-0.1.0-linux-x86_64-gnu.tar.gz
```

Install the executable in a user-owned directory:

```sh
mkdir -p "$HOME/.local/bin"
install -m 755 ./axle "$HOME/.local/bin/axle"
```

Make sure `$HOME/.local/bin` is on your `PATH`. For Bash, add this line to
`~/.bashrc` if it is not already configured:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Open a new terminal, or run `source ~/.bashrc`, then verify the installation:

```sh
axle --version
```

The expected output is `Axle compiler 0.1.0`.

## Check the toolchain

Confirm that the executable and native build tools are available:

```sh
command -v axle
command -v qbe
command -v cc
```

The compiler executable itself does not need QBE just to display its version,
parse source, or type-check a program. `axle build` and runtime test execution
need both QBE and a C compiler.

If QBE or your C compiler is installed under a non-standard command name, set
the tool path for the current shell:

```sh
export AXLE_QBE=/path/to/qbe
export AXLE_CC=/path/to/cc
```

Axle also honors `CC` when `AXLE_CC` is not set.

## Platform support

This release targets Linux x86_64 only. Windows and macOS binaries are not
provided, and the generated runtime uses POSIX interfaces.
