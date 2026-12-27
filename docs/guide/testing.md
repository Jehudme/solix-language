# Testing with `solix test`

> [!TIP]
> Write automated unit and integration tests in `tests/` and execute them with `solix test`. See the [Test Command Spec](../spec/toolchain/commands/test.md) for every CLI flag.

## 1. Test Conventions

Solix discovers zero-argument `public static void test_*()` methods in your `test` profile (by default files under `tests/`). If a project declares the `solix-test` dependency, you can also use `@Test`, `@Tag`, and `Assert::*` suites.

```solix
// tests/test_math.slx
package my_app.tests;

public class MathTests {
    public static void test_addition() {
        int32 total = 2 + 3;
        assert(total == 5, "expected 2 + 3 to equal 5");
    }

    public static void test_multiplication() {
        int32 product = 4 * 5;
        assert(product == 20, "expected 4 * 5 to equal 20");
    }
}
```

## 2. Running & Filtering Tests

Run the full test suite from your project root:

```bash
solix test
```

**Expected Output:**
```text
Running tests for my_app...
  PASS  MathTests::test_addition
  PASS  MathTests::test_multiplication
2 passed, 0 failed
```

Filter to a subset of tests by name:

```bash
solix test --filter addition
```

> [!NOTE]
> For richer assertions, fixtures, tags, and lifecycle hooks (`@BeforeEach`, `@AfterEach`), add [`solix-test`](https://github.com/Jehudme/solix-test) to your `test` profile dependencies.

## Next & Further Reading
- Next Guide: [Standard Library Essentials](stdlib_essentials.md)
- Deep Reference: [`solix test` Spec](../spec/toolchain/commands/test.md)
