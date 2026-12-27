# 01. Installation

> [!TIP]
> Install the `solix` toolchain using one of the methods below, then verify your setup with `solix --version`.

Solix ships as a single `solix` CLI binary that bundles the compiler, virtual machine, package manager, formatter, API doc generator, language server (`lsp`), debug adapter (`dap`), and offline wiki portal. Choose the installation method that matches your operating system and workflow.

## 1. Official Release Installers

Prebuilt release installers download the latest stable `solix` binary and add it to your shell `PATH` automatically.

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

To test unreleased compiler diagnostics, language features, or runtime improvements, install from the rolling `dev` channel:

```bash
# Linux & macOS
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Jehudme/solix-language/releases/download/dev/solix-toolchain-installer.sh | sh
```

```powershell
# Windows (PowerShell)
irm https://github.com/Jehudme/solix-language/releases/download/dev/solix-toolchain-installer.ps1 | iex
```

---

## 3. Install via Cargo (From Source)

If you have a Rust toolchain installed or want to build `solix` from source, install the `solix-toolchain` crate via Cargo:

```bash
cargo install --git https://github.com/Jehudme/solix-language.git solix-toolchain
```

Or clone the repository and build the release binary (`target/release/solix`):

```bash
git clone https://github.com/Jehudme/solix-language.git
cd solix-language
cargo build --release -p solix-toolchain
```

---

## 4. Verify Installation

Confirm `solix` is available on your `PATH`:

```bash
solix --version
```

**Expected Output:**
```text
solix 3.13.2
```

> [!NOTE]
> The Solix standard library ([`solix-standart`](https://github.com/Jehudme/solix-standart)) is distributed as an external package declared under `profiles.<name>.dependencies:` in `manifest.yaml`. See [Hello World Project](02_hello_world.md) and [Standard Library Essentials](13_stdlib_essentials.md) for setup details.

---

## Next & Further Reading
- Next Tutorial: [02. Hello World Project](02_hello_world.md)
- Deep Reference: [03. CLI Overview](03_cli_overview.md) · [CLI Dispatcher Spec](../spec/toolchain/cli/dispatcher.md) · [Install Command Spec](../spec/toolchain/commands/install.md)
