//! Suite: ConstructorDeclaration - Declarations (TESTS.md)

use solix_runtime::Value;
use solix_tests::common::{assert_compile_error, compile_and_run};

#[test]
fn test_case_3_1_chained_super_constructor() {
    let code = r#"
        class Base {
            public int32 id;
            public Base(int32 id) {
                this.id = id;
            }
        }

        class Sub extends Base {
            public Sub(int32 id) : super(id) {}
        }

        class Main {
            public static int32 main() {
                Sub s = new Sub(42);
                return s.id == 42 ? 0 : 1;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_3_2_overloaded_constructors_varying_arity() {
    let code = r#"
        class Point {
            public int32 x;
            public int32 y;
            public Point() { this.x = 0; this.y = 0; }
            public Point(int32 x, int32 y) { this.x = x; this.y = y; }
        }

        class Main {
            public static int32 main() {
                Point p1 = new Point();
                Point p2 = new Point(10, 20);
                return (p1.x == 0 && p2.x == 10 && p2.y == 20) ? 0 : 1;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_3_3_protected_constructor() {
    let code = r#"
        class BaseAuth {
            protected BaseAuth() {}
        }

        class UserAuth extends BaseAuth {
            public UserAuth() : super() {}
        }

        class Main {
            public static int32 main() {
                UserAuth u = new UserAuth();
                return 0;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_4_1_constructor_name_mismatch() {
    // Error: E0133 (ConstructorNameMismatch)
    let code = r#"
        class Widget {
            Gadget() {}
        }
    "#;
    assert_compile_error(code, "E0133");
}

#[test]
fn test_case_4_2_constructor_with_explicit_return_type() {
    // Error: E0105 or syntax error
    let code = r#"
        class Widget {
            void Widget() {}
        }
    "#;
    assert_compile_error(code, "return type");
}

#[test]
fn test_case_4_3_invoking_super_out_of_order() {
    // Error: E0218 (SuperConstructorMustBeFirst)
    let code = r#"
        class Base {}
        class Sub extends Base {
            public int32 val;
            public Sub() {
                this.val = 42;
                super();
            }
        }
    "#;
    assert_compile_error(code, "E0218");
}

#[test]
fn test_case_4_4_constructor_declared_outside_class() {
    // Error: E0119 (ConstructorOutsideClass)
    let code = r#"
        StandaloneConstructor() {
        }
    "#;
    assert_compile_error(code, "E0119");
}

#[test]
fn test_case_4_5_constructor_declared_inside_method_body() {
    // Error: E0119 or E0123
    let code = r#"
        class Main {
            public static void test() {
                MyClass() {}
            }
        }
    "#;
    assert_compile_error(code, "E01");
}

#[test]
fn test_issue_462_explicit_constructor_runs_inline_field_initializers() {
    let code = r#"
        class Inner {
            public int32 value = 7;
        }

        class Base {
            public int32 base_val = 10;
        }

        class Sub extends Base {
            public Inner inner = new Inner();
            public int32 extra = 5;

            public Sub(int32 override_val) : super() {
                this.inner.value += override_val;
            }
        }

        class GenericBox<T> {
            public int32 tag = 100;
            public T item;

            public GenericBox(T item) {
                this.item = item;
            }
        }

        class Main {
            public static int32 main() {
                Sub sub = new Sub(3);
                GenericBox<int32> boxed = new GenericBox<int32>(20);
                return sub.base_val + sub.inner.value + sub.extra + boxed.tag + boxed.item;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(145));
}

#[test]
fn test_issue_460_implicit_super_zero_arg_constructor_chaining() {
    let code = r#"
        class Entity {
            public int32[] children;

            public Entity() {
                this.children = new int32[2];
                this.children[0] = 40;
                this.children[1] = 2;
            }
        }

        class Player extends Entity {
            public int32 score;

            public Player(int32 score) {
                this.score = score;
            }
        }

        class Main {
            public static int32 main() {
                Player player = new Player(10);
                return player.children[0] + player.children[1] + player.score;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(52));
}

#[test]
fn test_issue_460_missing_super_when_base_requires_args_emits_diagnostic() {
    let code = r#"
        class Base {
            public int32 id;
            public Base(int32 id) {
                this.id = id;
            }
        }

        class Sub extends Base {
            public Sub() {
            }
        }
    "#;
    assert_compile_error(code, "E02");
}

#[test]
fn test_issue_472_this_constructor_delegation() {
    let code = r#"
        class Base {
            public int32 base_val;
            public Base(int32 base_val) {
                this.base_val = base_val;
            }
        }

        class Sub extends Base {
            public int32 x;
            public int32 y = 5;

            public Sub() : this(10) {
                this.y = this.y + 2;
            }

            public Sub(int32 x) : this(x, 20) {
            }

            public Sub(int32 x, int32 base_val) : super(base_val) {
                this.x = x;
            }
        }

        class Main {
            public static int32 main() {
                Sub s = new Sub();
                return s.base_val + s.x + s.y;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(37));
}
