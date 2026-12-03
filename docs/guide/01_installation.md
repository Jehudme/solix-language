# 01. Installation

> [!TIP]
> Install the `solix` toolchain using one of the methods below, then verify your setup with `solix --version`.

## 1. Official Release Installers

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

Track bleeding-edge builds from `dev` on Linux/macOS:
```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Jehudme/solix-language/releases/download/dev/solix-toolchain-installer.sh | sh
```

---

## 3. Install via Cargo (From Source)

Install directly from Git using Rust's Cargo toolchain:
```bash
cargo install --git https://github.com/Jehudme/solix-language.git solix-toolchain
```

Or clone and build a local release binary:
```bash
git clone https://github.com/Jehudme/solix-language.git
cd solix-language
cargo build --release -p solix-toolchain
```

---

## 4. Verify Installation & Bundled Standard Library

Run `solix --version` to verify your installation (on first run, Solix also bootstraps bundled `solixlib` automatically into `~/.solix/packages/`):
```bash
solix --version
solix install --bundled --force
```

---

## Next & Further Reading
- Next Tutorial: [CLI Overview](02_cli_overview.md)
- Deep Reference: [CLI Dispatcher Spec](../spec/toolchain/cli/dispatcher.md)
- Store Bootstrap Mechanics: [Bundled Bootstrap Spec](../spec/toolchain/store/bundled_bootstrap.md)
- Optional VS Code Extension: `solix install --vscode` ([Install Command Spec](../spec/toolchain/commands/install.md))
