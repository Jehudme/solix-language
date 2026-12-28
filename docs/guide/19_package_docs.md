# 19. Package Documentation

Bundle Markdown documentation directly inside your `.slxp` packages and browse everything - your project, the Solix language wiki, and your dependencies - in a single offline HTML portal.

## 1. Enable Docs per Profile

Bundling `docs/` into `.slxp` is **disabled by default** (`docs: false`) in every profile unless explicitly enabled.

In new projects created with `solix new` or `solix init`, the generated `manifest.yaml` enables docs on `release` and disables them on `debug` and `test`:

```yaml
configuration:
  name: my_library
  version: "1.0.0"
  # Optional: override directory or globally disable bundling
  # docs: docs        # default directory
  # docs: "handbook"  # custom safe relative path (no '..')
  # docs: false       # disable even if a profile sets docs: true

profiles:
  release:
    kind: library
    optimization_level: 3
    docs: true
    sources:
      - src
    platforms:
      - universal

  debug:
    kind: library
    optimization_level: 0
    docs: false
    sources:
      - src
    platforms:
      - host

  test:
    entrypoint: TestRunner::test
    optimization_level: 0
    docs: false
    sources:
      - src
      - tests
    platforms:
      - host
```

## 2. Override from the CLI

Use `--docs` or `--no-docs` (mutually exclusive) on `solix build` and `solix compile`:

```bash
# Force bundling docs even on a debug build
solix build --profile debug --docs

# Skip bundling docs on a release build
solix build --profile release --no-docs
```

## 3. Recommended `docs/` Layout

```text
my_library/
  README.md          # Used as fallback docs/README.md if missing
  docs/
    README.md        # Package overview (becomes index.html)
    guide/
      README.md
      01_getting_started.md
    api/
      README.md
      Client.md
    images/
      diagram.png    # Allowed: .md, .png, .jpg, .jpeg, .webp, .gif
```

> [!IMPORTANT]
> Only Markdown (`.md`) and safe image assets (`.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`) are staged into `<archive>/docs/`. Symlinks, path traversal (`..`), and oversized archives are rejected.

## 4. View Your Merged Docs Portal

Run `solix wiki --pkg <TARGET>` against a project directory, a `.slxp` archive, or an installed package name:

```bash
# Browse current project + Solix Language + direct deps + transitive public deps
solix wiki --pkg .

# Export the portal to a directory without opening a browser
solix wiki --pkg . -o build/docs --no-open

# Inspect a standalone .slxp archive
solix wiki --pkg build/release/my_library.slxp

# Export a browsable HTML portal .zip archive
solix wiki --pkg . -o build/docs-html.zip

# Export raw Markdown docs (directory or .zip - great for sharing or AI tools)
solix wiki --pkg . --raw -o build/docs-md
solix wiki --pkg . --raw -o build/docs-md.zip
```

The generated portal organizes everything into one searchable offline site:

- **Documentation Home** - summary table of included packages and page counts.
- **Project docs** - your root package's `docs/` pages.
- **Solix Language** (`solix_language/`) - bundled guides, architectures, and specifications.
- **Dependencies** (`dependencies/<name>/`) - all **direct** dependencies (both `public` and `private`) plus **transitive** `visibility: public` dependencies (depth ≥ 2).

## Next & Further Reading
- [15. Packaging & Dependencies](15_packaging_and_deps.md)
- [Package Docs Specification](../spec/toolchain/tools/package_docs.md)
- [`solix wiki` Command](../spec/toolchain/commands/wiki.md)
- [`solix build` Command](../spec/toolchain/commands/build.md)
