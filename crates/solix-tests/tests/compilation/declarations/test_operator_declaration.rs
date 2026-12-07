//! Suite: OperatorDeclaration - Declarations (TESTS.md)

use solix_runtime::Value;
use solix_tests::common::{assert_compile_error, compile_and_run};

#[test]
fn test_case_3_1_vector_addition_overload() {
    let code = r#"
        class Vector {
            public int32 x;
            public Vector(int32 x) { this.x = x; }
            public Vector operator+(Vector other) {
                return new Vector(this.x + other.x);
            }
        }

        class Main {
            public static int32 main() {
                Vector v1 = new Vector(10);
                Vector v2 = new Vector(20);
                Vector v3 = v1 + v2;
                return v3.x == 30 ? 0 : 1;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_3_2_overloading_subtraction_and_equality() {
    let code = r#"
        class Complex {
            public int32 re;
            public int32 im;
            public Complex(int32 r, int32 i) { this.re = r; this.im = i; }

            public Complex operator-(Complex rhs) {
                return new Complex(this.re - rhs.re, this.im - rhs.im);
            }
            public bool operator==(Complex rhs) {
                return this.re == rhs.re && this.im == rhs.im;
            }
        }

        class Main {
            public static int32 main() {
                Complex c1 = new Complex(10, 5);
                Complex c2 = new Complex(4, 2);
                Complex res = c1 - c2;
                return (res == new Complex(6, 3)) ? 0 : 1;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_4_1_unsupported_operator_overload() {
    // Error: E0100 / E0220
    let code = r#"
        class Test {
            bool operator&&(Test other) { return true; }
        }
    "#;
    assert_compile_error(code, "cannot be overloaded");
}

#[test]
fn test_case_4_2_binary_operator_declared_wrong_arity() {
    // Error: E0220 (InvalidOperatorOverload)
    let code = r#"
        class Vector {
            public Vector operator+(Vector a, Vector b) { return a; }
        }
    "#;
    assert_compile_error(code, "E0220");
}

#[test]
fn test_case_4_3_operator_overload_declared_at_top_level() {
    // Error: E0118 (OperatorOutsideClass)
    let code = r#"
        public int32 operator+(int32 a, int32 b) {
            return a + b;
        }
    "#;
    assert_compile_error(code, "E0118");
}

#[test]
fn test_case_4_5_operator_overload_declared_inside_method_body() {
    // Error: E0118 (OperatorOutsideClass)
    let code = r#"
        class Main {
            public static void test() {
                operator+(int32 a) {}
            }
        }
    "#;
    assert_compile_error(code, "E0118");
}

#[test]
fn test_case_4_6_package_level_native_compatibility_and_free_functions() {
    let code = r#"
        class Main {
            public static int32 main() {
                non_existent_free_function();
                return 0;
            }
        }
    "#;
    assert_compile_error(code, "E0201");
}

#[test]
fn test_case_4_7_raylib_variadic_api_adapters() {
    let code = r#"
        native void trace_log(int32 level, string text);

        class Main {
            public static int32 main() {
                trace_log(1, "hello", 123);
                return 0;
            }
        }
    "#;
    assert_compile_error(code, "E0238");
}

#[test]
fn test_case_4_8_raylib_value_type_structural_equality() {
    let code = r#"
        class Vector2 {
            public float64 x;
            public float64 y;
            public Vector2(float64 x, float64 y) {
                this.x = x;
                this.y = y;
            }
            public bool operator==(Vector2 other) {
                return this.x == other.x && this.y == other.y;
            }
        }

        class Main {
            public static int32 main() {
                Vector2 first = new Vector2(10.0, 20.0);
                Vector2 second = new Vector2(10.0, 20.0);
                Vector2 third = new Vector2(10.0, 25.0);
                if (!(first == second)) return 1;
                if (first == third) return 2;
                return 0;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_issue_472_unary_index_bitwise_and_inherited_operators() {
    let code = r#"
        class BaseBits {
            public int32 v;

            public BaseBits(int32 v) {
                this.v = v;
            }

            public BaseBits operator+(BaseBits other) {
                return new BaseBits(this.v + other.v);
            }

            public BaseBits operator-() {
                return new BaseBits(-this.v);
            }

            public bool operator!() {
                return this.v == 0;
            }

            public BaseBits operator~() {
                return new BaseBits(~this.v);
            }

            public BaseBits operator&(BaseBits other) {
                return new BaseBits(this.v & other.v);
            }

            public BaseBits operator|(BaseBits other) {
                return new BaseBits(this.v | other.v);
            }

            public BaseBits operator^(BaseBits other) {
                return new BaseBits(this.v ^ other.v);
            }

            public BaseBits operator<<(int32 shift) {
                return new BaseBits(this.v << shift);
            }

            public BaseBits operator>>(int32 shift) {
                return new BaseBits(this.v >> shift);
            }

            public int32 operator[](int32 idx) {
                return this.v + idx * 10;
            }
        }

        class DerivedBits extends BaseBits {
            public DerivedBits(int32 v) : super(v) {}
        }

        class Main {
            public static int32 main() {
                BaseBits a = new BaseBits(6);
                BaseBits b = new BaseBits(3);
                BaseBits neg = -a;
                if (neg.v != -6) return 1;
                if (!a) return 2;
                BaseBits zero = new BaseBits(0);
                if (!(!zero)) return 3;
                BaseBits inv = ~a;
                if (inv.v != ~6) return 4;
                if ((a & b).v != 2) return 5;
                if ((a | b).v != 7) return 6;
                if ((a ^ b).v != 5) return 7;
                if ((a << 2).v != 24) return 8;
                if ((a >> 1).v != 3) return 9;
                if (a[4] != 46) return 10;

                DerivedBits d1 = new DerivedBits(10);
                DerivedBits d2 = new DerivedBits(15);
                if ((d1 + d2).v != 25) return 11;
                if (d1[2] != 30) return 12;
                return 0;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_index_operator_get_set_and_compound_assignment() {
    let code = r#"
        class IntBox {
            public int32[] items;
            public IntBox() {
                this.items = new int32[4];
            }
            public int32 operator[](int32 index) {
                return this.items[index];
            }
            public void operator[](int32 index, int32 value) {
                this.items[index] = value;
            }
        }

        class StringLookup {
            public int32 alpha;
            public int32 beta;
            public StringLookup() {
                this.alpha = 10;
                this.beta = 20;
            }
            public int32 operator[](string key) {
                if (key == "alpha") return this.alpha;
                if (key == "beta") return this.beta;
                return -1;
            }
        }

        class Main {
            public static int32 main() {
                IntBox box = new IntBox();
                box[0] = 40;
                box[1] = 2;
                box[1] += 8;
                if (box[0] != 40) return 1;
                if (box[1] != 10) return 2;

                StringLookup lookup = new StringLookup();
                if (lookup["alpha"] != 10) return 3;
                if (lookup["beta"] != 20) return 4;
                if (lookup["missing"] != -1) return 5;
                return 0;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_unary_bitwise_overloaded_rhs_and_inherited_operators() {
    let code = r#"
        class BaseMask {
            public int32 bits;
            public BaseMask(int32 bits) { this.bits = bits; }
            public BaseMask operator&(BaseMask other) {
                return new BaseMask(this.bits & other.bits);
            }
            public BaseMask operator|(BaseMask other) {
                return new BaseMask(this.bits | other.bits);
            }
            public BaseMask operator~() {
                return new BaseMask(~this.bits);
            }
            public bool operator!() {
                return this.bits == 0;
            }
            public BaseMask operator-() {
                return new BaseMask(-this.bits);
            }
            public BaseMask operator++() {
                this.bits = this.bits + 1;
                return this;
            }
        }

        class ChildMask extends BaseMask {
            public ChildMask(int32 bits) : super(bits) {}
            public int32 operator*(int32 scale) {
                return this.bits * scale;
            }
            public int32 operator*(ChildMask other) {
                return this.bits * other.bits;
            }
        }

        class Main {
            public static int32 main() {
                BaseMask left = new BaseMask(6);
                BaseMask right = new BaseMask(3);
                BaseMask combined = (left & right) | new BaseMask(8);
                if (combined.bits != 10) return 1;

                BaseMask zero = new BaseMask(0);
                if (!zero != true) return 2;
                if (!left != false) return 3;

                BaseMask neg = -left;
                if (neg.bits != -6) return 4;

                BaseMask inv = ~zero;
                if (inv.bits != -1) return 5;

                ++left;
                if (left.bits != 7) return 6;

                ChildMask child = new ChildMask(5);
                if (child * 3 != 15) return 7;
                if (child * new ChildMask(4) != 20) return 8;
                BaseMask inherited = child & right;
                if (inherited.bits != 1) return 9;
                return 0;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_generic_class_index_operator() {
    let code = r#"
        class GenericBox<ItemType> {
            public ItemType[] storage;
            public GenericBox() {
                this.storage = new ItemType[4];
            }
            public ItemType operator[](int32 index) {
                return this.storage[index];
            }
            public void operator[](int32 index, ItemType value) {
                this.storage[index] = value;
            }
        }

        class Main {
            public static int32 main() {
                GenericBox<int32> numbers = new GenericBox<int32>();
                numbers[2] = 77;
                return numbers[2] == 77 ? 0 : 1;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_negative_operator_index_and_unary_arity_errors() {
    let bad_index_arity = r#"
        class BadBox {
            public int32 operator[]() { return 0; }
        }
    "#;
    assert_compile_error(bad_index_arity, "E0220");

    let bad_unary_arity = r#"
        class BadUnary {
            public bool operator!(BadUnary other) { return false; }
        }
    "#;
    assert_compile_error(bad_unary_arity, "E0220");

    let non_indexable = r#"
        class Plain {
            public int32 value;
        }
        class Main {
            public static int32 main() {
                Plain item = new Plain();
                return item[0];
            }
        }
    "#;
    assert_compile_error(non_indexable, "E0221");
}
