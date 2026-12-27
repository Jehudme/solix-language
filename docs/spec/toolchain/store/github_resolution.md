# GitHub Package Resolution (`github.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/github.rs`](../../../../crates/solix-toolchain/src/github.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

`github.rs` implements GitHub-native dependency resolution for `github:<owner>/<repo>[@<version>]` package specs and `manifest.yaml` `github:` entries. It resolves release metadata through GitHub Releases APIs, downloads verified `.slxp` release assets into the local store, and falls back to building from source when no matching prebuilt asset is published.

## Resolution Flow & Environment Overrides

- **API & download endpoints:** Defaults to `https://github.com` and `https://api.github.com`, overridable via `SOLIX_GITHUB_BASE_URL` and `SOLIX_GITHUB_API_BASE_URL` for local mirrors and deterministic integration tests.
- **Asset matching:** Selects the release asset matching the requested package version and profile (e.g. `<name>-<version>-release.slxp`), downloads it safely, verifies container integrity, and installs it into `~/.solix/packages/<name>-<profile>@<version>/`.
- **Source fallback:** When a release has no prebuilt `.slxp` matching the target profile/platform, the resolver checks out or downloads the tagged repository archive and compiles it locally via the standard build pipeline.

---

## References

### Uses / Redirects To
- [Local Package Store Layout](package_store.md) — Target directory structure for installed GitHub packages.
- [Lockfile Specification (`solix.lock`)](lockfile.md) — Pins resolved GitHub dependencies with SHA-256 digests.
- [`solix update` Command](../commands/update.md) — Refreshes GitHub and store dependencies and updates `solix.lock`.

### Used By / Referenced From
- [Local Package Store Index](README.md) — Indexes `github.rs` alongside local store, cache, and registry specs.
- [Toolchain Architecture](../../../architecture/toolchain.md) — Integrates GitHub resolution into the toolchain overview.
