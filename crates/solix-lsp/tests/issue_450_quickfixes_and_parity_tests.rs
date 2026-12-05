//! Apply-edit-and-recompile Quick Fix tests and cross-file diagnostics parity tests for Issue #450.

use solix_lsp::code_actions::code_actions;
use solix_lsp::diagnostics::position_to_byte_offset;
use solix_lsp::workspace::WorkspaceManager;
use std::path::PathBuf;
use tower_lsp::lsp_types::{
    CodeActionContext, CodeActionOrCommand, CodeActionParams, Diagnostic, NumberOrString,
    PartialResultParams, Position, Range, TextDocumentIdentifier, TextEdit, Url,
    WorkDoneProgressParams,
};

fn create_workspace() -> (WorkspaceManager, Url) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let workspace = WorkspaceManager::new(Some(root), None);
    let uri = Url::parse("file:///tmp/issue450_test.slx").unwrap();
    (workspace, uri)
}

fn apply_edits(source: &str, edits: &[TextEdit]) -> String {
    let mut sorted = edits.to_vec();
    sorted.sort_by(|a, b| {
        b.range
            .start
            .line
            .cmp(&a.range.start.line)
            .then_with(|| b.range.start.character.cmp(&a.range.start.character))
    });
    let mut result = source.to_string();
    for edit in sorted {
        let start = position_to_byte_offset(&result, edit.range.start);
        let end = position_to_byte_offset(&result, edit.range.end);
        result.replace_range(start..end, &edit.new_text);
    }
    result
}

fn apply_first_quickfix_for_code(
    workspace: &WorkspaceManager,
    uri: &Url,
    source: &str,
    code: &str,
) -> Option<(String, String)> {
    let snapshot = workspace.did_open(uri.clone(), 1, source.to_string());
    let diag = snapshot
        .diagnostics
        .iter()
        .find(|d| matches!(&d.code, Some(NumberOrString::String(c)) if c == code))
        .unwrap_or_else(|| {
            panic!(
                "Expected diagnostic '{code}', got: {:?}",
                snapshot.diagnostics
            )
        })
        .clone();

    let actions = code_actions(
        workspace,
        &snapshot,
        &CodeActionParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            range: diag.range,
            context: CodeActionContext {
                diagnostics: vec![diag],
                only: None,
                trigger_kind: None,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        },
    );

    for action in actions {
        if let CodeActionOrCommand::CodeAction(ca) = action
            && let Some(edit) = ca.edit
            && let Some(changes) = edit.changes
            && let Some(file_edits) = changes.get(uri)
        {
            return Some((ca.title, apply_edits(source, file_edits)));
        }
    }
    None
}

fn assert_no_errors(workspace: &WorkspaceManager, uri: &Url, patched: &str, label: &str) {
    let snap = workspace.did_change(uri, 2, patched.to_string());
    let errors: Vec<&Diagnostic> = snap
        .diagnostics
        .iter()
        .filter(|d| d.severity == Some(tower_lsp::lsp_types::DiagnosticSeverity::ERROR))
        .collect();
    assert!(
        errors.is_empty(),
        "Expected 0 compile errors after applying Quick Fix '{label}', got:\n{errors:#?}\nPatched source:\n{patched}"
    );
}

#[test]
fn test_450_e0206_interface_and_e0265_abstract_method_stub_recompile() {
    // 1. E0206: Interface implementation must NOT emit `override` and must keep return type & params
    let (ws1, uri1) = create_workspace();
    let iface_src = "\
interface IRenderable {
    int32 render_current(int32 width);
}
class Player implements IRenderable {
}
";
    let (title1, patched1) = apply_first_quickfix_for_code(&ws1, &uri1, iface_src, "E0206")
        .expect("Expected E0206 quick fix");
    assert!(
        title1.contains("render_current"),
        "Wrong stub title: {title1}"
    );
    assert!(
        !patched1.contains("override "),
        "Interface stub must not emit override: {patched1}"
    );
    assert!(
        patched1.contains("public int32 render_current(int32 width)"),
        "Missing signature: {patched1}"
    );
    assert_no_errors(&ws1, &uri1, &patched1, "E0206");

    // 2. E0265: Abstract class override MUST emit `override` and keep signature
    let (ws2, uri2) = create_workspace();
    let abs_src = "\
abstract class Entity {
    public abstract int32 render_current(int32 width);
}
class Player extends Entity {
}
";
    let (title2, patched2) = apply_first_quickfix_for_code(&ws2, &uri2, abs_src, "E0265")
        .expect("Expected E0265 quick fix");
    assert!(
        title2.contains("render_current"),
        "Wrong stub title: {title2}"
    );
    assert!(
        patched2.contains("public override int32 render_current(int32 width)"),
        "Missing override stub: {patched2}"
    );
    assert_no_errors(&ws2, &uri2, &patched2, "E0265");
}

#[test]
fn test_450_e0226_e0227_e0322_e0101_e0207_apply_and_recompile() {
    // 1. E0226: m.PI -> m::PI (never deletes PI)
    let (ws, uri) = create_workspace();
    let e0226_src = "\
class MathUtil {
    public static int32 PI = 3;
}
void main() {
    MathUtil m = new MathUtil();
    int32 val = m.PI;
}
";
    let (_t, patched) =
        apply_first_quickfix_for_code(&ws, &uri, e0226_src, "E0226").expect("Expected E0226 fix");
    assert!(
        patched.contains("m::PI;"),
        "Member name corrupted: {patched}"
    );
    assert_no_errors(&ws, &uri, &patched, "E0226");

    // 2. E0227: instance::field -> instance.field
    let (ws, uri) = create_workspace();
    let e0227_src = "\
class Box {
    public int32 count;
}
void main() {
    Box b = new Box();
    int32 val = b::count;
}
";
    let (_t, patched) =
        apply_first_quickfix_for_code(&ws, &uri, e0227_src, "E0227").expect("Expected E0227 fix");
    assert!(
        patched.contains("b.count;"),
        "Member name corrupted: {patched}"
    );
    assert_no_errors(&ws, &uri, &patched, "E0227");

    // 3. E0322: Inexhaustive enum switch -> adds default arm
    let (ws, uri) = create_workspace();
    let e0322_src = "\
enum Mode { FAST, SLOW }
void test_sw(Mode m) {
    switch (m) {
        case Mode::FAST: {
            break;
        }
    }
}
";
    let (_t, patched) =
        apply_first_quickfix_for_code(&ws, &uri, e0322_src, "E0322").expect("Expected E0322 fix");
    assert!(
        patched.contains("default:"),
        "Missing default arm: {patched}"
    );
    assert_no_errors(&ws, &uri, &patched, "E0322");

    // 4. E0101: Missing semicolon inserts `;` after previous token, not after next token
    let (ws, uri) = create_workspace();
    let e0101_src = "\
void main() {
    int32 a = 1
    int32 b = 2;
}
";
    let (_t, patched) =
        apply_first_quickfix_for_code(&ws, &uri, e0101_src, "E0101").expect("Expected E0101 fix");
    assert!(
        patched.contains("int32 a = 1;"),
        "Semicolon placed in wrong spot: {patched}"
    );
    assert_no_errors(&ws, &uri, &patched, "E0101");

    // 5. E0207: Missing override inserts `override` cleanly after `public`
    let (ws, uri) = create_workspace();
    let e0207_src = "\
class Base {
    public virtual void tick() {}
}
class Child extends Base {
    public void tick() {}
}
";
    let (_t, patched) =
        apply_first_quickfix_for_code(&ws, &uri, e0207_src, "E0207").expect("Expected E0207 fix");
    assert!(
        patched.contains("public override void tick()"),
        "Bad override placement: {patched}"
    );
    assert_no_errors(&ws, &uri, &patched, "E0207");
}

#[test]
fn test_450_custom_manifest_sources_and_cross_file_reanalysis() {
    let temp_dir = tempfile::tempdir().unwrap();
    let project_root = temp_dir.path();
    let custom_dir = project_root.join("game_src");
    std::fs::create_dir_all(&custom_dir).unwrap();

    std::fs::write(
        project_root.join("manifest.yaml"),
        "configuration:\n  name: demo\n  version: 0.1.0\nprofiles:\n  release:\n    kind: executable\n    sources:\n      - game_src/main.slx\n",
    )
    .unwrap();

    let entity_path = custom_dir.join("entity.slx");
    let player_path = custom_dir.join("player.slx");
    std::fs::write(
        &entity_path,
        "public abstract class Entity {\n    public abstract void tick();\n}\n",
    )
    .unwrap();
    std::fs::write(
        &player_path,
        "public class Player extends Entity {\n    public override void tick() {}\n}\nvoid main() {}\n",
    )
    .unwrap();

    let ws = WorkspaceManager::new(Some(project_root.to_path_buf()), None);
    let entity_uri = Url::from_file_path(&entity_path).unwrap();
    let player_uri = Url::from_file_path(&player_path).unwrap();

    let _entity_snap = ws.did_open(
        entity_uri.clone(),
        1,
        "public abstract class Entity {\n    public abstract void tick();\n}\n".to_string(),
    );
    let player_snap = ws.did_open(
        player_uri.clone(),
        1,
        "public class Player extends Entity {\n    public override void tick() {}\n}\nvoid main() {}\n"
            .to_string(),
    );
    assert!(
        player_snap
            .diagnostics
            .iter()
            .all(|d| d.severity != Some(tower_lsp::lsp_types::DiagnosticSeverity::ERROR)),
        "Expected 0 errors when both custom-source files match: {:?}",
        player_snap.diagnostics
    );

    // Edit entity.slx to add a second abstract method -> recompiling player.slx must report E0265
    let _entity_snap2 = ws.did_change(
        &entity_uri,
        2,
        "public abstract class Entity {\n    public abstract void tick();\n    public abstract void render();\n}\n"
            .to_string(),
    );
    let player_snap2 = ws.recompile_document(&player_uri).unwrap();
    assert!(
        player_snap2
            .diagnostics
            .iter()
            .any(|d| matches!(&d.code, Some(NumberOrString::String(c)) if c == "E0265")),
        "Expected E0265 in player.slx after entity.slx added abstract method, got: {:?}",
        player_snap2.diagnostics
    );

    // Also verify CRLF position_to_byte_offset symmetry
    let crlf = "ab\r\ncd";
    assert_eq!(position_to_byte_offset(crlf, Position::new(1, 1)), 5);
    assert_eq!(
        Range::new(Position::new(0, 0), Position::new(0, 0))
            .start
            .line,
        0
    );
}
