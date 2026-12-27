//! Exhaustive test suite for semantic versioning, dependency requirements,
//! manifest serialization, and the module solver engine.

#![forbid(unsafe_code)]

use solix_common::bytecode::{BinaryProgram, ExportManifest};
use solix_common::project::ProjectManifest;
use solix_common::solver::{
    DependencyRequirement, InMemoryModuleSolver, ModuleSolver, PackageVersion, SolvedPackage,
    SolverError,
};

// ============================================================================
// 1. PackageVersion Parsing & Display Tests
// ============================================================================

#[test]
fn test_package_version_parsing_valid() {
    let standard_version =
        PackageVersion::parse("1.2.3").expect("Parsing standard version must succeed");
    assert_eq!(standard_version.major, 1);
    assert_eq!(standard_version.medium, 2);
    assert_eq!(standard_version.minor, 3);
    assert_eq!(standard_version.to_string(), "1.2.3");

    let prefixed_version =
        PackageVersion::parse("v2.10.5").expect("Parsing v-prefixed version must succeed");
    assert_eq!(prefixed_version.major, 2);
    assert_eq!(prefixed_version.medium, 10);
    assert_eq!(prefixed_version.minor, 5);

    let zero_version = PackageVersion::parse("0.0.0").expect("Parsing zero version must succeed");
    assert_eq!(zero_version.major, 0);
    assert_eq!(zero_version.medium, 0);
    assert_eq!(zero_version.minor, 0);
}

#[test]
fn test_package_version_parsing_invalid() {
    assert!(PackageVersion::parse("1.2").is_err());
    assert!(PackageVersion::parse("1").is_err());
    assert!(PackageVersion::parse("1.2.3.4").is_err());
    assert!(PackageVersion::parse("a.b.c").is_err());
    assert!(PackageVersion::parse("1.-2.3").is_err());
    assert!(PackageVersion::parse("").is_err());
}

// ============================================================================
// 2. SemVer Compatibility Law Tests
// ============================================================================

#[test]
fn test_semver_compatibility_law() {
    let baseline_required = PackageVersion::new(1, 2, 0);

    // Exact match is compatible
    assert!(PackageVersion::new(1, 2, 0).is_compatible_with(&baseline_required));

    // Same major, same medium, higher minor is compatible
    assert!(PackageVersion::new(1, 2, 5).is_compatible_with(&baseline_required));

    // Same major, same medium, lower minor is incompatible
    let strict_required = PackageVersion::new(1, 2, 5);
    assert!(!PackageVersion::new(1, 2, 1).is_compatible_with(&strict_required));

    // Same major, strictly higher medium allows any minor (even lower than required!)
    let high_minor_required = PackageVersion::new(1, 2, 9);
    let higher_medium_candidate = PackageVersion::new(1, 4, 0);
    assert!(higher_medium_candidate.is_compatible_with(&high_minor_required));

    // Same major, lower medium is incompatible
    assert!(!PackageVersion::new(1, 1, 9).is_compatible_with(&baseline_required));

    // Different major is always incompatible (breaking change)
    assert!(!PackageVersion::new(2, 0, 0).is_compatible_with(&baseline_required));
    assert!(!PackageVersion::new(0, 2, 0).is_compatible_with(&baseline_required));
}

#[test]
fn test_package_version_ordering() {
    let version_one = PackageVersion::new(1, 0, 0);
    let version_two = PackageVersion::new(1, 2, 0);
    let version_three = PackageVersion::new(1, 2, 5);
    let version_four = PackageVersion::new(2, 0, 0);

    assert!(version_one < version_two);
    assert!(version_two < version_three);
    assert!(version_three < version_four);
}

// ============================================================================
// 3. DependencyRequirement Parsing & Display Tests
// ============================================================================

#[test]
fn test_dependency_requirement_parsing() {
    let requirement =
        DependencyRequirement::parse("raylib@1.2.0").expect("Parsing requirement must succeed");
    assert_eq!(requirement.name, "raylib");
    assert_eq!(requirement.profile, None);
    assert_eq!(requirement.version, PackageVersion::new(1, 2, 0));
    assert_eq!(requirement.to_string(), "raylib@1.2.0");

    let debug_requirement = DependencyRequirement::parse("raylib-debug@1.2.0")
        .expect("Parsing debug requirement must succeed");
    assert_eq!(debug_requirement.name, "raylib");
    assert_eq!(debug_requirement.profile.as_deref(), Some("debug"));
    assert_eq!(debug_requirement.version, PackageVersion::new(1, 2, 0));
    assert_eq!(debug_requirement.to_string(), "raylib-debug@1.2.0");

    let release_requirement = DependencyRequirement::parse("raylib-release@5.5.0")
        .expect("Parsing release requirement must succeed");
    assert_eq!(release_requirement.name, "raylib");
    assert_eq!(release_requirement.profile.as_deref(), Some("release"));
    assert_eq!(release_requirement.version, PackageVersion::new(5, 5, 0));

    let hyphenated_requirement = DependencyRequirement::parse("my-cool-package@2.0.0")
        .expect("Hyphenated package without profile must succeed");
    assert_eq!(hyphenated_requirement.name, "my-cool-package");
    assert_eq!(hyphenated_requirement.profile, None);
    assert_eq!(hyphenated_requirement.version, PackageVersion::new(2, 0, 0));

    let hyphenated_debug_requirement = DependencyRequirement::parse("my-cool-package-debug@2.0.0")
        .expect("Hyphenated package with debug profile must succeed");
    assert_eq!(hyphenated_debug_requirement.name, "my-cool-package");
    assert_eq!(
        hyphenated_debug_requirement.profile.as_deref(),
        Some("debug")
    );
    assert_eq!(
        hyphenated_debug_requirement.version,
        PackageVersion::new(2, 0, 0)
    );

    let hash_profile_requirement = DependencyRequirement::parse("raylib@1.2.0#release")
        .expect("Parsing #profile must succeed");
    assert_eq!(hash_profile_requirement.name, "raylib");
    assert_eq!(hash_profile_requirement.profile.as_deref(), Some("release"));

    let colon_debug_requirement = DependencyRequirement::parse("raylib:debug@1.2.0")
        .expect("Parsing colon debug requirement must succeed");
    assert_eq!(colon_debug_requirement.name, "raylib");
    assert_eq!(colon_debug_requirement.profile.as_deref(), Some("debug"));
    assert_eq!(
        colon_debug_requirement.version,
        PackageVersion::new(1, 2, 0)
    );

    let colon_hyphenated_requirement =
        DependencyRequirement::parse("my-cool-package:release@2.0.0")
            .expect("Parsing colon hyphenated package requirement must succeed");
    assert_eq!(colon_hyphenated_requirement.name, "my-cool-package");
    assert_eq!(
        colon_hyphenated_requirement.profile.as_deref(),
        Some("release")
    );
    assert_eq!(
        colon_hyphenated_requirement.version,
        PackageVersion::new(2, 0, 0)
    );

    let colon_after_version_requirement =
        DependencyRequirement::parse("my-cool-package@2.0.0:debug")
            .expect("Parsing colon after version must succeed");
    assert_eq!(colon_after_version_requirement.name, "my-cool-package");
    assert_eq!(
        colon_after_version_requirement.profile.as_deref(),
        Some("debug")
    );
    assert_eq!(
        colon_after_version_requirement.version,
        PackageVersion::new(2, 0, 0)
    );

    assert!(DependencyRequirement::parse("raylib").is_err());
    assert!(DependencyRequirement::parse("@1.2.0").is_err());
    assert!(DependencyRequirement::parse("-debug@1.2.0").is_err());
    assert!(DependencyRequirement::parse("raylib@1.2").is_err());
}

// ============================================================================
// 4. InMemoryModuleSolver Resolution Tests
// ============================================================================

#[test]
fn test_in_memory_module_solver_resolves_highest_compatible() {
    let dummy_program = BinaryProgram::default();

    let package_v100 = SolvedPackage::new(
        "engine",
        PackageVersion::new(1, 0, 0),
        dummy_program.clone(),
    );
    let package_v120 = SolvedPackage::new(
        "engine",
        PackageVersion::new(1, 2, 0),
        dummy_program.clone(),
    );
    let package_v125 = SolvedPackage::new(
        "engine",
        PackageVersion::new(1, 2, 5),
        dummy_program.clone(),
    );
    let package_v200 = SolvedPackage::new(
        "engine",
        PackageVersion::new(2, 0, 0),
        dummy_program.clone(),
    );

    let solver = InMemoryModuleSolver::new()
        .with_package(package_v100)
        .with_package(package_v120)
        .with_package(package_v125)
        .with_package(package_v200);

    // Requesting minimum 1.2.0 should select highest compatible version (1.2.5), not 2.0.0
    let resolved_compatible = solver
        .resolve_compatible("engine", PackageVersion::new(1, 2, 0))
        .expect("Compatible resolution must succeed");
    assert_eq!(resolved_compatible.version, PackageVersion::new(1, 2, 5));

    // Requesting latest should select absolute highest version (2.0.0)
    let resolved_latest = solver
        .resolve_latest("engine")
        .expect("Latest resolution must succeed");
    assert_eq!(resolved_latest.version, PackageVersion::new(2, 0, 0));

    // Requesting incompatible version should return NoCompatibleVersion error
    let incompatible_result = solver.resolve_compatible("engine", PackageVersion::new(3, 0, 0));
    assert!(matches!(
        incompatible_result,
        Err(SolverError::NoCompatibleVersion { .. })
    ));

    // Requesting missing package should return PackageNotFound error
    let missing_result = solver.resolve_compatible("non_existent", PackageVersion::new(1, 0, 0));
    assert!(matches!(
        missing_result,
        Err(SolverError::PackageNotFound { .. })
    ));
}

// ============================================================================
// 5. Manifest Serialization with Dependencies Tests
// ============================================================================

#[test]
fn test_export_manifest_serialization_with_dependencies() {
    let manifest = ExportManifest {
        package_name: "test_pkg".to_string(),
        package_version: "1.0.0".to_string(),
        package_description: "A test package".to_string(),
        dependencies: vec![
            DependencyRequirement::new("math", PackageVersion::new(2, 1, 0)),
            DependencyRequirement::new("logging", PackageVersion::new(0, 4, 2)),
        ],
        ..Default::default()
    };

    let serialized_json =
        serde_json::to_string_pretty(&manifest).expect("Manifest serialization must succeed");
    let deserialized_manifest: ExportManifest =
        serde_json::from_str(&serialized_json).expect("Manifest deserialization must succeed");

    assert_eq!(manifest.dependencies, deserialized_manifest.dependencies);
    assert_eq!(deserialized_manifest.dependencies.len(), 2);
    assert_eq!(deserialized_manifest.dependencies[0].name, "math");
    assert_eq!(
        deserialized_manifest.dependencies[0].version,
        PackageVersion::new(2, 1, 0)
    );
}

#[test]
fn test_project_manifest_dependencies_parsing() {
    let manifest_yaml = r#"
vars:
  shared_deps: &release_deps
    raylib: { version: "1.2.0", profile: release }

configuration:
  name: game_project
  version: "0.1.0"

profiles:
  release:
    dependencies: *release_deps

  debug:
    dependencies:
      <<: *release_deps
      math_utils: { version: "2.0.0", profile: debug }
"#;

    let project_manifest =
        ProjectManifest::from_yaml_str(manifest_yaml).expect("Parsing manifest.yaml must succeed");
    assert_eq!(project_manifest.name(), "game_project");

    let release_deps = project_manifest
        .resolved_dependencies_for_profile("release")
        .expect("resolve release deps");
    assert_eq!(release_deps.len(), 1);
    assert_eq!(release_deps[0].package_name, "raylib");

    let debug_deps = project_manifest
        .resolved_dependencies_for_profile("debug")
        .expect("resolve debug deps");
    assert_eq!(debug_deps.len(), 2);
    assert!(debug_deps.iter().any(|dep| dep.package_name == "raylib"));
    assert!(
        debug_deps
            .iter()
            .any(|dep| dep.package_name == "math_utils")
    );
}

#[test]
fn test_project_manifest_build_config_parsing() {
    let manifest_yaml = r#"
configuration:
  name: breakout
  version: "0.1.0"

profiles:
  release:
    entrypoint: Breakout::main
    optimization_level: 3
    inline_threshold: 12
    static: true
    verify_checksum: false
    sources: [src]
"#;

    let project_manifest =
        ProjectManifest::from_yaml_str(manifest_yaml).expect("Parsing manifest.yaml must succeed");
    let resolved_profile = project_manifest
        .resolve_profile("release")
        .expect("resolve profile");
    assert_eq!(resolved_profile.opt_level, 3);
    assert_eq!(resolved_profile.inline_threshold, 12);
    assert!(resolved_profile.is_static);
    assert!(!resolved_profile.verify_checksum);
    assert_eq!(resolved_profile.sources, vec!["src"]);
}

#[test]
fn test_independent_profiles_with_yaml_anchors() {
    let manifest_yaml = r#"
vars:
  base_entry: &main_entry "Main::main"
  base_sources: &base_src [src]

configuration:
  name: engine_demo
  version: "1.0.0"

profiles:
  release:
    entrypoint: *main_entry
    optimization_level: 3
    inline_threshold: 16
    debug_symbols: false
    static: true
    sources: *base_src
    platforms: [all]

  bench:
    entrypoint: *main_entry
    optimization_level: 3
    inline_threshold: 32
    jit_mode: eager
    sources: *base_src

  ci:
    entrypoint: *main_entry
    optimization_level: 0
    verify_checksum: true
    sources: [src, ci_tests]
"#;

    let project_manifest =
        ProjectManifest::from_yaml_str(manifest_yaml).expect("Parsing manifest.yaml must succeed");

    // 1. Resolve release profile
    let release_profile = project_manifest
        .resolve_profile("release")
        .expect("Release profile resolution must succeed");
    assert_eq!(release_profile.name, "release");
    assert_eq!(release_profile.opt_level, 3);
    assert_eq!(release_profile.inline_threshold, 16);
    assert!(!release_profile.debug_symbols);
    assert_eq!(release_profile.sources, vec!["src"]);

    // 2. Resolve bench profile independently (does not leak verify_checksum or ci_tests)
    let bench_profile = project_manifest
        .resolve_profile("bench")
        .expect("Bench profile resolution must succeed");
    assert_eq!(bench_profile.name, "bench");
    assert_eq!(bench_profile.opt_level, 3);
    assert_eq!(bench_profile.inline_threshold, 32);
    assert_eq!(bench_profile.jit_mode, solix_common::JitMode::Eager);
    assert_eq!(bench_profile.sources, vec!["src"]);

    // 3. Resolve ci profile independently
    let ci_profile = project_manifest
        .resolve_profile("ci")
        .expect("CI profile resolution must succeed");
    assert_eq!(ci_profile.name, "ci");
    assert_eq!(ci_profile.opt_level, 0);
    assert!(ci_profile.verify_checksum);
    assert_eq!(ci_profile.sources, vec!["src", "ci_tests"]);
}

#[test]
fn test_inherits_keyword_rejected_in_yaml() {
    let invalid_yaml = r#"
configuration:
  name: broken_project
  version: "0.1.0"

profiles:
  release: {}
  debug:
    inherits: release
"#;

    let parse_result = ProjectManifest::from_yaml_str(invalid_yaml);
    assert!(
        parse_result.is_err(),
        "Profile inheritance via inherits MUST be rejected in manifest.yaml"
    );
}

#[test]
fn test_profile_aware_dependency_specifications() {
    let manifest_yaml = r#"
configuration:
  name: full_stack_app
  version: "2.0.0"

profiles:
  release:
    dependencies:
      math: { version: "1.0.0", profile: release }
      solixlib: { version: "2.0.0" }

  debug:
    dependencies:
      raylib: { version: "5.5.0", profile: debug }

  test:
    dependencies:
      math: { version: "1.0.0", profile: release }
      solixlib: { version: "2.0.0" }
      raylib: { version: "5.5.0", profile: debug }
      crypto: { version: "0.4.0", profile: test }
"#;

    let project_manifest =
        ProjectManifest::from_yaml_str(manifest_yaml).expect("Parsing manifest.yaml must succeed");
    let debug_dependencies = project_manifest
        .resolved_dependencies_for_profile("debug")
        .expect("resolve debug dependencies");
    assert_eq!(
        debug_dependencies.len(),
        1,
        "debug profile must NOT inherit release dependencies"
    );

    let resolved_dependencies = project_manifest
        .resolved_dependencies_for_profile("test")
        .expect("resolve test dependencies");
    assert_eq!(resolved_dependencies.len(), 4);

    let math_dep = resolved_dependencies
        .iter()
        .find(|dependency| dependency.package_name == "math")
        .expect("math dependency must exist");
    assert_eq!(math_dep.version, "1.0.0");
    assert_eq!(math_dep.build_profile, "release");

    let raylib_dep = resolved_dependencies
        .iter()
        .find(|dependency| dependency.package_name == "raylib")
        .expect("raylib dependency must exist");
    assert_eq!(raylib_dep.version, "5.5.0");
    assert_eq!(raylib_dep.build_profile, "debug");

    let solixlib_dep = resolved_dependencies
        .iter()
        .find(|dependency| dependency.package_name == "solixlib")
        .expect("solixlib dependency must exist");
    assert_eq!(solixlib_dep.version, "2.0.0");
    assert_eq!(solixlib_dep.build_profile, "release");

    let crypto_dep = resolved_dependencies
        .iter()
        .find(|dependency| dependency.package_name == "crypto")
        .expect("crypto dependency must exist");
    assert_eq!(crypto_dep.version, "0.4.0");
    assert_eq!(crypto_dep.build_profile, "test");
}

#[test]
fn test_legacy_sections_rejected() {
    let legacy_info_toml = r#"
[info]
name = "legacy_project"
version = "1.0.0"

[dependencies]
raylib = "5.5.0"
"#;
    let parse_result = ProjectManifest::from_toml_str(legacy_info_toml);
    assert!(
        parse_result.is_err(),
        "Legacy sections [info] and root [dependencies] must be rejected"
    );
}

#[test]
fn test_missing_release_profile_rejected() {
    let no_release_toml = r#"
[configuration]
name = "no_release"
version = "1.0.0"

[profiles.debug]
optimization_level = 0
"#;
    let parse_result = ProjectManifest::from_toml_str(no_release_toml);
    assert!(
        parse_result.is_err(),
        "Manifest without mandatory [profiles.release] profile must be rejected"
    );
}

#[test]
fn test_client_module_solver_profile_fallback() {
    let temp_dir = std::env::temp_dir().join(format!("solix_test_solver_{}", std::process::id()));
    let store_dir = temp_dir.join("packages");
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&store_dir).expect("create store dir");

    // 1. Create raylib-debug@5.0.0 and raylib-release@5.5.0 in store
    let debug_dir = store_dir.join("raylib-debug@5.0.0");
    std::fs::create_dir_all(&debug_dir).expect("create debug dir");
    let dummy_program = BinaryProgram {
        package_name: "raylib".to_string(),
        package_version: "5.0.0".to_string(),
        build_profile: "debug".to_string(),
        ..Default::default()
    };
    std::fs::write(debug_dir.join("raylib.slxb"), dummy_program.to_bytes())
        .expect("write debug binary");

    let release_dir = store_dir.join("raylib-release@5.5.0");
    std::fs::create_dir_all(&release_dir).expect("create release dir");
    let release_program = BinaryProgram {
        package_name: "raylib".to_string(),
        package_version: "5.5.0".to_string(),
        build_profile: "release".to_string(),
        ..Default::default()
    };
    std::fs::write(release_dir.join("raylib.slxb"), release_program.to_bytes())
        .expect("write release binary");

    let solver = solix_common::solver::ClientModuleSolver::with_store_dir(store_dir);

    // Resolving without profile must choose release 5.5.0
    let resolved_default = solver
        .resolve_compatible("raylib", PackageVersion::new(5, 0, 0))
        .expect("must resolve release");
    assert_eq!(resolved_default.version, PackageVersion::new(5, 5, 0));

    // Resolving explicitly for debug must choose debug 5.0.0
    let resolved_debug = solver
        .resolve_compatible("raylib-debug", PackageVersion::new(5, 0, 0))
        .expect("must resolve debug");
    assert_eq!(resolved_debug.version, PackageVersion::new(5, 0, 0));

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_unknown_profile_rejected() {
    let toml = r#"
[configuration]
name = "audit_app"
version = "1.0.0"

[profiles.release]
entrypoint = "Main::main"
"#;
    let manifest = ProjectManifest::from_toml_str(toml).expect("parse manifest");
    let unknown_result = manifest.resolve_profile("nonexistent");
    assert!(unknown_result.is_err());
    let err_msg = format!("{:?}", unknown_result.err().unwrap());
    assert!(err_msg.contains("Unknown build profile 'nonexistent'"));
}

#[test]
fn test_positive_native_package_cache_hit_and_parallel_safety() {
    use solix_common::project::SlxarcArchive;
    use solix_common::solver::ClientModuleSolver;

    let temp_dir = tempfile::tempdir().expect("tempdir");
    let stage_dir = temp_dir.path().join("stage");
    let bin_dir = stage_dir.join("bin");
    let lib_dir = stage_dir.join("bin");
    std::fs::create_dir_all(&bin_dir).expect("create bin dir");

    let manifest_content = r#"
[configuration]
name = "nativepkg"
version = "1.0.0"

[profiles.release]
"#;
    std::fs::write(stage_dir.join("manifest.toml"), manifest_content).expect("write manifest");

    #[cfg(target_os = "windows")]
    let host_lib_name = "__native_nativepkg.dll";
    #[cfg(target_os = "macos")]
    let host_lib_name = "lib__native_nativepkg.dylib";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let host_lib_name = "lib__native_nativepkg.so";

    let lib_bytes = b"simulated_native_library_payload_for_atomic_cache_test";
    let lib_path = lib_dir.join(host_lib_name);
    std::fs::write(&lib_path, lib_bytes).expect("write dummy native lib");
    let expected_hash = solix_common::hash::sha256_hex(lib_bytes);

    let mut program = BinaryProgram::new();
    program
        .native_library_checksums
        .insert(format!("bin/{host_lib_name}"), expected_hash.clone());
    std::fs::write(bin_dir.join("nativepkg.slxb"), program.to_bytes()).expect("write binary");

    let store_dir = temp_dir.path().join("packages");
    let pkg_dir = store_dir.join("nativepkg-release@1.0.0");
    std::fs::create_dir_all(&pkg_dir).expect("create pkg dir");
    let archive_path = pkg_dir.join("nativepkg.slxarc");
    SlxarcArchive::pack_directory(&stage_dir, &archive_path).expect("pack archive");

    // Resolve across parallel threads against the shared store and native cache
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let store_clone = store_dir.clone();
            std::thread::spawn(move || {
                let solver = ClientModuleSolver::with_store_dir(store_clone);
                solver
                    .resolve_compatible("nativepkg", PackageVersion::new(1, 0, 0))
                    .expect("parallel native package resolution must succeed")
            })
        })
        .collect();

    for handle in handles {
        let resolved = handle.join().expect("thread join");
        assert_eq!(resolved.native_libraries.len(), 1);
        assert!(resolved.native_libraries[0].exists());
    }

    // Subsequent resolution hits authenticated cache with preserved native library
    let solver = ClientModuleSolver::with_store_dir(store_dir);
    let cached = solver
        .resolve_compatible("nativepkg", PackageVersion::new(1, 0, 0))
        .expect("cache-hit resolution must succeed");
    assert_eq!(cached.native_libraries.len(), 1);
    assert_eq!(
        solix_common::hash::sha256_file(&cached.native_libraries[0]).expect("hash cached lib"),
        expected_hash
    );
}

#[test]
fn test_pure_solix_package_cache_hit_without_native_libraries() {
    use solix_common::project::SlxarcArchive;
    use solix_common::solver::ClientModuleSolver;

    let temp_directory = tempfile::tempdir().expect("create temp dir");
    let staging_directory = temp_directory.path().join("purepkg_stage");
    let binary_directory = staging_directory.join("bin");
    std::fs::create_dir_all(&binary_directory).expect("create bin dir");

    let manifest_content = r#"
[configuration]
name = "purepkg"
version = "1.0.0"
entrypoint = "Main::main"

[profiles.release]
entrypoint = "Main::main"
"#;
    std::fs::write(staging_directory.join("manifest.toml"), manifest_content)
        .expect("write manifest");

    let mut bytecode_program = BinaryProgram::new();
    bytecode_program.entry_point = Some("Main::main".to_string());
    // Pure Solix package has zero native libraries and empty native_library_checksums
    assert!(bytecode_program.native_library_checksums.is_empty());

    std::fs::write(
        binary_directory.join("purepkg.slxb"),
        bytecode_program.to_bytes(),
    )
    .expect("write binary");

    let store_directory = temp_directory.path().join("packages");
    let package_directory = store_directory.join("purepkg-release@1.0.0");
    std::fs::create_dir_all(&package_directory).expect("create pkg dir");
    let archive_path = package_directory.join("purepkg.slxarc");
    SlxarcArchive::pack_directory(&staging_directory, &archive_path).expect("pack archive");

    let module_solver = ClientModuleSolver::with_store_dir(store_directory.clone());

    // First resolution extracts archive and populates cache
    let first_resolution = module_solver
        .resolve_compatible("purepkg", PackageVersion::new(1, 0, 0))
        .expect("first resolution must succeed");
    assert_eq!(first_resolution.name, "purepkg");
    assert_eq!(first_resolution.version, PackageVersion::new(1, 0, 0));
    assert!(first_resolution.native_libraries.is_empty());

    // Second resolution must hit authenticated cache successfully without re-extracting
    let second_resolution = module_solver
        .resolve_compatible("purepkg", PackageVersion::new(1, 0, 0))
        .expect("second resolution must hit cache and succeed");
    assert_eq!(second_resolution.name, "purepkg");
    assert_eq!(second_resolution.version, PackageVersion::new(1, 0, 0));
    assert!(second_resolution.native_libraries.is_empty());
}

#[test]
fn test_version_constraint_parsing_and_invalid_operator_diagnostics() {
    for valid_spec in [
        "raylib@6.0.1",
        "raylib@>=6.0.1",
        "raylib@^6.0.1",
        "raylib@~6.0.1",
        "raylib@=6.0.1",
    ] {
        let parsed = DependencyRequirement::parse(valid_spec)
            .unwrap_or_else(|err| panic!("Expected '{valid_spec}' to parse: {err}"));
        assert_eq!(parsed.name, "raylib");
        assert_eq!(parsed.version, PackageVersion::new(6, 0, 1));
    }

    let wildcard = DependencyRequirement::parse("raylib@*").expect("wildcard must parse");
    assert_eq!(wildcard.version, PackageVersion::new(0, 0, 0));

    let invalid_op_err = DependencyRequirement::parse("raylib@=<6.0.1")
        .expect_err("Invalid operator '=<' must be rejected");
    let err_msg = invalid_op_err.to_string();
    assert!(
        err_msg.contains("Unsupported version constraint operator '=<'"),
        "Unexpected error message: {err_msg}"
    );
}

#[test]
fn test_in_memory_solver_resolve_constraint_filters_before_selecting() {
    use solix_common::solver::VersionConstraintKind;
    let mut solver = InMemoryModuleSolver::new();
    for version in [
        PackageVersion::new(1, 2, 0),
        PackageVersion::new(1, 2, 4),
        PackageVersion::new(1, 3, 0),
        PackageVersion::new(2, 0, 0),
    ] {
        solver = solver.with_package(SolvedPackage::new("demo", version, BinaryProgram::new()));
    }

    assert_eq!(
        solver
            .resolve_constraint(
                "demo",
                PackageVersion::new(1, 2, 0),
                VersionConstraintKind::Exact
            )
            .expect("exact 1.2.0")
            .version,
        PackageVersion::new(1, 2, 0)
    );
    assert_eq!(
        solver
            .resolve_constraint(
                "demo",
                PackageVersion::new(1, 2, 0),
                VersionConstraintKind::Tilde
            )
            .expect("tilde 1.2.0")
            .version,
        PackageVersion::new(1, 2, 4)
    );
    assert_eq!(
        solver
            .resolve_constraint(
                "demo",
                PackageVersion::new(1, 2, 0),
                VersionConstraintKind::Caret
            )
            .expect("caret 1.2.0")
            .version,
        PackageVersion::new(1, 3, 0)
    );
    assert_eq!(
        solver
            .resolve_constraint(
                "demo",
                PackageVersion::new(1, 2, 0),
                VersionConstraintKind::GreaterOrEqual
            )
            .expect(">= 1.2.0")
            .version,
        PackageVersion::new(2, 0, 0)
    );
    assert_eq!(
        solver
            .resolve_constraint(
                "demo",
                PackageVersion::new(0, 0, 0),
                VersionConstraintKind::Any
            )
            .expect("any")
            .version,
        PackageVersion::new(2, 0, 0)
    );
}

#[test]
fn test_manifest_only_decoding_and_cache_mtime_fast_path() {
    use solix_common::bytecode::{
        CompiledFunction, DeclarationModifier, Instruction, OpCode, PUBLIC_API_AST_VERSION,
        PublicApiAst, PublicApiItem, PublicFunctionDecl, PublicTypeRef,
    };
    use solix_common::cache::{FilesystemPackageCache, PackageCache};

    let mut program = BinaryProgram::new();
    program.package_name = "fast_pkg".to_string();
    program.package_version = "1.2.3".to_string();
    program.build_profile = "release".to_string();
    program.export_manifest.build_profile = "release".to_string();
    let api_ast = PublicApiAst {
        version: PUBLIC_API_AST_VERSION,
        package_name: "fast_pkg".to_string(),
        package_version: "1.2.3".to_string(),
        package_description: String::new(),
        public_dependencies: Vec::new(),
        items: vec![PublicApiItem::Function(PublicFunctionDecl {
            qualified_name: "fast_pkg::ping".to_string(),
            simple_name: "ping".to_string(),
            namespace: "fast_pkg".to_string(),
            modifiers: vec![DeclarationModifier::Public],
            generic_params: Vec::new(),
            params: Vec::new(),
            return_type: PublicTypeRef::Void,
            is_native: false,
            body_ast: None,
        })],
    };
    program.export_manifest.exported_ast_bytes =
        api_ast.encode().expect("PublicApiAst encode succeeds");
    let _ = program.constant_pool.add_string("fast_const");
    let mut ping_fn = CompiledFunction::new("fast_pkg::ping", 0, 0, 2);
    ping_fn
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
    program.functions.push(ping_fn);

    let raw_bytes = program.to_bytes();
    let manifest_only = BinaryProgram::from_bytes_manifest_only(&raw_bytes)
        .expect("manifest-only decoding must succeed");
    assert_eq!(manifest_only.package_name, "fast_pkg");
    assert_eq!(manifest_only.package_version, "1.2.3");
    assert_eq!(
        manifest_only.export_manifest.resolve_public_api_ast(),
        api_ast
    );
    assert!(
        manifest_only.functions.is_empty(),
        "manifest-only decoding must skip Sections 2-5 function allocations"
    );

    let temp_dir = tempfile::tempdir().expect("tempdir");
    let cache_root = temp_dir.path().join("cache");
    let archive_path = temp_dir.path().join("fast_pkg.slxp");
    std::fs::write(&archive_path, b"archive-v1").expect("write archive v1");

    let cache = FilesystemPackageCache::with_root(cache_root);
    cache
        .put_cached_binary(
            "fast_pkg",
            PackageVersion::new(1, 2, 3),
            &archive_path,
            &program,
            &raw_bytes,
        )
        .expect("put cached binary");

    let hit = cache
        .get_cached_binary("fast_pkg", PackageVersion::new(1, 2, 3), &archive_path)
        .expect("get cached binary")
        .expect("expected cache hit");
    assert_eq!(hit.package_name, "fast_pkg");

    // Changing archive size invalidates the fast-path cache cleanly
    std::fs::write(&archive_path, b"archive-v2-modified").expect("write archive v2");
    let miss = cache
        .get_cached_binary("fast_pkg", PackageVersion::new(1, 2, 3), &archive_path)
        .expect("get cached binary after modification");
    assert!(miss.is_none(), "modified archive must invalidate cache");
}

#[test]
fn test_dependency_requirement_visibility_suffix_and_sha256_solver() {
    use solix_common::DependencyVisibility;
    use solix_common::bytecode::{CompiledFunction, Instruction, OpCode};

    let default_req = DependencyRequirement::parse("core@1.2.3").expect("default parse");
    assert_eq!(default_req.visibility, DependencyVisibility::Private);
    assert_eq!(default_req.to_string(), "core@1.2.3");

    let public_req = DependencyRequirement::parse("core@1.2.3:public").expect("public suffix");
    assert_eq!(public_req.visibility, DependencyVisibility::Public);
    assert_eq!(public_req.to_string(), "core@1.2.3:public");

    let explicit_private =
        DependencyRequirement::parse("core-debug@1.2.3:private").expect("private suffix");
    assert_eq!(explicit_private.visibility, DependencyVisibility::Private);
    assert_eq!(explicit_private.profile.as_deref(), Some("debug"));
    assert_eq!(explicit_private.to_string(), "core-debug@1.2.3");

    let profile_and_public =
        DependencyRequirement::parse("core@1.2.3:debug:public").expect("profile plus public");
    assert_eq!(profile_and_public.profile.as_deref(), Some("debug"));
    assert_eq!(profile_and_public.visibility, DependencyVisibility::Public);

    assert_eq!(DependencyVisibility::parse_str("internal"), None);
    assert_eq!(
        DependencyVisibility::parse_str("PUBLIC"),
        Some(DependencyVisibility::Public)
    );
    assert!(
        DependencyRequirement::parse("core@1.2.3@bad").is_err(),
        "malformed requirement must fail parsing"
    );

    let make_build = |ret_val: u32| {
        let mut prog = BinaryProgram::new();
        prog.package_name = "core".to_string();
        prog.package_version = "1.0.0".to_string();
        let mut func = CompiledFunction::new("core::Core::val", 0, 0, 1);
        func.instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 0, ret_val));
        func.instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
        prog.functions.push(func);
        prog
    };

    let build_first = make_build(101);
    let build_second = make_build(202);
    let hash_first = build_first.compute_sha256();
    let hash_second = build_second.compute_sha256();
    assert_ne!(hash_first, hash_second);

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "core",
        PackageVersion::new(1, 0, 0),
        build_first,
    ));
    solver.add_package(SolvedPackage::new(
        "core",
        PackageVersion::new(1, 0, 0),
        build_second,
    ));

    let matched_first = solver
        .resolve_by_sha256("core", PackageVersion::new(1, 0, 0), &hash_first)
        .expect("resolve first build by sha256");
    assert_eq!(matched_first.program.compute_sha256(), hash_first);

    let matched_second = solver
        .resolve_by_sha256("core", PackageVersion::new(1, 0, 0), &hash_second)
        .expect("resolve second build by sha256");
    assert_eq!(matched_second.program.compute_sha256(), hash_second);
}

#[test]
fn test_client_solver_resolve_exact_container_path() {
    use solix_common::ClientModuleSolver;

    let temp_dir = tempfile::tempdir().expect("tempdir");
    let store_dir = temp_dir.path();
    for version in ["4.0.1", "4.0.2"] {
        let pkg_dir = store_dir.join(format!("solix-release@{version}"));
        std::fs::create_dir_all(&pkg_dir).expect("mkdir pkg");
        std::fs::write(pkg_dir.join("solix.slxb"), format!("stub-{version}")).expect("write slxb");
    }
    let solver = ClientModuleSolver::with_store_dir(store_dir.to_path_buf());

    let (resolved_ver, resolved_path) = solver
        .resolve_exact_container_path("solix-release", PackageVersion::new(4, 0, 1))
        .expect("exact 4.0.1 must resolve without upgrading to 4.0.2");
    assert_eq!(resolved_ver, PackageVersion::new(4, 0, 1));
    assert!(resolved_path.to_string_lossy().contains("4.0.1"));

    let missing_exact =
        solver.resolve_exact_container_path("solix-release", PackageVersion::new(4, 0, 0));
    assert!(matches!(
        missing_exact,
        Err(SolverError::NoCompatibleVersion { .. })
    ));
}
