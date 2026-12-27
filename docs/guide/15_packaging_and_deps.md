# 15. Packaging & Dependencies

> [!TIP]
> Solix resolves dependencies from three sources: your local package store (`~/.solix/packages/`), local filesystem paths (`path:`), and GitHub releases (`github:`). There is no central remote registry.

## 1. Create, Build & Install a Local Library

Scaffold a reusable library with `--lib`, build the `release` profile, and install the `.slxp` archive into `~/.solix/packages/`:

```bash
solix new --lib math_helpers
cd math_helpers
solix build --profile release
solix install build/release/math_helpers.slxp
```

Verify it appears in the store (use `--force` to overwrite an existing version):

```bash
solix list
```

## 2. Dependency Sources & Version Constraints

Add a local-store dependency using `solix add` (supports `--dep-profile`, `--visibility public|private`, and `--pkg-dir`):

```bash
cd ../my_app
solix add math_helpers@0.1.0 --visibility private
```

Or declare any of the three dependency sources directly under `profiles.<name>.dependencies:` in `manifest.yaml`:

```yaml
profiles:
  release:
    dependencies:
      # 1. Local store (~/.solix/packages/)
      math_helpers:
        version: "0.1.0"
        profile: release
      # 2. Local directory path
      local_core:
        version: "0.1.0"
        path: "../local_core"
        profile: release
      # 3. GitHub release asset
      solix:
        version: "4.0.2"
        profile: release
        github: "Jehudme/solix-standart"
```

Version constraints support exact pins (`"4.0.2"`), caret ranges (`"^4.0"`), comparators (`">=1.0, <2.0"`), and wildcards (`"*"`).

## 3. Lockfiles (`solix.lock`), Updates & Integrity

- `solix.lock` pins every resolved package with its cryptographic **SHA-256** digest.
- Run `solix update` (or `solix update <pkg>`) to refresh dependency resolutions and update `solix.lock`.
- Use `--no-verify` only for local debugging when bypassing checksum verification.
- Manage the local store and exports with `solix uninstall`, `solix export`, and `solix info`.

## 4. `public` vs `private` Visibility & Isolation

Set `visibility: private` (the default) when a dependency is an internal implementation detail so downstream consumers do not inherit or conflict with its symbols or version. Because Solix isolates per-binary native registries and content-addresses dependency symbols, two packages can depend on different versions of `solix-standart` simultaneously without colliding.

Use `visibility: public` only when types from that dependency appear directly in your library's public method signatures, fields, or inheritance hierarchies (`E0328` rejects private-dependency leaks).

> [!WARNING]
> When iterating on a `path:` dependency that shares the same version as an older package cached in `~/.solix/packages/`, install the rebuilt archive with `solix install --force` or test with an isolated `--pkg-dir` so `solix run` does not pick up the stale cached copy.

---

## Next & Further Reading
- Next Tutorial: [16. Multithreading & Concurrency](16_multithreading.md)
- Deep Reference: [`solix install`](../spec/toolchain/commands/install.md) · [`solix add`](../spec/toolchain/commands/add.md) · [`solix update`](../spec/toolchain/commands/update.md) · [Dependency Solver](../spec/compilation/dependency_system/solver.md)
