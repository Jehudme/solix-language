# DAP Debug Adapter Client (`debug.ts`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`editors/vscode/src/debug.ts`](../../../../../editors/vscode/src/debug.ts), [`editors/vscode/package.json`](../../../../../editors/vscode/package.json) |
| **Last Verified** | `2026-12-03` |

## Summary

The debug client module in [`editors/vscode/src/debug.ts`](../../../../../editors/vscode/src/debug.ts) connects VS Code's Debug Adapter Protocol UI to `solix dap`, enabling interactive breakpoints, stepping, call stack inspection, and inline variable overlays for Solix programs and test suites. It bridges a critical gap between source editing and VM execution: because `solix dap` debugs compiled `.slxb` or `.slxp`/`.slxarc` bytecode containers rather than uncompiled `.slx` text, the debug client automatically compiles the enclosing project before starting a debug session and rewrites the launch target to the freshly built archive.

Mechanically, `debug.ts` exports three providers registered in [`VS Code Extension Entrypoint`](extension.md): `SolixDebugAdapterDescriptorFactory` (which spawns `solix dap` either in an integrated terminal over an ephemeral localhost TCP port or in headless `--stdio` mode), `SolixDebugConfigurationProvider` (which handles zero-configuration `F5` launches and pre-launch `solix build` orchestration), and `SolixInlineValuesProvider` (which scans visible source lines to render live variable values inline while paused at a breakpoint).

> [!NOTE]
> Protocol-level DAP request handling, breakpoint mapping, register/heap inspection, and Watch expression evaluation are documented in the [DAP Index](../dap/README.md) and [`solix dap`](../../commands/dap.md).

## Debug Adapter Transport Modes (`SolixDebugAdapterDescriptorFactory`)

`SolixDebugAdapterDescriptorFactory.createDebugAdapterDescriptor` selects between two transport modes based on `session.configuration.console` and the `SOLIX_HEADLESS_DAP` environment variable. When `session.configuration.console === 'internalConsole'` or `process.env.SOLIX_HEADLESS_DAP === '1'`, the factory returns a `vscode.DebugAdapterExecutable` that spawns `this.solixBinaryPath` with `['dap', '--stdio']` and `RUST_BACKTRACE: '1'`, routing all DAP JSON-RPC frames over standard I/O without opening a terminal.

In the default integrated-terminal mode, the factory binds an ephemeral TCP port on `127.0.0.1:0` using Node's `net.createServer()` (`getAvailablePort`), closes the probe socket, and opens a `Solix Debug` terminal configured with `cwd: session.configuration.cwd || undefined`. It shows the terminal, sends `"<solixBinaryPath>" dap --port <port>` (using PowerShell call syntax `& "..."` on `win32`), polls `127.0.0.1:<port>` every `25` ms via `waitForTcpPort` for up to `8000` ms until the DAP listener accepts connections, and returns `new vscode.DebugAdapterServer(port, '127.0.0.1')`. Running `solix dap` inside an integrated terminal allows interactive `stdin` and colored `stdout`/`stderr` from the debugged Solix program to flow naturally in the terminal pane.

## Zero-Config Launch & Pre-Launch Build (`SolixDebugConfigurationProvider`)

`package.json` contributes the `'solix'` debugger type with launch properties `program` (default `"${workspaceFolder}"`), `stopOnEntry` (default `false`), `args` (default `[]`), `cwd` (default `"${workspaceFolder}"`), and `testMode` (default `false`), alongside an initial configuration named `Debug Solix Program`. `SolixDebugConfigurationProvider.provideDebugConfigurations` supplies a matching initial template targeting `"${file}"` when generating a new `launch.json`.

When a user presses `F5` without a `launch.json`—leaving `type`, `request`, and `name` all undefined—`resolveDebugConfiguration` synthesizes a launch configuration automatically: if the active editor's `languageId` is `'solix'`, it creates `Debug Current File` targeting the active file; otherwise, if a `WorkspaceFolder` is open, it creates `Debug Solix Project` targeting `folder.uri.fsPath`; otherwise it displays an error and returns `undefined` to cancel the launch.

Once a `targetPath` is resolved (falling back to the active editor or workspace folder if `debugConfiguration.program` is empty), `resolveDebugConfiguration` calls `findProjectRoot(targetPath)` from [`Workspace Manifest & Profile Discovery`](manifest_discovery.md). Inside a manifest project, it sets `debugConfiguration.cwd = projectRoot`, determines `selectedProfile` (`debugConfiguration.profile` if non-empty, else `'test'` when `debugConfiguration.testMode` is `true`, else `getActiveBuildProfile()` from [`Extension Commands`](commands.md)), and executes `solix build --profile <selectedProfile>` asynchronously with a `60000` ms timeout. If the pre-launch build fails, an error notification is shown and `undefined` aborts debugging cleanly; if it succeeds, `resolveArtifactPath(projectRoot, selectedProfile, packageName)` locates the `.slxp` (or `.slxarc`) archive and assigns it to `debugConfiguration.program`. Outside a manifest project, `debugConfiguration.program` remains `targetPath` for single-file debugging.

## Inline Variable Value Lookup (`SolixInlineValuesProvider`)

While execution is paused at a breakpoint, VS Code queries `SolixInlineValuesProvider.provideInlineValues(document, viewPort, context)` to annotate source lines with live variable values. The provider iterates from `viewPort.start.line` through `context.stoppedLocation.end.line`, strips single- and double-quoted string literals (replacing them with spaces to preserve column offsets) and `//` line comments, and matches typed variable declarations—`var`, primitive types (`int8`–`int64`, `uint8`–`uint64`, `float32`, `float64`, `bool`, `char`, `string`), or `PascalCase` class/interface types—followed by an identifier and `=`, `;`, `,`, or `)`. For each match, it computes the exact `vscode.Range` of the identifier and returns a `vscode.InlineValueVariableLookup(wordRange, variableName, false)` entry so VS Code queries the active DAP session's current frame scope for each declared variable.

---

## References

### Uses / Redirects To
- [VS Code Index](README.md) — Parent index for all VS Code extension specifications.
- [Workspace Manifest & Profile Discovery (`manifest.ts`)](manifest_discovery.md) — Provides `findProjectRoot`, `resolveManifestFile`, and `resolveArtifactPath` during pre-launch resolution.
- [Extension Commands (`commands.ts`)](commands.md) — Supplies `getActiveBuildProfile()` and invokes `solix.debugMain` / `solix.debugTest`.
- [DAP Index](../dap/README.md) — Documents the `solix dap` server protocol and VM debugging capabilities.
- [`solix dap`](../../commands/dap.md) — Documents the `--stdio` and `--port` CLI flags used by `SolixDebugAdapterDescriptorFactory`.

### Used By / Referenced From
- [VS Code Index](README.md) — Indexes `debug.ts` as the DAP debug client specification.
- [VS Code Extension Entrypoint (`extension.ts`)](extension.md) — Registers `SolixDebugAdapterDescriptorFactory`, `SolixDebugConfigurationProvider`, and `SolixInlineValuesProvider`.
