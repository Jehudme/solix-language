#!/usr/bin/env python3
"""Automated Stdlib Public API Test Coverage Gate for Solix.

Parses every `.slx` file in `libraries/solixlib/src/` to extract every `public`
class, interface, and enum along with its `public` constructors, methods, and
operators (including overloads).

Verifies that `libraries/solixlib/tests/**/*.slx` (and native bridge tests in
`libraries/solixlib/natives/solixlib_native/tests/` when applicable) exercises
and references 100% of those public types and callables.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
import re
import sys

TYPE_DECL_RE = re.compile(
    r"^(?:public\s+(?:abstract\s+|final\s+|sealed\s+)?|(?:private\s+|internal\s+)?(?:abstract\s+|final\s+|sealed\s+)?)"
    r"(class|interface|enum)\s+([A-Za-z_]\w*)"
)
PUBLIC_TYPE_RE = re.compile(
    r"^public\s+(?:abstract\s+|final\s+|sealed\s+)?(class|interface|enum)\s+([A-Za-z_]\w*)"
)
OP_DECL_RE = re.compile(
    r"^public\s+(?:static\s+)?(.+?)\s+operator\s*(==|!=|<=|>=|<|>|\+|-|\*|/|%)\s*\((.*)\)\s*$"
)
METHOD_DECL_RE = re.compile(
    r"^(?:public\s+)?(?:static\s+|abstract\s+|override\s+|virtual\s+|final\s+|native\s+)*"
    r"(.+?)\s+([A-Za-z_]\w*)(?:<[^>]*>)?\s*\((.*)\)\s*$"
)
CTOR_DECL_RE = re.compile(r"^public\s+([A-Za-z_]\w*)(?:<[^>]*>)?\s*\((.*)\)\s*$")
VAR_DECL_RE = re.compile(
    r"\b([A-Za-z_]\w*(?:<[^;=()]+>)?(?:\[\])*)\s+([A-Za-z_]\w*)\s*(?:=|;|,|\))"
)

PRIMITIVE_TYPES = frozenset(
    {
        "void",
        "bool",
        "char",
        "int8",
        "int16",
        "int32",
        "int64",
        "uint8",
        "uint16",
        "uint32",
        "uint64",
        "float32",
        "float64",
        "string",
    }
)

CONTROL_KEYWORDS = frozenset(
    {
        "if",
        "else",
        "for",
        "while",
        "switch",
        "case",
        "return",
        "throw",
        "catch",
        "try",
        "new",
        "class",
        "interface",
        "enum",
        "public",
        "private",
        "protected",
        "static",
    }
)


@dataclass(frozen=True)
class CallableSignature:
    """Represents a single public constructor, method, or operator overload."""

    owner: str
    kind: str  # "constructor" | "method" | "operator"
    name: str
    is_static: bool
    return_type: str
    param_types: tuple[str, ...]
    source_file: Path
    line: int

    @property
    def arity(self) -> int:
        return len(self.param_types)

    def format_sig(self) -> str:
        params = ", ".join(self.param_types)
        if self.kind == "constructor":
            return f"{self.owner}({params})"
        prefix = "static " if self.is_static else ""
        return f"{self.owner}::{prefix}{self.name}({params})"


@dataclass
class PublicType:
    """Represents a public class, interface, or enum in solixlib/src."""

    kind: str  # "class" | "interface" | "enum"
    name: str
    source_file: Path
    line: int
    parents: list[str] = field(default_factory=list)
    enum_variants: list[str] = field(default_factory=list)
    callables: list[CallableSignature] = field(default_factory=list)


def strip_comments_keep_literals(text: str) -> str:
    """Strips // and /* */ comments while keeping string/char literals as \"\" / ''."""
    out: list[str] = []
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""
        if ch == "/" and nxt == "/":
            i += 2
            while i < n and text[i] != "\n":
                i += 1
        elif ch == "/" and nxt == "*":
            i += 2
            while i < n and not (text[i] == "*" and i + 1 < n and text[i + 1] == "/"):
                if text[i] == "\n":
                    out.append("\n")
                i += 1
            i += 2
        elif ch == '"':
            out.append('""')
            i += 1
            while i < n:
                if text[i] == "\\":
                    i += 2
                    continue
                if text[i] == '"':
                    i += 1
                    break
                if text[i] == "\n":
                    out.append("\n")
                i += 1
        elif ch == "'":
            out.append("''")
            i += 1
            while i < n:
                if text[i] == "\\":
                    i += 2
                    continue
                if text[i] == "'":
                    i += 1
                    break
                if text[i] == "\n":
                    out.append("\n")
                i += 1
        else:
            out.append(ch)
            i += 1
    return "".join(out)


def split_top_level(text: str, sep: str = ",") -> list[str]:
    """Splits text by sep at bracket/paren/angle depth 0."""
    items: list[str] = []
    current: list[str] = []
    paren = 0
    angle = 0
    bracket = 0
    for ch in text:
        if ch == "(":
            paren += 1
        elif ch == ")":
            paren = max(0, paren - 1)
        elif ch == "<":
            angle += 1
        elif ch == ">":
            angle = max(0, angle - 1)
        elif ch == "[":
            bracket += 1
        elif ch == "]":
            bracket = max(0, bracket - 1)
        if ch == sep and paren == 0 and angle == 0 and bracket == 0:
            items.append("".join(current).strip())
            current = []
        else:
            current.append(ch)
    tail = "".join(current).strip()
    if tail:
        items.append(tail)
    return items


def normalize_type(raw_type: str) -> str:
    """Normalizes a Solix type expression, preserving [] and stripping generics."""
    cleaned = re.sub(r"\s+", " ", raw_type.strip())
    # Strip outer generic arguments like List<String> -> List, preserving trailing []
    out: list[str] = []
    angle = 0
    for ch in cleaned:
        if ch == "<":
            angle += 1
        elif ch == ">":
            angle = max(0, angle - 1)
        elif angle == 0:
            out.append(ch)
    return "".join(out).replace(" ", "")


def parse_param_types(params_str: str) -> tuple[str, ...]:
    """Extracts normalized parameter types from a parameter list."""
    stripped = params_str.strip()
    if not stripped:
        return ()
    types: list[str] = []
    for param in split_top_level(stripped, ","):
        # Remove default value if any
        param_no_default = param.split("=", 1)[0].strip()
        # Last token is parameter name; everything before it is type
        parts = param_no_default.rsplit(None, 1)
        if len(parts) == 2:
            types.append(normalize_type(parts[0]))
        elif len(parts) == 1:
            types.append(normalize_type(parts[0]))
    return tuple(types)


def _extract_parents(header: str) -> list[str]:
    parents: list[str] = []
    for kw in ("extends", "implements"):
        m = re.search(rf"\b{kw}\b\s+(.+)", header)
        if m:
            clause = m.group(1)
            # Stop at the other keyword if present
            clause = re.split(r"\b(?:extends|implements)\b", clause)[0]
            for item in split_top_level(clause, ","):
                base = normalize_type(item)
                if base:
                    parents.append(base)
    return parents


def parse_slx_public_api(file_path: Path) -> list[PublicType]:
    """Parses a single .slx source file and returns its public types and callables."""
    raw = file_path.read_text(encoding="utf-8")
    clean = strip_comments_keep_literals(raw)
    types: list[PublicType] = []

    depth = 0
    current_type: PublicType | None = None
    in_non_public_type = False
    stmt_buf: list[str] = []
    stmt_start_line = 1
    line_num = 1

    def flush_member_statement(stmt: str, start_line: int) -> None:
        if current_type is None or current_type.kind == "enum":
            return
        stmt = re.sub(r"\s+", " ", stmt).strip()
        if not stmt:
            return
        if current_type.kind == "class" and not stmt.startswith("public "):
            return
        # Strip `: super(...)` / `: this(...)` constructor initializer before `{`
        # Note: `stmt` does not include trailing `{` or `;`
        if "(" not in stmt:
            return
        # Handle constructor initializer `: super(...)` or `: this(...)`
        # Find the first balanced `(...)` to separate signature from `: super(...)`
        paren_idx = stmt.find("(")
        pdepth = 0
        end_paren = -1
        for idx in range(paren_idx, len(stmt)):
            if stmt[idx] == "(":
                pdepth += 1
            elif stmt[idx] == ")":
                pdepth -= 1
                if pdepth == 0:
                    end_paren = idx
                    break
        if end_paren == -1:
            return
        sig_head = stmt[: end_paren + 1].strip()

        op_match = OP_DECL_RE.match(sig_head)
        if op_match:
            ret_type = normalize_type(op_match.group(1))
            op_sym = op_match.group(2)
            params = parse_param_types(op_match.group(3))
            current_type.callables.append(
                CallableSignature(
                    owner=current_type.name,
                    kind="operator",
                    name=f"operator{op_sym}",
                    is_static=False,
                    return_type=ret_type,
                    param_types=params,
                    source_file=file_path,
                    line=start_line,
                )
            )
            return

        ctor_match = CTOR_DECL_RE.match(sig_head)
        if ctor_match and ctor_match.group(1) == current_type.name:
            params = parse_param_types(ctor_match.group(2))
            current_type.callables.append(
                CallableSignature(
                    owner=current_type.name,
                    kind="constructor",
                    name=current_type.name,
                    is_static=False,
                    return_type=current_type.name,
                    param_types=params,
                    source_file=file_path,
                    line=start_line,
                )
            )
            return

        method_match = METHOD_DECL_RE.match(sig_head)
        if method_match:
            ret_raw = method_match.group(1).strip()
            method_name = method_match.group(2)
            params = parse_param_types(method_match.group(3))
            is_static = " static " in f" {sig_head.split(method_name)[0]} "
            current_type.callables.append(
                CallableSignature(
                    owner=current_type.name,
                    kind="method",
                    name=method_name,
                    is_static=is_static,
                    return_type=normalize_type(ret_raw),
                    param_types=params,
                    source_file=file_path,
                    line=start_line,
                )
            )

    for ch in clean:
        if ch == "\n":
            line_num += 1
        if ch == "{":
            header = re.sub(r"\s+", " ", "".join(stmt_buf)).strip()
            if depth == 0:
                pub_m = PUBLIC_TYPE_RE.match(header)
                if pub_m:
                    current_type = PublicType(
                        kind=pub_m.group(1),
                        name=pub_m.group(2),
                        source_file=file_path,
                        line=stmt_start_line,
                        parents=_extract_parents(header),
                    )
                    types.append(current_type)
                    in_non_public_type = False
                else:
                    type_m = TYPE_DECL_RE.match(header)
                    if type_m:
                        in_non_public_type = True
                        current_type = None
            elif depth == 1 and current_type is not None and not in_non_public_type:
                flush_member_statement(header, stmt_start_line)
            stmt_buf = []
            stmt_start_line = line_num
            depth += 1
        elif ch == "}":
            if depth == 1 and current_type is not None and current_type.kind == "enum":
                body = "".join(stmt_buf)
                for item in body.split(","):
                    variant = item.strip().split("=")[0].strip()
                    if variant and re.match(r"^[A-Za-z_]\w*$", variant):
                        current_type.enum_variants.append(variant)
            depth = max(0, depth - 1)
            if depth == 0:
                current_type = None
                in_non_public_type = False
            stmt_buf = []
            stmt_start_line = line_num
        elif ch == ";":
            if depth == 1 and current_type is not None and not in_non_public_type:
                flush_member_statement("".join(stmt_buf), stmt_start_line)
            stmt_buf = []
            stmt_start_line = line_num
        else:
            if not stmt_buf and not ch.isspace():
                stmt_start_line = line_num
            stmt_buf.append(ch)

    return types


def collect_stdlib_api(repo_root: Path) -> list[PublicType]:
    """Collects all public types and callables from libraries/solixlib/src/."""
    src_root = repo_root / "libraries" / "solixlib" / "src"
    all_types: list[PublicType] = []
    if not src_root.is_dir():
        return all_types
    for slx_file in sorted(src_root.rglob("*.slx")):
        all_types.extend(parse_slx_public_api(slx_file))
    return all_types


def _infer_expr_type(
    expr: str,
    var_types: dict[str, str],
    static_return_types: dict[tuple[str, str], str],
    instance_return_types: dict[tuple[str, str], str],
) -> str | None:
    expr = expr.strip()
    if not expr:
        return None
    if expr == '""' or expr.startswith('"" +') or expr.endswith('+ ""'):
        return "string"
    if expr == "''":
        return "char"
    if expr in ("true", "false"):
        return "bool"
    if expr == "null":
        return "null"
    if re.match(r"^-?\d+[lL]$", expr):
        return "int64"
    if re.match(r"^-?\d+$", expr):
        return "int32"
    if re.match(r"^-?\d+\.\d+([eE][+-]?\d+)?[fF]?$", expr):
        return "float64"
    if expr.endswith(".data"):
        return "string"
    m_enum = re.match(r"^([A-Za-z_]\w*)::([A-Za-z_]\w*)$", expr)
    if m_enum:
        return m_enum.group(1)
    m_new_arr = re.match(r"^new\s+([A-Za-z_]\w*)\s*\[", expr)
    if m_new_arr:
        return f"{m_new_arr.group(1)}[]"
    m_new = re.match(r"^new\s+([A-Za-z_]\w*)(?:<[^>]*>)?\s*\(", expr)
    if m_new:
        return m_new.group(1)
    if expr in var_types:
        return var_types[expr]
    m_static = re.match(r"^([A-Za-z_]\w*)::([A-Za-z_]\w*)(?:<[^>]*>)?\s*\(", expr)
    if m_static:
        return static_return_types.get((m_static.group(1), m_static.group(2)))
    m_inst = re.match(r"^([A-Za-z_]\w*)\.([A-Za-z_]\w*)(?:<[^>]*>)?\s*\(", expr)
    if m_inst:
        recv_type = var_types.get(m_inst.group(1))
        if recv_type:
            return instance_return_types.get((recv_type, m_inst.group(2)))
    return None


@dataclass
class TestUsageIndex:
    """Indexes all type references, calls, and operators found in test files."""

    identifiers: set[str] = field(default_factory=set)
    # (class_name, arity, arg_types)
    ctor_calls: list[tuple[str, int, tuple[str | None, ...]]] = field(default_factory=list)
    # (class_name, method_name, arity, arg_types)
    static_calls: list[tuple[str, str, int, tuple[str | None, ...]]] = field(default_factory=list)
    # (receiver_type_or_None, method_name, arity, arg_types)
    instance_calls: list[tuple[str | None, str, int, tuple[str | None, ...]]] = field(default_factory=list)
    # (lhs_type_or_None, op_symbol, rhs_type_or_None)
    operator_uses: list[tuple[str | None, str, str | None]] = field(default_factory=list)


def _extract_call_args(text: str, open_paren_idx: int) -> tuple[str, int]:
    """Returns (args_str, close_paren_idx) for a '(' at open_paren_idx."""
    depth = 0
    for idx in range(open_paren_idx, len(text)):
        ch = text[idx]
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
            if depth == 0:
                return text[open_paren_idx + 1 : idx], idx
    return "", open_paren_idx


def collect_test_usage(
    repo_root: Path, api_types: list[PublicType]
) -> TestUsageIndex:
    """Scans libraries/solixlib/tests/**/*.slx for all API references and calls."""
    index = TestUsageIndex()
    static_ret: dict[tuple[str, str], str] = {}
    inst_ret: dict[tuple[str, str], str] = {}
    for pt in api_types:
        for c in pt.callables:
            if c.kind == "method":
                if c.is_static:
                    static_ret[(pt.name, c.name)] = c.return_type
                else:
                    inst_ret[(pt.name, c.name)] = c.return_type

    tests_root = repo_root / "libraries" / "solixlib" / "tests"
    if not tests_root.is_dir():
        return index

    for slx_file in sorted(tests_root.rglob("*.slx")):
        clean = strip_comments_keep_literals(slx_file.read_text(encoding="utf-8"))
        for ident in re.findall(r"\b[A-Za-z_]\w*\b", clean):
            index.identifiers.add(ident)

        # Build file-level variable type map (sufficient for test_* methods with unique names)
        var_types: dict[str, str] = {}
        for m in VAR_DECL_RE.finditer(clean):
            raw_t, var_name = m.group(1), m.group(2)
            base_t = normalize_type(raw_t)
            if base_t in CONTROL_KEYWORDS or var_name in CONTROL_KEYWORDS:
                continue
            var_types[var_name] = base_t

        # Scan constructor calls: new Type(...)
        for m in re.finditer(r"\bnew\s+([A-Za-z_]\w*)(?:<[^>]*>)?\s*\(", clean):
            cls_name = m.group(1)
            args_str, _ = _extract_call_args(clean, m.end() - 1)
            args = split_top_level(args_str, ",") if args_str.strip() else []
            arg_types = tuple(
                _infer_expr_type(a, var_types, static_ret, inst_ret) for a in args
            )
            index.ctor_calls.append((cls_name, len(args), arg_types))

        # Scan static calls: Class::method(...)
        for m in re.finditer(
            r"\b([A-Za-z_]\w*)::([A-Za-z_]\w*)(?:<[^>]*>)?\s*\(", clean
        ):
            cls_name, method_name = m.group(1), m.group(2)
            args_str, _ = _extract_call_args(clean, m.end() - 1)
            args = split_top_level(args_str, ",") if args_str.strip() else []
            arg_types = tuple(
                _infer_expr_type(a, var_types, static_ret, inst_ret) for a in args
            )
            index.static_calls.append((cls_name, method_name, len(args), arg_types))

        # Scan instance calls: receiver.method(...)
        for m in re.finditer(
            r"([A-Za-z_]\w*|\)|\]|\"\")\s*\.\s*([A-Za-z_]\w*)(?:<[^>]*>)?\s*\(",
            clean,
        ):
            recv_tok, method_name = m.group(1), m.group(2)
            recv_type: str | None = None
            if recv_tok == '""':
                recv_type = "string"
            elif recv_tok not in (")", "]"):
                recv_type = var_types.get(recv_tok)
            args_str, _ = _extract_call_args(clean, m.end() - 1)
            args = split_top_level(args_str, ",") if args_str.strip() else []
            arg_types = tuple(
                _infer_expr_type(a, var_types, static_ret, inst_ret) for a in args
            )
            index.instance_calls.append((recv_type, method_name, len(args), arg_types))

        # Scan binary operator uses: lhs op rhs
        for m in re.finditer(
            r"\b([A-Za-z_]\w*)\s*(==|!=|<=|>=|<|>|\+|-|\*|/)\s*(new\s+[A-Za-z_]\w*(?:<[^>]*>)?\([^)]*\)|[A-Za-z_]\w*|\"\"|''|-?\d+[lL]?)",
            clean,
        ):
            lhs_tok, op_sym, rhs_tok = m.group(1), m.group(2), m.group(3)
            lhs_type = var_types.get(lhs_tok)
            rhs_type = _infer_expr_type(rhs_tok, var_types, static_ret, inst_ret)
            if lhs_type is not None:
                index.operator_uses.append((lhs_type, op_sym, rhs_type))

    return index


def _arg_matches_param(inferred: str | None, param: str) -> bool:
    """Checks if an inferred argument type is compatible with a parameter type."""
    if inferred is None:
        return True
    if inferred == param:
        return True
    if inferred == "null" and param not in PRIMITIVE_TYPES:
        return True
    # Generic type parameters like T, K, V accept any type
    if len(param) == 1 and param.isupper():
        return True
    if param == "T[]" and inferred.endswith("[]"):
        return True
    if "(*)" in param:
        return True
    return False


def _is_callable_covered(
    sig: CallableSignature,
    all_overloads: list[CallableSignature],
    usage: TestUsageIndex,
    implementors: dict[str, set[str]],
) -> bool:
    same_arity_overloads = [
        o for o in all_overloads if o.name == sig.name and o.arity == sig.arity
    ]
    strict_arg_match = len(same_arity_overloads) > 1
    is_variadic = bool(sig.param_types and "..." in sig.param_types[-1])
    min_arity = sig.arity - 1 if is_variadic else sig.arity
    fixed_count = min_arity

    def arity_matches(call_arity: int) -> bool:
        return call_arity >= min_arity if is_variadic else call_arity == sig.arity

    if sig.kind == "constructor":
        for cls_name, arity, arg_types in usage.ctor_calls:
            if cls_name != sig.owner or not arity_matches(arity):
                continue
            if not strict_arg_match:
                return True
            if all(
                arg_types[i] is not None and _arg_matches_param(arg_types[i], sig.param_types[i])
                for i in range(fixed_count)
            ):
                return True
        return False

    if sig.kind == "operator":
        op_sym = sig.name[len("operator") :]
        same_op_overloads = [o for o in all_overloads if o.name == sig.name]
        strict_op = len(same_op_overloads) > 1
        for lhs_type, sym, rhs_type in usage.operator_uses:
            if sym != op_sym or lhs_type != sig.owner:
                continue
            if not strict_op:
                return True
            if rhs_type is not None and _arg_matches_param(rhs_type, sig.param_types[0]):
                return True
        return False

    # Method
    if sig.is_static:
        for cls_name, method_name, arity, arg_types in usage.static_calls:
            if cls_name != sig.owner or method_name != sig.name or not arity_matches(arity):
                continue
            if not strict_arg_match:
                return True
            if all(
                arg_types[i] is not None and _arg_matches_param(arg_types[i], sig.param_types[i])
                for i in range(fixed_count)
            ):
                return True
        return False

    # Instance method (including interface methods)
    valid_owners = {sig.owner} | implementors.get(sig.owner, set())
    for recv_type, method_name, arity, arg_types in usage.instance_calls:
        if method_name != sig.name or not arity_matches(arity):
            continue
        if recv_type is not None and recv_type not in valid_owners:
            continue
        if strict_arg_match:
            if not all(
                arg_types[i] is not None and _arg_matches_param(arg_types[i], sig.param_types[i])
                for i in range(fixed_count)
            ):
                continue
        return True
    return False


def verify_stdlib_test_coverage(repo_root: Path) -> tuple[list[str], int, int]:
    """Verifies 100% public API test coverage for libraries/solixlib/src/.

    Returns (errors, total_callables, covered_callables).
    """
    api_types = collect_stdlib_api(repo_root)
    usage = collect_test_usage(repo_root, api_types)

    # Map each interface/base class to its transitive implementing/extending classes
    implementors: dict[str, set[str]] = {}
    for pt in api_types:
        for parent in pt.parents:
            implementors.setdefault(parent, set()).add(pt.name)
    changed = True
    while changed:
        changed = False
        for parent, children in list(implementors.items()):
            extra: set[str] = set()
            for child in children:
                extra |= implementors.get(child, set())
            if not extra.issubset(children):
                children |= extra
                changed = True

    errors: list[str] = []
    total_callables = 0
    covered_callables = 0

    for pt in api_types:
        if pt.name not in usage.identifiers:
            rel = pt.source_file.relative_to(repo_root) if pt.source_file.is_relative_to(repo_root) else pt.source_file
            errors.append(
                f"Uncovered public {pt.kind} {pt.name} ({rel}:{pt.line}): never referenced in tests"
            )
        for sig in pt.callables:
            total_callables += 1
            if _is_callable_covered(sig, pt.callables, usage, implementors):
                covered_callables += 1
            else:
                rel = sig.source_file.relative_to(repo_root) if sig.source_file.is_relative_to(repo_root) else sig.source_file
                errors.append(
                    f"Uncovered public {sig.kind} {sig.format_sig()} ({rel}:{sig.line})"
                )

    return errors, total_callables, covered_callables


def main() -> int:
    repo_root = Path(__file__).resolve().parents[2]
    errors, total_callables, covered_callables = verify_stdlib_test_coverage(repo_root)
    if errors:
        pct = (100.0 * covered_callables / total_callables) if total_callables else 100.0
        print(
            f"[FAIL] Stdlib public API test coverage gate: {covered_callables}/{total_callables} "
            f"callables covered ({pct:.1f}%), {len(errors)} uncovered item(s):",
            file=sys.stderr,
        )
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1
    print(
        f"[PASS] Verified stdlib public API test coverage: {covered_callables}/{total_callables} "
        f"callables (100.0%) covered."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
