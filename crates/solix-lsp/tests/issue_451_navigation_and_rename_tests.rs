//! Regression tests for Issue #451: Ctrl+Click Go-to-Definition, cross-file rename,
//! CodeLens reference deduplication, resource links, and type/call hierarchy.

use solix_lsp::code_lens::code_lenses;
use solix_lsp::hierarchy::{outgoing_calls, prepare_call_hierarchy, prepare_type_hierarchy};
use solix_lsp::navigation::{document_links, find_definition, find_references};
use solix_lsp::rename::{prepare_rename, rename_symbol_checked};
use solix_lsp::workspace::WorkspaceManager;
use tower_lsp::lsp_types::{
    GotoDefinitionResponse, Position, PrepareRenameResponse, SymbolKind, Url,
};

#[test]
fn test_451_cross_file_goto_def_rename_codelens_and_deleted_file_cleanup() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    let src_dir = root.join("src");
    let res_dir = root.join("resources");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&res_dir).unwrap();
    std::fs::write(res_dir.join("hero.png"), b"PNG").unwrap();
    std::fs::write(
        root.join("manifest.yaml"),
        "configuration:\n  name: navdemo\n  version: 0.1.0\nprofiles:\n  release:\n    kind: executable\n",
    )
    .unwrap();

    let helper_path = src_dir.join("helper.slx");
    let main_path = src_dir.join("main.slx");
    let helper_src = "\
// Header comment line 1
// Header comment line 2
public class Helper {
    public int32 value;
    public Helper(int32 v) { this.value = v; }
}
";
    let main_src = "\
void main() {
    Helper h = new Helper(42);
    string tex = \"res://hero.png\";
    string missing = \"res://missing.png\";
}
";
    std::fs::write(&helper_path, helper_src).unwrap();
    std::fs::write(&main_path, main_src).unwrap();

    let ws = WorkspaceManager::new(Some(root.to_path_buf()), None);
    let helper_uri = Url::from_file_path(&helper_path).unwrap();
    let main_uri = Url::from_file_path(&main_path).unwrap();

    let helper_snap = ws.did_open(helper_uri.clone(), 1, helper_src.to_string());
    let main_snap = ws.did_open(main_uri.clone(), 1, main_src.to_string());

    // 1. Ctrl+Click Go-to-Definition on `Helper` in main.slx -> points to helper.slx line 2
    let def_resp =
        find_definition(&ws, &main_snap, Position::new(1, 6)).expect("Expected definition");
    let GotoDefinitionResponse::Scalar(loc) = def_resp else {
        panic!("Expected scalar location");
    };
    assert_eq!(loc.uri, helper_uri);
    assert_eq!(
        loc.range.start.line, 2,
        "Range must be mapped against helper.slx, not main.slx"
    );

    // 2. Document links: res://hero.png resolves to resources/hero.png; missing.png omitted
    let links = document_links(&ws, &main_snap);
    assert!(
        links.iter().any(|l| l
            .target
            .as_ref()
            .is_some_and(|u| u.as_str().ends_with("resources/hero.png"))),
        "Expected resources/hero.png link, got: {links:?}"
    );
    assert!(
        !links.iter().any(|l| l
            .target
            .as_ref()
            .is_some_and(|u| u.as_str().contains("missing.png"))),
        "Non-existent res://missing.png should not emit broken link"
    );

    // 3. Cross-file prepare_rename & rename_symbol_checked from usage site in main.slx
    let prep =
        prepare_rename(&main_snap, Position::new(1, 6)).expect("Cross-file rename must be allowed");
    let PrepareRenameResponse::Range(prep_range) = prep else {
        panic!("Expected cursor range from prepare_rename");
    };
    assert_eq!(
        prep_range.start.line, 1,
        "prepare_rename must return cursor usage range, not declaration"
    );

    let edit = rename_symbol_checked(
        &ws,
        &main_snap,
        Position::new(1, 6),
        "GameHelper".to_string(),
    )
    .expect("Cross-file rename should succeed");
    let changes = edit.changes.unwrap();
    assert!(
        changes.contains_key(&helper_uri),
        "Rename must update helper.slx"
    );
    assert!(
        changes.contains_key(&main_uri),
        "Rename must update main.slx"
    );

    // 4. CodeLens reference count is deduplicated across open tabs & uses name_span
    let lenses = code_lenses(&ws, &helper_snap);
    let helper_lens = lenses
        .iter()
        .find(|l| {
            l.command
                .as_ref()
                .is_some_and(|c| c.command == "solix.showReferences")
        })
        .unwrap();
    let refs = find_references(&ws, &helper_snap, Position::new(2, 14), false).unwrap_or_default();
    let title = &helper_lens.command.as_ref().unwrap().title;
    let count_num: usize = title.split_whitespace().next().unwrap().parse().unwrap();
    assert_eq!(
        count_num,
        refs.len(),
        "CodeLens count should not multiply by open tab count"
    );

    // 5. Deleting + closing helper.slx removes stale snapshot
    std::fs::remove_file(&helper_path).unwrap();
    ws.did_close(&helper_uri);
    assert!(
        ws.get_snapshot(&helper_uri).is_none(),
        "Deleted closed file must be purged from snapshots"
    );
}

#[test]
fn test_451_interface_type_hierarchy_and_outgoing_calls() {
    let temp_dir = tempfile::tempdir().unwrap();
    let uri = Url::parse("file:///tmp/issue451_hier.slx").unwrap();
    let src = "\
interface IWorker {
    void work();
}
void leaf() {}
void caller() {
    leaf();
}
";
    let ws = WorkspaceManager::new(Some(temp_dir.path().to_path_buf()), None);
    let snap = ws.did_open(uri, 1, src.to_string());

    let iface_hier = prepare_type_hierarchy(&snap, Position::new(0, 11))
        .expect("Expected type hierarchy for interface");
    assert_eq!(iface_hier[0].kind, SymbolKind::INTERFACE);

    let call_items =
        prepare_call_hierarchy(&snap, Position::new(4, 5)).expect("Expected call hierarchy");
    let outgoing = outgoing_calls(&ws, &call_items[0]).expect("Expected outgoing calls");
    assert_eq!(outgoing[0].to.name, "leaf");
    assert_eq!(
        outgoing[0].to.range.start.line, 3,
        "Outgoing call target must point to leaf() declaration, not call site"
    );
}
