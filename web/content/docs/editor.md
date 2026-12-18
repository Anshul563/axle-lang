## VS Code extension

The Axle Language extension provides `.axl` syntax highlighting, language
configuration, offline completions, and an **Axle: Debug Current File** command.
Install the extension from the Visual Studio Marketplace by searching for
**Axle Language** (publisher `anshulll84`) or use the
[extension page](https://marketplace.visualstudio.com/items?itemName=anshulll84.axle-language).

The extension does not install the compiler for you. Install the Linux
compiler and make sure `axle` is on the environment `PATH` used by VS Code.
If it is installed elsewhere, configure the compiler executable:

```json
{
  "axle.compilerPath": "/path/to/axle"
}
```

## Source debugging

The extension's debug command uses the Axle compiler to build a scalar
debuggable program and uses GDB through the Microsoft C/C++ extension. Install
the C/C++ extension and GDB, then open a `.axl` file and run
**Axle: Debug Current File** from the Command Palette.

If GDB is not named `gdb` or is not on `PATH`, set:

```json
{
  "axle.debuggerPath": "/path/to/gdb"
}
```

The current debug path is for scalar programs supported by Axle's C backend,
including int, bool, and string values. It is not a complete debugger for every
aggregate, async, or HTTP feature.

## Language server

The compiler includes `axle lsp`, a JSON-RPC language-server process that
communicates over standard input and output. It is a protocol endpoint; editor
integration depends on a client that launches it and understands the
implemented features. The current VS Code extension provides its own
completions and does not require the language server to be started manually.
