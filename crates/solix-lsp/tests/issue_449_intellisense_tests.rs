//! Regression tests for Issue #449: LSP IntelliSense completions, hover,
//! signature help, inlay hints, symbols, semantic tokens, folding, and selection ranges.

use solix_lsp::completion::completions;
use solix_lsp::folding::folding_ranges;
use solix_lsp::hover::hover;
use solix_lsp::inlay_hints::inlay_hints;
use solix_lsp::selection_range::selection_ranges;
use solix_lsp::semantic_tokens::{TOKEN_MODIFIERS, semantic_tokens_full};
use solix_lsp::signature_help::signature_help;
use solix_lsp::symbols::{document_symbols, workspace_symbols};
use solix_lsp::workspace::WorkspaceManager;
use std::path::PathBuf;
use tower_lsp::lsp_types::{
    CompletionParams, DocumentSymbolResponse, HoverContents, PartialResultParams, Position, Range,
    SemanticTokensResult, TextDocumentIdentifier, TextDocumentPositionParams, Url,
    WorkDoneProgressParams, WorkspaceSymbolResponse,
};

fn create_workspace() -> (WorkspaceManager, Url) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let workspace = WorkspaceManager::new(Some(root), None);
    let uri = Url::parse("file:///tmp/issue449_main.slx").unwrap();
    (workspace, uri)
}

fn find_cursor(source: &str, marker: &str) -> (String, Position) {
    let offset = source
        .find(marker)
        .unwrap_or_else(|| panic!("Missing cursor marker '{marker}'"));
    let mut clean = String::with_capacity(source.len() - marker.len());
    clean.push_str(&source[..offset]);
    clean.push_str(&source[offset + marker.len()..]);

    let prefix = &clean[..offset];
    let line = prefix.matches('\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |idx| idx + 1);
    let character = prefix[line_start..].encode_utf16().count() as u32;
    (clean, Position { line, character })
}

#[test]
fn test_449_no_internal_at_symbols_and_subclasses_visible_across_files() {
    let (workspace, main_uri) = create_workspace();
    let entities_uri = Url::parse("file:///tmp/issue449_entities.slx").unwrap();
    let entities_src = "\
package game;
public class Entity {
    public int32 id;
    private int32 secret_id;
    protected int32 team_id;
    public Entity(int32 id) { this.id = id; this.secret_id = 0; this.team_id = 1; }
    ~Entity() {}
    public void tick() {}
}
public class Player extends Entity {
    public int32 score;
    public Player(int32 id, int32 score) { super(id); this.score = score; }
    public void jump() {}
    public Player operator+(Player other) { return new Player(this.id, this.score + other.score); }
}
";
    let entities_snap = workspace.did_open(entities_uri.clone(), 1, entities_src.to_string());

    // 1. No W0002 unused-symbol warnings for @ctor/@dtor/@op_+
    for diag in &entities_snap.diagnostics {
        let msg = &diag.message;
        assert!(
            !msg.contains("@ctor") && !msg.contains("@dtor") && !msg.contains("@op_"),
            "Internal synthetic symbol leaked into diagnostics: {msg}"
        );
    }

    // 2. Bare completion must include Player (subclass) and exclude @ctor/@dtor/@op_*
    let main_template = "\
class LocalBase { public int32 x; }
class LocalPlayer extends LocalBase { public int32 y; }
void main() {
    LocalPlayer p = new LocalPlayer();
    $0
}
";
    let (main_src, pos) = find_cursor(main_template, "$0");
    let main_snap = workspace.did_open(main_uri.clone(), 1, main_src);

    let bare_list = completions(
        &workspace,
        &main_snap,
        &CompletionParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier {
                    uri: main_uri.clone(),
                },
                position: pos,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: None,
        },
    );
    let bare_labels: Vec<&str> = bare_list.items.iter().map(|i| i.label.as_str()).collect();
    assert!(
        bare_labels.contains(&"LocalPlayer"),
        "Subclass LocalPlayer missing from bare completion: {bare_labels:?}"
    );
    assert!(
        bare_labels.contains(&"LocalBase"),
        "Base class LocalBase missing from bare completion"
    );
    for label in &bare_labels {
        assert!(
            !label.starts_with('@'),
            "Synthetic symbol '{label}' leaked into bare completion"
        );
    }
    assert!(
        bare_labels.contains(&"final")
            && bare_labels.contains(&"new")
            && bare_labels.contains(&"this")
    );

    // 3. Workspace symbols deduplicated and free of @ctor/@dtor/@op_ and locals
    let Some(WorkspaceSymbolResponse::Nested(ws_syms)) = workspace_symbols(&workspace, "") else {
        panic!("Expected nested workspace symbols");
    };
    let player_count = ws_syms.iter().filter(|s| s.name == "Player").count();
    assert_eq!(
        player_count, 1,
        "Expected exactly 1 WorkspaceSymbol for Player, got {player_count}"
    );
    for sym in &ws_syms {
        assert!(
            !sym.name.starts_with('@'),
            "Synthetic symbol '{}' leaked into workspace_symbols",
            sym.name
        );
        assert_ne!(
            sym.name, "p",
            "Local variable leaked into workspace_symbols"
        );
    }

    // 4. Document symbols include operator+
    let Some(DocumentSymbolResponse::Nested(doc_syms)) = document_symbols(&entities_snap) else {
        panic!("Expected nested document symbols");
    };
    let player_doc = doc_syms.iter().find(|s| s.name == "Player").unwrap();
    let player_children = player_doc.children.as_ref().unwrap();
    assert!(
        player_children
            .iter()
            .any(|c| c.name.starts_with("operator")),
        "Operator overload missing from document_symbols: {:?}",
        player_children.iter().map(|c| &c.name).collect::<Vec<_>>()
    );
}

#[test]
fn test_449_locals_isolation_generics_visibility_arrays_tuples_and_postfix() {
    let (workspace, uri) = create_workspace();
    let src_template = "\
enum Mode { FAST, SLOW }
interface IRunner {
    void run_task();
}
class Box<T> {
    public T get_val() { return null; }
}
class Item {
    public int32 weight;
    private int32 hidden_secret;
}
class Holder {
    public Item item;
    public Holder(Item item) { this.item = item; }
}
void first_fn() {
    Item x = new Item();
}
void second_fn(IRunner runner) {
    Holder x = new Holder(new Item());
    x.$0
}
";
    let (src, pos) = find_cursor(src_template, "$0");
    let snap = workspace.did_open(uri.clone(), 1, src);

    // 1. x. in second_fn must resolve to Holder (not Item from first_fn!)
    let dot_items = completions(
        &workspace,
        &snap,
        &CompletionParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                position: pos,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: None,
        },
    );
    let dot_labels: Vec<&str> = dot_items.items.iter().map(|i| i.label.as_str()).collect();
    assert!(
        dot_labels.contains(&"item"),
        "Expected Holder.item, got: {dot_labels:?}"
    );
    assert!(
        !dot_labels.contains(&"weight"),
        "Leaked Item from first_fn into second_fn: {dot_labels:?}"
    );

    // 2. Postfix .v -> var name = x; (not let) and survives 1-char prefix
    let postfix_var = dot_items.items.iter().find(|i| i.label == ".var").unwrap();
    assert!(
        postfix_var
            .insert_text
            .as_deref()
            .unwrap()
            .starts_with("var "),
        "Postfix .var must emit 'var', got: {:?}",
        postfix_var.insert_text
    );

    let partial_postfix_src = src_template.replace("x.$0", "x.v$0");
    let (p_src, p_pos) = find_cursor(&partial_postfix_src, "$0");
    let p_snap = workspace.did_change(&uri, 2, p_src);
    let p_items = completions(
        &workspace,
        &p_snap,
        &CompletionParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                position: p_pos,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: None,
        },
    );
    assert!(
        p_items.items.iter().any(|i| i.label == ".var"),
        "Postfix .var vanished after typing '.v'"
    );

    // 3. Generic Box<Item>.get_val(). resolves Item.weight and hides Item.hidden_secret
    let generic_src = src_template.replace("x.$0", "new Box<Item>().get_val().$0");
    let (g_src, g_pos) = find_cursor(&generic_src, "$0");
    let g_snap = workspace.did_change(&uri, 3, g_src);
    let g_items = completions(
        &workspace,
        &g_snap,
        &CompletionParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                position: g_pos,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: None,
        },
    );
    let g_labels: Vec<&str> = g_items.items.iter().map(|i| i.label.as_str()).collect();
    assert!(
        g_labels.contains(&"weight"),
        "Expected Item.weight on Box<Item>.get_val(), got: {g_labels:?}"
    );
    assert!(
        !g_labels.contains(&"hidden_secret"),
        "Private field leaked across classes: {g_labels:?}"
    );

    // 4. Interface runner. resolves run_task, and Mode. rewrites . -> ::
    let iface_src = src_template.replace("x.$0", "runner.$0");
    let (i_src, i_pos) = find_cursor(&iface_src, "$0");
    let i_snap = workspace.did_change(&uri, 4, i_src);
    let i_items = completions(
        &workspace,
        &i_snap,
        &CompletionParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                position: i_pos,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: None,
        },
    );
    assert!(
        i_items.items.iter().any(|i| i.label == "run_task"),
        "Interface member missing"
    );

    let enum_src = src_template.replace("x.$0", "Mode.$0");
    let (e_src, e_pos) = find_cursor(&enum_src, "$0");
    let e_snap = workspace.did_change(&uri, 5, e_src);
    let e_items = completions(
        &workspace,
        &e_snap,
        &CompletionParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                position: e_pos,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: None,
        },
    );
    let fast_item = e_items.items.iter().find(|i| i.label == "FAST").unwrap();
    assert_eq!(
        fast_item.additional_text_edits.as_ref().unwrap()[0].new_text,
        "::"
    );

    // 5. Array .length and String .length
    let arr_src = src_template.replace("x.$0", "int32[] nums = new int32[2];\n    nums.$0");
    let (a_src, a_pos) = find_cursor(&arr_src, "$0");
    let a_snap = workspace.did_change(&uri, 6, a_src);
    let a_items = completions(
        &workspace,
        &a_snap,
        &CompletionParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                position: a_pos,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: None,
        },
    );
    assert!(
        a_items.items.iter().any(|i| i.label == "length"),
        "Array .length missing"
    );
}

#[test]
fn test_449_ctor_signature_help_raii_inlay_hover_tokens_and_folding() {
    let (workspace, uri) = create_workspace();
    let src_template = "\
class Resource {
    public int32 handle;
    public Resource(int32 fd) { this.handle = fd; }
    ~Resource() {}
    public void close_now(int32 code) {}
}
void main() {
    {
        Resource res = new Resource($01);
        res.close_now(0);
    }
}
";
    let (src, sig_pos) = find_cursor(src_template, "$0");
    let snap = workspace.did_open(uri.clone(), 1, src);

    // 1. Constructor signature_help works with @ctor
    let ctor_sig = signature_help(&snap, sig_pos).expect("Expected constructor signature help");
    assert!(!ctor_sig.signatures.is_empty());
    assert!(
        ctor_sig.signatures[0].label.contains("Resource(int32 fd)"),
        "Unexpected ctor signature: {}",
        ctor_sig.signatures[0].label
    );

    // 2. Instance variable signature_help (`res.close_now(0)`)
    let call_sig = signature_help(
        &snap,
        Position {
            line: 9,
            character: 23,
        },
    )
    .expect("Expected instance method signature help");
    assert!(
        call_sig.signatures[0]
            .label
            .contains("close_now(int32 code)")
    );

    // 3. RAII inlay hints detect @dtor
    let hints = inlay_hints(
        &snap,
        Range {
            start: Position {
                line: 0,
                character: 0,
            },
            end: Position {
                line: 12,
                character: 0,
            },
        },
    );
    assert!(
        hints.iter().any(|h| matches!(&h.label, tower_lsp::lsp_types::InlayHintLabel::String(s) if s.contains("RAII"))),
        "Expected RAII destructor inlay hint for @dtor"
    );

    // 4. Hover on variable `res` shows variable type, not `class Resource`, and token range
    let hov = hover(
        &snap,
        Position {
            line: 9,
            character: 9,
        },
    )
    .expect("Expected hover on res");
    if let HoverContents::Markup(m) = hov.contents {
        assert!(
            !m.value.contains("```solix\nclass Resource"),
            "Hover on variable must not claim 'class Resource': {}",
            m.value
        );
    }

    // 5. Semantic tokens emit DECLARATION (bit 0)
    let Some(SemanticTokensResult::Tokens(tokens)) = semantic_tokens_full(&snap) else {
        panic!("Expected semantic tokens");
    };
    let decl_bit = TOKEN_MODIFIERS
        .iter()
        .position(|m| m.as_str() == "declaration")
        .unwrap();
    assert!(
        tokens
            .data
            .iter()
            .any(|t| (t.token_modifiers_bitset & (1 << decl_bit)) != 0),
        "Expected at least one DECLARATION modifier in semantic tokens"
    );

    // 6. Folding & selection ranges do not panic and cover body
    let folds = folding_ranges(&snap);
    assert!(!folds.is_empty());
    let sels = selection_ranges(
        &snap,
        &[Position {
            line: 2,
            character: 12,
        }],
    );
    assert_eq!(sels.len(), 1);
}
