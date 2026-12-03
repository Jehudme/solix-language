# Build & Run Task Provider (`tasks.ts`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`editors/vscode/src/tasks.ts`](../../../../../editors/vscode/src/tasks.ts), [`editors/vscode/package.json`](../../../../../editors/vscode/package.json) |
| **Last Verified** | `2026-12-03` |

## Summary

The task provider in [`editors/vscode/src/tasks.ts`](../../../../../editors/vscode/src/tasks.ts) integrates Solix project builds and execution into VS Code's native `Tasks: Run Task` and `tasks.json` automation framework. By exposing `SolixTaskProvider` under task type `'solix'`, developers can bind Solix builds to default keyboard shortcuts (`Ctrl+Shift+B`), run pre-launch build tasks from `launch.json`, and customize subcommand arguments per workspace without writing shell wrapper scripts.

Mechanically, `SolixTaskProvider` receives the resolved `solixBinaryPath` from [`VS Code Extension Entrypoint`](extension.md) at activation time and implements both `provideTasks()` (to synthesize standard workspace tasks dynamically) and `resolveTask(task)` (to hydrate user-authored `tasks.json` definitions). Every generated `vscode.Task` executes `this.solixBinaryPath` directly via `vscode.ProcessExecution` rather than through an intermediate shell, ensuring consistent argument passing across Linux, macOS, and Windows.

> [!NOTE]
> The `package.json` manifest declares a `taskDefinitions` schema for `"type": "solix"` requiring `"command"` and optionally accepting `"profile"`, while `SolixTaskProvider.resolveTask` reads `taskDefinition.command` and `taskDefinition.args` to construct the `ProcessExecution` invocation.

## Auto-Provided Workspace Tasks

When VS Code queries `provideTasks()`, `createTasks()` inspects `vscode.workspace.workspaceFolders`. If no workspace folders are open, it returns an empty array so non-workspace single-file sessions are not cluttered with project tasks. When at least one workspace folder is present, `createTasks()` scaffolds four standard tasks scoped to `workspaceFolders[0]`:
1. `solix build --debug` — Built with subcommand `'build'` and argument `['--debug']`, assigned to `vscode.TaskGroup.Build`.
2. `solix build --release` — Built with subcommand `'build'` and argument `['--release']`, assigned to `vscode.TaskGroup.Build`.
3. `solix build --test` — Built with subcommand `'build'` and argument `['--test']`, assigned to `vscode.TaskGroup.Test`.
4. `solix run` — Built with subcommand `'run'` and empty arguments `[]`, left ungrouped so it appears in general task lists without competing as the default build task.

Each task sets its human-readable name to `solix <subcommand> <args>` (or `solix run` when `args` is empty) and its source label to `'solix'`.

## Custom `tasks.json` Resolution & Process Execution

When a user defines a custom task in `.vscode/tasks.json` with `"type": "solix"`, VS Code invokes `resolveTask(task)` before execution. `SolixTaskProvider` verifies `task.definition.type === 'solix'` (returning `undefined` for unrelated task types) and delegates to `buildTask`, defaulting `subcommand` to `'build'` if `taskDefinition.command` is omitted, defaulting `extraArguments` to `[]` if `taskDefinition.args` is omitted, and preserving `task.scope || vscode.TaskScope.Workspace`.

Inside `buildTask`, `SolixTaskProvider` constructs `vscode.ProcessExecution(this.solixBinaryPath, [subcommand, ...extraArguments], executionOptions)`. When `scope` is a concrete `vscode.WorkspaceFolder` (detected via `typeof scope === 'object' && 'uri' in scope`), `executionOptions.cwd` is set to `scope.uri.fsPath` so `solix` locates `manifest.yaml` in the workspace root. The resulting `vscode.Task` attaches the `['$solix']` problem matcher identifier and stores `{ type: 'solix', command: subcommand, args: extraArguments }` as its task definition.

---

## References

### Uses / Redirects To
- [VS Code Index](README.md) — Parent index for all VS Code extension specifications.
- [`solix build`](../../commands/build.md) — Documents the `solix build` subcommand and profile flags invoked by build tasks.
- [`solix run`](../../commands/run.md) — Documents the `solix run` subcommand invoked by the run task.

### Used By / Referenced From
- [VS Code Index](README.md) — Indexes `tasks.ts` as the build and run task provider specification.
- [VS Code Extension Entrypoint (`extension.ts`)](extension.md) — Registers `SolixTaskProvider` during extension activation.
