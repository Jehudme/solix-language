# 01. Installation

> [!TIP]
> Install the `solix` toolchain using one of the methods below, then verify your setup with `solix --version`.

Solix ships as a single `solix` CLI binary that bundles the compiler, virtual machine, package manager, formatter, and offline documentation portal. Choose the installation method that best matches your operating system and workflow.

## 1. Official Release Installers

Prebuilt release installers download the latest stable `solix` binary and add it to your shell `PATH` automatically, making them the fastest way to get started.

### Linux & macOS (bash / zsh)
```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Jehudme/solix-language/releases/latest/download/solix-toolchain-installer.sh | sh
```

### Windows (PowerShell)
```powershell
irm https://github.com/Jehudme/solix-language/releases/latest/download/solix-toolchain-installer.ps1 | iex
```

---

## 2. Rolling Dev (Nightly) Channel

If you want to test unreleased compiler diagnostics, language features, or runtime improvements, you can install from the rolling `dev` channel on Linux or macOS. Keep in mind that `dev` builds track active development and may change between releases.

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Jehudme/solix-language/releases/download/dev/solix-toolchain-installer.sh | sh
```

---

## 3. Install via Cargo (From Source)

If you already have a Rust toolchain installed or want to build `solix` directly from source, install the `solix-toolchain` crate via Cargo:

```bash
cargo install --git https://github.com/Jehudme/solix-language.git solix-toolchain
```

Alternatively, clone the repository locally to inspect the workspace or build a release binary yourself:

```bash
git clone https://github.com/Jehudme/solix-language.git
cd solix-language
cargo build --release -p solix-toolchain
```

---

## 4. Verify Installation & Bundled Standard Library

Once installation completes, run `solix --version` to confirm the binary is available on your `PATH`. On first run, Solix automatically bootstraps the bundled `solixlib` standard library into `~/.solix/packages/` so standard imports such as `solix.io.Console` resolve immediately without network access. If you ever need to reinstall or repair those bundled packages, pass `--bundled --force` to `solix install`:

```bash
solix --version
solix install --bundled --force
```

> [!NOTE]
> For details on how the CLI routes subcommands and how `solixlib` is unpacked into your local package store, see the [CLI Dispatcher Spec](../spec/toolchain/cli/dispatcher.md) and the [Bundled Bootstrap Spec](../spec/toolchain/store/bundled_bootstrap.md). To install optional VS Code editor support, run `solix install --vscode` as documented in the [Install Command Spec](../spec/toolchain/commands/install.md).

---

## Next & Further Reading
- Next Tutorial: [CLI Overview](02_cli_overview.md)
- Deep Reference: [CLI Dispatcher Spec](../spec/toolchain/cli/dispatcher.md) · [Bundled Bootstrap Spec](../spec/toolchain/store/bundled_bootstrap.md) · [Install Command Spec](../spec/toolchain/commands/install.md)
