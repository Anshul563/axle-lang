# Axle VS Code extension

This folder contains the manifest, language configuration, and TextMate grammar
for Axle. Open this folder in VS Code and press `F5` to launch an Extension
Development Host.

Axle files use the Axle logo in the Explorer and language icon locations. The
`Axle` file icon theme can be selected in VS Code with **Preferences: File Icon
Theme**. The same logo is used as the Marketplace extension icon.

The extension provides offline completions for Axle keywords, types, builtins,
and common code snippets. Use **Axle: Debug Current File** to build and start a
source-level debug session. Debugging currently supports one source file
without imports through the scalar C backend. It requires the Axle compiler, a
C compiler, GDB, and the Microsoft C/C++ VS Code extension; aggregate, async,
and service programs are not supported yet. Set `axle.compilerPath` or
`axle.debuggerPath` if the tools are not available on `PATH`.
