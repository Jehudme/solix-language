//! Runtime integration tests verifying Weak-ARC cycle-free doubly-linked structures,
//! overload resolution for `(string)` vs `(BoxedText)` and `: super(...)`.

#![forbid(unsafe_code)]

use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_runtime::{RuntimeContext, RuntimeOptions, Value, VirtualMachine};
use solix_tests::common::compile_and_run;

#[test]
fn test_weak_arc_doubly_linked_nodes_clean_without_cycle_collector() {
    let source_code = r#"
public class ListNode {
    public int32 value;
    public ListNode next;
    public weak ListNode prev;

    public ListNode(int32 initial_value) {
        this.value = initial_value;
        this.next = null;
        this.prev = null;
    }
}

public class DoublyLinkedChain {
    public ListNode head;
    public ListNode tail;

    public DoublyLinkedChain() {
        this.head = null;
        this.tail = null;
    }

    public void push_back(int32 val) {
        ListNode node = new ListNode(val);
        if (this.tail == null) {
            this.head = node;
            this.tail = node;
        } else {
            this.tail.next = node;
            node.prev = this.tail;
            this.tail = node;
        }
    }

    public int32 sum_backward() {
        int32 acc = 0;
        ListNode cursor = this.tail;
        while (cursor != null) {
            acc = acc + cursor.value;
            cursor = cursor.prev;
        }
        return acc;
    }
}

public class Main {
    private static int32 exercise_chain() {
        DoublyLinkedChain chain = new DoublyLinkedChain();
        for (int32 idx = 1; idx <= 20; idx = idx + 1) {
            chain.push_back(idx);
        }
        return chain.sum_backward();
    }

    public static int32 main() {
        int32 total = Main::exercise_chain();
        if (total != 210) {
            return 1;
        }
        return 0;
    }
}
"#;

    let options = CompilationOptions::new().with_source("main.slx", source_code);
    let mut context = CompilationContext::new(options);
    context.execute().expect("Compilation failed");
    let program = context
        .emission_artifacts
        .expect("Emission artifacts must exist")
        .program;
    let entry_symbol = program
        .functions
        .iter()
        .find(|func| func.symbol.ends_with("::main"))
        .map(|func| func.symbol.clone())
        .expect("Main::main entry present");

    let options = RuntimeOptions::new()
        .with_binary(program)
        .with_entry_point(&entry_symbol)
        .with_cycle_collector(false);

    let context = RuntimeContext::new(options).expect("RuntimeContext init failed");
    let mut vm = VirtualMachine::new(context);
    let exit_val = vm.run().expect("VM run failed");
    assert_eq!(exit_val, Value::I32(0));

    vm.verify_clean_memory().expect(
        "Weak back-references must leave zero leaked cycles even with cycle collector disabled",
    );
}

#[test]
fn test_overloaded_string_vs_boxed_null_args_and_super_ctor_runtime() {
    let source_code = r#"
public class BoxedText {
    public string raw_text;
    public BoxedText(string initial) {
        this.raw_text = initial;
    }
    public int32 len() {
        return this.raw_text.length;
    }
}

public class PairMap<KeyType, ValueType> {
    public int32 tag;
    public PairMap(int32 initial_tag) {
        this.tag = initial_tag;
    }
}

public class BaseCustomError {
    public string detail;
    public BaseCustomError() {
        this.detail = "empty";
    }
    public BaseCustomError(string message) {
        this.detail = message;
    }
}

public class DerivedCustomError extends BaseCustomError {
    public DerivedCustomError() : super("default") {}
    public DerivedCustomError(string message) : super(message) {}
}

public class OverloadDispatch {
    public int32 measure(string raw) {
        return this.measure(new BoxedText(raw));
    }
    public int32 measure(BoxedText boxed) {
        return (boxed != null) ? boxed.len() : -1;
    }

    public static int32 route(string verb, string path) {
        return OverloadDispatch::route(new BoxedText(verb), new BoxedText(path), null, null);
    }
    public static int32 route(
        BoxedText verb,
        BoxedText path,
        BoxedText body,
        PairMap<BoxedText, BoxedText> headers
    ) {
        int32 acc = verb.len() + path.len();
        if (body != null) {
            acc = acc + body.len();
        }
        if (headers != null) {
            acc = acc + headers.tag;
        }
        return acc;
    }
}

public class Main {
    public static int32 main() {
        OverloadDispatch dispatcher = new OverloadDispatch();
        int32 m1 = dispatcher.measure("solix");
        int32 m2 = dispatcher.measure(new BoxedText("lang"));
        int32 r1 = OverloadDispatch::route("GET", "/status");
        int32 r2 = OverloadDispatch::route(
            new BoxedText("POST"),
            new BoxedText("/v1"),
            new BoxedText("payload"),
            new PairMap<BoxedText, BoxedText>(5)
        );
        DerivedCustomError derived = new DerivedCustomError("custom-msg");
        if (m1 != 5 || m2 != 4 || r1 != 10 || r2 != 19) {
            return 1;
        }
        if (derived.detail != "custom-msg") {
            return 2;
        }
        return 77;
    }
}
"#;

    let (result, _vm) = compile_and_run(source_code);
    assert_eq!(result, Value::I32(77));
}
