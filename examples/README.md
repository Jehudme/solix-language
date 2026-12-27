# Solix Examples

Runnable example projects demonstrating pure Solix, Raylib games, and dual-backend C/Rust FFI:

| Example | Description | Dependencies |
| :--- | :--- | :--- |
| [`hello_solix/`](hello_solix/README.md) | Minimal pure-Solix greeting | `solix 4.0.2` |
| [`breakout/`](breakout/README.md) | Neon Breakout game | `raylib 6.4.2` |
| [`invader/`](invader/README.md) | Cyber Neon Space Invaders game | `raylib 6.4.2`, `solix 4.0.2` |
| [`pong/`](pong/README.md) | Classic Pong game | `raylib 6.4.2`, `solix 4.0.2` |
| [`ffi_dual_backend/`](ffi_dual_backend/README.md) | Dual-backend C11/C++17 & Rust FFI showcase | native backends |

Run any example from its directory:

```bash
cd examples/hello_solix
solix build --release
solix run
```
