## Install with the graphical installer (Linux)

Axle v0.1.0 is a **Linux x86_64 (GNU/Linux)** release. Open the
[download page](/download) to detect your platform and download the matching
installer. Prebuilt packages are currently available only for Linux x86_64;
Windows and macOS are not supported yet.

Download `axle-installer.sh` from the
[v0.1.0 release page](https://github.com/Anshul563/axle-lang/releases/tag/v0.1.0),
then start the graphical setup wizard:

```sh
chmod +x ~/Downloads/axle-installer.sh
~/Downloads/axle-installer.sh --gui
```

The installer:

- selects the Linux x86_64 release archive and verifies its SHA-256 checksum;
- installs `axle` to `~/.local/bin/axle`;
- adds that directory to your shell PATH in `.bashrc`, `.zshrc`, or the fish
  configuration based on your `$SHELL`;
- checks whether `qbe` and a C compiler are available for native builds.

`--gui` uses `zenity` or `kdialog` to display setup dialogs. On systems without
either tool, or over SSH, run the installer in the terminal instead.

## Install from the terminal

```sh
curl -fsSL https://github.com/Anshul563/axle-lang/releases/download/v0.1.0/axle-installer.sh -o axle-installer.sh
chmod +x axle-installer.sh
./axle-installer.sh --cli --yes
```

The installer resolves the latest release manifest by default. Common options:

| Option | Meaning |
|---|---|
| `--gui` / `--cli` | Choose graphical dialogs or terminal output |
| `--yes` | Skip confirmation prompts (useful for automation) |
| `--version <version>` | Install a specific release, such as `0.1.0` |
| `--prefix <dir>` | Install somewhere other than `~/.local/bin` |
| `--no-path` | Do not modify shell PATH configuration |
| `--archive <file>` | Install from a local release archive |
| `--sha256 <digest>` | Expected SHA-256 digest for `--archive` |

For an explicit release version you can also run:

```sh
./axle-installer.sh --version 0.1.0 --prefix "$HOME/.local/bin"
```

Open a new terminal after installation, then verify the compiler:

```sh
axle --version
```

The expected output is `Axle compiler 0.1.0`.

## Manual tarball installation

If you prefer to install the release archive yourself, download
`axle-0.1.0-linux-x86_64-gnu.tar.gz` and `SHA256SUMS` from the
[v0.1.0 release page](https://github.com/Anshul563/axle-lang/releases/tag/v0.1.0),
then verify and extract it:

```sh
sha256sum -c --ignore-missing SHA256SUMS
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

Open a new terminal, or run `source ~/.bashrc`, then verify:

```sh
axle --version
```

## Check the toolchain

Confirm that the executable and native build tools are available:

```sh
command -v axle
command -v qbe
command -v cc
```

The compiler executable itself does not need QBE just to display its version,
parse source, or type-check a program. `axle build` and runtime test execution
need both QBE and a C compiler. On Ubuntu or Debian:

```sh
sudo apt update
sudo apt install qbe build-essential
```

If QBE or your C compiler is installed under a non-standard command name, set
the tool path for the current shell:

```sh
export AXLE_QBE=/path/to/qbe
export AXLE_CC=/path/to/cc
```

Axle also honors `CC` when `AXLE_CC` is not set.

## Platform support

This release targets Linux x86_64 only. Windows and macOS binaries and
installers are not provided, and the generated runtime uses POSIX interfaces.
See the [repository quick start](https://github.com/Anshul563/axle-lang#quick-start)
to build the compiler from source with Rust.
