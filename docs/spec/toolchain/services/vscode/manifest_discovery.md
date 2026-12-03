# Workspace Manifest & Profile Discovery (`manifest.ts`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`editors/vscode/src/manifest.ts`](../../../../../editors/vscode/src/manifest.ts) |
| **Last Verified** | `2026-12-03` |

## Summary

The manifest discovery module in [`editors/vscode/src/manifest.ts`](../../../../../editors/vscode/src/manifest.ts) provides pure filesystem and text-parsing utilities that locate Solix project roots, extract declared build profiles, resolve compiled package artifacts, and construct profile-routed CLI argument arrays. Because commands, task providers, and debug launchers all need to map an arbitrary open `.slx` file or workspace folder back to its enclosing project configuration without spawning a subprocess on every UI interaction, `manifest.ts` keeps project discovery synchronous, deterministic, and independent of the Language Server.

Mechanically, `findProjectRoot` walks upward from a file or directory for up to ten ancestor levels looking for `manifest.yaml`, `manifest.yml`, or `manifest.toml` via `resolveManifestFile`. Once a manifest is located, `parseManifestProfiles` extracts custom or standard profile entries (falling back to `debug`, `release`, and `test` when none are declared), `resolveArtifactPath` locates `.slxp` or `.slxarc` build outputs under `build/<profile>/`, and `buildProfileCommandArgs` formats consistent `build`, `run`, and `test` argument vectors for [`Extension Commands`](commands.md) and [`DAP Debug Adapter Client`](debug_client.md).

> [!NOTE]
> The lightweight parser in `manifest.ts` extracts profile metadata for VS Code QuickPick menus and command routing only; authoritative manifest validation, YAML anchor expansion, and dependency graph resolution are performed by the compiler as specified in [Manifest Schema](../../../compilation/project_config/manifest_schema.md).

## Project Root & Manifest Resolution

`resolveManifestFile(directory)` checks `MANIFEST_FILENAMES` in strict precedence order—`manifest.yaml`, `manifest.yml`, and `manifest.toml`—returning the first existing path inside `directory` or `undefined` when none is present. By prioritizing `manifest.yaml` ahead of compatibility `.yml` and `.toml` filenames, the extension aligns with the canonical project configuration format while still supporting legacy workspaces.

`findProjectRoot(initialFilePath)` normalizes `initialFilePath` by calling `fs.statSync`: if the path is a directory, traversal begins at that directory; otherwise it begins at `path.dirname(initialFilePath)`. The loop probes `resolveManifestFile` across at most `10` parent hops (`depthIndex < 10`), terminating early if `path.dirname(currentDirectory) === currentDirectory` at the filesystem root. Any filesystem error (such as a deleted file or virtual URI path) is caught and returns `undefined`, allowing callers to degrade gracefully to single-file execution.

## Profile Extraction & Default Presets

`parseManifestProfiles(manifestContent, isYaml = true)` extracts `ManifestProfileEntry` records (`{ label, description }`) from manifest text while deduplicating profile names through a `Set<string>`. In YAML mode, a line-oriented indentation scanner locates the `profiles:` block, treats keys indented at `profilesIndent + 2` that end with `:` (excluding YAML anchor `&` prefixes and `<<` merge keys) as profile names, and inspects nested keys at `profilesIndent + 4` or deeper for `description`, `build_type`, and `optimization` fields. Inline `#` comments and surrounding quotes are stripped before joining those fields into the QuickPick `description` string.

When `isYaml` is `false` (for `manifest.toml`), `parseManifestProfiles` scans for `[profiles.<name>]` section headers instead. In either mode, if a profile declares no descriptive fields, `defaultProfileDescription` supplies standard descriptions for `debug` (`Development build profile with debugging symbols`), `release` (`Optimized build profile with bytecode inlining`), and `test` (`Test build profile with unit testing harnesses enabled`), or formats `Custom manifest build profile '<name>'` for user-defined profiles. If zero profiles are found—for example in a minimal manifest or missing file—`parseManifestProfiles` returns a fresh copy of `DEFAULT_PROFILES` (`debug`, `release`, `test`).

## Artifact Discovery, Source Collection & CLI Routing

`resolveArtifactPath(projectRoot, profileName, packageName)` maps a project root, active profile, and package name to its expected output archive under `build/<profileName>/`. It checks for `<packageName>.slxp` first and falls back to `<packageName>.slxarc` if the `.slxp` container does not exist on disk; if neither file exists yet (for example before the first build), it returns the canonical `.slxp` path so downstream `build` + `run` chains target the standard [Package Container](../../../compilation/bundling/slxp_container.md) extension.

For whole-project inspection commands such as disassembly and synthesized API generation, `collectSolixSourcesRecursive(directory)` recursively traverses `directory` (typically `<projectRoot>/src`), collects every regular file ending in `.slx`, and sorts the resulting paths lexicographically for deterministic compiler invocation. Finally, `buildProfileCommandArgs(action, profileName, artifactOrTarget?)` centralizes CLI flag construction across `commands.ts`: `'build'` yields `['build', '--profile', profileName]`, `'test'` yields `['run', '--profile', profileName, '--test', ...]` (appending `artifactOrTarget` when provided), and `'run'` yields `['run', '--profile', profileName, ...]` (appending `artifactOrTarget` when provided).

---

## References

### Uses / Redirects To
- [VS Code Index](README.md) — Parent index for all VS Code extension specifications.
- [Manifest Schema](../../../compilation/project_config/manifest_schema.md) — Defines the authoritative `manifest.yaml` schema parsed by `manifest.ts`.
- [Package Container](../../../compilation/bundling/slxp_container.md) — Specifies the `.slxp` and `.slxarc` archive formats resolved by `resolveArtifactPath`.

### Used By / Referenced From
- [VS Code Index](README.md) — Indexes `manifest.ts` as the workspace discovery module.
- [Extension Commands (`commands.ts`)](commands.md) — Uses `findProjectRoot`, `parseManifestProfiles`, `resolveArtifactPath`, `collectSolixSourcesRecursive`, and `buildProfileCommandArgs`.
- [DAP Debug Adapter Client (`debug.ts`)](debug_client.md) — Uses `findProjectRoot`, `resolveManifestFile`, and `resolveArtifactPath` during pre-launch debug configuration resolution.
