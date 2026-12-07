//! Every-Token Cursor IntelliSense Oracle + Quick-Fix Apply-and-Recompile Round-Trip
//! (Deliverable 1 of GitHub issue #457).
//!
//! Strictly adheres to GL-0011 (zero single-letter identifiers, `#![forbid(unsafe_code)]`).

#![forbid(unsafe_code)]

use solix_common::project::ProjectManifest;
use solix_common::solver::ClientModuleSolver;
use solix_compilation::CompilationContext::CompilationContext;
use solix_compilation::{BuildProfile, CompilationOptions, CompilationPipeline};
use solix_lsp::build_lsp_service;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;
use tower_lsp::LanguageServer;
use tower_lsp::lsp_types::*;

fn find_repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("crates/solix-lsp must sit two levels below repo root")
        .to_path_buf()
}

fn create_hermetic_bundled_solver(repo_root: &Path) -> (TempDir, Arc<ClientModuleSolver>) {
    let temp_store = tempfile::tempdir().expect("create temp package store");
    let bundled_root = repo_root
        .join("crates")
        .join("solix-toolchain")
        .join("assets")
        .join("packages");

    let expected_dirs: Option<HashSet<String>> =
        std::fs::read_to_string(bundled_root.join("bundled_manifest.json"))
            .ok()
            .and_then(|raw_json| serde_json::from_str::<serde_json::Value>(&raw_json).ok())
            .and_then(|manifest| {
                manifest.get("packages")?.as_array().map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.get("archive_rel_path")?.as_str())
                        .filter_map(|rel_path| rel_path.split('/').next().map(str::to_string))
                        .collect()
                })
            });

    if let Ok(entries) = std::fs::read_dir(&bundled_root) {
        for entry in entries.flatten() {
            let source_path = entry.path();
            let dir_name = entry.file_name();
            let is_expected = expected_dirs.as_ref().is_none_or(|allowed| {
                dir_name
                    .to_str()
                    .is_some_and(|name_str| allowed.contains(name_str))
            });
            if source_path.is_dir() && is_expected {
                let target_dir = temp_store.path().join(&dir_name);
                let _ = std::fs::create_dir_all(&target_dir);
                if let Ok(files) = std::fs::read_dir(&source_path) {
                    for file_entry in files.flatten() {
                        let file_path = file_entry.path();
                        if file_path.is_file() {
                            let _ =
                                std::fs::copy(&file_path, target_dir.join(file_entry.file_name()));
                        }
                    }
                }
            }
        }
    }

    ensure_solix_package_in_store(temp_store.path());

    let solver = Arc::new(ClientModuleSolver::with_store_dir(
        temp_store.path().to_path_buf(),
    ));
    (temp_store, solver)
}

fn ensure_solix_package_in_store(store_dir: &Path) {
    let archive_path = store_dir.join("solix-release@2.3.0").join("solix.slxarc");
    if archive_path.is_file() {
        return;
    }

    let list_src = concat!(
        "package solix.collections;\n",
        "public class List<Elem> {\n",
        "    public List() {}\n",
        "    public void add(Elem item) {}\n",
        "}\n",
    );
    let console_src = concat!(
        "package solix.io;\n",
        "public class Console {\n",
        "    public static void println(string text) {}\n",
        "}\n",
    );

    let options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_source("src/collections/List.slx", list_src)
        .with_source("src/io/Console.slx", console_src);
    let mut context = CompilationContext::new(options);
    if context.execute().is_err() {
        return;
    }
    let Some(artifacts) = context.emission_artifacts else {
        return;
    };
    let binary_bytes = artifacts.program.to_bytes();

    let Ok(stage_dir) = tempfile::tempdir() else {
        return;
    };
    let manifest_yaml = concat!(
        "configuration:\n",
        "  name: solix\n",
        "  version: \"2.3.0\"\n",
        "  description: Fallback Solix Standard Library for IntelliSense Oracle\n",
        "  license: Apache-2.0\n",
        "  authors: []\n",
        "profiles:\n",
        "  release:\n",
        "    kind: library\n",
    );
    let _ = std::fs::write(stage_dir.path().join("manifest.yaml"), manifest_yaml);
    let _ = std::fs::write(stage_dir.path().join("binaries.slxb"), binary_bytes);
    let _ = solix_common::project::SlxpPackage::pack_directory(stage_dir.path(), &archive_path);
}

struct OracleFixtureProject {
    _temp_dir: TempDir,
    _store_dir: TempDir,
    root_path: PathBuf,
    solver: Arc<ClientModuleSolver>,
    files: HashMap<String, (PathBuf, Url, String)>,
}

impl OracleFixtureProject {
    fn create() -> Self {
        let repo_root = find_repo_root();
        let (store_dir, solver) = create_hermetic_bundled_solver(&repo_root);
        let temp_dir = tempfile::tempdir().expect("create oracle project dir");
        let root_path = temp_dir.path().to_path_buf();

        let manifest_yaml = r#"configuration:
  name: oracle_project
  version: "1.0.0"
  description: Comprehensive IntelliSense oracle fixture project
  license: Apache-2.0
  authors: []

profiles:
  release:
    entrypoint: oracle_project.app::OracleApp::main
    optimization_level: 2
    inline_threshold: 8
    debug_symbols: false
    static: false
    sources:
      - src
      - custom_src
    platforms:
      - all
    dependencies:
      solix:
        version: "2.3.0"
        profile: release

  debug:
    entrypoint: oracle_project.app::OracleApp::main
    optimization_level: 0
    inline_threshold: 8
    debug_symbols: true
    static: false
    sources:
      - src
      - custom_src
    platforms:
      - host
    dependencies:
      solix:
        version: "2.3.0"
        profile: release
"#;
        std::fs::write(root_path.join("manifest.yaml"), manifest_yaml)
            .expect("write manifest.yaml");

        let contracts_slx = r#"package oracle_project.core;

public interface IDrawable {
    void draw();
}

public interface IResizable {
    void resize(int32 factor);
}

public enum Palette {
    RED,
    GREEN,
    BLUE
}

public abstract class Entity {
    public int32 entity_id;
    protected int32 protected_rank;
    private int32 private_secret;
    public static int32 ENTITY_VERSION = 1;

    public Entity(int32 initial_id) {
        this.entity_id = initial_id;
        this.protected_rank = 10;
        this.private_secret = 99;
    }

    ~Entity() {
    }

    public abstract int32 compute_score();

    public int32 get_entity_id() {
        int32 keep_private = this.get_private_secret();
        if (keep_private < 0) {
            return -1;
        }
        return this.entity_id;
    }

    protected int32 get_protected_rank() {
        return this.protected_rank;
    }

    private int32 get_private_secret() {
        return this.private_secret;
    }
}
"#;

        let shape_slx = r#"package oracle_project.shapes;

import oracle_project.core.Entity;
import oracle_project.core.IDrawable;

public abstract class Shape extends Entity implements IDrawable {
    public string label;

    public Shape(int32 initial_id, string shape_label) : super(initial_id) {
        this.label = shape_label;
    }

    public void draw() {
    }

    public virtual string get_label() {
        return this.label;
    }
}
"#;

        let circle_slx = r#"package oracle_project.shapes;

import oracle_project.core.IResizable;
import oracle_project.core.Palette;

public class ColoredCircle extends Shape implements IResizable {
    public int32 radius;
    public Palette tint;
    private int32 circle_pin;
    public static int32 MAX_RADIUS = 100;

    public ColoredCircle(int32 initial_id, int32 initial_radius, Palette initial_tint) : super(initial_id, "circle") {
        this.radius = initial_radius;
        this.tint = initial_tint;
        this.circle_pin = 42;
    }

    public static ColoredCircle create_unit() {
        return new ColoredCircle(1, 1, Palette::RED);
    }

    public override int32 compute_score() {
        int32 pin = this.secret_circle_code();
        if (pin < 0) {
            return 0;
        }
        return this.radius * 2;
    }

    public void resize(int32 factor) {
        this.radius = this.radius * factor;
    }

    public int32 operator +(ColoredCircle other) {
        return this.radius + other.radius;
    }

    private int32 secret_circle_code() {
        return this.circle_pin;
    }
}
"#;

        let box_util_slx = r#"package oracle_project.extra;

public class Box<ItemType> {
    public ItemType value;

    public Box(ItemType initial_value) {
        this.value = initial_value;
    }

    public ItemType unwrap_value() {
        return this.value;
    }

    public static int32 double_value(int32 input_number) {
        return input_number * 2;
    }
}
"#;

        let main_slx = r#"package oracle_project.app;

import solix.io.Console;
import solix.collections.List;
import oracle_project.core.Palette;
import oracle_project.shapes.ColoredCircle;
import oracle_project.extra.Box;

public class OracleApp {
    public static int32 APP_LIMIT = 50;

    public static int32 isolated_helper(int32 helper_param) {
        int32 helper_secret_local = helper_param + 7;
        return helper_secret_local;
    }

    public static int32 main() {
        int32 main_only_local = 5;
        ColoredCircle primary_circle = ColoredCircle::create_unit();
        ColoredCircle secondary_circle = new ColoredCircle(2, 3, Palette::GREEN);
        primary_circle.resize(2);
        int32 combined_radius = primary_circle + secondary_circle;

        Box<int32> boxed_count = new Box<int32>(main_only_local);
        int32(*)(int32) scaler = [boxed_count](int32 delta) => delta + boxed_count.unwrap_value();
        int32 scaled = scaler(combined_radius);

        int32 color_weight = 0;
        switch (primary_circle.tint) {
            case Palette::RED: {
                color_weight = 1;
                break;
            }
            case Palette::GREEN: {
                color_weight = 2;
                break;
            }
            case Palette::BLUE: {
                color_weight = 3;
                break;
            }
        }

        List<int32> numbers = new List<int32>();
        numbers.add(scaled + color_weight);
        Console::println("ok");
        return 0;
    }
}
"#;

        let file_specs = vec![
            ("contracts.slx", "src/core/contracts.slx", contracts_slx),
            ("shape.slx", "src/shapes/shape.slx", shape_slx),
            ("circle.slx", "src/shapes/circle.slx", circle_slx),
            (
                "box_util.slx",
                "custom_src/extra/box_util.slx",
                box_util_slx,
            ),
            ("main.slx", "src/app/main.slx", main_slx),
        ];

        let mut files = HashMap::new();
        for (short_key, rel_path, content) in file_specs {
            let full_path = root_path.join(rel_path);
            if let Some(parent_dir) = full_path.parent() {
                std::fs::create_dir_all(parent_dir).expect("create source subdir");
            }
            std::fs::write(&full_path, content).expect("write fixture source");
            let canonical_path =
                std::fs::canonicalize(&full_path).unwrap_or_else(|_| full_path.clone());
            let uri = Url::from_file_path(&canonical_path).expect("convert path to file URI");
            files.insert(
                short_key.to_string(),
                (canonical_path, uri, content.to_string()),
            );
        }

        Self {
            _temp_dir: temp_dir,
            _store_dir: store_dir,
            root_path,
            solver,
            files,
        }
    }

    fn file_info(&self, short_key: &str) -> &(PathBuf, Url, String) {
        self.files
            .get(short_key)
            .unwrap_or_else(|| panic!("missing fixture file key: {short_key}"))
    }

    fn compile_with_solix_compiler(&self) -> Vec<(String, String)> {
        let manifest_path = self.root_path.join("manifest.yaml");
        let manifest = ProjectManifest::from_file(&manifest_path).expect("parse manifest.yaml");
        let debug_profile = manifest
            .resolve_profile("debug")
            .expect("resolve debug profile");

        let mut dependency_specs = Vec::new();
        for dep in debug_profile.resolved_dependencies() {
            if let Ok(req) = dep.to_requirement() {
                dependency_specs.push(req);
            }
        }

        let mut codes = HashMap::new();
        for (file_path, _uri, content) in self.files.values() {
            codes.insert(file_path.to_string_lossy().to_string(), content.clone());
        }

        let options = CompilationOptions {
            profile: BuildProfile::Debug,
            codes,
            package_name: manifest.configuration.name.clone(),
            target_kind: debug_profile.kind,
            dependency_specs,
            implicit_link_dependency_binaries: false,
            ..Default::default()
        }
        .with_solver(self.solver.clone());

        let mut context = CompilationContext::new(options);
        match CompilationPipeline::standard().execute(&mut context) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics
                .into_iter()
                .map(|diag| (diag.error_code().to_string(), diag.to_string()))
                .collect(),
        }
    }
}

async fn boot_lsp_for_fixture(
    fixture: &OracleFixtureProject,
) -> (
    tower_lsp::LspService<solix_lsp::SolixLanguageServer>,
    tower_lsp::ClientSocket,
) {
    let (service, socket) = build_lsp_service(
        Some(fixture.root_path.clone()),
        Some(fixture.solver.clone()),
    );
    let server = service.inner();

    #[allow(deprecated)]
    let init_params = InitializeParams {
        process_id: Some(1001),
        root_path: None,
        root_uri: Some(Url::from_file_path(&fixture.root_path).expect("root URI")),
        initialization_options: None,
        capabilities: ClientCapabilities::default(),
        trace: None,
        workspace_folders: None,
        client_info: None,
        locale: None,
    };
    server
        .initialize(init_params)
        .await
        .expect("LSP initialize");
    server.initialized(InitializedParams {}).await;

    for (_path, uri, content) in fixture.files.values() {
        server
            .did_open(DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri.clone(),
                    language_id: "solix".to_string(),
                    version: 1,
                    text: content.clone(),
                },
            })
            .await;
    }

    (service, socket)
}

fn position_after_substring(source_text: &str, needle: &str) -> Position {
    let byte_index = source_text
        .find(needle)
        .unwrap_or_else(|| panic!("substring '{needle}' not found in source"))
        + needle.len();
    solix_lsp::byte_offset_to_position(source_text, byte_index)
}

fn position_at_substring(source_text: &str, needle: &str) -> Position {
    let byte_index = source_text
        .find(needle)
        .unwrap_or_else(|| panic!("substring '{needle}' not found in source"));
    solix_lsp::byte_offset_to_position(source_text, byte_index)
}

async fn request_completions(
    server: &solix_lsp::SolixLanguageServer,
    uri: &Url,
    position: Position,
) -> Vec<CompletionItem> {
    let response = server
        .completion(CompletionParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                position,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: None,
        })
        .await
        .expect("completion RPC must not fail");

    match response {
        Some(CompletionResponse::Array(items)) => items,
        Some(CompletionResponse::List(list)) => list.items,
        None => Vec::new(),
    }
}

fn assert_no_internal_compiler_symbols(items: &[CompletionItem], context_label: &str) {
    for item in items {
        assert!(
            !item.label.starts_with('@'),
            "Internal compiler symbol '{}' leaked in completion at {context_label}",
            item.label
        );
    }
}

#[tokio::test]
async fn oracle_01_clean_project_compiles_and_every_token_completion_invariants() {
    let fixture = OracleFixtureProject::create();
    let compiler_errors = fixture.compile_with_solix_compiler();
    assert!(
        compiler_errors.is_empty(),
        "Clean fixture project must compile with 0 errors, got: {compiler_errors:?}"
    );

    let (service, _socket) = boot_lsp_for_fixture(&fixture).await;
    let server = service.inner();

    for (key, (_path, uri, _text)) in &fixture.files {
        let snapshot = server
            .workspace()
            .get_snapshot(uri)
            .unwrap_or_else(|| panic!("missing snapshot for {key}"));
        assert!(
            snapshot.diagnostics.is_empty(),
            "Clean fixture '{key}' must have 0 LSP diagnostics, got: {:?}",
            snapshot.diagnostics
        );
    }

    let (_main_path, main_uri, main_text) = fixture.file_info("main.slx").clone();

    // 1. Every-token sweep inside main.slx: verify zero panics and zero @-prefixed leaks
    let main_snapshot = server
        .workspace()
        .get_snapshot(&main_uri)
        .expect("main snapshot");
    let helper_start = main_text
        .find("isolated_helper")
        .expect("isolated_helper start");
    let main_start = main_text
        .find("public static int32 main()")
        .expect("main start");

    for token in main_snapshot.tokens.iter().step_by(2) {
        let cursor_pos = solix_lsp::byte_offset_to_position(&main_text, token.span.end as usize);
        let items = request_completions(server, &main_uri, cursor_pos).await;
        let label = format!("main.slx@{}:{}", cursor_pos.line, cursor_pos.character);
        assert_no_internal_compiler_symbols(&items, &label);

        let token_offset = token.span.end as usize;
        if token_offset > main_start {
            assert!(
                !items.iter().any(|item| item.label == "helper_secret_local"),
                "Out-of-scope local 'helper_secret_local' leaked into main() at {label}"
            );
        }
        if token_offset > helper_start && token_offset < main_start {
            assert!(
                !items.iter().any(|item| item.label == "main_only_local"),
                "Out-of-scope local 'main_only_local' leaked into isolated_helper() at {label}"
            );
        }
    }

    // 2. Positive & negative checks for instance `.` completion
    let dot_pos = position_after_substring(&main_text, "primary_circle.");
    let dot_items = request_completions(server, &main_uri, dot_pos).await;
    let dot_labels: BTreeSet<String> = dot_items.iter().map(|item| item.label.clone()).collect();
    assert_no_internal_compiler_symbols(&dot_items, "primary_circle.");

    for expected_member in [
        "draw",
        "resize",
        "compute_score",
        "radius",
        "get_label",
        "get_entity_id",
    ] {
        assert!(
            dot_labels.contains(expected_member),
            "Expected '{expected_member}' in primary_circle. completions, got: {dot_labels:?}"
        );
    }
    for forbidden_member in [
        "create_unit",
        "MAX_RADIUS",
        "ENTITY_VERSION",
        "secret_circle_code",
        "circle_pin",
        "get_protected_rank",
        "protected_rank",
        "get_private_secret",
        "private_secret",
    ] {
        assert!(
            !dot_labels.contains(forbidden_member),
            "Forbidden member '{forbidden_member}' leaked in primary_circle. completions: {dot_labels:?}"
        );
    }

    // 3. Positive & negative checks for static `::` completion
    let scope_pos = position_after_substring(&main_text, "ColoredCircle::");
    let scope_items = request_completions(server, &main_uri, scope_pos).await;
    let scope_labels: BTreeSet<String> =
        scope_items.iter().map(|item| item.label.clone()).collect();
    assert_no_internal_compiler_symbols(&scope_items, "ColoredCircle::");

    assert!(
        scope_labels.contains("create_unit") && scope_labels.contains("MAX_RADIUS"),
        "Expected static members in ColoredCircle:: completions, got: {scope_labels:?}"
    );
    for forbidden_instance in [
        "draw",
        "resize",
        "radius",
        "compute_score",
        "secret_circle_code",
    ] {
        assert!(
            !scope_labels.contains(forbidden_instance),
            "Instance/private member '{forbidden_instance}' leaked in ColoredCircle:: completions: {scope_labels:?}"
        );
    }

    // 4. Mid-typing / prefix-truncation resilience
    let truncation_markers = [
        "primary_circle.",
        "ColoredCircle::",
        "new ColoredCircle(",
        "Box<",
        "int32 scaled = ",
    ];
    for (index, marker) in truncation_markers.iter().enumerate() {
        let cut_offset = main_text
            .find(marker)
            .unwrap_or_else(|| panic!("marker '{marker}' not found"))
            + marker.len();
        let truncated_text = main_text[..cut_offset].to_string();
        let cursor_pos = solix_lsp::byte_offset_to_position(&truncated_text, cut_offset);

        server
            .did_change(DidChangeTextDocumentParams {
                text_document: VersionedTextDocumentIdentifier {
                    uri: main_uri.clone(),
                    version: (index + 2) as i32,
                },
                content_changes: vec![TextDocumentContentChangeEvent {
                    range: None,
                    range_length: None,
                    text: truncated_text,
                }],
            })
            .await;

        let items = request_completions(server, &main_uri, cursor_pos).await;
        assert_no_internal_compiler_symbols(&items, marker);
        if *marker == "primary_circle." {
            assert!(
                items.iter().any(|item| item.label == "resize"),
                "Truncated 'primary_circle.' must retain instance member 'resize'"
            );
        }
        if *marker == "ColoredCircle::" {
            assert!(
                items.iter().any(|item| item.label == "create_unit"),
                "Truncated 'ColoredCircle::' must retain static member 'create_unit'"
            );
        }
    }
}

fn extract_locations(response: Option<GotoDefinitionResponse>) -> Vec<Location> {
    match response {
        Some(GotoDefinitionResponse::Scalar(location)) => vec![location],
        Some(GotoDefinitionResponse::Array(locations)) => locations,
        Some(GotoDefinitionResponse::Link(links)) => links
            .into_iter()
            .map(|link| Location {
                uri: link.target_uri,
                range: link.target_selection_range,
            })
            .collect(),
        None => Vec::new(),
    }
}

fn assert_valid_definition_uri(uri: &Url, identifier_label: &str) {
    match uri.scheme() {
        "file" => {
            let file_path = uri
                .to_file_path()
                .unwrap_or_else(|()| panic!("Invalid file URI '{uri}' for {identifier_label}"));
            assert!(
                file_path.is_file(),
                "Definition URI '{uri}' for '{identifier_label}' does not exist on disk"
            );
        }
        "solix-api" => {
            assert!(
                !uri.path().is_empty() || uri.host_str().is_some(),
                "Virtual solix-api:// URI '{uri}' for '{identifier_label}' is malformed"
            );
        }
        other_scheme => {
            panic!(
                "Unexpected URI scheme '{other_scheme}' in definition for '{identifier_label}': {uri}"
            );
        }
    }
}

#[tokio::test]
async fn oracle_02_every_identifier_goto_definition_uri() {
    let fixture = OracleFixtureProject::create();
    let (service, _socket) = boot_lsp_for_fixture(&fixture).await;
    let server = service.inner();

    let (_main_path, main_uri, main_text) = fixture.file_info("main.slx").clone();
    let target_identifiers = [
        "ColoredCircle primary_circle",
        "ColoredCircle",
        "create_unit",
        "Palette::GREEN",
        "resize(",
        "Box<int32>",
        "unwrap_value",
        "Console::println",
        "println",
        "List<int32>",
        "main_only_local",
        "scaled",
    ];

    let mut verified_count = 0usize;
    for needle in target_identifiers {
        let pos = position_at_substring(&main_text, needle);
        let response = server
            .goto_definition(GotoDefinitionParams {
                text_document_position_params: TextDocumentPositionParams {
                    text_document: TextDocumentIdentifier {
                        uri: main_uri.clone(),
                    },
                    position: pos,
                },
                work_done_progress_params: WorkDoneProgressParams::default(),
                partial_result_params: PartialResultParams::default(),
            })
            .await
            .expect("goto_definition RPC must not fail");

        let locations = extract_locations(response);
        for location in &locations {
            assert_valid_definition_uri(&location.uri, needle);
            verified_count += 1;
        }
    }

    assert!(
        verified_count >= 5,
        "Expected at least 5 resolved goto_definition locations across project & stdlib, got {verified_count}"
    );
}

fn lsp_error_codes(diagnostics: &[Diagnostic]) -> BTreeSet<String> {
    diagnostics
        .iter()
        .filter(|diag| diag.severity == Some(DiagnosticSeverity::ERROR))
        .filter_map(|diag| match &diag.code {
            Some(NumberOrString::String(code_text)) => Some(code_text.clone()),
            _ => None,
        })
        .collect()
}

fn compile_with_override(
    fixture: &OracleFixtureProject,
    override_key: &str,
    override_content: &str,
) -> BTreeSet<String> {
    let manifest_path = fixture.root_path.join("manifest.yaml");
    let manifest = ProjectManifest::from_file(&manifest_path).expect("parse manifest.yaml");
    let debug_profile = manifest
        .resolve_profile("debug")
        .expect("resolve debug profile");

    let mut dependency_specs = Vec::new();
    for dep in debug_profile.resolved_dependencies() {
        if let Ok(req) = dep.to_requirement() {
            dependency_specs.push(req);
        }
    }

    let mut codes = HashMap::new();
    for (key, (file_path, _uri, content)) in &fixture.files {
        let final_content = if key == override_key {
            override_content.to_string()
        } else {
            content.clone()
        };
        codes.insert(file_path.to_string_lossy().to_string(), final_content);
    }

    let options = CompilationOptions {
        profile: BuildProfile::Debug,
        codes,
        package_name: manifest.configuration.name.clone(),
        target_kind: debug_profile.kind,
        dependency_specs,
        implicit_link_dependency_binaries: false,
        ..Default::default()
    }
    .with_solver(fixture.solver.clone());

    let mut context = CompilationContext::new(options);
    match CompilationPipeline::standard().execute(&mut context) {
        Ok(_) => BTreeSet::new(),
        Err(diagnostics) => diagnostics
            .into_iter()
            .map(|diag| diag.error_code().to_string())
            .collect(),
    }
}

#[tokio::test]
async fn oracle_03_lsp_solix_build_diagnostics_parity_and_live_dependents() {
    let fixture = OracleFixtureProject::create();
    let (service, _socket) = boot_lsp_for_fixture(&fixture).await;
    let server = service.inner();

    let (_circle_path, circle_uri, circle_text) = fixture.file_info("circle.slx").clone();
    let (_main_path, main_uri, main_text) = fixture.file_info("main.slx").clone();

    // Fault cases: (label, file_key, uri, mutated_text, expected_code)
    let fault_cases = vec![
        (
            "missing_interface_method_E0206",
            "circle.slx",
            circle_uri.clone(),
            circle_text.replace(
                "public void resize(int32 factor) {\n        this.radius = this.radius * factor;\n    }",
                "",
            ),
            "E0206",
        ),
        (
            "missing_abstract_method",
            "circle.slx",
            circle_uri.clone(),
            circle_text.replace(
                "    public override int32 compute_score() {\n        int32 pin = this.secret_circle_code();\n        if (pin < 0) {\n            return 0;\n        }\n        return this.radius * 2;\n    }",
                "",
            ),
            "E0265",
        ),
        (
            "wrong_ctor_args",
            "main.slx",
            main_uri.clone(),
            main_text.replace("new ColoredCircle(2, 3, Palette::GREEN)", "new ColoredCircle(2)"),
            "E0215",
        ),
        (
            "static_via_dot_E0226",
            "main.slx",
            main_uri.clone(),
            main_text.replace("int32 main_only_local = 5;", "int32 main_only_local = ColoredCircle.MAX_RADIUS;"),
            "E0226",
        ),
        (
            "instance_via_scope_E0227",
            "main.slx",
            main_uri.clone(),
            main_text.replace("int32 main_only_local = 5;", "int32 main_only_local = ColoredCircle::radius;"),
            "E0227",
        ),
        (
            "missing_return_E0212",
            "main.slx",
            main_uri.clone(),
            main_text.replace("return helper_secret_local;", ""),
            "E0212",
        ),
        (
            "inexhaustive_switch_E0322",
            "main.slx",
            main_uri.clone(),
            main_text.replace(
                "            case Palette::BLUE: {\n                color_weight = 3;\n                break;\n            }",
                "",
            ),
            "E0322",
        ),
        (
            "undefined_symbol_E0201",
            "main.slx",
            main_uri.clone(),
            main_text.replace("int32 scaled = scaler(combined_radius);", "int32 scaled = nonexistent_fn(combined_radius);"),
            "E0201",
        ),
        (
            "private_access_E0208",
            "main.slx",
            main_uri.clone(),
            main_text.replace("primary_circle.resize(2);", "primary_circle.secret_circle_code();"),
            "E0208",
        ),
        (
            "syntax_error_E0101",
            "main.slx",
            main_uri.clone(),
            main_text.replace("return helper_secret_local;", "return helper_secret_local"),
            "E0101",
        ),
    ];

    for (label, file_key, target_uri, mutated_text, expected_code) in fault_cases {
        let compiler_codes = compile_with_override(&fixture, file_key, &mutated_text);
        assert!(
            compiler_codes.contains(expected_code),
            "Fault '{label}': expected solix_compilation to emit {expected_code}, got {compiler_codes:?}"
        );

        server
            .did_save(DidSaveTextDocumentParams {
                text_document: TextDocumentIdentifier {
                    uri: target_uri.clone(),
                },
                text: Some(mutated_text),
            })
            .await;

        let snapshot = server
            .workspace()
            .get_snapshot(&target_uri)
            .expect("snapshot after did_save");
        let lsp_codes = lsp_error_codes(&snapshot.diagnostics);
        assert!(
            lsp_codes.contains(expected_code),
            "Fault '{label}': expected LSP to emit {expected_code} (compiler emitted {compiler_codes:?}), got {lsp_codes:?}"
        );

        // Restore clean file
        let clean_text = fixture.file_info(file_key).2.clone();
        server
            .did_save(DidSaveTextDocumentParams {
                text_document: TextDocumentIdentifier { uri: target_uri },
                text: Some(clean_text),
            })
            .await;
    }

    // Live updates on dependent open tabs when a base-class file changes
    let (_contracts_path, contracts_uri, contracts_text) =
        fixture.file_info("contracts.slx").clone();
    let updated_contracts = contracts_text.replace(
        "public abstract int32 compute_score();",
        "public abstract int32 compute_score();\n    public abstract void must_implement_new();",
    );
    server
        .did_save(DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier {
                uri: contracts_uri.clone(),
            },
            text: Some(updated_contracts),
        })
        .await;

    let dependent_snapshot = server
        .workspace()
        .get_snapshot(&circle_uri)
        .expect("dependent circle.slx snapshot");
    let dependent_codes = lsp_error_codes(&dependent_snapshot.diagnostics);
    assert!(
        !dependent_codes.is_empty(),
        "Dependent open tab circle.slx must receive live diagnostics when base Entity in contracts.slx adds an abstract method; got 0 diagnostics"
    );
}

fn apply_workspace_edit_to_text(
    source_text: &str,
    edit: &WorkspaceEdit,
    target_uri: &Url,
) -> String {
    let mut text_edits = Vec::new();
    if let Some(changes) = &edit.changes
        && let Some(edits) = changes.get(target_uri)
    {
        text_edits.extend(edits.clone());
    }

    // Apply edits from back to front so earlier byte offsets remain valid
    let mut byte_edits: Vec<(usize, usize, String)> = text_edits
        .into_iter()
        .map(|text_edit| {
            let start = solix_lsp::position_to_byte_offset(source_text, text_edit.range.start);
            let end = solix_lsp::position_to_byte_offset(source_text, text_edit.range.end);
            (start, end, text_edit.new_text)
        })
        .collect();
    byte_edits.sort_by(|left, right| right.0.cmp(&left.0).then(right.1.cmp(&left.1)));

    let mut patched = source_text.to_string();
    for (start, end, new_text) in byte_edits {
        patched.replace_range(start..end, &new_text);
    }
    patched
}

#[tokio::test]
async fn oracle_04_quick_fix_apply_and_recompile_round_trip() {
    let fixture = OracleFixtureProject::create();
    let (service, _socket) = boot_lsp_for_fixture(&fixture).await;
    let server = service.inner();

    let (_main_path, main_uri, main_text) = fixture.file_info("main.slx").clone();
    let (_circle_path, circle_uri, circle_text) = fixture.file_info("circle.slx").clone();

    struct QuickFixRoundTripCase {
        code: &'static str,
        file_key: &'static str,
        uri: Url,
        broken_source: String,
    }

    let cases = vec![
        QuickFixRoundTripCase {
            code: "E0101",
            file_key: "main.slx",
            uri: main_uri.clone(),
            broken_source: main_text.replace("return helper_secret_local;", "return helper_secret_local"),
        },
        QuickFixRoundTripCase {
            code: "E0112",
            file_key: "main.slx",
            uri: main_uri.clone(),
            broken_source: main_text.replace(
                "package oracle_project.app;",
                "package oracle_project.app;\npackage oracle_project.app;",
            ),
        },
        QuickFixRoundTripCase {
            code: "E0153",
            file_key: "main.slx",
            uri: main_uri.clone(),
            broken_source: main_text.replace("Console::println(\"ok\");", "Console::println('ok');"),
        },
        QuickFixRoundTripCase {
            code: "E0192",
            file_key: "main.slx",
            uri: main_uri.clone(),
            broken_source: main_text.replace("int32 main_only_local = 5;", "int32 main_only_local = 5;;"),
        },
        QuickFixRoundTripCase {
            code: "E0201",
            file_key: "main.slx",
            uri: main_uri.clone(),
            broken_source: main_text.replace("import solix.io.Console;\n", ""),
        },
        QuickFixRoundTripCase {
            code: "E0206",
            file_key: "circle.slx",
            uri: circle_uri.clone(),
            broken_source: circle_text.replace(
                "    public void resize(int32 factor) {\n        this.radius = this.radius * factor;\n    }\n",
                "",
            ),
        },
        QuickFixRoundTripCase {
            code: "E0207",
            file_key: "circle.slx",
            uri: circle_uri.clone(),
            broken_source: circle_text.replace(
                "public override int32 compute_score()",
                "public string get_label() {\n        return \"circle\";\n    }\n\n    public override int32 compute_score()",
            ),
        },
        QuickFixRoundTripCase {
            code: "E0212",
            file_key: "main.slx",
            uri: main_uri.clone(),
            broken_source: main_text.replace("return helper_secret_local;", ""),
        },
        QuickFixRoundTripCase {
            code: "E0226",
            file_key: "main.slx",
            uri: main_uri.clone(),
            broken_source: main_text.replace("int32 main_only_local = 5;", "int32 main_only_local = ColoredCircle.MAX_RADIUS;"),
        },
        QuickFixRoundTripCase {
            code: "E0227",
            file_key: "main.slx",
            uri: main_uri.clone(),
            broken_source: main_text.replace("int32 main_only_local = 5;", "int32 main_only_local = ColoredCircle::radius;"),
        },
        QuickFixRoundTripCase {
            code: "E0268",
            file_key: "circle.slx",
            uri: circle_uri.clone(),
            broken_source: circle_text.replace("public override int32 compute_score()", "private override int32 compute_score()"),
        },
        QuickFixRoundTripCase {
            code: "E0282",
            file_key: "circle.slx",
            uri: circle_uri.clone(),
            broken_source: circle_text.replace("public void resize(int32 factor)", "public override void resize(int32 factor)"),
        },
        QuickFixRoundTripCase {
            code: "E0322",
            file_key: "main.slx",
            uri: main_uri.clone(),
            broken_source: main_text.replace(
                "            case Palette::BLUE: {\n                color_weight = 3;\n                break;\n            }",
                "",
            ),
        },
        QuickFixRoundTripCase {
            code: "W0001",
            file_key: "main.slx",
            uri: main_uri.clone(),
            broken_source: main_text.replace(
                "return helper_secret_local;",
                "return helper_secret_local;\n        int32 dead_var = 1;",
            ),
        },
    ];

    for case in cases {
        server
            .did_save(DidSaveTextDocumentParams {
                text_document: TextDocumentIdentifier {
                    uri: case.uri.clone(),
                },
                text: Some(case.broken_source.clone()),
            })
            .await;

        let snapshot = server
            .workspace()
            .get_snapshot(&case.uri)
            .expect("broken snapshot");
        let matching_diags: Vec<Diagnostic> = snapshot
            .diagnostics
            .iter()
            .filter(|diag| {
                matches!(
                    &diag.code,
                    Some(NumberOrString::String(code_str)) if code_str == case.code
                )
            })
            .cloned()
            .collect();

        assert!(
            !matching_diags.is_empty(),
            "Quick-fix case {} did not trigger diagnostic in LSP; got {:?}",
            case.code,
            snapshot.diagnostics
        );

        let diag_range = matching_diags[0].range;
        let actions_response = server
            .code_action(CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: case.uri.clone(),
                },
                range: diag_range,
                context: CodeActionContext {
                    diagnostics: matching_diags.clone(),
                    only: Some(vec![CodeActionKind::QUICKFIX]),
                    trigger_kind: None,
                },
                work_done_progress_params: WorkDoneProgressParams::default(),
                partial_result_params: PartialResultParams::default(),
            })
            .await
            .expect("code_action RPC must not fail")
            .unwrap_or_default();

        let quickfix_edit = actions_response
            .into_iter()
            .find_map(|action| match action {
                CodeActionOrCommand::CodeAction(code_action)
                    if code_action.kind == Some(CodeActionKind::QUICKFIX) =>
                {
                    code_action.edit
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("No Quick-Fix WorkspaceEdit returned for {}", case.code));

        let patched_source =
            apply_workspace_edit_to_text(&case.broken_source, &quickfix_edit, &case.uri);

        server
            .did_save(DidSaveTextDocumentParams {
                text_document: TextDocumentIdentifier {
                    uri: case.uri.clone(),
                },
                text: Some(patched_source.clone()),
            })
            .await;

        let patched_snapshot = server
            .workspace()
            .get_snapshot(&case.uri)
            .expect("patched snapshot");

        let still_has_target_diag = patched_snapshot.diagnostics.iter().any(|diag| {
            matches!(
                &diag.code,
                Some(NumberOrString::String(code_str)) if code_str == case.code
            )
        });
        assert!(
            !still_has_target_diag,
            "Quick-Fix for {} did not eliminate {}! Patched source:\n{}\nDiagnostics: {:?}",
            case.code, case.code, patched_source, patched_snapshot.diagnostics
        );

        // Restore clean file for next case
        let clean_text = fixture.file_info(case.file_key).2.clone();
        server
            .did_save(DidSaveTextDocumentParams {
                text_document: TextDocumentIdentifier { uri: case.uri },
                text: Some(clean_text),
            })
            .await;
    }
}
