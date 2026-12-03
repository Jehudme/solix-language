# Dependency Requirement Syntax

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/solver.rs`](../../../../crates/solix-common/src/solver.rs), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Dependency requirements in Solix can be expressed either as structured YAML entries inside `manifest.yaml` under `profiles.<profile>.dependencies` or as compact CLI specifier strings passed to toolchain commands such as `--deps`. Both input forms normalize into a single typed `DependencyRequirement` record consisting of a canonical package `name`, an optional `profile` (`Option<String>`), a minimum compatible `PackageVersion`, an optional `sha256` hex digest pin, and a `DependencyVisibility` (`Private` or `Public`).

Enforcing a unified requirement representation ensures that CLI overrides, manifest declarations, and transitive dependency records stored inside compiled `.slxb` export manifests obey identical parsing and validation rules. By separating the package identity from its build profile, checksum pin, and re-export visibility, the compiler prevents accidental cross-profile linking and guarantees that visibility boundaries are preserved when packages are re-exported downstream.

> [!NOTE]
> Once parsed into `DependencyRequirement` values, requirements are passed to the [Package Solver](solver.md) for SemVer matching and transitive graph expansion, and their visibility flags are enforced by the [Visibility Rules](../project_config/visibility_rules.md) during semantic binding.

## CLI Specifier Parsing Rules

`DependencyRequirement::parse` accepts strings following the general grammar `<name>[@<version>][#<profile>][#<sha256>][:<public|private>]` (as well as profile-suffixed names such as `<name>-debug@<version>` or `<name>:<profile>@<version>`). Parsing proceeds deterministically from the outer delimiters inward so that optional modifiers never corrupt the base package name or version triple.

First, `split_trailing_visibility_token` inspects the end of the trimmed input for a final `:public` or `:private` suffix (matched case-insensitively via `DependencyVisibility::parse_str`). If present, that visibility is stripped and recorded; otherwise, `split_trailing_visibility_token` also checks immediately after the version segment before any `#` modifier, allowing forms such as `helper_pkg@1.2.0:public#debug`. When neither position specifies visibility, `DependencyVisibility::Private` is assigned by default.

Next, the remaining specifier is split on `@`. Exactly two segments are required (`<name_part>@<version_and_modifiers>`); missing or repeated `@` delimiters fail immediately with `SolverError::InvalidVersionString`. The left-hand package segment must be non-empty and is checked for a `:` profile delimiter (`<name>:<profile>`) or, failing that, a `-debug`, `-release`, or `-test` suffix. Because a package's canonical name may itself contain hyphens (for example, `my-test`), any explicit `#<profile>` or `@<version>:<profile>` modifier takes precedence over a `-debug`, `-release`, or `-test` name suffix when computing the effective profile.

The right-hand segment after `@` is split on the first `#` to separate the version constraint from optional `#<profile>`, `#<sha256>`, or `#<profile>#<sha256>` modifiers. When a single `#` token is present, `is_likely_sha256_token` distinguishes a cryptographic digest from a custom profile name: a token of at least 16 characters consisting solely of ASCII hexadecimal digits (`0-9`, `a-f`, `A-F`) is treated as a `sha256` pin, whereas any shorter or non-hex token is treated as a `profile` name. Empty segments after `#` or empty sub-segments in `#profile#sha256` are rejected with `SolverError::InvalidVersionString`.

When formatting a `DependencyRequirement` back to a string via `Display`, standard profiles (`"debug"`, `"release"`, `"test"`) are rendered as `<name>-<profile>@<version>`, while custom profile names are rendered as `<name>@<version>#<profile>`. Non-empty `sha256` digests are appended as `#<sha256>`, and `Public` visibility appends `:public` (`Private` visibility is omitted).

```text
helper_pkg@1.2.0#release#e3b0c44298fc1c14:public
│          │     │       │                └─ DependencyVisibility::Public
│          │     │       └─ sha256 pin (>= 16 ASCII hex chars)
│          │     └─ effective profile ("release")
│          └─ PackageVersion (1.2.0)
└─ canonical package name ("helper_pkg")
```

## Version Constraints and `PackageVersion`

Version strings are parsed by `PackageVersion::parse_constraint`, which normalizes a requirement into a base `PackageVersion` triple (`major`, `medium`, `minor` as `u32` components). A wildcard `"*"` normalizes to `0.0.0`. Exact semantic versions (`"1.2.0"` or `"v1.2.0"`) and supported constraint prefixes (`">="`, `"^"`, `"~"`, `"="`) strip the prefix and delegate to `PackageVersion::parse`, which strips an optional leading `'v'` and requires three dot-separated unsigned 32-bit integers.

Unsupported comparison operators (`"=<"`, `"<>"`, `"<="`, `"!="`, `"=="`, `">"`, `"<"`) are explicitly rejected with `SolverError::InvalidVersionString` and a diagnostic hint suggesting `">="` or exact semver. Empty constraint strings or version triples with fewer or more than three dot-separated components also return `SolverError::InvalidVersionString`.

> [!IMPORTANT]
> Solix represents every version constraint as a minimum compatible `PackageVersion` within the same major version. See [Package Solver](solver.md) for the exact `PackageVersion::is_compatible_with` matching predicate.

## Manifest Table Form (`manifest.yaml`)

Inside `manifest.yaml`, dependencies are declared under `profiles.<profile>.dependencies` as a map from package name to a strictly typed `DependencySpec` table (`#[serde(deny_unknown_fields)]`). Each entry requires a `version` string, defaults `profile` to `"release"` when omitted, and defaults `visibility` to `"private"` when omitted (`Private` visibility is omitted when serializing manifests back to YAML).

```yaml
profiles:
  release:
    entrypoint: Main::main
    dependencies:
      helper_pkg:
        version: "^1.2.0"
        profile: "release"
        visibility: "public"
      internal_util:
        version: "0.4.1"
```

When the project loader converts manifest entries into `ResolvedDependency` records, `ResolvedDependency::to_requirement` constructs `<package_name>@<version>#<build_profile>` (or `<package_name>@<version>` if `build_profile` is empty), parses it with `DependencyRequirement::parse`, and applies the configured `visibility`. This guarantees that manifest-declared dependencies undergo the exact same version and profile validation as CLI `--deps` specifiers.

## Diagnostics and Edge Cases

Malformed CLI specifiers, empty package names, invalid `:profile` suffixes, empty `#` modifiers, and unsupported version operators all return `SolverError::InvalidVersionString`. During compilation, [Dependency Resolution Phase](../pipeline/dependency_resolution.md) translates unsatisfied or incompatible solver results into compiler diagnostics `E0289` (`IncompatibleDependencyVersion`) and `E0290` (`ExternalPackageNotFound`).

---

## References

### Uses / Redirects To
- [Dependency System Index](README.md) — Parent category overview summarizing how requirement syntax feeds into version solving and checksum verification.
- [Package Solver](solver.md) — Consumes parsed `DependencyRequirement` structs to resolve compatible package versions and expand transitive graphs.
- [Visibility Rules](../project_config/visibility_rules.md) — Enforces `private` and `public` re-export boundaries on resolved dependencies during semantic binding.

### Used By / Referenced From
- [Dependency System Index](README.md) — Indexes this specification as the entry point for dependency declaration rules.
- [Toolchain Add Command](../../toolchain/commands/add.md) — Parses CLI dependency specifiers when adding packages to `manifest.yaml`.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Parses `--deps` requirement strings passed directly on the command line.
