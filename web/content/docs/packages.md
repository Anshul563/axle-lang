## Package layout

An Axle package is a directory with an `axle.toml` manifest and a `src/`
directory:

```text
my-service/
├── axle.toml
└── src/
    ├── main.axl
    └── greeting.axl
```

Create this structure with:

```sh
axle init my-service
```

This writes a starter manifest and `src/main.axl`. By convention,
`src/main.axl` is an executable package entry point; `src/lib.axl` is a library
entry point.

## Manifest and local dependencies

The current manifest format supports a package name/version and local path
dependencies, with optional semantic version constraints:

```toml
[package]
name = "my-service"
version = "0.1.0"

[dependencies]
text = "../axle-text"
geometry = { path = "../axle-geometry", version = "^1.2.0" }

[dependencies.http]
path = "../axle-http"
version = "~0.4.0"
```

A dependency path points to another package directory containing
`axle.toml` and `src/lib.axl`. A bare string path has no version constraint.
Package versions use `major.minor.patch`. Constraints may use caret or bare
versions (`^1.2.3`, `1.2.3`), tilde (`~1.2.3`), exact (`=1.2.3`), comparisons
(`>`, `>=`, `<`, `<=`), comma-separated conjunctions, and wildcards (`*`,
`1.*`, `1.2.*`). Axle checks each dependency's manifest version when resolving
imports and when generating a lockfile. Resolution follows dependencies
transitively: each dependency's manifest contributes its own dependencies,
cycles are tolerated, and a shared package reached by multiple importers is
resolved once while every version constraint is still validated. Axle does not
yet download registry packages.

Generate `axle.lock` from the manifest's local dependency paths with:

```sh
cd my-service
axle lock
```

The lockfile records canonical dependency paths, resolved versions, and hashes
of their manifests for direct and transitive dependencies. Direct entries use
their manifest keys; transitive entries use a quoted slash-separated path from
the root package, such as `"text/unicode"`. The current command validates
version constraints and regenerates the lockfile; it is not a package installer
or a registry resolver.

## Import source files

Use `mod name;` to load a sibling module. Axle looks for `name.axl`, then
`name/mod.axl`. Use `import` for an explicit relative path:

```axl
import "greeting.axl" as greeting;

fn main() -> int {
    print(greeting::hello());
    return 0;
}
```

If `as name` is omitted, the import derives its namespace from the source
filename. Refer to declarations through that namespace with `::`.

## Visibility and initialization

Functions and structs are private to their source module by default. Add `pub`
to expose a function or struct to importing modules:

```axl
pub fn hello() -> string {
    return "Hello";
}
```

An optional `fn init() -> int` runs once before the root `main`. Imported
modules initialize before their importers. Returning a nonzero value stops
startup and becomes the process exit status.

Each source module is loaded once, including when reached through multiple
imports. Native package builds generate separate QBE and assembly units for
modules before linking one executable.

## Check and build a package

Pass the package directory or its manifest:

```sh
axle check .
axle build . -o ./my-service
./my-service
```

Without `-o`, a package build writes to `target/<package-directory-name>`.
See the [CLI reference](/docs/cli) for output and toolchain options.
