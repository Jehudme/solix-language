# 14. Testing

> [!TIP]
> Write automated unit and integration tests under `tests/` and run them with `solix test` or `solix build --profile test && solix run --profile test`. See the [Test Command Spec](../spec/toolchain/commands/test.md) for every CLI flag.

## 1. Basic `test_*` Functions (`solix test`)

Out of the box, `solix test` discovers zero-argument `public static void test_*()` methods in your `test` profile:

```solix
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

Run all tests, filter by substring, or override profile/store/JIT options:

```bash
solix test
solix test --filter addition
solix test --profile test --jit tiered
```

Other options include `[path]`, `--pkg-dir`, and `--no-verify` (alias `--ignore-checksum`).

## 2. Full Test Suites with `solix-test`

For JUnit-style suites (`@Test`, `@Tag`, `@Order`, `@Disabled`, `@BeforeEach`, `@AfterEach`, `@BeforeAll`, `@AfterAll`, and `Assert::*`), add [`solix-test`](https://github.com/Jehudme/solix-test) to your `test` profile and disable dead-code stripping so `@Test`-annotated methods stay discoverable:

```yaml
profiles:
  test:
    optimization_level: 0
    strip_dead_code: false
    sources:
      - src
      - tests
    platforms:
      - host
    dependencies:
      solix:
        version: "4.0.2"
        profile: release
        github: "Jehudme/solix-standart"
      solix_test:
        version: "0.1.2"
        profile: release
        github: "Jehudme/solix-test"
```

Because `solix-test` ships its own `@EntryPoint(priority = 100)`, build and run the `test` profile directly:

```bash
solix build --profile test
solix run --profile test
```

> [!IMPORTANT]
> When specifying an explicit `entrypoint` in `manifest.yaml` (such as a bootstrap test harness), always use `::` separators (for example `solix_test::tests::TestRunner::test`), never dotted paths.

> [!NOTE]
> If a library itself is tested with `solix-test` (like `solix-standart`), keep tests in a nested `tests/manifest.yaml` referencing the library via `path: ".."` to avoid circular dependencies.

---

## Next & Further Reading
- Next Tutorial: [15. Packaging & Dependencies](15_packaging_and_deps.md)
- Deep Reference: [`solix test` Spec](../spec/toolchain/commands/test.md) · [12. Attributes](12_attributes.md)
