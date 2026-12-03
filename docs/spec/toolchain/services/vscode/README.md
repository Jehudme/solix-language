# VS Code Extension Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`editors/vscode/`](../../../../../../editors/vscode/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies the official Solix Visual Studio Code extension (`editors/vscode`), client commands, debugger integration, task providers, and TextMate grammars.

## Extension Modules

- [VS Code Extension Entrypoint (`extension.ts`)](extension.md) — Initializes the `vscode-languageclient` (`^11.0.1`) connection to `solix lsp`, registers commands/tasks/debug providers, and monitors `manifest.yaml` changes.
- [Extension Commands (`commands.ts`)](commands.md) — Implements `solix.runMain`, `solix.debugMain`, `solix.runTest`, `solix.debugTest`, `solix.buildProject`, `solix.syncPackages`, `solix.showDisassembly`, `solix.showSynthesizedApi`, `solix.selectProfile`, and `solix.restartServer`.
- [DAP Debug Adapter Client (`debug.ts`)](debug_client.md) — Spawns `solix dap` sessions for `solix` debug configurations and maps active profile/entry launch settings cleanly.
- [Build & Run Task Provider (`tasks.ts`)](tasks.md) — Provides integrated VS Code build/test/clean tasks backed by `solix build` and `solix test`.
- [Workspace Manifest & Profile Discovery (`manifest.ts`)](manifest_discovery.md) — Detects `manifest.yaml` projects in workspace folders, surfaces profile pickers, and resolves toolchain binary paths.
- [TextMate Syntax Grammars & Snippets](grammars.md) — Defines TextMate scopes for `.slx` (`solix.tmLanguage.json`), `.slxdasm`/`.slxasm` (`solix-disasm.tmLanguage.json`), `language-configuration.json`, and `snippets/solix.code-snippets`.

---

## References

### Uses / Redirects To
- [VS Code Extension Entrypoint (`extension.ts`)](extension.md) — Initializes the `vscode-languageclient` (`^11.0.1`) connection to `solix lsp`, registers c
- [Extension Commands (`commands.ts`)](commands.md) — Implements `solix.runMain`, `solix.debugMain`, `solix.runTest`, `solix.debugTest`, `solix.
- [DAP Debug Adapter Client (`debug.ts`)](debug_client.md) — Spawns `solix dap` sessions for `solix` debug configurations and maps active profile/entry
- [Build & Run Task Provider (`tasks.ts`)](tasks.md) — Provides integrated VS Code build/test/clean tasks backed by `solix build` and `solix test
- [Workspace Manifest & Profile Discovery (`manifest.ts`)](manifest_discovery.md) — Detects `manifest.yaml` projects in workspace folders, surfaces profile pickers, and resol
- [TextMate Syntax Grammars & Snippets](grammars.md) — Defines TextMate scopes for `.slx` (`solix.tmLanguage.json`), `.slxdasm`/`.slxasm` (`solix
- [LSP Index](../lsp/README.md) — Language server backend.
- [DAP Index](../dap/README.md) — Debug adapter backend.
- [Manifest Schema](../../../compilation/project_config/manifest_schema.md) — Discovered project manifests.

### Used By / Referenced From
- [Services Index](../README.md) — Parent services group.
- [Install Command](../../commands/install.md) — Installs extension via `solix install --vscode`.
