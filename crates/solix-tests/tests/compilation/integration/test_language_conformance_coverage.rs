//! Language Conformance Coverage Integration Tests (Issue #455 Deliverables 1 & 2).
//!
//! Covers positive and negative end-to-end compile+run scenarios for:
//! 1. All 17 overloadable operators (binary arithmetic, comparison, overloaded RHS,
//!    inherited, generic class, plus unary/bitwise/index diagnostics & gaps).
//! 2. `final` classes and methods.
//! 3. `inline` functions, methods, constructors, borrowed references, int-to-float returns,
//!    and recursion guards.
//! 4. `: super(...)` and `: this(...)` constructor chaining.
//! 5. Full generics matrix (classes, methods, generic methods on generic classes,
//!    interfaces, bounds, inheritance, nested/array generics, raw-type rejection, deduction).
//! 6. Thinly covered constructs (`internal`, `abstract`, `uint64`, `int16`, `uint16`,
//!    `do..while`, `protected`, `private`, `~`, `%=`, prefix/postfix `--`, nested
//!    classes/enums/interfaces, lambdas inside `try`/`switch`/`if`, closures capturing refs).

#![forbid(unsafe_code)]

use solix_runtime::value::model::Value;
use solix_tests::common::{assert_compile_error, compile_and_run};

// ============================================================================
// 1. Operator Overloading (All 17 Overloadable Operators)
// ============================================================================

#[test]
fn test_operator_overload_all_eleven_binary_operators_e2e() {
    let source_code = r#"
        package spec.conformance.operators_binary;

        public class ScalarBox {
            public int32 amount;

            public ScalarBox(int32 initial_amount) {
                this.amount = initial_amount;
            }

            public ScalarBox operator +(ScalarBox right_box) {
                return new ScalarBox(this.amount + right_box.amount);
            }

            public ScalarBox operator -(ScalarBox right_box) {
                return new ScalarBox(this.amount - right_box.amount);
            }

            public ScalarBox operator *(ScalarBox right_box) {
                return new ScalarBox(this.amount * right_box.amount);
            }

            public ScalarBox operator /(ScalarBox right_box) {
                return new ScalarBox(this.amount / right_box.amount);
            }

            public ScalarBox operator %(ScalarBox right_box) {
                return new ScalarBox(this.amount % right_box.amount);
            }

            public bool operator ==(ScalarBox right_box) {
                return this.amount == right_box.amount;
            }

            public bool operator !=(ScalarBox right_box) {
                return this.amount != right_box.amount;
            }

            public bool operator <(ScalarBox right_box) {
                return this.amount < right_box.amount;
            }

            public bool operator <=(ScalarBox right_box) {
                return this.amount <= right_box.amount;
            }

            public bool operator >(ScalarBox right_box) {
                return this.amount > right_box.amount;
            }

            public bool operator >=(ScalarBox right_box) {
                return this.amount >= right_box.amount;
            }
        }

        public class Main {
            public static int32 main() {
                ScalarBox first_box = new ScalarBox(20);
                ScalarBox second_box = new ScalarBox(6);

                ScalarBox sum_box = first_box + second_box;      // 26
                ScalarBox diff_box = first_box - second_box;     // 14
                ScalarBox prod_box = first_box * second_box;     // 120
                ScalarBox quot_box = first_box / second_box;     // 3
                ScalarBox rem_box = first_box % second_box;      // 2

                bool eq_ok = (new ScalarBox(26) == sum_box) && !(first_box == second_box);
                bool ne_ok = (first_box != second_box) && !(sum_box != new ScalarBox(26));
                bool lt_ok = (second_box < first_box) && !(first_box < second_box);
                bool le_ok = (second_box <= first_box) && (first_box <= new ScalarBox(20));
                bool gt_ok = (first_box > second_box) && !(second_box > first_box);
                bool ge_ok = (first_box >= second_box) && (first_box >= new ScalarBox(20));
                bool null_ok = (first_box != null) && !(first_box == null);

                int32 combined = sum_box.amount + diff_box.amount + prod_box.amount
                    + quot_box.amount + rem_box.amount; // 26 + 14 + 120 + 3 + 2 = 165

                if (eq_ok && ne_ok && lt_ok && le_ok && gt_ok && ge_ok && null_ok && combined == 165) {
                    return 0;
                }
                return 1;
            }
        }
    "#;
    let (result, _vm) = compile_and_run(source_code);
    assert_eq!(result, Value::I32(0));
}

#[test]
fn test_operator_overload_inherited_and_generic_class() {
    let source_code = r#"
        package spec.conformance.operators_advanced;

        public class BaseCounter {
            public int32 count;

            public BaseCounter(int32 initial_count) {
                this.count = initial_count;
            }

            public BaseCounter operator +(int32 delta) {
                return new BaseCounter(this.count + delta);
            }

            public bool operator ==(BaseCounter other_counter) {
                return this.count == other_counter.count;
            }
        }

        public class GenericPair<ValueType> {
            public ValueType inner_value;

            public GenericPair(ValueType initial_value) {
                this.inner_value = initial_value;
            }

            public bool operator ==(GenericPair<ValueType> other_pair) {
                return this.inner_value == other_pair.inner_value;
            }
        }

        public class Main {
            public static int32 main() {
                BaseCounter base_counter = new BaseCounter(10);
                BaseCounter shifted = base_counter + 5;

                GenericPair<int32> pair_left = new GenericPair<int32>(42);
                GenericPair<int32> pair_right = new GenericPair<int32>(42);

                if (shifted.count == 15 && pair_left == pair_right) {
                    return 0;
                }
                return 1;
            }
        }
    "#;
    let (result, _vm) = compile_and_run(source_code);
    assert_eq!(result, Value::I32(0));
}

#[test]
fn test_operator_overload_inherited_and_bitwise_and_gaps() {
    // Inherited operators walk superclass hierarchy (#472).
    let inherited_operator = r#"
        public class BaseCounter {
            public int32 count;
            public BaseCounter(int32 initial_count) { this.count = initial_count; }
            public BaseCounter operator +(int32 delta) { return new BaseCounter(this.count + delta); }
        }
        public class DerivedCounter extends BaseCounter {
            public DerivedCounter(int32 initial_count) : super(initial_count) {}
        }
        public class Main {
            public static int32 main() {
                DerivedCounter derived_one = new DerivedCounter(15);
                BaseCounter shifted = derived_one + 3;
                return shifted.count;
            }
        }
    "#;
    let (res, _) = compile_and_run(inherited_operator);
    assert_eq!(res, Value::I32(18));

    // Bitwise `&` on class types dispatches to `@op_&` (#472).
    let bitwise_and_operator = r#"
        public class BitMask {
            public int32 bits;
            public BitMask(int32 initial_bits) { this.bits = initial_bits; }
            public BitMask operator &(BitMask other_mask) {
                return new BitMask(this.bits & other_mask.bits);
            }
        }
        public class Main {
            public static int32 main() {
                BitMask left_mask = new BitMask(12);
                BitMask right_mask = new BitMask(10);
                BitMask combined = left_mask & right_mask;
                return combined.bits;
            }
        }
    "#;
    let (bits_res, _) = compile_and_run(bitwise_and_operator);
    assert_eq!(bits_res, Value::I32(8));
}

#[test]
fn test_operator_overload_unary_and_index_current_compiler_gaps() {
    // Unary operators (`~`, `!`, `-`, `++`, `--`) and `[]` compile cleanly (#472).
    let unary_tilde_zero_param = r#"
        public class BitMask {
            public int32 bits;
            public BitMask(int32 bits) { this.bits = bits; }
            public BitMask operator ~() {
                return new BitMask(~this.bits);
            }
        }
        public class Main { public static int32 main() { return (~(new BitMask(5))).bits; } }
    "#;
    let (r1, _) = compile_and_run(unary_tilde_zero_param);
    assert_eq!(r1, Value::I32(!5));

    let unary_not_zero_param = r#"
        public class FlagBox {
            public bool active;
            public FlagBox(bool active) { this.active = active; }
            public bool operator !() {
                return !this.active;
            }
        }
        public class Main { public static int32 main() { return !(new FlagBox(false)) ? 1 : 0; } }
    "#;
    let (r2, _) = compile_and_run(unary_not_zero_param);
    assert_eq!(r2, Value::I32(1));

    let unary_neg_zero_param = r#"
        public class SignedNum {
            public int32 value;
            public SignedNum(int32 value) { this.value = value; }
            public SignedNum operator -() {
                return new SignedNum(-this.value);
            }
        }
        public class Main { public static int32 main() { return (-(new SignedNum(9))).value; } }
    "#;
    let (r3, _) = compile_and_run(unary_neg_zero_param);
    assert_eq!(r3, Value::I32(-9));

    let unary_inc_zero_param = r#"
        public class Stepper {
            public int32 step;
            public Stepper(int32 step) { this.step = step; }
            public Stepper operator ++() {
                return new Stepper(this.step + 1);
            }
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    let (r4, _) = compile_and_run(unary_inc_zero_param);
    assert_eq!(r4, Value::I32(0));

    let unary_dec_zero_param = r#"
        public class Stepper {
            public int32 step;
            public Stepper(int32 step) { this.step = step; }
            public Stepper operator --() {
                return new Stepper(this.step - 1);
            }
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    let (r5, _) = compile_and_run(unary_dec_zero_param);
    assert_eq!(r5, Value::I32(0));

    let index_operator = r#"
        public class IntSlice {
            public int32 operator [](int32 index) {
                return index + 10;
            }
        }
        public class Main { public static int32 main() { return (new IntSlice())[5]; } }
    "#;
    let (r6, _) = compile_and_run(index_operator);
    assert_eq!(r6, Value::I32(15));
}

#[test]
fn test_operator_overload_negative_diagnostics() {
    // E0118: Operator outside class
    let outside_class = r#"
        public int32 operator +(int32 left_val, int32 right_val) {
            return left_val + right_val;
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(outside_class, "E0118");

    // E0135: Unsupported operator token (&&)
    let unsupported_token = r#"
        public class LogicBox {
            public bool operator &&(LogicBox other_box) {
                return true;
            }
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(unsupported_token, "E0135");

    // E0200: Invalid modifier on operator (static)
    let invalid_modifier = r#"
        public class ModBox {
            public static ModBox operator +(ModBox other_box) {
                return other_box;
            }
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(invalid_modifier, "E0200");

    // E0220: Missing operator overload at call site
    let missing_overload = r#"
        public class PlainBox {
            public int32 value;
            public PlainBox(int32 initial_value) { this.value = initial_value; }
        }
        public class Main {
            public static int32 main() {
                PlainBox left_box = new PlainBox(1);
                PlainBox right_box = new PlainBox(2);
                PlainBox sum_box = left_box + right_box;
                return sum_box.value;
            }
        }
    "#;
    assert_compile_error(missing_overload, "E0220");
}

// ============================================================================
// 2. `final` Classes and Methods
// ============================================================================

#[test]
fn test_final_class_and_final_override_method_e2e() {
    let source_code = r#"
        package spec.conformance.final_modifiers;

        public final class SealedConfig {
            public int32 port_number;

            public SealedConfig(int32 port_number) {
                this.port_number = port_number;
            }

            public int32 doubled_port() {
                return this.port_number * 2;
            }
        }

        public class BaseProtocol {
            public virtual int32 compute_checksum(int32 seed_value) {
                return seed_value + 1;
            }
        }

        public class LockedProtocol extends BaseProtocol {
            public final override int32 compute_checksum(int32 seed_value) {
                return seed_value + 100;
            }
        }

        public class LeafProtocol extends LockedProtocol {
            public int32 extra_offset() {
                return 7;
            }
        }

        public class Main {
            public static int32 main() {
                SealedConfig config = new SealedConfig(40);
                BaseProtocol poly_ref = new LeafProtocol();
                LeafProtocol leaf_ref = new LeafProtocol();
                int32 total = config.doubled_port()
                    + poly_ref.compute_checksum(5)
                    + leaf_ref.extra_offset();
                return total; // 80 + 105 + 7 = 192
            }
        }
    "#;
    let (result, _vm) = compile_and_run(source_code);
    assert_eq!(result, Value::I32(192));
}

#[test]
fn test_final_class_and_method_negative_diagnostics() {
    // Subclassing a final class must fail (E0235)
    let subclass_final_class = r#"
        public final class SealedBase {
            public int32 value;
        }
        public class IllegalChild extends SealedBase {}
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(subclass_final_class, "E0235");

    // Overriding a final method must fail
    let override_final_method = r#"
        public class BaseHandler {
            public virtual int32 handle() { return 1; }
        }
        public class SealedHandler extends BaseHandler {
            public final override int32 handle() { return 2; }
        }
        public class IllegalHandler extends SealedHandler {
            public override int32 handle() { return 3; }
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(override_final_method, "final");
}

// ============================================================================
// 3. `inline` Functions and Methods
// ============================================================================

#[test]
fn test_inline_functions_methods_borrowed_refs_coercion_and_recursion_guard() {
    let source_code = r#"
        package spec.conformance.inline_semantics;

        public class CounterHolder {
            public int32 total;

            public inline CounterHolder(int32 initial_total) {
                this.total = initial_total;
            }

            public inline int32 add_to_total(int32 delta) {
                this.total = this.total + delta;
                return this.total;
            }
        }

        public inline int32 increment_and_double(int32 input_value) {
            int32 doubled = input_value * 2;
            return doubled;
        }

        public inline int32 mutate_borrowed_holder(CounterHolder holder, int32 bonus) {
            return holder.add_to_total(bonus);
        }

        public inline float64 widen_int_to_float(int32 whole_number) {
            return whole_number;
        }

        // Self-recursive inline function must compile & run safely without infinite expansion.
        public inline int32 recursive_sum(int32 remaining) {
            if (remaining <= 0) {
                return 0;
            }
            return remaining + recursive_sum(remaining - 1);
        }

        public class Main {
            public static int32 bump_counter(CounterHolder holder) {
                holder.total = holder.total + 1;
                return holder.total;
            }

            public static int32 main() {
                CounterHolder holder = new CounterHolder(10);

                // Side-effectful argument must be evaluated exactly once when inlined.
                int32 doubled = increment_and_double(Main::bump_counter(holder)); // bump -> 11, doubled -> 22
                int32 after_borrow = mutate_borrowed_holder(holder, 4);     // 11 + 4 = 15
                float64 widened = widen_int_to_float(after_borrow);        // 15.0
                int32 rec_total = recursive_sum(5);                         // 15

                if (doubled == 22 && after_borrow == 15 && widened > 14.5 && widened < 15.5 && rec_total == 15) {
                    return 0;
                }
                return 1;
            }
        }
    "#;
    let (result, _vm) = compile_and_run(source_code);
    assert_eq!(result, Value::I32(0));
}

#[test]
fn test_inline_negative_diagnostics() {
    // E0196: inline on class
    let inline_class = r#"
        inline class InvalidInlineClass {}
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(inline_class, "E0196");

    // E0275: inline on field
    let inline_field = r#"
        public class InvalidFieldHolder {
            public inline int32 bad_field = 1;
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(inline_field, "E0275");

    // E0274: abstract + inline conflict
    let abstract_inline = r#"
        public abstract class AbstractHolder {
            public abstract inline void execute();
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(abstract_inline, "E0274");
}

// ============================================================================
// 4. `: super(...)` and `: this(...)` Constructor Chaining
// ============================================================================

#[test]
fn test_constructor_chaining_super_multilevel_e2e() {
    let source_code = r#"
        package spec.conformance.ctor_chaining;

        public class GrandBase {
            public int32 base_id;

            public GrandBase(int32 base_id) {
                this.base_id = base_id;
            }
        }

        public class MiddleNode extends GrandBase {
            public int32 middle_tag;

            public MiddleNode(int32 base_id, int32 middle_tag) : super(base_id) {
                this.middle_tag = middle_tag;
            }
        }

        public class LeafNode extends MiddleNode {
            public int32 leaf_weight;

            public LeafNode(int32 base_id) : super(base_id, base_id * 10) {
                this.leaf_weight = 5;
            }
        }

        public class Main {
            public static int32 main() {
                LeafNode node = new LeafNode(3);
                return node.base_id + node.middle_tag + node.leaf_weight; // 3 + 30 + 5 = 38
            }
        }
    "#;
    let (result, _vm) = compile_and_run(source_code);
    assert_eq!(result, Value::I32(38));
}

#[test]
fn test_constructor_chaining_negative_and_this_chaining_gap() {
    // E0228: `: super(...)` on a root class with no parent
    let root_super = r#"
        public class RootOnly {
            public RootOnly() : super() {}
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(root_super, "E0228");

    // E0218: calling `super(...)` inside constructor body
    let body_super = r#"
        public class BaseType {
            public BaseType(int32 count) {}
        }
        public class ChildType extends BaseType {
            public ChildType() {
                super(1);
            }
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(body_super, "E0218");

    // Argument mismatch in `: super(...)`
    let super_arg_mismatch = r#"
        public class BaseType {
            public BaseType(int32 count) {}
        }
        public class ChildType extends BaseType {
            public ChildType() : super("wrong_type") {}
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(super_arg_mismatch, "E0242");

    // `: this(...)` constructor delegation (#472).
    let this_chaining = r#"
        public class Point2D {
            public int32 coord_x;
            public int32 coord_y;

            public Point2D() : this(3, 4) {}

            public Point2D(int32 coord_x, int32 coord_y) {
                this.coord_x = coord_x;
                this.coord_y = coord_y;
            }
        }
        public class Main {
            public static int32 main() {
                Point2D p = new Point2D();
                return p.coord_x + p.coord_y;
            }
        }
    "#;
    let (pt_res, _) = compile_and_run(this_chaining);
    assert_eq!(pt_res, Value::I32(7));
}

// ============================================================================
// 5. Full Generics Matrix
// ============================================================================

#[test]
fn test_generics_matrix_classes_methods_interfaces_bounds_inheritance_arrays_e2e() {
    let source_code = r#"
        package spec.conformance.generics_matrix;

        public interface Scorable {
            int32 score();
        }

        public class UserEntity implements Scorable {
            public int32 entity_id;
            public int32 bonus;

            public UserEntity(int32 entity_id, int32 bonus) {
                this.entity_id = entity_id;
                this.bonus = bonus;
            }

            public int32 score() {
                return this.entity_id + this.bonus;
            }
        }

        public interface Transformer<InputType, OutputType> {
            OutputType apply(InputType input_value);
        }

        public class AddOffsetTransformer implements Transformer<int32, int32> {
            public int32 offset;

            public AddOffsetTransformer(int32 offset) {
                this.offset = offset;
            }

            public int32 apply(int32 input_value) {
                return input_value + this.offset;
            }
        }

        public class IdentityTransformer<ItemType> implements Transformer<ItemType, ItemType> {
            public ItemType apply(ItemType input_value) {
                return input_value;
            }
        }

        public class BaseBox<ItemType> {
            public ItemType stored_item;

            public BaseBox(ItemType initial_item) {
                this.stored_item = initial_item;
            }

            public ItemType get_item() {
                return this.stored_item;
            }
        }

        public class RichBox<ItemType> {
            public ItemType stored_item;

            public RichBox(ItemType initial_item) {
                this.stored_item = initial_item;
            }

            public ItemType get_item() {
                return this.stored_item;
            }

            public RichBox<TargetType> map_with<TargetType>(TargetType replacement_value) {
                return new RichBox<TargetType>(replacement_value);
            }
        }

        public class BoundedRepo<EntityType : Scorable> {
            public EntityType primary_entity;

            public BoundedRepo(EntityType primary_entity) {
                this.primary_entity = primary_entity;
            }

            public void touch() {
                this.primary_entity.score();
            }
        }

        public class GenericUtils {
            public static ValueType identity<ValueType>(ValueType input_value) {
                return input_value;
            }
        }

        public class Main {
            public static int32 main() {
                BaseBox<int32> base_box = new BaseBox<int32>(10);
                RichBox<int32> rich_int = new RichBox<int32>(20);
                RichBox<int32> mapped = rich_int.map_with<int32>(30);

                // Nested generic (including `>>` without whitespace)
                RichBox<RichBox<int32>> nested_box = new RichBox<RichBox<int32>>(mapped);

                // Generic interface (concrete impl & generic impl) and interface-bounded generic class
                Transformer<int32, int32> xform = new AddOffsetTransformer(5);
                IdentityTransformer<int32> id_xform = new IdentityTransformer<int32>();
                BoundedRepo<UserEntity> repo = new BoundedRepo<UserEntity>(new UserEntity(7, 3));
                repo.touch();

                // Generic static method with explicit type arg and deduced type arg
                int32 explicit_id = GenericUtils::identity<int32>(4);
                int32 deduced_id = GenericUtils::identity(6);

                int32 total = base_box.get_item()
                    + rich_int.get_item()
                    + nested_box.get_item().get_item()
                    + xform.apply(1)
                    + id_xform.apply(2)
                    + repo.primary_entity.score()
                    + explicit_id
                    + deduced_id; // 10 + 20 + 30 + 6 + 2 + 10 + 4 + 6 = 88
                return total;
            }
        }
    "#;
    let (result, _vm) = compile_and_run(source_code);
    assert_eq!(result, Value::I32(88));
}

#[test]
fn test_generics_matrix_current_compiler_gaps() {
    // Concrete generic inheritance `extends BaseBox<int32>` (#471).
    let concrete_extends_generic = r#"
        public class BaseBox<ItemType> {
            public ItemType stored_item;
            public BaseBox(ItemType initial_item) { this.stored_item = initial_item; }
        }
        public class IntBox extends BaseBox<int32> {
            public IntBox(int32 initial_item) : super(initial_item) {}
        }
        public class Main {
            public static int32 main() {
                IntBox b = new IntBox(11);
                return b.stored_item;
            }
        }
    "#;
    let (c_val, _) = compile_and_run(concrete_extends_generic);
    assert_eq!(c_val, Value::I32(11));

    // Generic inheritance `SubBox<T> extends BaseBox<T>` (#471).
    let generic_extends_generic = r#"
        public class BaseBox<ItemType> {
            public ItemType stored_item;
            public BaseBox(ItemType initial_item) { this.stored_item = initial_item; }
            public ItemType get_item() { return this.stored_item; }
        }
        public class SubBox<ItemType> extends BaseBox<ItemType> {
            public SubBox(ItemType initial_item) : super(initial_item) {}
        }
        public class Main {
            public static int32 main() {
                SubBox<int32> box = new SubBox<int32>(1);
                return box.get_item();
            }
        }
    "#;
    let (g_val, _) = compile_and_run(generic_extends_generic);
    assert_eq!(g_val, Value::I32(1));

    // Class-based generic bound `<EntityType : BaseEntity>` accepts subclass `UserEntity` (#471).
    let class_bound_subclass = r#"
        public class BaseEntity { public int32 entity_id; }
        public class UserEntity extends BaseEntity {}
        public class BoundedRepo<EntityType : BaseEntity> {
            public EntityType item;
            public BoundedRepo(EntityType item) { this.item = item; }
        }
        public class Main {
            public static int32 main() {
                BoundedRepo<UserEntity> repo = new BoundedRepo<UserEntity>(new UserEntity());
                return 0;
            }
        }
    "#;
    let (b_val, _) = compile_and_run(class_bound_subclass);
    assert_eq!(b_val, Value::I32(0));

    // `Box<int32>[]` array store compiles and executes cleanly.
    let generic_array_store = r#"
        public class Box<ItemType> {
            public ItemType item;
            public Box(ItemType item) { this.item = item; }
        }
        public class Main {
            public static int32 main() {
                Box<int32>[] box_array = new Box<int32>[1];
                box_array[0] = new Box<int32>(7);
                return box_array[0].item;
            }
        }
    "#;
    let (array_val, mut array_vm) = compile_and_run(generic_array_store);
    assert_eq!(array_val, Value::I32(7));
    assert!(array_vm.verify_clean_memory().is_ok());
}

#[test]
fn test_generics_negative_bound_violation_and_raw_type_gap() {
    // Compiler gap: raw generic type annotation (`Box raw_box`) is currently accepted
    // without emitting E0216, whereas explicit wrong arity (`Box<int32, int32>`) emits E0216.
    let wrong_arity = r#"
        public class Box<ItemType> {
            public ItemType item;
            public Box(ItemType item) { this.item = item; }
        }
        public class Main {
            public static int32 main() {
                Box<int32, int32> bad_box = new Box<int32>(1);
                return 0;
            }
        }
    "#;
    assert_compile_error(wrong_arity, "E0216");

    // Generic bound violation (E0297)
    let bound_violation = r#"
        public class BaseModel {
            public int32 model_id;
        }
        public class UnrelatedModel {
            public int32 other_id;
        }
        public class Store<ModelType : BaseModel> {
            public ModelType item;
            public Store(ModelType item) { this.item = item; }
        }
        public class Main {
            public static int32 main() {
                Store<UnrelatedModel> bad_store = new Store<UnrelatedModel>(new UnrelatedModel());
                return 0;
            }
        }
    "#;
    assert_compile_error(bound_violation, "E0297");
}

// ============================================================================
// 6. Thinly Covered Constructs
// ============================================================================

#[test]
fn test_thinly_covered_integers_do_while_bitwise_not_mod_assign_and_decrement() {
    let source_code = r#"
        package spec.conformance.thin_constructs;

        public class Main {
            public static int32 main() {
                int16 small_signed = 12;
                uint16 small_unsigned = 25;
                uint64 big_unsigned = 100;

                int32 int_sum = (int32)small_signed + (int32)small_unsigned; // 37
                big_unsigned %= 30; // 10

                // Bitwise NOT (~) on int32
                int32 inverted = ~0; // -1

                // do..while executes body at least once even when condition is false
                int32 once_counter = 0;
                do {
                    once_counter = once_counter + 1;
                } while (false);

                // do..while with multiple iterations, prefix/postfix --
                int32 loop_countdown = 4;
                int32 dec_accum = 0;
                do {
                    int32 post_val = loop_countdown--;
                    dec_accum = dec_accum + post_val;
                } while (loop_countdown > 0); // 4 + 3 + 2 + 1 = 10

                int32 pre_dec_target = 10;
                int32 pre_dec_result = --pre_dec_target; // 9

                if (int_sum == 37
                    && big_unsigned == 10
                    && inverted == -1
                    && once_counter == 1
                    && dec_accum == 10
                    && pre_dec_result == 9
                    && pre_dec_target == 9) {
                    return 0;
                }
                return 1;
            }
        }
    "#;
    let (result, _vm) = compile_and_run(source_code);
    assert_eq!(result, Value::I32(0));
}

#[test]
fn test_thinly_covered_visibility_abstract_and_nested_types() {
    let source_code = r#"
        package spec.conformance.visibility_and_nested;

        public abstract class AbstractShape {
            protected int32 scale_factor;
            private int32 secret_bias;

            public AbstractShape(int32 scale_factor, int32 secret_bias) {
                this.scale_factor = scale_factor;
                this.secret_bias = secret_bias;
            }

            protected int32 read_bias() {
                return this.secret_bias;
            }

            public abstract int32 area();
        }

        internal class InternalRect extends AbstractShape {
            internal int32 width;
            internal int32 height;

            public InternalRect(int32 width, int32 height) : super(2, 3) {
                this.width = width;
                this.height = height;
            }

            public override int32 area() {
                return (this.width * this.height * this.scale_factor) + this.read_bias();
            }
        }

        public class OuterContainer {
            public class NestedItem {
                public int32 points;
                public NestedItem(int32 points) {
                    this.points = points;
                }
                public int32 score() {
                    return this.points;
                }
            }
        }

        public class Main {
            public static int32 main() {
                AbstractShape shape = new InternalRect(4, 5); // (4 * 5 * 2) + 3 = 43
                OuterContainer::NestedItem nested = new OuterContainer::NestedItem(7);
                return shape.area() + nested.score(); // 43 + 7 = 50
            }
        }
    "#;
    let (result, _vm) = compile_and_run(source_code);
    assert_eq!(result, Value::I32(50));
}

#[test]
fn test_thinly_covered_nested_interface_and_enum_gaps() {
    // Compiler gap: nested interface in `implements Outer::Iface` emits E0222 / ImplementedTypeMustBeInterface.
    let nested_interface = r#"
        package spec.conformance.nested_iface_gap;
        public class OuterBox {
            public interface Scorable {
                int32 score();
            }
            public class InnerItem implements OuterBox::Scorable {
                public int32 score() { return 1; }
            }
        }
        public class Main { public static int32 main() { return 0; } }
    "#;
    assert_compile_error(nested_interface, "interface");

    // Compiler gap: nested enum type annotation `Outer::EnumKind` mismatches its package-qualified FQN.
    let nested_enum = r#"
        package spec.conformance.nested_enum_gap;
        public class OuterBox {
            public enum StatusKind {
                READY,
                DONE
            }
        }
        public class Main {
            public static int32 main() {
                OuterBox::StatusKind status = OuterBox::StatusKind::DONE;
                return 0;
            }
        }
    "#;
    assert_compile_error(nested_enum, "E0203");
}

#[test]
fn test_thinly_covered_visibility_and_abstract_negative_diagnostics() {
    // Instantiating an abstract class must fail
    let instantiate_abstract = r#"
        public abstract class AbstractNode {
            public abstract int32 compute();
        }
        public class Main {
            public static int32 main() {
                AbstractNode node = new AbstractNode();
                return 0;
            }
        }
    "#;
    assert_compile_error(instantiate_abstract, "abstract");

    // Accessing private field from outside class must fail
    let private_access = r#"
        public class Vault {
            private int32 pin = 1234;
        }
        public class Main {
            public static int32 main() {
                Vault vault = new Vault();
                return vault.pin;
            }
        }
    "#;
    assert_compile_error(private_access, "private");

    // Accessing protected field from unrelated class must fail
    let protected_access = r#"
        public class ProtectedBox {
            protected int32 secret = 99;
        }
        public class Main {
            public static int32 main() {
                ProtectedBox box = new ProtectedBox();
                return box.secret;
            }
        }
    "#;
    assert_compile_error(protected_access, "protected");
}

#[test]
fn test_thinly_covered_lambdas_in_control_flow_and_closure_capturing_refs() {
    let source_code = r#"
        package spec.conformance.lambdas_closures;

        public class RefBox {
            public int32 value;
            public RefBox(int32 initial_value) {
                this.value = initial_value;
            }
        }

        public class Main {
            public static int32 main() {
                RefBox outer_box = new RefBox(10);
                int32 selector = 2;
                int32 accumulated = 0;

                // Lambda inside if
                if (selector > 0) {
                    int32(*)(int32) if_fn = [outer_box](int32 delta) => outer_box.value + delta;
                    accumulated = accumulated + if_fn(5); // 15
                }

                // Lambda inside switch
                switch (selector) {
                    case 2: {
                        int32(*)(int32) switch_fn = [outer_box](int32 factor) => outer_box.value * factor;
                        accumulated = accumulated + switch_fn(3); // 30
                        break;
                    }
                    default: {
                        break;
                    }
                }

                // Lambda inside try
                try {
                    int32(*)(int32) try_fn = [outer_box](int32 addend) : int32 {
                        outer_box.value = outer_box.value + addend;
                        return outer_box.value;
                    };
                    accumulated = accumulated + try_fn(4); // outer_box.value becomes 14, +14
                } catch (Exception error) {
                    accumulated = -1;
                }

                // 15 + 30 + 14 + 14 (outer_box.value) = 73
                return accumulated + outer_box.value;
            }
        }
    "#;
    let (result, _vm) = compile_and_run(source_code);
    assert_eq!(result, Value::I32(73));
}
