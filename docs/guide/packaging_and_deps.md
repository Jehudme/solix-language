# Packaging & Local Dependencies

> [!TIP]
> `solix add` resolves versioned packages from your local store (`~/.solix/packages/`)—there is no central remote registry. Use `manifest.yaml` `github:` entries for remote dependencies or `solix install` for local `.slxp` archives.

## 1. Create & Install a Local Library

Scaffold a reusable library with `--lib`, build it, and install the resulting `.slxp` archive into `~/.solix/packages/`:

```bash
solix new --lib math_helpers
cd math_helpers
solix build --release
solix install build/release/math_helpers-0.1.0-release.slxp
```

Confirm the package is registered locally:

```bash
solix list
```

**Expected Output:**
```text
math_helpers  0.1.0  (release)
```

## 2. Consume a Local Dependency with `solix add`

From your application project, add the installed library by name and version:

```bash
cd ../my_app
solix add math_helpers@0.1.0
```

This writes the dependency into `manifest.yaml`:

```yaml
dependencies:
  math_helpers:
    version: 0.1.0
```

## 3. `public` vs `private` Dependency Visibility

Set `visibility: private` when a dependency is purely an internal implementation detail so downstream consumers of your library do not inherit or conflict with its symbols or version:

```yaml
dependencies:
  solix:
    github: Jehudme/solix-standart
    tag: v4.0.2
    visibility: private
```

Use the default `public` visibility only when types from that dependency appear directly in your library's public method signatures or class hierarchies.

## Next & Further Reading
- Previous Guide: [Standard Library Essentials](stdlib_essentials.md)
- Deep Reference: [`solix install` Spec](../spec/toolchain/commands/install.md) · [`solix add` Spec](../spec/toolchain/commands/add.md) · [`solix list` Spec](../spec/toolchain/commands/list.md)
