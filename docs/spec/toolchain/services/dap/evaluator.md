# Interactive Debug Expression Evaluator

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-dap/src/evaluator.rs`](../../../../../crates/solix-dap/src/evaluator.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

[`evaluator.rs`](../../../../../crates/solix-dap/src/evaluator.rs) provides a lightweight, side-effect-free expression evaluator (`evaluate_expression_in_frame`) used across three interactive debugging surfaces: DAP `Command::Evaluate` requests (Watch expressions, Debug Console, and Hover tooltips), conditional breakpoint guards, and logpoint message interpolation. Rather than invoking the full Solix compiler pipeline or mutating VM state, it parses and evaluates expressions directly against a paused `VirtualMachine` and target `frame_index`.

The evaluator supports boolean, `null`, `i32`, `i64` (including `L`/`l`-suffixed integers), and `f64` literals, short-circuiting logical operators (`||`, `&&`), relational comparisons, wrapping integer and floating-point arithmetic, unary negation (`!`, `-`), chained field access (`.`), array indexing (`[...]`), raw register lookups (`r0`, `r1`, ...), local variable lookups, and `static_<index>` global slots. Numeric operands are automatically widened along `I32 -> I64 -> F64` during comparisons and arithmetic.

Alongside `evaluate_expression_in_frame`, `evaluator.rs` exports two helper functions consumed by `DapController` ([breakpoints.md](breakpoints.md)): `check_hit_condition` for evaluating breakpoint hit-count predicates, and `interpolate_log_template` for rendering `{expression}` placeholders in non-pausing logpoints.

> [!NOTE]
> Because `evaluate_expression_in_frame` operates purely by inspecting `VirtualMachine` registers, locals, statics, and heap headers, it cannot call Solix methods or trigger side effects during breakpoint evaluation or hover inspection.

## Expression Grammar, Precedence & Type Coercion

`evaluate_expression_in_frame` first strips matching balanced outer parentheses via `strip_enclosing_parentheses` and trims whitespace, returning `"Empty expression"` if nothing remains. It then checks literals (`true`, `false`, `null`, `i32`, `i64`, `L`/`l`-suffixed `i64`, and `f64`) before scanning for operators at parenthesis depth zero using `find_operator_at_zero_depth`.

Operators are resolved from lowest to highest precedence:
1. **Logical Disjunction (`||`)** — Scanned left-to-right at depth zero with short-circuiting; requires `Value::Bool` operands.
2. **Logical Conjunction (`&&`)** — Scanned left-to-right at depth zero with short-circuiting; requires `Value::Bool` operands.
3. **Binary Comparisons (`==`, `!=`, `<=`, `>=`, `<`, `>`)** — Evaluated before unary `!` and `-` so expressions such as `!flag == false` or `count > -1` parse cleanly. Supports widening between `I32`, `I64`, and `F64`, `Bool` equality, `Ref` address equality, and `Null` vs `Ref(0)` checks.
4. **Additive & Multiplicative Arithmetic (`+`, `-`, then `*`, `/`, `%`)** — Scanned right-to-left for left-associativity (skipping leading unary `-`). Integer operations use `wrapping_add`, `wrapping_sub`, `wrapping_mul`, `wrapping_div`, and `wrapping_rem`, returning explicit errors on division or modulo by zero and widening `I32 -> I64 -> F64` across mixed numeric types.
5. **Unary Operators (`!`, `-`)** — Prefix `!` negates `Value::Bool`, while prefix `-` negates `Value::I32`, `Value::I64`, or `Value::F64`.
6. **Member Access (`.`) & Array Indexing (`[...]`)** — Dot access scans right-to-left at depth zero for chaining (such as `player.position.coord`), evaluating the receiver to `Value::Ref(heap_address)` and searching `virtual_machine.inspect_object_fields(heap_address)`. Bracket indexing uses `find_matching_open_bracket`, requires a non-negative `I32` or `I64` index, and bounds-checks against `virtual_machine.inspect_array_elements(array_heap_address)`.
7. **Symbol Lookup** — Resolves `r<number>` against `target_frame.register_base + register_number` in `register_stack`, then searches `virtual_machine.inspect_frame_locals(frame_index)`, and finally checks `static_<index>` in `virtual_machine.static_slots`.

## Hit-Count Conditions & Logpoint Interpolation

`check_hit_condition(hit_count, condition_text)` evaluates breakpoint hit-count expressions against the monotonically increasing `current_hit_count`. An empty string returns `true`; a bare unsigned integer `count` is treated as `hit_count >= count`; and explicit prefixes `>=`, `<=`, `==`, `>`, and `<` compare `hit_count` against the parsed `u64` threshold. It also supports modulo expressions of the form `% divisor == target` (requiring `divisor > 0`), returning `false` for unrecognized syntax.

`interpolate_log_template(template_string, virtual_machine, frame_index)` scans logpoint templates for `{...}` spans. Each enclosed expression is passed to `evaluate_expression_in_frame`; successful results are formatted with `{evaluated_value:?}`, while evaluation errors are embedded inline as `<error: ...>` so logpoints never abort program execution. Unclosed `{` braces are emitted literally.

## DAP `Evaluate` Integration

When `Command::Evaluate` arrives in [`server.rs`](../../../../../crates/solix-dap/src/server.rs), the server evaluates `evaluate_arguments.expression` against `evaluate_arguments.frame_id.unwrap_or(0) as usize`. On error, it replies with `request.error(&error_string)`. On success, if the resulting `Value` is a non-null `Value::Ref(object_address)`, the server inspects `vm_ref.heap.read_header(object_address)` and allocates a child `VariableScopeType::ArrayElements` or `VariableScopeType::ObjectFields` handle in `reference_manager` ([state.md](state.md)), returning the formatted value string via `format_runtime_value_with_vm`, its `type_name()`, and the `variables_reference` handle for expandable Watch/Hover trees.

---

## References

### Uses / Redirects To
- [DAP Index](README.md) — Parent category overview of the `solix-dap` subsystem.
- [Threads, Stack Frames, Scopes & Variables](state.md) — Provides `VariableReferenceManager` child handles and `format_runtime_value_with_vm` for `Evaluate` responses.
- [Virtual Machine](../../../runtime/embedding/virtual_machine.md) — Exposes `inspect_frame_locals`, `inspect_object_fields`, `inspect_array_elements`, `register_stack`, and `static_slots`.

### Used By / Referenced From
- [DAP Index](README.md) — Indexes `evaluator.md` as the interactive expression evaluator specification.
- [DAP Server & Message Transport](protocol.md) — Dispatches `Command::Evaluate` to `evaluate_expression_in_frame`.
- [Source Breakpoint Resolution & Execution Control](breakpoints.md) — Calls `evaluate_expression_in_frame`, `check_hit_condition`, and `interpolate_log_template` inside `DapController::before_instruction`.
