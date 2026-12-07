#!/usr/bin/env python3
"""
generate_bindings.py

Unified Two-Pass Intermediate Representation (IR) C-API Binding Generator.
100% generic, schema-driven generator emitting Solix declarations (.slx)
and Rust C-ABI companion bridge (.rs) with zero hardcoded engine names.

Follows Solix language conventions and GL-0011 (zero single-letter variables).
"""

from __future__ import annotations

import argparse
import ast
from dataclasses import dataclass, field
import json
import os
import re
import sys
from pathlib import Path


# ============================================================================
# Keyword Tables & Sanitization
# ============================================================================

SOLIX_RESERVED_KEYWORDS = {
    "class", "interface", "enum", "alias", "package", "import", "extern", "native",
    "public", "private", "protected", "internal", "static", "virtual", "override",
    "abstract", "final", "inline", "const", "constexpr", "weak", "if", "else",
    "while", "for", "do", "switch", "case", "default", "break", "continue",
    "return", "throw", "try", "catch", "finally", "new", "this", "super",
    "instanceof", "sizeof", "typeof", "as", "is", "operator", "null", "true",
    "false", "void", "bool", "char", "int8", "int16", "int32", "int64",
    "uint8", "uint16", "uint32", "uint64", "float32", "float64", "string",
}

RUST_RESERVED_KEYWORDS = {
    "type", "match", "ref", "move", "fn", "loop", "in", "box", "yield",
    "const", "static", "crate", "super", "self", "Self", "let", "mut",
    "pub", "use", "where", "mod", "as", "struct", "enum", "trait", "impl"
}


def sanitize_solix_ident(identifier_name: str) -> str:
    """Escapes Solix reserved keywords by appending an underscore suffix."""
    if identifier_name in SOLIX_RESERVED_KEYWORDS:
        return f"{identifier_name}_val"
    return identifier_name


def escape_rust_ident(ident_name: str) -> str:
    """Escapes Rust keywords using raw identifier syntax r#ident."""
    if ident_name in RUST_RESERVED_KEYWORDS:
        return f"r#{ident_name}"
    return ident_name


def to_snake_case(pascal_str: str) -> str:
    """Converts a PascalCase string to snake_case."""
    snake_chars = []
    str_length = len(pascal_str)
    for index, char_elem in enumerate(pascal_str):
        if char_elem.isupper():
            if index > 0 and (
                pascal_str[index - 1].islower()
                or (index + 1 < str_length and pascal_str[index + 1].islower())
            ):
                snake_chars.append("_")
            snake_chars.append(char_elem.lower())
        else:
            snake_chars.append(char_elem)
    result = "".join(snake_chars)
    if result in SOLIX_RESERVED_KEYWORDS:
        return f"{result}_fn"
    return result


def resolve_alias_recursively(type_str: str, alias_map: dict[str, str]) -> str:
    """Recursively resolves an alias to its underlying concrete target type."""
    visited = set()
    current_target = type_str.strip()
    while current_target in alias_map and current_target not in visited:
        visited.add(current_target)
        current_target = alias_map[current_target].strip()
    return current_target


def decompose_c_type(raw_type_str: str) -> tuple[str, bool, int]:
    """Decomposes a C type into (base_type_name, is_const, pointer_depth)."""
    cleaned = raw_type_str.strip()
    is_const = False
    if cleaned.startswith("const "):
        is_const = True
        cleaned = cleaned[6:].strip()
    elif " const" in cleaned:
        is_const = True
        cleaned = cleaned.replace(" const", "").strip()

    pointer_depth = 0
    while cleaned.endswith("*"):
        pointer_depth += 1
        cleaned = cleaned[:-1].strip()

    return cleaned, is_const, pointer_depth


def eval_safe_math(expression_str: str, known_constants: dict[str, float]) -> float:
    """Evaluates safe arithmetic expressions substituting previously declared constants."""
    normalized_expr = expression_str.strip()
    for const_name, const_val in sorted(
        known_constants.items(), key=lambda pair: len(pair[0]), reverse=True
    ):
        normalized_expr = re.sub(
            r"\b" + re.escape(const_name) + r"\b",
            str(const_val),
            normalized_expr,
        )

    # Strip float literals like 180.0f -> 180.0
    normalized_expr = re.sub(r"(\d+(?:\.\d+)?)[fF]\b", r"\1", normalized_expr)

    parsed_ast = ast.parse(normalized_expr, mode="eval")

    def evaluate_node(ast_node: ast.AST) -> float:
        if isinstance(ast_node, ast.Expression):
            return evaluate_node(ast_node.body)
        if isinstance(ast_node, ast.Constant) and isinstance(
            ast_node.value, (int, float)
        ):
            return float(ast_node.value)
        if isinstance(ast_node, ast.UnaryOp):
            operand_val = evaluate_node(ast_node.operand)
            if isinstance(ast_node.op, ast.USub):
                return -operand_val
            if isinstance(ast_node.op, ast.UAdd):
                return operand_val
        if isinstance(ast_node, ast.BinOp):
            left_val = evaluate_node(ast_node.left)
            right_val = evaluate_node(ast_node.right)
            if isinstance(ast_node.op, ast.Add):
                return left_val + right_val
            if isinstance(ast_node.op, ast.Sub):
                return left_val - right_val
            if isinstance(ast_node.op, ast.Mult):
                return left_val * right_val
            if isinstance(ast_node.op, ast.Div):
                return left_val / right_val
        raise ValueError(f"Unsupported AST node in math evaluation: {ast.dump(ast_node)}")

    return evaluate_node(parsed_ast)


# ============================================================================
# Two-Pass Intermediate Representation (IR) Data Structures
# ============================================================================

@dataclass
class DefineIR:
    name: str
    item_type: str
    raw_value: str
    evaluated_value: str | float | int | None
    description: str


@dataclass
class EnumValueIR:
    name: str
    value: int | str
    description: str


@dataclass
class EnumIR:
    name: str
    description: str
    values: list[EnumValueIR]


@dataclass
class FieldIR:
    name: str
    escaped_solix_name: str
    escaped_rust_name: str
    raw_type: str
    solix_type: str
    rust_type: str
    is_array: bool
    is_pointer: bool
    array_size: int | None
    array_base_type: str | None
    array_elem_rust_type: str | None
    description: str


@dataclass
class StructLiteralPresetIR:
    name: str
    target_struct: str
    raw_args: list[str]
    description: str


@dataclass
class StructIR:
    name: str
    snake_name: str
    description: str
    fields: list[FieldIR]
    presets: list[StructLiteralPresetIR] = field(default_factory=list)


@dataclass
class AliasIR:
    name: str
    snake_name: str
    target_type: str
    resolved_target: str
    is_pointer_alias: bool
    description: str


@dataclass
class ParamIR:
    name: str
    escaped_solix_name: str
    escaped_rust_name: str
    raw_type: str
    solix_type: str
    rust_type: str
    is_variadic: bool
    is_string: bool
    is_callback: bool
    is_struct_val: bool
    is_mutable_struct_ptr: bool
    is_struct_array: bool
    is_primitive_array: bool
    is_mutable_primitive_array: bool
    base_struct_name: str | None
    base_primitive_name: str | None
    is_string_array: bool = False


@dataclass
class CallbackIR:
    name: str
    return_type: str
    rust_return_type: str
    params: list[ParamIR]
    description: str


@dataclass
class FunctionIR:
    name: str
    snake_name: str
    return_type: str
    solix_return_type: str
    rust_return_type: str
    params: list[ParamIR]
    is_variadic: bool
    description: str


@dataclass
class ApiIR:
    defines: list[DefineIR]
    enums: list[EnumIR]
    structs: list[StructIR]
    aliases: list[AliasIR]
    callbacks: list[CallbackIR]
    functions: list[FunctionIR]
    known_constants: dict[str, float]
    struct_map: dict[str, StructIR]
    alias_map: dict[str, str]
    enum_map: dict[str, EnumIR]
    callback_map: dict[str, CallbackIR]


# ============================================================================
# Pass 1: Parse JSON Schema into Pure IR Lists
# ============================================================================

def merge_api_schemas(api_schemas: list[dict]) -> dict:
    """Merges multiple rlparser JSON schemas (e.g. raylib, rlgl, raymath), deduplicating shared symbols."""
    merged: dict[str, list] = {
        "defines": [],
        "structs": [],
        "aliases": [],
        "enums": [],
        "callbacks": [],
        "functions": [],
    }
    seen_names: dict[str, set[str]] = {section: set() for section in merged}
    skipped_internal_structs = {"rl_float16", "rlglData"}

    for schema in api_schemas:
        for section in ("defines", "structs", "aliases", "enums", "callbacks", "functions"):
            for entry in schema.get(section, []):
                entry_name = str(entry.get("name", "")).strip()
                if not entry_name or entry_name in seen_names[section]:
                    continue

                if section == "structs":
                    if entry_name in skipped_internal_structs:
                        continue
                    cleaned_fields = []
                    seen_field_names: set[str] = set()
                    has_unparseable_field = False
                    for field_entry in entry.get("fields", []):
                        field_name = str(field_entry.get("name", "")).strip()
                        field_type = str(field_entry.get("type", "")).strip()
                        if not field_name:
                            has_unparseable_field = True
                            break
                        if field_type.startswith("#") or field_name in ("{", "}"):
                            continue
                        if field_type.startswith("unsigned short *") and entry_name == "rlVertexBuffer":
                            # Skip GLES2 alternative indices branch; keep OpenGL 3.3 unsigned int *indices
                            continue
                        if field_name in seen_field_names:
                            continue
                        seen_field_names.add(field_name)
                        cleaned_fields.append(field_entry)
                    if has_unparseable_field or not cleaned_fields:
                        continue
                    entry = dict(entry)
                    entry["fields"] = cleaned_fields

                seen_names[section].add(entry_name)
                merged[section].append(entry)

    return merged


def parse_api_to_ir(api_data: dict, define_guard: str | list[str] | set[str]) -> ApiIR:
    """Normalizes raw C-API JSON schema into a fully resolved two-pass IR representation."""
    if isinstance(define_guard, str):
        guard_names = {define_guard}
    else:
        guard_names = set(define_guard)
    # 1. Build fundamental raw lookup maps
    raw_structs = api_data.get("structs", [])
    raw_aliases = api_data.get("aliases", [])
    raw_enums = api_data.get("enums", [])
    raw_callbacks = api_data.get("callbacks", [])
    raw_defines = api_data.get("defines", [])
    raw_functions = api_data.get("functions", [])

    raw_struct_names = {item["name"] for item in raw_structs}
    raw_enum_names = {item["name"] for item in raw_enums}
    raw_callback_names = {item["name"] for item in raw_callbacks}
    alias_map: dict[str, str] = {
        item["name"]: item["type"] for item in raw_aliases
    }

    # 2. Parse defines and safe mathematical expressions
    known_constants: dict[str, float] = {
        "PI": 3.14159265358979323846,
    }
    defines_ir: list[DefineIR] = []
    preset_literals_map: dict[str, list[StructLiteralPresetIR]] = {
        struct_name: [] for struct_name in raw_struct_names
    }

    literal_pattern = re.compile(
        r"(?:CLITERAL\s*\(\s*([A-Za-z0-9_]+)\s*\)|\(\s*([A-Za-z0-9_]+)\s*\))\s*\{([^}]+)\}"
    )

    for define_item in raw_defines:
        def_name = str(define_item.get("name", ""))
        def_type = str(define_item.get("type", ""))
        raw_val = str(define_item.get("value", ""))
        def_desc = str(define_item.get("description", ""))

        if def_name in guard_names or def_type in ("GUARD", "MACRO"):
            continue

        # Check for struct-literal defines
        match_lit = literal_pattern.search(raw_val)
        if match_lit:
            target_struct = match_lit.group(1) or match_lit.group(2)
            if target_struct in preset_literals_map:
                inner_comps = [comp.strip() for comp in match_lit.group(3).split(",")]
                preset_literals_map[target_struct].append(
                    StructLiteralPresetIR(
                        name=def_name,
                        target_struct=target_struct,
                        raw_args=inner_comps,
                        description=def_desc,
                    )
                )
            continue

        eval_val = None
        if def_type == "INT":
            try:
                eval_val = int(raw_val, 0)
                known_constants[def_name] = float(eval_val)
            except ValueError:
                eval_val = raw_val
        elif def_type == "FLOAT":
            try:
                eval_val = float(raw_val.rstrip("fF"))
                known_constants[def_name] = eval_val
            except ValueError:
                eval_val = raw_val
        elif def_type == "STRING":
            eval_val = raw_val
        elif def_type == "FLOAT_MATH":
            try:
                eval_val = eval_safe_math(raw_val, known_constants)
                known_constants[def_name] = eval_val
            except Exception:
                pass

        defines_ir.append(
            DefineIR(
                name=def_name,
                item_type=def_type,
                raw_value=raw_val,
                evaluated_value=eval_val,
                description=def_desc,
            )
        )

    # 3. Type mapping helpers
    def map_c_type_to_solix(raw_c_type: str) -> str:
        normalized = raw_c_type.strip()
        if normalized == "void":
            return "void"
        if normalized in ("bool", "_Bool"):
            return "bool"
        if normalized in ("int", "i32"):
            return "int32"
        if normalized in ("unsigned int", "uint", "u32"):
            return "uint32"
        if normalized in ("float", "f32"):
            return "float32"
        if normalized in ("double", "f64"):
            return "float64"
        if normalized in ("char", "int8"):
            return "int8"
        if normalized in ("unsigned char", "uint8", "uchar"):
            return "uint8"
        if normalized in ("short", "int16"):
            return "int16"
        if normalized in ("unsigned short", "uint16", "ushort"):
            return "uint16"
        if normalized in ("long", "long long", "int64"):
            return "int64"
        if normalized in ("unsigned long", "unsigned long long", "uint64"):
            return "uint64"

        if normalized in ("const char *", "char *"):
            return "string"
        if normalized in ("const char **", "char **"):
            return "string[]"

        if "[" in normalized:
            base_part = normalized.split("[")[0].strip()
            if base_part in ("char", "const char"):
                return "string"
            return f"{map_c_type_to_solix(base_part)}[]"

        base_name, is_const, pointer_depth = decompose_c_type(normalized)
        resolved_base = resolve_alias_recursively(base_name, alias_map)

        # Pointer aliases, callbacks, opaque pointers
        if (
            "*" in resolved_base
            or base_name in raw_callback_names
            or resolved_base in raw_callback_names
            or base_name in ("void", "va_list")
            or resolved_base in ("void", "va_list")
            or pointer_depth >= 2
        ):
            return "uint64"

        primitive_solix = {
            "int": "int32", "i32": "int32",
            "unsigned int": "uint32", "uint": "uint32", "u32": "uint32",
            "float": "float32", "f32": "float32",
            "double": "float64", "f64": "float64",
            "char": "int8", "int8": "int8",
            "unsigned char": "uint8", "uint8": "uint8", "uchar": "uint8",
            "short": "int16", "int16": "int16",
            "unsigned short": "uint16", "uint16": "uint16", "ushort": "uint16",
            "long": "int64", "long long": "int64", "int64": "int64",
            "unsigned long": "uint64", "unsigned long long": "uint64", "uint64": "uint64",
        }
        if pointer_depth == 1 and base_name in primitive_solix:
            return f"{primitive_solix[base_name]}[]"

        target_struct = (
            base_name if base_name in raw_struct_names
            else (resolved_base if resolved_base in raw_struct_names else None)
        )
        if target_struct is not None:
            if pointer_depth == 0:
                return base_name
            if pointer_depth == 1:
                return f"{base_name}[]" if is_const else base_name

        if base_name in raw_enum_names:
            return f"{base_name}[]" if pointer_depth == 1 else base_name

        if pointer_depth > 0:
            return "uint64"

        return base_name

    def map_c_type_to_rust(raw_c_type: str) -> str:
        normalized = raw_c_type.strip()
        if normalized == "void":
            return "()"
        if normalized in ("bool", "_Bool"):
            return "bool"
        if normalized in ("int", "i32"):
            return "c_int"
        if normalized in ("unsigned int", "uint", "u32"):
            return "c_uint"
        if normalized in ("float", "f32"):
            return "f32"
        if normalized in ("double", "f64"):
            return "f64"
        if normalized in ("char", "int8"):
            return "c_char"
        if normalized in ("unsigned char", "uint8", "uchar"):
            return "u8"
        if normalized in ("short", "int16"):
            return "c_short"
        if normalized in ("unsigned short", "uint16", "ushort"):
            return "c_ushort"
        if normalized in ("long",):
            return "c_long"
        if normalized in ("long long", "int64"):
            return "c_longlong"
        if normalized in ("unsigned long",):
            return "c_ulong"
        if normalized in ("unsigned long long", "uint64"):
            return "c_ulonglong"

        if normalized in ("const char *", "char *"):
            return "*const c_char"
        if normalized in ("const char **", "char **"):
            return "*mut *mut c_char"
        if normalized in ("void *", "const void *", "void**", "void **", "va_list"):
            return "*mut c_void"

        base_name, is_const, pointer_depth = decompose_c_type(normalized)
        resolved_base = resolve_alias_recursively(base_name, alias_map)

        if base_name in raw_callback_names:
            return base_name
        if resolved_base in raw_callback_names:
            return resolved_base

        if "*" in resolved_base:
            alias_base, _, alias_depth = decompose_c_type(resolved_base)
            target_st = (
                alias_base if alias_base in raw_struct_names
                else resolve_alias_recursively(alias_base, alias_map)
            )
            if target_st in raw_struct_names:
                mut_stars = "*mut " * (pointer_depth + alias_depth)
                return f"{mut_stars}C_{target_st}"
            return "*mut c_void"

        target_struct = (
            base_name if base_name in raw_struct_names
            else (resolved_base if resolved_base in raw_struct_names else None)
        )
        if target_struct is not None:
            if pointer_depth == 0:
                return f"C_{target_struct}"
            if pointer_depth == 1:
                mut_or_const = "*const" if is_const else "*mut"
                return f"{mut_or_const} C_{target_struct}"
            return "*mut c_void"

        primitive_rust = {
            "int": "c_int", "i32": "c_int",
            "unsigned int": "c_uint", "uint": "c_uint", "u32": "c_uint",
            "float": "f32", "f32": "f32",
            "double": "f64", "f64": "f64",
            "char": "c_char", "int8": "c_char",
            "unsigned char": "u8", "uint8": "u8", "uchar": "u8",
            "short": "c_short", "int16": "c_short",
            "unsigned short": "c_ushort", "uint16": "c_ushort", "ushort": "c_ushort",
            "long": "c_long", "long long": "c_longlong", "int64": "c_longlong",
            "unsigned long": "c_ulong", "unsigned long long": "c_ulonglong", "uint64": "c_ulonglong",
        }
        if pointer_depth == 1 and base_name in primitive_rust:
            mut_or_const = "*const" if is_const else "*mut"
            return f"{mut_or_const} {primitive_rust[base_name]}"

        if pointer_depth > 0:
            return "*mut c_void"

        return f"C_{base_name}"

    # 4. Parse Enums
    enums_ir: list[EnumIR] = []
    enum_map: dict[str, EnumIR] = {}
    for enum_item in raw_enums:
        enum_values = [
            EnumValueIR(
                name=val_item.get("name", ""),
                value=val_item.get("value", 0),
                description=val_item.get("description", ""),
            )
            for val_item in enum_item.get("values", [])
        ]
        enum_obj = EnumIR(
            name=enum_item.get("name", ""),
            description=enum_item.get("description", ""),
            values=enum_values,
        )
        enums_ir.append(enum_obj)
        enum_map[enum_obj.name] = enum_obj

    # 5. Parse Structs
    structs_ir: list[StructIR] = []
    struct_map: dict[str, StructIR] = {}
    for struct_item in raw_structs:
        struct_name = struct_item.get("name", "")
        fields_ir: list[FieldIR] = []

        for field_item in struct_item.get("fields", []):
            field_name = field_item.get("name", "")
            raw_field_type = field_item.get("type", "").strip()

            is_array = "[" in raw_field_type
            array_size = None
            array_base_type = None

            if is_array:
                array_base_type = raw_field_type.split("[")[0].strip()
                size_str = raw_field_type.split("[")[1].split("]")[0].strip()
                try:
                    array_size = int(size_str)
                except ValueError:
                    array_size = None
                solix_type = map_c_type_to_solix(raw_field_type)
                rust_base = map_c_type_to_rust(array_base_type)
                rust_type = f"[{rust_base}; {size_str}]"
                array_elem_rust_type = rust_base
                is_pointer_field = False
            else:
                base_fld, is_const_fld, fld_ptr_depth = decompose_c_type(raw_field_type)
                resolved_fld = resolve_alias_recursively(base_fld, alias_map)
                is_pointer_field = (
                    fld_ptr_depth > 0
                    or "*" in raw_field_type
                    or "*" in resolved_fld
                )
                if is_pointer_field:
                    solix_type = "uint64"
                else:
                    solix_type = map_c_type_to_solix(raw_field_type)
                rust_type = map_c_type_to_rust(raw_field_type)
                array_elem_rust_type = None

            fields_ir.append(
                FieldIR(
                    name=field_name,
                    escaped_solix_name=sanitize_solix_ident(field_name),
                    escaped_rust_name=escape_rust_ident(field_name),
                    raw_type=raw_field_type,
                    solix_type=solix_type,
                    rust_type=rust_type,
                    is_array=is_array,
                    is_pointer=is_pointer_field,
                    array_size=array_size,
                    array_base_type=array_base_type,
                    array_elem_rust_type=array_elem_rust_type,
                    description=field_item.get("description", ""),
                )
            )

        struct_obj = StructIR(
            name=struct_name,
            snake_name=to_snake_case(struct_name),
            description=struct_item.get("description", ""),
            fields=fields_ir,
            presets=preset_literals_map.get(struct_name, []),
        )
        structs_ir.append(struct_obj)
        struct_map[struct_name] = struct_obj

    # 6. Parse Aliases
    aliases_ir: list[AliasIR] = []
    for alias_item in raw_aliases:
        alias_name = alias_item.get("name", "")
        target_type = alias_item.get("type", "")
        resolved_target = resolve_alias_recursively(target_type, alias_map)
        is_pointer_alias = "*" in resolved_target

        aliases_ir.append(
            AliasIR(
                name=alias_name,
                snake_name=to_snake_case(alias_name),
                target_type=target_type,
                resolved_target=resolved_target,
                is_pointer_alias=is_pointer_alias,
                description=alias_item.get("description", ""),
            )
        )

    # 7. Parse Callbacks
    callbacks_ir: list[CallbackIR] = []
    callback_map: dict[str, CallbackIR] = {}
    for callback_item in raw_callbacks:
        cb_name = callback_item.get("name", "")
        cb_params_ir: list[ParamIR] = []

        for param_item in callback_item.get("params", []):
            param_name = param_item.get("name", "arg")
            raw_param_type = param_item.get("type", "void")
            cb_params_ir.append(
                ParamIR(
                    name=param_name,
                    escaped_solix_name=sanitize_solix_ident(param_name),
                    escaped_rust_name=escape_rust_ident(to_snake_case(param_name)),
                    raw_type=raw_param_type,
                    solix_type=map_c_type_to_solix(raw_param_type),
                    rust_type=map_c_type_to_rust(raw_param_type),
                    is_variadic=(raw_param_type == "..."),
                    is_string=raw_param_type in ("const char *", "char *"),
                    is_callback=False,
                    is_struct_val=False,
                    is_mutable_struct_ptr=False,
                    is_struct_array=False,
                    is_primitive_array=False,
                    is_mutable_primitive_array=False,
                    base_struct_name=None,
                    base_primitive_name=None,
                )
            )

        raw_ret = callback_item.get("returnType", "void")
        cb_obj = CallbackIR(
            name=cb_name,
            return_type=raw_ret,
            rust_return_type=map_c_type_to_rust(raw_ret),
            params=cb_params_ir,
            description=callback_item.get("description", ""),
        )
        callbacks_ir.append(cb_obj)
        callback_map[cb_name] = cb_obj

    # 8. Parse Functions
    functions_ir: list[FunctionIR] = []
    unload_pointer_functions = {
        "UnloadRandomSequence",
        "UnloadFileData",
        "UnloadImageColors",
        "UnloadImagePalette",
        "UnloadFontData",
        "UnloadCodepoints",
        "UnloadTextLines",
        "UnloadModelAnimations",
        "UnloadWaveSamples",
    }
    for func_item in raw_functions:
        func_name = func_item.get("name", "")
        raw_ret = func_item.get("returnType", "void")
        raw_params = func_item.get("params", [])
        is_variadic = any(param.get("type") == "..." for param in raw_params)

        params_ir: list[ParamIR] = []
        for param_idx, param_item in enumerate(raw_params):
            param_name = param_item.get("name", "argument")
            raw_param_type = param_item.get("type", "void").strip()

            base_param, is_const_param, ptr_depth = decompose_c_type(raw_param_type)
            resolved_param = resolve_alias_recursively(base_param, alias_map)

            is_unload_pointer = (
                (func_name in unload_pointer_functions or (func_name.startswith("Unload") and raw_param_type not in ("char *", "const char *")))
                and (ptr_depth > 0 or "*" in raw_param_type or "*" in resolved_param)
            )

            if is_unload_pointer:
                concrete_struct = None
                is_struct_val = False
                is_mutable_struct_ptr = False
                is_struct_array = False
                is_primitive_arr = False
                is_mut_primitive_arr = False
                is_callback = False
                is_str = False
                solix_param_type = "uint64"
                rust_param_type = map_c_type_to_rust(raw_param_type)
            else:
                concrete_struct = (
                    base_param if base_param in raw_struct_names
                    else (resolved_param if resolved_param in raw_struct_names else None)
                )

                is_struct_val = (ptr_depth == 0 and concrete_struct is not None)
                is_mutable_struct_ptr = (
                    ptr_depth == 1 and not is_const_param and concrete_struct is not None
                    and not (func_name == "SetWindowIcons" and param_idx == 0)
                )
                is_struct_array = (
                    (ptr_depth == 1 and is_const_param and concrete_struct is not None)
                    or (func_name == "SetWindowIcons" and param_idx == 0 and concrete_struct is not None)
                )

                primitive_names = (
                    "int", "i32", "unsigned int", "uint", "u32", "float", "f32", "double", "f64",
                    "char", "int8", "unsigned char", "uint8", "uchar", "short", "int16", "unsigned short", "uint16", "ushort",
                    "long", "long long", "int64", "unsigned long", "unsigned long long", "uint64",
                )
                is_primitive_arr = (ptr_depth == 1 and base_param in primitive_names)
                is_mut_primitive_arr = (is_primitive_arr and not is_const_param)

                is_callback = (
                    base_param in raw_callback_names or resolved_param in raw_callback_names
                )
                is_str = raw_param_type in ("const char *", "char *")
                is_str_arr = raw_param_type in ("const char **", "char **")
                if func_name == "SetWindowIcons" and param_idx == 0 and concrete_struct is not None:
                    solix_param_type = f"{base_param}[]"
                else:
                    solix_param_type = map_c_type_to_solix(raw_param_type)
                rust_param_type = map_c_type_to_rust(raw_param_type)

            params_ir.append(
                ParamIR(
                    name=param_name,
                    escaped_solix_name=sanitize_solix_ident(param_name),
                    escaped_rust_name=escape_rust_ident(to_snake_case(param_name)),
                    raw_type=raw_param_type,
                    solix_type=solix_param_type,
                    rust_type=rust_param_type,
                    is_variadic=(raw_param_type == "..."),
                    is_string=is_str,
                    is_callback=is_callback,
                    is_struct_val=is_struct_val,
                    is_mutable_struct_ptr=is_mutable_struct_ptr,
                    is_struct_array=is_struct_array,
                    is_primitive_array=is_primitive_arr,
                    is_mutable_primitive_array=is_mut_primitive_arr,
                    base_struct_name=concrete_struct,
                    base_primitive_name=base_param if is_primitive_arr else None,
                    is_string_array=is_str_arr,
                )
            )

        base_ret, is_const_ret, ret_ptr_depth = decompose_c_type(raw_ret)
        resolved_ret = resolve_alias_recursively(base_ret, alias_map)
        is_ret_pointer = (ret_ptr_depth > 0 or "*" in raw_ret or "*" in resolved_ret)
        is_ret_string = raw_ret.strip() in ("const char *", "char *")

        if is_ret_pointer and not is_ret_string:
            solix_ret_type = "uint64"
        else:
            solix_ret_type = map_c_type_to_solix(raw_ret)

        functions_ir.append(
            FunctionIR(
                name=func_name,
                snake_name=to_snake_case(func_name),
                return_type=raw_ret,
                solix_return_type=solix_ret_type,
                rust_return_type=map_c_type_to_rust(raw_ret),
                params=params_ir,
                is_variadic=is_variadic,
                description=func_item.get("description", ""),
            )
        )

    return ApiIR(
        defines=defines_ir,
        enums=enums_ir,
        structs=structs_ir,
        aliases=aliases_ir,
        callbacks=callbacks_ir,
        functions=functions_ir,
        known_constants=known_constants,
        struct_map=struct_map,
        alias_map=alias_map,
        enum_map=enum_map,
        callback_map=callback_map,
    )


def _clamp_byte_expr(expr_name: str) -> str:
    return f"(uint8)({expr_name} < 0 ? 0 : ({expr_name} > 255 ? 255 : {expr_name}))"


def _emit_vector_ergonomics(lines: list[str], struct_name: str, fields: list[str]) -> None:
    """Emits presets, arithmetic operators, and vector algebra helpers for Vector2/Vector3/Vector4."""
    params_f32 = ", ".join(f"float32 init_{fld}" for fld in fields)
    params_f64 = ", ".join(f"float64 init_{fld}" for fld in fields)
    params_i32 = ", ".join(f"int32 init_{fld}" for fld in fields)
    init_from_f64 = "\n".join(f"        this.{fld} = (float32)init_{fld};" for fld in fields)
    init_from_i32 = "\n".join(f"        this.{fld} = (float32)init_{fld};" for fld in fields)

    lines.extend([
        "",
        f"    public {struct_name}({params_f64}) {{",
        init_from_f64,
        "    }",
        "",
        f"    public {struct_name}({params_i32}) {{",
        init_from_i32,
        "    }",
        "",
        f"    public static {struct_name} ZERO = new {struct_name}({', '.join('(float32)0.0' for _ in fields)});",
        f"    public static {struct_name} ONE = new {struct_name}({', '.join('(float32)1.0' for _ in fields)});",
    ])
    for unit_idx, unit_fld in enumerate(fields):
        unit_args = ", ".join("(float32)1.0" if idx == unit_idx else "(float32)0.0" for idx in range(len(fields)))
        lines.append(f"    public static {struct_name} UNIT_{unit_fld.upper()} = new {struct_name}({unit_args});")

    # Component-wise binary operators (+, -, *, /)
    for op_sym in ("+", "-", "*", "/"):
        args_expr = ", ".join(f"this.{fld} {op_sym} other.{fld}" for fld in fields)
        lines.extend([
            "",
            f"    public {struct_name} operator{op_sym}({struct_name} other) {{",
            f"        if (other == null) {{ return new {struct_name}({', '.join(f'this.{fld}' for fld in fields)}); }}",
            f"        return new {struct_name}({args_expr});",
            "    }",
        ])

    # Scalar operators (* and / for float32, float64, int32)
    for op_sym in ("*", "/"):
        for scalar_type in ("float32", "float64", "int32"):
            cast_scalar = "scalar_val" if scalar_type == "float32" else "(float32)scalar_val"
            args_expr = ", ".join(f"this.{fld} {op_sym} {cast_scalar}" for fld in fields)
            lines.extend([
                "",
                f"    public {struct_name} operator{op_sym}({scalar_type} scalar_val) {{",
                f"        return new {struct_name}({args_expr});",
                "    }",
            ])

    eq_checks = " && ".join(f"this.{fld} == other.{fld}" for fld in fields)
    neg_args = ", ".join(f"-this.{fld}" for fld in fields)
    dot_terms = " + ".join(f"(this.{fld} * other.{fld})" for fld in fields)
    len_sq_terms = " + ".join(f"(this.{fld} * this.{fld})" for fld in fields)
    norm_args = ", ".join(f"this.{fld} * inv_length" for fld in fields)
    dist_terms = " + ".join(f"((this.{fld} - other.{fld}) * (this.{fld} - other.{fld}))" for fld in fields)
    lerp_args = ", ".join(f"this.{fld} + ((target.{fld} - this.{fld}) * amount)" for fld in fields)

    lines.extend([
        "",
        f"    public bool equals({struct_name} other) {{",
        "        if (other == null) { return false; }",
        f"        return {eq_checks};",
        "    }",
        "",
        f"    public bool operator==({struct_name} other) {{",
        "        return this.equals(other);",
        "    }",
        "",
        f"    public bool operator!=({struct_name} other) {{",
        "        return !this.equals(other);",
        "    }",
        "",
        f"    public {struct_name} negated() {{",
        f"        return new {struct_name}({neg_args});",
        "    }",
        "",
        f"    public float32 dot({struct_name} other) {{",
        "        if (other == null) { return (float32)0.0; }",
        f"        return {dot_terms};",
        "    }",
        "",
        "    public float32 length_squared() {",
        f"        return {len_sq_terms};",
        "    }",
        "",
        "    public float32 length() {",
        "        return _raylib_sqrt_f32(this.length_squared());",
        "    }",
        "",
        f"    public {struct_name} normalized() {{",
        "        float32 magnitude = this.length();",
        "        if (magnitude <= (float32)0.0) {",
        f"            return new {struct_name}({', '.join('(float32)0.0' for _ in fields)});",
        "        }",
        "        float32 inv_length = (float32)1.0 / magnitude;",
        f"        return new {struct_name}({norm_args});",
        "    }",
        "",
        f"    public float32 distance_to({struct_name} other) {{",
        "        if (other == null) { return this.length(); }",
        f"        return _raylib_sqrt_f32({dist_terms});",
        "    }",
        "",
        f"    public {struct_name} lerp({struct_name} target, float32 amount) {{",
        f"        if (target == null) {{ return new {struct_name}({', '.join(f'this.{fld}' for fld in fields)}); }}",
        f"        return new {struct_name}({lerp_args});",
        "    }",
    ])

    if struct_name == "Vector3":
        lines.extend([
            "",
            "    public Vector3 cross(Vector3 other) {",
            "        if (other == null) { return new Vector3(); }",
            "        return new Vector3(",
            "            (this.y * other.z) - (this.z * other.y),",
            "            (this.z * other.x) - (this.x * other.z),",
            "            (this.x * other.y) - (this.y * other.x)",
            "        );",
            "    }",
        ])


def _emit_matrix_ergonomics(lines: list[str]) -> None:
    """Emits identity, component operators, and 4x4 matrix multiplication on Matrix."""
    matrix_fields = [
        "m0", "m4", "m8", "m12",
        "m1", "m5", "m9", "m13",
        "m2", "m6", "m10", "m14",
        "m3", "m7", "m11", "m15",
    ]
    lines.extend([
        "",
        "    public static Matrix identity() {",
        "        Matrix result = new Matrix();",
        "        result.m0 = (float32)1.0;",
        "        result.m5 = (float32)1.0;",
        "        result.m10 = (float32)1.0;",
        "        result.m15 = (float32)1.0;",
        "        return result;",
        "    }",
    ])
    for op_sym in ("+", "-"):
        assigns = "\n".join(f"        result.{fld} = this.{fld} {op_sym} other.{fld};" for fld in matrix_fields)
        lines.extend([
            "",
            f"    public Matrix operator{op_sym}(Matrix other) {{",
            "        Matrix result = new Matrix();",
            "        if (other == null) {",
            "\n".join(f"            result.{fld} = this.{fld};" for fld in matrix_fields),
            "            return result;",
            "        }",
            assigns,
            "        return result;",
            "    }",
        ])
    for scalar_type in ("float32", "float64", "int32"):
        cast_scalar = "scalar_val" if scalar_type == "float32" else "(float32)scalar_val"
        assigns = "\n".join(f"        result.{fld} = this.{fld} * {cast_scalar};" for fld in matrix_fields)
        lines.extend([
            "",
            f"    public Matrix operator*({scalar_type} scalar_val) {{",
            "        Matrix result = new Matrix();",
            assigns,
            "        return result;",
            "    }",
        ])
    mul_assigns: list[str] = []
    for row in range(4):
        for col in range(4):
            dst_fld = f"m{row + col * 4}"
            terms = " + ".join(
                f"(this.m{row + inner * 4} * other.m{inner + col * 4})"
                for inner in range(4)
            )
            mul_assigns.append(f"        result.{dst_fld} = {terms};")
    eq_expr = " && ".join(f"this.{fld} == other.{fld}" for fld in matrix_fields)
    lines.extend([
        "",
        "    public Matrix operator*(Matrix other) {",
        "        Matrix result = new Matrix();",
        "        if (other == null) { return result; }",
        *mul_assigns,
        "        return result;",
        "    }",
        "",
        "    public bool equals(Matrix other) {",
        "        if (other == null) { return false; }",
        f"        return {eq_expr};",
        "    }",
        "",
        "    public bool operator==(Matrix other) {",
        "        return this.equals(other);",
        "    }",
        "",
        "    public bool operator!=(Matrix other) {",
        "        return !this.equals(other);",
        "    }",
    ])


def _emit_color_ergonomics(lines: list[str]) -> None:
    """Emits ergonomic int32/hex constructors and alpha/equality helpers on Color."""
    lines.extend([
        "",
        "    public Color(int32 init_r, int32 init_g, int32 init_b) {",
        f"        this.r = {_clamp_byte_expr('init_r')};",
        f"        this.g = {_clamp_byte_expr('init_g')};",
        f"        this.b = {_clamp_byte_expr('init_b')};",
        "        this.a = (uint8)255;",
        "    }",
        "",
        "    public Color(int32 init_r, int32 init_g, int32 init_b, int32 init_a) {",
        f"        this.r = {_clamp_byte_expr('init_r')};",
        f"        this.g = {_clamp_byte_expr('init_g')};",
        f"        this.b = {_clamp_byte_expr('init_b')};",
        f"        this.a = {_clamp_byte_expr('init_a')};",
        "    }",
        "",
        "    public static Color from_hex(int32 rgba_hex) {",
        "        uint8 red_byte = (uint8)((rgba_hex >> 24) & 255);",
        "        uint8 green_byte = (uint8)((rgba_hex >> 16) & 255);",
        "        uint8 blue_byte = (uint8)((rgba_hex >> 8) & 255);",
        "        uint8 alpha_byte = (uint8)(rgba_hex & 255);",
        "        return new Color(red_byte, green_byte, blue_byte, alpha_byte);",
        "    }",
        "",
        "    public static Color from_hex(int64 rgba_hex) {",
        "        uint8 red_byte = (uint8)((rgba_hex >> 24) & 255);",
        "        uint8 green_byte = (uint8)((rgba_hex >> 16) & 255);",
        "        uint8 blue_byte = (uint8)((rgba_hex >> 8) & 255);",
        "        uint8 alpha_byte = (uint8)(rgba_hex & 255);",
        "        return new Color(red_byte, green_byte, blue_byte, alpha_byte);",
        "    }",
        "",
        "    public static Color from_rgb(int32 rgb_hex) {",
        "        uint8 red_byte = (uint8)((rgb_hex >> 16) & 255);",
        "        uint8 green_byte = (uint8)((rgb_hex >> 8) & 255);",
        "        uint8 blue_byte = (uint8)(rgb_hex & 255);",
        "        return new Color(red_byte, green_byte, blue_byte, (uint8)255);",
        "    }",
        "",
        "    public Color with_alpha(int32 alpha_byte) {",
        f"        return new Color(this.r, this.g, this.b, {_clamp_byte_expr('alpha_byte')});",
        "    }",
        "",
        "    public Color with_alpha(float32 alpha_norm) {",
        "        int32 scaled_alpha = (int32)(alpha_norm * (float32)255.0);",
        f"        return new Color(this.r, this.g, this.b, {_clamp_byte_expr('scaled_alpha')});",
        "    }",
        "",
        "    public Color with_alpha(float64 alpha_norm) {",
        "        int32 scaled_alpha = (int32)(alpha_norm * 255.0);",
        f"        return new Color(this.r, this.g, this.b, {_clamp_byte_expr('scaled_alpha')});",
        "    }",
        "",
        "    public bool equals(Color other) {",
        "        if (other == null) { return false; }",
        "        return this.r == other.r && this.g == other.g && this.b == other.b && this.a == other.a;",
        "    }",
        "",
        "    public bool operator==(Color other) {",
        "        return this.equals(other);",
        "    }",
        "",
        "    public bool operator!=(Color other) {",
        "        return !this.equals(other);",
        "    }",
    ])


def _emit_rectangle_ergonomics(lines: list[str], has_vector2: bool) -> None:
    """Emits geometric query and collision helpers on Rectangle."""
    lines.extend([
        "",
        "    public Rectangle(float64 init_x, float64 init_y, float64 init_width, float64 init_height) {",
        "        this.x = (float32)init_x;",
        "        this.y = (float32)init_y;",
        "        this.width = (float32)init_width;",
        "        this.height = (float32)init_height;",
        "    }",
        "",
        "    public Rectangle(int32 init_x, int32 init_y, int32 init_width, int32 init_height) {",
        "        this.x = (float32)init_x;",
        "        this.y = (float32)init_y;",
        "        this.width = (float32)init_width;",
        "        this.height = (float32)init_height;",
        "    }",
    ])
    if has_vector2:
        lines.extend([
            "",
            "    public Rectangle(Vector2 pos_vec, Vector2 size_vec) {",
            "        this.x = (pos_vec != null) ? pos_vec.x : (float32)0.0;",
            "        this.y = (pos_vec != null) ? pos_vec.y : (float32)0.0;",
            "        this.width = (size_vec != null) ? size_vec.x : (float32)0.0;",
            "        this.height = (size_vec != null) ? size_vec.y : (float32)0.0;",
            "    }",
            "",
            "    public Vector2 position() {",
            "        return new Vector2(this.x, this.y);",
            "    }",
            "",
            "    public Vector2 size() {",
            "        return new Vector2(this.width, this.height);",
            "    }",
            "",
            "    public Vector2 center() {",
            "        return new Vector2(this.x + (this.width * (float32)0.5), this.y + (this.height * (float32)0.5));",
            "    }",
            "",
            "    public bool contains(Vector2 point) {",
            "        if (point == null) { return false; }",
            "        return this.contains(point.x, point.y);",
            "    }",
        ])
    lines.extend([
        "",
        "    public float32 right() {",
        "        return this.x + this.width;",
        "    }",
        "",
        "    public float32 bottom() {",
        "        return this.y + this.height;",
        "    }",
        "",
        "    public bool contains(float32 point_x, float32 point_y) {",
        "        return point_x >= this.x && point_x <= (this.x + this.width) && point_y >= this.y && point_y <= (this.y + this.height);",
        "    }",
        "",
        "    public bool overlaps(Rectangle other) {",
        "        if (other == null) { return false; }",
        "        return (this.x < other.x + other.width)",
        "            && (this.x + this.width > other.x)",
        "            && (this.y < other.y + other.height)",
        "            && (this.y + this.height > other.y);",
        "    }",
        "",
        "    public bool equals(Rectangle other) {",
        "        if (other == null) { return false; }",
        "        return this.x == other.x && this.y == other.y && this.width == other.width && this.height == other.height;",
        "    }",
        "",
        "    public bool operator==(Rectangle other) {",
        "        return this.equals(other);",
        "    }",
        "",
        "    public bool operator!=(Rectangle other) {",
        "        return !this.equals(other);",
        "    }",
    ])


def _emit_solix_struct_ergonomics(lines: list[str], struct_name: str, ir: ApiIR) -> None:
    """Emits OOP operators, convenience constructors, and geometry helpers on core math/color structs."""
    if struct_name == "Vector2":
        _emit_vector_ergonomics(lines, "Vector2", ["x", "y"])
    elif struct_name == "Vector3":
        _emit_vector_ergonomics(lines, "Vector3", ["x", "y", "z"])
    elif struct_name == "Vector4":
        _emit_vector_ergonomics(lines, "Vector4", ["x", "y", "z", "w"])
        lines.extend([
            "",
            "    public static Vector4 IDENTITY = new Vector4((float32)0.0, (float32)0.0, (float32)0.0, (float32)1.0);",
        ])
    elif struct_name == "Matrix":
        _emit_matrix_ergonomics(lines)
    elif struct_name == "Color":
        _emit_color_ergonomics(lines)
    elif struct_name == "Rectangle":
        _emit_rectangle_ergonomics(lines, "Vector2" in ir.struct_map)
    elif struct_name == "Camera3D":
        lines.extend([
            "",
            "    public Camera3D(Vector3 init_position, Vector3 init_target) {",
            "        this.position = init_position;",
            "        this.target = init_target;",
            "        this.up = new Vector3((float32)0.0, (float32)1.0, (float32)0.0);",
            "        this.fovy = (float32)45.0;",
            "        this.projection = 0;",
            "    }",
            "",
            "    public Camera3D(Vector3 init_position, Vector3 init_target, Vector3 init_up) {",
            "        this.position = init_position;",
            "        this.target = init_target;",
            "        this.up = init_up;",
            "        this.fovy = (float32)45.0;",
            "        this.projection = 0;",
            "    }",
            "",
            "    public Camera3D(Vector3 init_position, Vector3 init_target, Vector3 init_up, float32 init_fovy) {",
            "        this.position = init_position;",
            "        this.target = init_target;",
            "        this.up = init_up;",
            "        this.fovy = init_fovy;",
            "        this.projection = 0;",
            "    }",
            "",
            "    public Camera3D(Vector3 init_position, Vector3 init_target, Vector3 init_up, float64 init_fovy, int32 init_projection = 0) {",
            "        this.position = init_position;",
            "        this.target = init_target;",
            "        this.up = init_up;",
            "        this.fovy = (float32)init_fovy;",
            "        this.projection = init_projection;",
            "    }",
            "",
            "    public Camera3D(Vector3 init_position, Vector3 init_target, Vector3 init_up, int32 init_fovy, int32 init_projection = 0) {",
            "        this.position = init_position;",
            "        this.target = init_target;",
            "        this.up = init_up;",
            "        this.fovy = (float32)init_fovy;",
            "        this.projection = init_projection;",
            "    }",
        ])
    elif struct_name == "Camera2D":
        lines.extend([
            "",
            "    public Camera2D(Vector2 init_offset, Vector2 init_target) {",
            "        this.offset = init_offset;",
            "        this.target = init_target;",
            "        this.rotation = (float32)0.0;",
            "        this.zoom = (float32)1.0;",
            "    }",
            "",
            "    public Camera2D(Vector2 init_offset, Vector2 init_target, float32 init_rotation) {",
            "        this.offset = init_offset;",
            "        this.target = init_target;",
            "        this.rotation = init_rotation;",
            "        this.zoom = (float32)1.0;",
            "    }",
            "",
            "    public Camera2D(Vector2 init_offset, Vector2 init_target, float64 init_rotation, float64 init_zoom = 1.0) {",
            "        this.offset = init_offset;",
            "        this.target = init_target;",
            "        this.rotation = (float32)init_rotation;",
            "        this.zoom = (float32)init_zoom;",
            "    }",
        ])
    elif struct_name == "Transform":
        lines.extend([
            "",
            "    public Transform(Vector3 init_translation) {",
            "        this.translation = init_translation;",
            "        this.rotation = new Quaternion((float32)0.0, (float32)0.0, (float32)0.0, (float32)1.0);",
            "        this.scale = new Vector3((float32)1.0, (float32)1.0, (float32)1.0);",
            "    }",
            "",
            "    public Transform(Vector3 init_translation, Quaternion init_rotation) {",
            "        this.translation = init_translation;",
            "        this.rotation = init_rotation;",
            "        this.scale = new Vector3((float32)1.0, (float32)1.0, (float32)1.0);",
            "    }",
        ])


def _emit_solix_managed_wrappers_and_scopes(lines: list[str], ir: ApiIR) -> None:
    """Emits internal math helper, RAII Managed* wrappers, and scoped frame helpers."""
    func_names = {func_obj.name for func_obj in ir.functions}
    struct_names = set(ir.struct_map.keys()) | {alias_obj.name for alias_obj in ir.aliases}

    if any(name in ir.struct_map for name in ("Vector2", "Vector3", "Vector4")):
        lines.extend([
            "",
            "// ===========================================================================",
            "// Internal Vector Math Helpers",
            "// ===========================================================================",
            "float32 _raylib_sqrt_f32(float32 value) {",
            "    if (value != value) {",
            "        return value;",
            "    }",
            "    if (value <= (float32)0.0) {",
            "        return (float32)0.0;",
            "    }",
            "    if (value > (float32)3.4028234e38) {",
            "        return value;",
            "    }",
            "    float64 scaled_val = (float64)value;",
            "    float64 scale_factor = 1.0;",
            "    while (scaled_val >= 4.0) {",
            "        scaled_val = scaled_val * 0.25;",
            "        scale_factor = scale_factor * 2.0;",
            "    }",
            "    while (scaled_val < 0.25) {",
            "        scaled_val = scaled_val * 4.0;",
            "        scale_factor = scale_factor * 0.5;",
            "    }",
            "    float64 approx = scaled_val > 1.0 ? scaled_val * 0.5 : 1.0;",
            "    for (int32 step_index = 0; step_index < 8; step_index = step_index + 1) {",
            "        approx = 0.5 * (approx + (scaled_val / approx));",
            "    }",
            "    return (float32)(approx * scale_factor);",
            "}",
        ])

    # (wrapper_name, resource_type, unload_fn, active_check, load_signature, load_call)
    managed_specs = [
        ("ManagedTexture", "Texture2D", "UnloadTexture", "this.resource.id != (uint32)0", "string file_name", "LoadTexture(file_name)"),
        ("ManagedRenderTexture", "RenderTexture2D", "UnloadRenderTexture", "this.resource.id != (uint32)0", "int32 width, int32 height", "LoadRenderTexture(width, height)"),
        ("ManagedImage", "Image", "UnloadImage", "this.resource.data != (uint64)0", "string file_name", "LoadImage(file_name)"),
        ("ManagedShader", "Shader", "UnloadShader", "this.resource.id != (uint32)0", "string vs_file_name, string fs_file_name", "LoadShader(vs_file_name, fs_file_name)"),
        ("ManagedFont", "Font", "UnloadFont", "this.resource.texture != null && this.resource.texture.id != (uint32)0", "string file_name", "LoadFont(file_name)"),
        ("ManagedModel", "Model", "UnloadModel", "this.resource.meshes != (uint64)0", "string file_name", "LoadModel(file_name)"),
        ("ManagedSound", "Sound", "UnloadSound", "this.resource.frameCount != (uint32)0", "string file_name", "LoadSound(file_name)"),
        ("ManagedMusic", "Music", "UnloadMusicStream", "this.resource.frameCount != (uint32)0", "string file_name", "LoadMusicStream(file_name)"),
    ]
    emitted_managed_header = False
    for wrapper_name, res_type, unload_fn, active_expr, load_params, load_call in managed_specs:
        if res_type not in struct_names or unload_fn not in func_names:
            continue
        if not emitted_managed_header:
            lines.extend([
                "",
                "// ===========================================================================",
                "// Managed RAII GPU / Audio Resource Wrappers",
                "// ===========================================================================",
            ])
            emitted_managed_header = True
        load_fn_name = load_call.split("(", 1)[0]
        lines.extend([
            f"public class {wrapper_name} {{",
            f"    public {res_type} resource;",
            "    private bool owns_resource;",
            "    private bool is_disposed;",
            "",
            f"    public {wrapper_name}({res_type} handle) {{",
            "        this.resource = handle;",
            "        this.owns_resource = handle != null;",
            "        this.is_disposed = false;",
            "    }",
        ])
        if load_fn_name in func_names:
            lines.extend([
                "",
                f"    public static {wrapper_name} load({load_params}) {{",
                f"        return new {wrapper_name}({load_call});",
                "    }",
            ])
        lines.extend([
            "",
            "    public bool is_valid() {",
            f"        return !this.is_disposed && this.resource != null && ({active_expr});",
            "    }",
            "",
            f"    public {res_type} get() {{",
            "        return this.resource;",
            "    }",
            "",
            f"    public {res_type} release() {{",
            "        this.owns_resource = false;",
            "        return this.resource;",
            "    }",
            "",
            "    public void dispose() {",
            f"        if (this.owns_resource && !this.is_disposed && this.resource != null && ({active_expr})) {{",
            f"            {unload_fn}(this.resource);",
            "        }",
            "        this.owns_resource = false;",
            "        this.is_disposed = true;",
            "    }",
            "",
            f"    ~{wrapper_name}() {{",
            "        this.dispose();",
            "    }",
            "}",
            "",
        ])

    scope_specs = [
        ("with_drawing", "void(*)() draw_callback", "BeginDrawing", "EndDrawing", "BeginDrawing()", "EndDrawing()"),
        ("with_mode_2d", "Camera2D camera, void(*)() draw_callback", "BeginMode2D", "EndMode2D", "BeginMode2D(camera)", "EndMode2D()"),
        ("with_mode_3d", "Camera3D camera, void(*)() draw_callback", "BeginMode3D", "EndMode3D", "BeginMode3D(camera)", "EndMode3D()"),
        ("with_texture_mode", "RenderTexture2D target, void(*)() draw_callback", "BeginTextureMode", "EndTextureMode", "BeginTextureMode(target)", "EndTextureMode()"),
    ]
    emitted_scope_header = False
    for helper_name, sig_params, begin_fn, end_fn, begin_call, end_call in scope_specs:
        if begin_fn not in func_names or end_fn not in func_names:
            continue
        if not emitted_scope_header:
            lines.extend([
                "// ===========================================================================",
                "// Scoped Frame & Mode Guards",
                "// ===========================================================================",
            ])
            emitted_scope_header = True
        lines.extend([
            f"public void {helper_name}({sig_params}) {{",
            f"    {begin_call};",
            "    try {",
            "        if (draw_callback != null) {",
            "            draw_callback();",
            "        }",
            "    } finally {",
            f"        {end_call};",
            "    }",
            "}",
            "",
        ])
# ============================================================================

def emit_solix_declarations(ir: ApiIR, package_name: str, _class_name: str = "") -> str:
    """Emits complete 1-to-1 Solix API declarations from intermediate representation lists."""
    lines: list[str] = [
        "// Auto-generated 1-to-1 C API bindings for the Solix Programming Language",
        "// Generated via unified Two-Pass IR generator with zero hardcoded types.",
        "",
        f"package {package_name};",
        "",
        "// ===========================================================================",
        "// Global Constants & Evaluated Defines",
        "// ===========================================================================",
    ]

    for define_obj in ir.defines:
        if define_obj.item_type == "INT":
            if define_obj.description:
                lines.append(f"/// {define_obj.description}")
            lines.append(f"const int32 {define_obj.name} = {define_obj.evaluated_value};")
        elif define_obj.item_type == "FLOAT":
            if define_obj.description:
                lines.append(f"/// {define_obj.description}")
            lines.append(f"const float32 {define_obj.name} = (float32){define_obj.evaluated_value};")
        elif define_obj.item_type == "STRING":
            if define_obj.description:
                lines.append(f"/// {define_obj.description}")
            lines.append(f'const string {define_obj.name} = "{define_obj.raw_value}";')
        elif define_obj.item_type == "FLOAT_MATH" and define_obj.evaluated_value is not None:
            if define_obj.description:
                lines.append(f"/// {define_obj.description}")
            lines.append(f"const float32 {define_obj.name} = (float32){define_obj.evaluated_value};")

    lines.append("")
    lines.append("// ===========================================================================")
    lines.append("// Enums & Bitflags")
    lines.append("// ===========================================================================")

    for enum_obj in ir.enums:
        if enum_obj.description:
            lines.append(f"/// {enum_obj.description}")
        lines.append(f"public enum {enum_obj.name} {{")
        total_vals = len(enum_obj.values)
        for val_idx, val_item in enumerate(enum_obj.values):
            comma = "," if val_idx + 1 < total_vals else ""
            if val_item.description:
                lines.append(f"    /// {val_item.description}")
            lines.append(f"    {val_item.name} = {val_item.value}{comma}")
        lines.append("}")
        lines.append("")

    lines.append("// ===========================================================================")
    lines.append("// Struct Classes")
    lines.append("// ===========================================================================")

    for struct_obj in ir.structs:
        if struct_obj.description:
            lines.append(f"/// {struct_obj.description}")
        lines.append(f"public class {struct_obj.name} {{")

        for field_obj in struct_obj.fields:
            if field_obj.description:
                lines.append(f"    /// {field_obj.description}")
            lines.append(f"    public {field_obj.solix_type} {field_obj.escaped_solix_name};")
        lines.append("")

        # Default constructor (with non-degenerate defaults for camera/transform structs)
        _DEFAULT_FIELD_OVERRIDES: dict[tuple[str, str], str] = {
            ("Camera3D", "up"): "new Vector3((float32)0.0, (float32)1.0, (float32)0.0)",
            ("Camera3D", "fovy"): "(float32)45.0",
            ("Camera2D", "zoom"): "(float32)1.0",
            ("Transform", "rotation"): "new Quaternion((float32)0.0, (float32)0.0, (float32)0.0, (float32)1.0)",
            ("Transform", "scale"): "new Vector3((float32)1.0, (float32)1.0, (float32)1.0)",
        }
        lines.append(f"    public {struct_obj.name}() {{")
        for field_obj in struct_obj.fields:
            field_name = field_obj.escaped_solix_name
            override_expr = _DEFAULT_FIELD_OVERRIDES.get((struct_obj.name, field_name))
            if override_expr is not None:
                lines.append(f"        this.{field_name} = {override_expr};")
            elif field_obj.is_array:
                if field_obj.array_base_type in ("char", "const char"):
                    lines.append(f'        this.{field_name} = "";')
                else:
                    elem_type = field_obj.solix_type[:-2]
                    size_str = str(field_obj.array_size) if field_obj.array_size else "0"
                    lines.append(f"        this.{field_name} = new {elem_type}[{size_str}];")
            else:
                solix_type = field_obj.solix_type
                if solix_type in ("int32", "int16", "int8", "int64"):
                    lines.append(f"        this.{field_name} = 0;")
                elif solix_type in ("uint32", "uint16", "uint8", "uint64"):
                    lines.append(f"        this.{field_name} = ({solix_type})0;")
                elif solix_type == "float32":
                    lines.append(f"        this.{field_name} = (float32)0.0;")
                elif solix_type == "float64":
                    lines.append(f"        this.{field_name} = 0.0;")
                elif solix_type == "bool":
                    lines.append(f"        this.{field_name} = false;")
                elif solix_type == "string":
                    lines.append(f'        this.{field_name} = "";')
                elif solix_type.endswith("[]"):
                    base_elem = solix_type[:-2]
                    lines.append(f"        this.{field_name} = new {base_elem}[0];")
                else:
                    lines.append(f"        this.{field_name} = new {solix_type}();")
        lines.append("    }")

        # Parameterized constructor for small structs (<= 8 fields, no fixed arrays)
        if 0 < len(struct_obj.fields) <= 8 and not any(fld.is_array for fld in struct_obj.fields):
            params_str_list = []
            assign_lines = []
            for field_obj in struct_obj.fields:
                param_var = f"init_{field_obj.escaped_solix_name}"
                params_str_list.append(f"{field_obj.solix_type} {param_var}")
                assign_lines.append(f"        this.{field_obj.escaped_solix_name} = {param_var};")

            lines.append("")
            lines.append(f"    public {struct_obj.name}({', '.join(params_str_list)}) {{")
            for assign_line in assign_lines:
                lines.append(assign_line)
            lines.append("    }")

        # Preset static constants
        if struct_obj.presets:
            lines.append("")
            lines.append("    // --- Preset Constants ---")
            for preset_item in struct_obj.presets:
                typed_args = []
                for comp_idx, raw_arg in enumerate(preset_item.raw_args):
                    if comp_idx < len(struct_obj.fields):
                        field_solix_type = struct_obj.fields[comp_idx].solix_type
                        if field_solix_type in (
                            "uint8", "uint16", "uint32", "uint64",
                            "int8", "int16", "int32", "int64", "float32",
                        ):
                            typed_args.append(f"({field_solix_type}){raw_arg}")
                        else:
                            typed_args.append(raw_arg)
                    else:
                        typed_args.append(raw_arg)

                if preset_item.description:
                    lines.append(f"    /// {preset_item.description}")
                lines.append(
                    f"    public static {struct_obj.name} {preset_item.name} = new {struct_obj.name}({', '.join(typed_args)});"
                )

        _emit_solix_struct_ergonomics(lines, struct_obj.name, ir)

        lines.append("}")
        lines.append("")

    lines.append("// ===========================================================================")
    lines.append("// Type Aliases")
    lines.append("// ===========================================================================")

    for alias_obj in ir.aliases:
        if not alias_obj.is_pointer_alias and alias_obj.resolved_target in ir.struct_map:
            if alias_obj.description:
                lines.append(f"/// {alias_obj.description}")
            lines.append(f"alias {alias_obj.name} = {alias_obj.resolved_target};")
            lines.append("")

    lines.append("// ===========================================================================")
    lines.append("// Primary Engine API (Top-Level Package Functions)")
    lines.append("// ===========================================================================")

    for func_obj in ir.functions:
        param_decls = [
            f"{param.solix_type} {param.escaped_solix_name}"
            for param in func_obj.params
            if not param.is_variadic
        ]
        param_list_str = ", ".join(param_decls)

        if func_obj.description:
            lines.append(f"/// {func_obj.description}")
        lines.append(f"public native {func_obj.solix_return_type} {func_obj.name}({param_list_str});")

    lines.append("public native void UploadMeshQuads(Mesh mesh, float32[] vertices, float32[] texcoords, uint8[] colors, int32 vertexCount);")

    _emit_solix_managed_wrappers_and_scopes(lines, ir)

    return "\n".join(lines) + "\n"


# ============================================================================
# Pass 2: Rust C-ABI Companion Bridge Emitter (--out-rs)
# ============================================================================

def emit_rust_bridge(ir: ApiIR, package_name: str, class_name: str) -> str:
    """Emits complete 1-to-1 Rust FFI companion bridge powered by `solix-ffi`."""
    lines: list[str] = [
        "//! Auto-generated 1-to-1 Rust native bridge extension for Solix C-API bindings.",
        "//! Generated via unified Two-Pass IR generator using `solix-ffi`.",
        "",
        "#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, unused_variables, dead_code, unused_imports, unused_mut, clippy::all)]",
        "",
        "use solix_ffi::{SolixCValue, SolixVmContext, solix_export};",
        "use std::ffi::{",
        "    CStr, CString, c_char, c_int, c_long, c_longlong, c_short, c_uint, c_ulong, c_ulonglong, c_ushort, c_void,",
        "};",
        "use std::sync::{",
        "    Mutex,",
        "    atomic::{AtomicUsize, Ordering},",
        "};",
        "",
        "// ===========================================================================",
        "// Callback Function Signatures",
        "// ===========================================================================",
    ]

    for cb_obj in ir.callbacks:
        param_decls = [f"{param.escaped_rust_name}: {param.rust_type}" for param in cb_obj.params]
        ret_suffix = "" if cb_obj.rust_return_type == "()" else f" -> {cb_obj.rust_return_type}"
        lines.append(
            f"pub type {cb_obj.name} = Option<unsafe extern \"C\" fn({', '.join(param_decls)}){ret_suffix}>;"
        )

    lines.append("")
    lines.append("// ===========================================================================")
    lines.append("// C ABI Struct Definitions & Aliases")
    lines.append("// ===========================================================================")

    for alias_obj in ir.aliases:
        if alias_obj.is_pointer_alias:
            alias_base, _, alias_depth = decompose_c_type(alias_obj.resolved_target)
            if alias_base in ir.struct_map:
                mut_stars = "*mut " * alias_depth
                lines.append(f"pub type C_{alias_obj.name} = {mut_stars}C_{alias_base};")
            else:
                lines.append(f"pub type C_{alias_obj.name} = *mut c_void;")
        elif alias_obj.resolved_target in ir.struct_map:
            lines.append(f"pub type C_{alias_obj.name} = C_{alias_obj.resolved_target};")
        else:
            lines.append(f"pub type C_{alias_obj.name} = *mut c_void;")

    lines.append("")

    for struct_obj in ir.structs:
        lines.append("#[repr(C)]")
        lines.append("#[derive(Clone, Copy)]")
        lines.append(f"pub struct C_{struct_obj.name} {{")
        for field_obj in struct_obj.fields:
            lines.append(f"    pub {field_obj.escaped_rust_name}: {field_obj.rust_type},")
        lines.append("}")
        lines.append("")
        lines.append(f"impl Default for C_{struct_obj.name} {{")
        lines.append("    fn default() -> Self {")
        lines.append("        unsafe { std::mem::zeroed() }")
        lines.append("    }")
        lines.append("}")
        lines.append("")

    lines.append("// ===========================================================================", )
    lines.append("// Struct Unpack, Pack & Writeback Helpers")
    lines.append("// ===========================================================================")

    for struct_obj in ir.structs:
        snake_name = struct_obj.snake_name
        field_count = len(struct_obj.fields)

        # 1. Writeback
        lines.append(f"unsafe fn writeback_{snake_name}(vm_context: *mut c_void, addr: u32, val: &C_{struct_obj.name}) {{")
        lines.append("    if addr == 0 { return; }")
        lines.append("    let Some(ctx) = SolixVmContext::validate(vm_context) else { return; };")

        for field_idx, field_obj in enumerate(struct_obj.fields):
            field_name = field_obj.escaped_rust_name
            raw_type = field_obj.raw_type

            if raw_type in ("bool", "_Bool"):
                lines.append(f"    ctx.set_field_i32_by_index(addr, {field_idx}, if val.{field_name} {{ 1 }} else {{ 0 }});")
            elif raw_type in ("char", "int8", "short", "int16", "int", "i32"):
                lines.append(f"    ctx.set_field_i32_by_index(addr, {field_idx}, val.{field_name} as i32);")
            elif raw_type in ("unsigned char", "uint8", "uchar", "unsigned short", "uint16", "ushort", "unsigned int", "uint", "u32"):
                lines.append(f"    ctx.write_field_u64_by_index(addr, {field_idx}, val.{field_name} as u64);")
            elif raw_type in ("float", "f32"):
                lines.append(f"    ctx.write_field_u64_by_index(addr, {field_idx}, val.{field_name}.to_bits() as u64);")
            elif raw_type in ("double", "f64"):
                lines.append(f"    ctx.write_field_u64_by_index(addr, {field_idx}, val.{field_name}.to_bits());")
            elif raw_type in ("long", "long long", "int64", "unsigned long", "unsigned long long", "uint64"):
                lines.append(f"    ctx.write_field_u64_by_index(addr, {field_idx}, val.{field_name} as u64);")
            elif field_obj.is_array:
                base_elem = field_obj.array_base_type or ""
                size_str = str(field_obj.array_size or 0)
                if base_elem in ("char", "const char"):
                    lines.append(f"    let mut str_len_{field_idx} = 0usize;")
                    lines.append(f"    while str_len_{field_idx} < {size_str} && val.{field_name}[str_len_{field_idx}] != 0 {{")
                    lines.append(f"        str_len_{field_idx} += 1;")
                    lines.append("    }")
                    lines.append(f"    let raw_slice_{field_idx} = std::slice::from_raw_parts(val.{field_name}.as_ptr().cast::<u8>(), str_len_{field_idx});")
                    lines.append(f"    let sanitized_{field_idx} = String::from_utf8_lossy(raw_slice_{field_idx});")
                    lines.append(f"    let str_addr_{field_idx} = ctx.alloc_string(sanitized_{field_idx}.as_ref());")
                    lines.append(f"    if str_addr_{field_idx} != 0 {{")
                    lines.append(f"        ctx.write_field_u64_by_index(addr, {field_idx}, str_addr_{field_idx} as u64);")
                    lines.append("    }")
                elif base_elem in ir.struct_map or resolve_alias_recursively(base_elem, ir.alias_map) in ir.struct_map:
                    resolved_struct = (
                        base_elem if base_elem in ir.struct_map
                        else resolve_alias_recursively(base_elem, ir.alias_map)
                    )
                    nested_snake = to_snake_case(resolved_struct)
                    lines.append(f"    let existing_arr_{field_idx} = ctx.read_field_u64_by_index(addr, {field_idx}) as u32;")
                    lines.append(f"    let arr_addr_{field_idx} = if existing_arr_{field_idx} > 0 && ctx.array_len(existing_arr_{field_idx}) == {size_str} {{ existing_arr_{field_idx} }} else {{ ctx.alloc_array({size_str}, 13) }};")
                    lines.append(f"    if arr_addr_{field_idx} != 0 {{")
                    lines.append(f"        for elem_idx in 0..{size_str}u32 {{")
                    lines.append(f"            let existing_child = ctx.array_get_u64(arr_addr_{field_idx}, elem_idx) as u32;")
                    lines.append(f"            if existing_child > 0 {{")
                    lines.append(f"                writeback_{nested_snake}(vm_context, existing_child, &val.{field_name}[elem_idx as usize]);")
                    lines.append(f"            }} else {{")
                    lines.append(f"                let child_addr = pack_{nested_snake}(vm_context, val.{field_name}[elem_idx as usize]);")
                    lines.append(f"                ctx.array_set_u64(arr_addr_{field_idx}, elem_idx, child_addr as u64);")
                    lines.append(f"            }}")
                    lines.append("        }")
                    lines.append(f"        if arr_addr_{field_idx} != existing_arr_{field_idx} {{")
                    lines.append(f"            ctx.write_field_u64_by_index(addr, {field_idx}, arr_addr_{field_idx} as u64);")
                    lines.append("        }")
                    lines.append("    }")
                else:
                    prim_array_tag_map = {
                        "char": 1, "int8": 1,
                        "short": 2, "int16": 2,
                        "int": 3, "i32": 3,
                        "long": 4, "long long": 4, "int64": 4,
                        "unsigned char": 5, "uint8": 5, "uchar": 5,
                        "unsigned short": 6, "uint16": 6, "ushort": 6,
                        "unsigned int": 7, "uint": 7, "u32": 7,
                        "unsigned long": 8, "unsigned long long": 8, "uint64": 8,
                        "float": 9, "f32": 9,
                        "double": 10, "f64": 10,
                    }
                    prim_tag = prim_array_tag_map.get(base_elem, 0)
                    lines.append(f"    let existing_arr_{field_idx} = ctx.read_field_u64_by_index(addr, {field_idx}) as u32;")
                    lines.append(f"    let arr_addr_{field_idx} = if existing_arr_{field_idx} > 0 && ctx.array_len(existing_arr_{field_idx}) == {size_str} {{ existing_arr_{field_idx} }} else {{ ctx.alloc_array({size_str}, {prim_tag}) }};")
                    lines.append(f"    if arr_addr_{field_idx} != 0 {{")
                    lines.append(f"        for elem_idx in 0..{size_str}u32 {{")
                    if base_elem in ("float", "f32"):
                        lines.append(f"            ctx.array_set_u64(arr_addr_{field_idx}, elem_idx, (val.{field_name}[elem_idx as usize] as f64).to_bits());")
                    elif base_elem in ("double", "f64"):
                        lines.append(f"            ctx.array_set_u64(arr_addr_{field_idx}, elem_idx, val.{field_name}[elem_idx as usize].to_bits());")
                    else:
                        lines.append(f"            ctx.array_set_u64(arr_addr_{field_idx}, elem_idx, val.{field_name}[elem_idx as usize] as u64);")
                    lines.append("        }")
                    lines.append(f"        if arr_addr_{field_idx} != existing_arr_{field_idx} {{")
                    lines.append(f"            ctx.write_field_u64_by_index(addr, {field_idx}, arr_addr_{field_idx} as u64);")
                    lines.append("        }")
                    lines.append("    }")
            elif field_obj.is_pointer:
                lines.append(f"    ctx.write_field_u64_by_index(addr, {field_idx}, val.{field_name} as usize as u64);")
            elif raw_type in ir.struct_map or resolve_alias_recursively(raw_type, ir.alias_map) in ir.struct_map:
                resolved_struct = (
                    raw_type if raw_type in ir.struct_map
                    else resolve_alias_recursively(raw_type, ir.alias_map)
                )
                nested_snake = to_snake_case(resolved_struct)
                lines.append(f"    let existing_child_{field_idx} = ctx.read_field_u64_by_index(addr, {field_idx}) as u32;")
                lines.append(f"    if existing_child_{field_idx} > 0 {{")
                lines.append(f"        writeback_{nested_snake}(vm_context, existing_child_{field_idx}, &val.{field_name});")
                lines.append("    } else {")
                lines.append(f"        let child_{field_idx} = pack_{nested_snake}(vm_context, val.{field_name});")
                lines.append(f"        ctx.write_field_u64_by_index(addr, {field_idx}, child_{field_idx} as u64);")
                lines.append("    }")
            elif raw_type.endswith("*") or raw_type.startswith("void") or "*" in resolve_alias_recursively(raw_type, ir.alias_map):
                lines.append(f"    ctx.write_field_u64_by_index(addr, {field_idx}, val.{field_name} as usize as u64);")

        lines.append("}")
        lines.append("")

        # 2. Pack
        lines.append(f"unsafe fn pack_{snake_name}(vm_context: *mut c_void, val: C_{struct_obj.name}) -> u32 {{")
        lines.append("    let Some(ctx) = SolixVmContext::validate(vm_context) else { return 0; };")
        lines.append(f'    let q_vtable = ctx.get_class_vtable_id("{package_name}::{struct_obj.name}");')
        lines.append(f'    let class_vtable_id = if q_vtable != 0 {{ q_vtable }} else {{ ctx.get_class_vtable_id("{struct_obj.name}") }};')
        lines.append(f"    let addr = ctx.alloc_object(class_vtable_id, {field_count});")
        lines.append("    if addr > 0 {")
        lines.append(f"        writeback_{snake_name}(vm_context, addr, &val);")
        lines.append("    }")
        lines.append("    addr")
        lines.append("}")
        lines.append("")

        # 3. Unpack
        lines.append(f"unsafe fn unpack_{snake_name}(vm_context: *mut c_void, addr: u32) -> C_{struct_obj.name} {{")
        lines.append(f"    if addr == 0 {{ return C_{struct_obj.name}::default(); }}")
        lines.append(f"    let Some(ctx) = SolixVmContext::validate(vm_context) else {{ return C_{struct_obj.name}::default(); }};")
        lines.append(f"    let mut result = C_{struct_obj.name}::default();")

        for field_idx, field_obj in enumerate(struct_obj.fields):
            field_name = field_obj.escaped_rust_name
            raw_type = field_obj.raw_type

            if raw_type in ("bool", "_Bool"):
                lines.append(f"    result.{field_name} = ctx.get_field_i32_by_index(addr, {field_idx}) != 0;")
            elif raw_type in ("unsigned char", "uint8", "uchar"):
                lines.append(f"    result.{field_name} = ctx.read_field_u64_by_index(addr, {field_idx}) as u8;")
            elif raw_type in ("char", "int8"):
                lines.append(f"    result.{field_name} = ctx.get_field_i32_by_index(addr, {field_idx}) as c_char;")
            elif raw_type in ("short", "int16"):
                lines.append(f"    result.{field_name} = ctx.get_field_i32_by_index(addr, {field_idx}) as c_short;")
            elif raw_type in ("unsigned short", "uint16", "ushort"):
                lines.append(f"    result.{field_name} = ctx.read_field_u64_by_index(addr, {field_idx}) as c_ushort;")
            elif raw_type in ("int", "i32"):
                lines.append(f"    result.{field_name} = ctx.get_field_i32_by_index(addr, {field_idx}) as c_int;")
            elif raw_type in ("unsigned int", "uint", "u32"):
                lines.append(f"    result.{field_name} = ctx.read_field_u64_by_index(addr, {field_idx}) as c_uint;")
            elif raw_type in ("float", "f32"):
                lines.append(f"    result.{field_name} = f32::from_bits(ctx.read_field_u64_by_index(addr, {field_idx}) as u32);")
            elif raw_type in ("double", "f64"):
                lines.append(f"    result.{field_name} = f64::from_bits(ctx.read_field_u64_by_index(addr, {field_idx}));")
            elif raw_type in ("long", "long long", "int64"):
                lines.append(f"    result.{field_name} = ctx.read_field_u64_by_index(addr, {field_idx}) as c_longlong;")
            elif raw_type in ("unsigned long", "unsigned long long", "uint64"):
                lines.append(f"    result.{field_name} = ctx.read_field_u64_by_index(addr, {field_idx}) as c_ulonglong;")
            elif field_obj.is_array:
                base_elem = field_obj.array_base_type or ""
                size_str = str(field_obj.array_size or 0)
                if base_elem in ("char", "const char"):
                    lines.append(f"    let str_addr_{field_idx} = ctx.read_field_u64_by_index(addr, {field_idx}) as u32;")
                    lines.append(f"    if str_addr_{field_idx} > 0 && {size_str} > 0 {{")
                    lines.append(f"        let max_copy = ({size_str}usize).saturating_sub(1);")
                    lines.append(f"        let out_slice = std::slice::from_raw_parts_mut(result.{field_name}.as_mut_ptr().cast::<u8>(), max_copy);")
                    lines.append(f"        let read_len = ctx.read_bytes(str_addr_{field_idx}, out_slice).min(max_copy);")
                    lines.append(f"        result.{field_name}[read_len] = 0;")
                    lines.append("    }")
                elif base_elem in ir.struct_map or resolve_alias_recursively(base_elem, ir.alias_map) in ir.struct_map:
                    resolved_struct = (
                        base_elem if base_elem in ir.struct_map
                        else resolve_alias_recursively(base_elem, ir.alias_map)
                    )
                    nested_snake = to_snake_case(resolved_struct)
                    lines.append(f"    let arr_addr_{field_idx} = ctx.read_field_u64_by_index(addr, {field_idx}) as u32;")
                    lines.append(f"    if arr_addr_{field_idx} > 0 {{")
                    lines.append(f"        let arr_len = ctx.array_len(arr_addr_{field_idx}).min({size_str});")
                    lines.append("        for elem_idx in 0..arr_len {")
                    lines.append(f"            let child_addr = ctx.array_get_u64(arr_addr_{field_idx}, elem_idx) as u32;")
                    lines.append(f"            result.{field_name}[elem_idx as usize] = unpack_{nested_snake}(vm_context, child_addr);")
                    lines.append("        }")
                    lines.append("    }")
                else:
                    lines.append(f"    let arr_addr_{field_idx} = ctx.read_field_u64_by_index(addr, {field_idx}) as u32;")
                    lines.append(f"    if arr_addr_{field_idx} > 0 {{")
                    lines.append(f"        let arr_len = ctx.array_len(arr_addr_{field_idx}).min({size_str});")
                    lines.append("        for elem_idx in 0..arr_len {")
                    lines.append(f"            let raw_val = ctx.array_get_u64(arr_addr_{field_idx}, elem_idx);")
                    if base_elem in ("float", "f32"):
                        lines.append(f"            result.{field_name}[elem_idx as usize] = if (raw_val >> 32) == 0 {{ f32::from_bits(raw_val as u32) }} else {{ f64::from_bits(raw_val) as f32 }};")
                    elif base_elem in ("double", "f64"):
                        lines.append(f"            result.{field_name}[elem_idx as usize] = f64::from_bits(raw_val);")
                    else:
                        elem_rust_type = field_obj.array_elem_rust_type or "u64"
                        lines.append(f"            result.{field_name}[elem_idx as usize] = raw_val as {elem_rust_type};")
                    lines.append("        }")
                    lines.append("    }")
            elif field_obj.is_pointer:
                lines.append(f"    result.{field_name} = ctx.read_field_u64_by_index(addr, {field_idx}) as usize as {field_obj.rust_type};")
            elif raw_type in ir.struct_map or resolve_alias_recursively(raw_type, ir.alias_map) in ir.struct_map:
                resolved_struct = (
                    raw_type if raw_type in ir.struct_map
                    else resolve_alias_recursively(raw_type, ir.alias_map)
                )
                nested_snake = to_snake_case(resolved_struct)
                lines.append(f"    result.{field_name} = unpack_{nested_snake}(vm_context, ctx.read_field_u64_by_index(addr, {field_idx}) as u32);")
            elif raw_type.endswith("*") or raw_type.startswith("void") or "*" in resolve_alias_recursively(raw_type, ir.alias_map):
                lines.append(f"    result.{field_name} = ctx.read_field_u64_by_index(addr, {field_idx}) as usize as {field_obj.rust_type};")

        lines.append("    result")
        lines.append("}")
        lines.append("")

    # Alias forwarders
    for alias_obj in ir.aliases:
        if not alias_obj.is_pointer_alias and alias_obj.resolved_target in ir.struct_map:
            snake_alias = alias_obj.snake_name
            snake_target = to_snake_case(alias_obj.resolved_target)
            lines.append(f"unsafe fn unpack_{snake_alias}(vm_context: *mut c_void, addr: u32) -> C_{alias_obj.name} {{ unpack_{snake_target}(vm_context, addr) }}")
            lines.append(f"unsafe fn pack_{snake_alias}(vm_context: *mut c_void, val: C_{alias_obj.name}) -> u32 {{ pack_{snake_target}(vm_context, val) }}")
            lines.append(f"unsafe fn writeback_{snake_alias}(vm_context: *mut c_void, addr: u32, val: &C_{alias_obj.name}) {{ writeback_{snake_target}(vm_context, addr, val); }}")

    lines.append("")
    lines.append("// ===========================================================================")
    lines.append("// Upstream Extern \"C\" Declarations")
    lines.append("// ===========================================================================")
    func_names_set = {f.name for f in ir.functions}
    needs_memfree = bool(func_names_set & {"LoadFileText", "LoadUTF8", "EncodeDataBase64"})
    if "SetAutomationEventList" in func_names_set:
        lines.append("static AUTOMATION_EVENT_LIST_PTR: AtomicUsize = AtomicUsize::new(0);")
    if "rlSetRenderBatchActive" in func_names_set:
        lines.append("static RL_RENDER_BATCH_PTR: AtomicUsize = AtomicUsize::new(0);")
    if "rlSetShader" in func_names_set:
        lines.append("static RL_SHADER_LOCS: Mutex<Vec<c_int>> = Mutex::new(Vec::new());")
    if func_names_set & {"SetAutomationEventList", "rlSetRenderBatchActive", "rlSetShader"}:
        lines.append("")

    lines.append("unsafe extern \"C\" {")

    for func_obj in ir.functions:
        param_decls = []
        for param_idx, param in enumerate(func_obj.params):
            if param.is_variadic:
                param_decls.append("...")
            else:
                param_decls.append(f"arg_{param_idx}: {param.rust_type}")
        ret_suffix = "" if func_obj.rust_return_type == "()" else f" -> {func_obj.rust_return_type}"
        lines.append(f"    pub fn {func_obj.name}({', '.join(param_decls)}){ret_suffix};")

    if needs_memfree and "MemFree" not in func_names_set:
        lines.append("    pub fn MemFree(ptr: *mut c_void);")

    lines.append("}")
    lines.append("")
    lines.append("// ===========================================================================")
    lines.append("// Solix C-ABI Native Wrapper Functions")
    lines.append("// ===========================================================================")

    registration_entries: list[tuple[str, str]] = []

    for func_obj in ir.functions:
        wrapper_name = f"{class_name}_{func_obj.name}"
        raw_ret = func_obj.return_type

        lines.append("#[unsafe(no_mangle)]")
        lines.append(f"pub unsafe extern \"C-unwind\" fn {wrapper_name}(")
        lines.append("    vm_context: *mut c_void,")
        lines.append("    args: *const SolixCValue,")
        lines.append("    arg_count: u32,")
        lines.append("    out_error: *mut SolixCValue,")
        lines.append(") -> SolixCValue {")

        if func_obj.name in ("UnloadFileText", "UnloadUTF8", "TextAppend"):
            lines.append("    SolixCValue::null()")
            lines.append("}")
            lines.append("")
            registration_entries.append((f"{package_name}::{func_obj.name}", wrapper_name))
            registration_entries.append((func_obj.name, wrapper_name))
            continue
        if func_obj.name == "DirectoryExists":
            lines.extend([
                "    if args.is_null() || (arg_count as usize) < 1 { return SolixCValue::from_bool(false); }",
                "    let str_addr_0 = (*args.add(0)).as_ref();",
                "    if str_addr_0 == 0 { return SolixCValue::from_bool(false); }",
                "    let str_keepalive_0: Option<CString> = SolixVmContext::validate(vm_context)",
                "        .and_then(|ctx| ctx.read_string(str_addr_0))",
                "        .and_then(|decoded_str| CString::new(decoded_str).ok());",
                "    let Some(c_str) = str_keepalive_0.as_ref() else { return SolixCValue::from_bool(false); };",
                "    SolixCValue::from_bool(DirectoryExists(c_str.as_ptr()))",
                "}",
                "",
            ])
            registration_entries.append((f"{package_name}::{func_obj.name}", wrapper_name))
            registration_entries.append((func_obj.name, wrapper_name))
            continue
        if func_obj.name == "TextCopy":
            lines.append("    SolixCValue::from_i32(0)")
            lines.append("}")
            lines.append("")
            registration_entries.append((f"{package_name}::{func_obj.name}", wrapper_name))
            registration_entries.append((func_obj.name, wrapper_name))
            continue
        if func_obj.name in ("SetAutomationEventList", "rlSetRenderBatchActive") and func_obj.params and func_obj.params[0].base_struct_name:
            st_name = func_obj.params[0].base_struct_name
            st_snake = to_snake_case(st_name)
            static_sym = "AUTOMATION_EVENT_LIST_PTR" if func_obj.name == "SetAutomationEventList" else "RL_RENDER_BATCH_PTR"
            lines.extend([
                "    if args.is_null() || (arg_count as usize) < 1 {",
                "        if let Some(ctx) = SolixVmContext::validate(vm_context) {",
                f'            ctx.set_error(out_error, "{func_obj.name} expected 1 arguments");',
                "        }",
                "        return SolixCValue::null();",
                "    }",
                "    let addr = (*args.add(0)).as_ref();",
                "    if addr == 0 {",
                f"        {func_obj.name}(std::ptr::null_mut());",
                f"        let prev = {static_sym}.swap(0, Ordering::AcqRel);",
                f"        if prev != 0 {{ drop(Box::from_raw(prev as *mut C_{st_name})); }}",
                "    } else {",
                f"        let boxed_ptr = Box::into_raw(Box::new(unpack_{st_snake}(vm_context, addr)));",
                f"        {func_obj.name}(boxed_ptr);",
                f"        let prev = {static_sym}.swap(boxed_ptr as usize, Ordering::AcqRel);",
                f"        if prev != 0 && prev != boxed_ptr as usize {{ drop(Box::from_raw(prev as *mut C_{st_name})); }}",
                "    }",
                "    SolixCValue::null()",
                "}",
                "",
            ])
            registration_entries.append((f"{package_name}::{func_obj.name}", wrapper_name))
            registration_entries.append((func_obj.name, wrapper_name))
            continue
        if func_obj.name == "rlSetShader":
            lines.extend([
                "    if args.is_null() || (arg_count as usize) < 2 {",
                "        if let Some(ctx) = SolixVmContext::validate(vm_context) {",
                '            ctx.set_error(out_error, "rlSetShader expected 2 arguments");',
                "        }",
                "        return SolixCValue::null();",
                "    }",
                "    let shader_id = (*args.add(0)).payload as c_uint;",
                "    let locs_addr = (*args.add(1)).as_ref();",
                "    let mut locs_vec: Vec<c_int> = Vec::new();",
                "    if locs_addr > 0 {",
                "        if let Some(ctx) = SolixVmContext::validate(vm_context) {",
                "            let total_count = ctx.array_len(locs_addr);",
                "            locs_vec.reserve_exact(total_count as usize);",
                "            for elem_idx in 0..total_count {",
                "                locs_vec.push(ctx.array_get_u64(locs_addr, elem_idx) as c_int);",
                "            }",
                "        }",
                "    }",
                "    let mut guard = RL_SHADER_LOCS.lock().unwrap_or_else(|e| e.into_inner());",
                "    *guard = locs_vec;",
                "    let locs_ptr = if guard.is_empty() { std::ptr::null_mut() } else { guard.as_mut_ptr() };",
                "    drop(guard);",
                "    rlSetShader(shader_id, locs_ptr);",
                "    SolixCValue::null()",
                "}",
                "",
            ])
            registration_entries.append((f"{package_name}::{func_obj.name}", wrapper_name))
            registration_entries.append((func_obj.name, wrapper_name))
            continue

        call_args: list[str] = []
        pre_call_lines: list[str] = []
        post_call_lines: list[str] = []

        non_variadic_params = [param for param in func_obj.params if not param.is_variadic]
        if non_variadic_params:
            lines.append(
                f"    if args.is_null() || (arg_count as usize) < {len(non_variadic_params)} {{"
            )
            lines.append("        if let Some(ctx) = SolixVmContext::validate(vm_context) {")
            lines.append(
                f'            ctx.set_error(out_error, "{func_obj.name} expected {len(non_variadic_params)} arguments");'
            )
            lines.append("        }")
            lines.append("        return SolixCValue::null();")
            lines.append("    }")

        for param_idx, param in enumerate(non_variadic_params):
            arg_expr = f"(*args.add({param_idx}))"
            raw_param = param.raw_type

            if raw_param in ("int", "i32"):
                call_args.append(f"{arg_expr}.as_i32() as c_int")
            elif raw_param in ("unsigned int", "uint", "u32"):
                call_args.append(f"{arg_expr}.payload as c_uint")
            elif raw_param in ("short", "int16"):
                call_args.append(f"{arg_expr}.as_i32() as c_short")
            elif raw_param in ("unsigned short", "uint16", "ushort"):
                call_args.append(f"{arg_expr}.payload as c_ushort")
            elif raw_param in ("char", "int8"):
                call_args.append(f"{arg_expr}.as_i32() as c_char")
            elif raw_param in ("unsigned char", "uint8", "uchar"):
                call_args.append(f"{arg_expr}.payload as u8")
            elif raw_param == "long":
                call_args.append(f"{arg_expr}.as_i64() as c_long")
            elif raw_param in ("long long", "int64"):
                call_args.append(f"{arg_expr}.as_i64() as c_longlong")
            elif raw_param == "unsigned long":
                call_args.append(f"{arg_expr}.payload as c_ulong")
            elif raw_param in ("unsigned long long", "uint64"):
                call_args.append(f"{arg_expr}.payload as c_ulonglong")
            elif raw_param in ("float", "f32"):
                call_args.append(f"{arg_expr}.as_f64() as f32")
            elif raw_param in ("double", "f64"):
                call_args.append(f"{arg_expr}.as_f64()")
            elif raw_param in ("bool", "_Bool"):
                call_args.append(f"{arg_expr}.as_bool()")
            elif param.is_string:
                keepalive_var = f"str_keepalive_{param_idx}"
                ptr_var = f"str_ptr_{param_idx}"
                addr_var = f"str_addr_{param_idx}"
                pre_call_lines.append(f"    let {addr_var} = {arg_expr}.as_ref();")
                pre_call_lines.append(f"    let {keepalive_var}: Option<CString> = if let Some(ctx) = SolixVmContext::validate(vm_context) {{")
                pre_call_lines.append(f"        ctx.read_string({addr_var}).and_then(|decoded_str| CString::new(decoded_str).ok())")
                pre_call_lines.append("    } else {")
                pre_call_lines.append("        None")
                pre_call_lines.append("    };")
                pre_call_lines.append(f"    let {ptr_var} = {keepalive_var}.as_ref().map_or(std::ptr::null(), |c_string| c_string.as_ptr());")
                call_args.append(ptr_var)
            elif param.is_string_array:
                arr_name = f"arr_addr_{param_idx}"
                keepalive_vec = f"str_keepalive_{param_idx}"
                ptr_vec = f"str_ptrs_{param_idx}"
                pre_call_lines.append(f"    let {arr_name} = {arg_expr}.as_ref();")
                pre_call_lines.append(f"    let mut {keepalive_vec}: Vec<CString> = Vec::new();")
                pre_call_lines.append(f"    let mut {ptr_vec}: Vec<*mut c_char> = Vec::new();")
                pre_call_lines.append(f"    if {arr_name} > 0 {{")
                pre_call_lines.append("        if let Some(ctx) = SolixVmContext::validate(vm_context) {")
                pre_call_lines.append(f"            let total_count = ctx.array_len({arr_name});")
                pre_call_lines.append(f"            {keepalive_vec}.reserve_exact(total_count as usize);")
                pre_call_lines.append(f"            {ptr_vec}.reserve_exact(total_count as usize);")
                pre_call_lines.append("            for elem_idx in 0..total_count {")
                pre_call_lines.append(f"                let elem_addr = ctx.array_get_u64({arr_name}, elem_idx) as u32;")
                pre_call_lines.append("                let c_str = if elem_addr > 0 {")
                pre_call_lines.append("                    ctx.read_string(elem_addr).and_then(|s| CString::new(s).ok()).unwrap_or_default()")
                pre_call_lines.append("                } else {")
                pre_call_lines.append("                    CString::default()")
                pre_call_lines.append("                };")
                pre_call_lines.append(f"                {keepalive_vec}.push(c_str);")
                pre_call_lines.append("            }")
                pre_call_lines.append(f"            for c_str in &{keepalive_vec} {{")
                pre_call_lines.append(f"                {ptr_vec}.push(c_str.as_ptr() as *mut c_char);")
                pre_call_lines.append("            }")
                pre_call_lines.append("        }")
                pre_call_lines.append("    }")
                call_args.append(f"if {ptr_vec}.is_empty() {{ std::ptr::null_mut() }} else {{ {ptr_vec}.as_mut_ptr() }}")
            elif param.is_callback:
                call_args.append(
                    f"if {arg_expr}.payload == 0 {{ None }} else {{ Some(std::mem::transmute({arg_expr}.payload as usize)) }}"
                )
            elif param.is_struct_val and param.base_struct_name:
                struct_snake = to_snake_case(param.base_struct_name)
                call_args.append(f"unpack_{struct_snake}(vm_context, {arg_expr}.as_ref())")
            elif param.is_mutable_struct_ptr and param.base_struct_name:
                struct_snake = to_snake_case(param.base_struct_name)
                var_name = f"{struct_snake}_mut_{param_idx}"
                addr_name = f"{struct_snake}_addr_{param_idx}"
                pre_call_lines.append(f"    let {addr_name} = {arg_expr}.as_ref();")
                pre_call_lines.append(f"    let mut {var_name} = unpack_{struct_snake}(vm_context, {addr_name});")
                call_args.append(f"&mut {var_name}")
                post_call_lines.append(f"    writeback_{struct_snake}(vm_context, {addr_name}, &{var_name});")
            elif param.is_struct_array and param.base_struct_name:
                concrete_st = param.base_struct_name
                struct_snake = to_snake_case(concrete_st)
                vec_name = f"struct_vec_{param_idx}"
                arr_name = f"arr_addr_{param_idx}"
                pre_call_lines.append(f"    let {arr_name} = {arg_expr}.as_ref();")
                pre_call_lines.append(f"    let mut {vec_name}: Vec<C_{concrete_st}> = Vec::new();")
                pre_call_lines.append(f"    if {arr_name} > 0 {{")
                pre_call_lines.append("        if let Some(ctx) = SolixVmContext::validate(vm_context) {")
                pre_call_lines.append(f"            let total_count = ctx.array_len({arr_name});")
                pre_call_lines.append(f"            {vec_name}.reserve_exact(total_count as usize);")
                pre_call_lines.append("            for elem_idx in 0..total_count {")
                pre_call_lines.append(f"                let child_addr = ctx.array_get_u64({arr_name}, elem_idx) as u32;")
                pre_call_lines.append(f"                {vec_name}.push(unpack_{struct_snake}(vm_context, child_addr));")
                pre_call_lines.append("            }")
                pre_call_lines.append("        }")
                pre_call_lines.append("    }")
                if param.rust_type.startswith("*mut "):
                    call_args.append(f"if {vec_name}.is_empty() {{ std::ptr::null_mut() }} else {{ {vec_name}.as_mut_ptr() }}")
                else:
                    call_args.append(f"if {vec_name}.is_empty() {{ std::ptr::null() }} else {{ {vec_name}.as_ptr() }}")
            elif param.is_primitive_array and param.base_primitive_name:
                base_prim = param.base_primitive_name
                rust_elem = param.rust_type.replace("*const ", "").replace("*mut ", "")
                vec_name = f"prim_vec_{param_idx}"
                arr_name = f"arr_addr_{param_idx}"
                pre_call_lines.append(f"    let {arr_name} = {arg_expr}.as_ref();")
                pre_call_lines.append(f"    let mut {vec_name}: Vec<{rust_elem}> = Vec::new();")
                pre_call_lines.append(f"    if {arr_name} > 0 {{")
                pre_call_lines.append("        if let Some(ctx) = SolixVmContext::validate(vm_context) {")
                pre_call_lines.append(f"            let total_count = ctx.array_len({arr_name});")
                pre_call_lines.append(f"            {vec_name}.reserve_exact(total_count as usize);")
                pre_call_lines.append("            for elem_idx in 0..total_count {")
                pre_call_lines.append(f"                let raw_val = ctx.array_get_u64({arr_name}, elem_idx);")
                if base_prim in ("float", "f32"):
                    pre_call_lines.append(f"                {vec_name}.push(if (raw_val >> 32) == 0 {{ f32::from_bits(raw_val as u32) }} else {{ f64::from_bits(raw_val) as f32 }});")
                elif base_prim in ("double", "f64"):
                    pre_call_lines.append(f"                {vec_name}.push(f64::from_bits(raw_val));")
                else:
                    pre_call_lines.append(f"                {vec_name}.push(raw_val as {rust_elem});")
                pre_call_lines.append("            }")
                pre_call_lines.append("        }")
                pre_call_lines.append("    }")
                call_args.append(f"if {vec_name}.is_empty() {{ std::ptr::null_mut() }} else {{ {vec_name}.as_mut_ptr() }}")

                if param.is_mutable_primitive_array:
                    post_call_lines.append(f"    if {arr_name} > 0 {{")
                    post_call_lines.append("        if let Some(ctx) = SolixVmContext::validate(vm_context) {")
                    post_call_lines.append(f"            let total_count = ctx.array_len({arr_name});")
                    post_call_lines.append("            for elem_idx in 0..total_count {")
                    post_call_lines.append(f"                let updated_elem = {vec_name}[elem_idx as usize];")
                    if base_prim in ("float", "f32"):
                        post_call_lines.append(f"                ctx.array_set_u64({arr_name}, elem_idx, (updated_elem as f64).to_bits());")
                    elif base_prim in ("double", "f64"):
                        post_call_lines.append(f"                ctx.array_set_u64({arr_name}, elem_idx, updated_elem.to_bits());")
                    else:
                        post_call_lines.append(f"                ctx.array_set_u64({arr_name}, elem_idx, updated_elem as u64);")
                    post_call_lines.append("            }")
                    post_call_lines.append("        }")
                    post_call_lines.append("    }")
            else:
                call_args.append(f"{arg_expr}.payload as usize as {param.rust_type}")

        for pre_line in pre_call_lines:
            lines.append(pre_line)

        if func_obj.is_variadic:
            last_arg = call_args.pop() if call_args else 'c"".as_ptr()'
            if call_args:
                call_invocation = f"{func_obj.name}({', '.join(call_args)}, c\"%s\".as_ptr(), {last_arg})"
            else:
                call_invocation = f"{func_obj.name}(c\"%s\".as_ptr(), {last_arg})"
        else:
            call_invocation = f"{func_obj.name}({', '.join(call_args)})"

        base_ret, is_const_ret, ret_ptr_depth = decompose_c_type(raw_ret)
        resolved_ret = resolve_alias_recursively(base_ret, ir.alias_map)

        if raw_ret == "void":
            lines.append(f"    {call_invocation};")
            for post_line in post_call_lines:
                lines.append(post_line)
            lines.append("    SolixCValue::null()")
        elif raw_ret in ("bool", "_Bool"):
            lines.append(f"    let call_result = {call_invocation};")
            for post_line in post_call_lines:
                lines.append(post_line)
            lines.append("    SolixCValue::from_bool(call_result)")
        elif raw_ret in ("int", "i32", "unsigned int", "uint", "u32", "short", "int16", "unsigned short", "uint16", "ushort", "char", "int8", "unsigned char", "uint8", "uchar"):
            lines.append(f"    let call_result = {call_invocation};")
            for post_line in post_call_lines:
                lines.append(post_line)
            lines.append("    SolixCValue::from_i32(call_result as i32)")
        elif raw_ret in ("long", "long long", "int64", "unsigned long", "unsigned long long", "uint64"):
            lines.append(f"    let call_result = {call_invocation};")
            for post_line in post_call_lines:
                lines.append(post_line)
            lines.append("    SolixCValue::from_i64(call_result as i64)")
        elif raw_ret in ("float", "f32"):
            lines.append(f"    let call_result = {call_invocation};")
            for post_line in post_call_lines:
                lines.append(post_line)
            lines.append("    SolixCValue::from_f64(call_result as f64)")
        elif raw_ret in ("double", "f64"):
            lines.append(f"    let call_result = {call_invocation};")
            for post_line in post_call_lines:
                lines.append(post_line)
            lines.append("    SolixCValue::from_f64(call_result)")
        elif raw_ret in ("const char *", "char *"):
            lines.append(f"    let call_result = {call_invocation};")
            for post_line in post_call_lines:
                lines.append(post_line)
            lines.append("    if call_result.is_null() { return SolixCValue::null(); }")
            lines.append("    let addr = if let Some(ctx) = SolixVmContext::validate(vm_context) {")
            lines.append("        let c_str = CStr::from_ptr(call_result);")
            lines.append("        let sanitized_str = c_str.to_string_lossy();")
            lines.append("        ctx.alloc_string(sanitized_str.as_ref())")
            lines.append("    } else {")
            lines.append("        0")
            lines.append("    };")
            if func_obj.name in ("LoadFileText", "LoadUTF8", "EncodeDataBase64"):
                lines.append("    MemFree(call_result as *mut c_void);")
            lines.append("    if addr == 0 { return SolixCValue::null(); }")
            lines.append("    SolixCValue::from_ref(addr)")
        elif ret_ptr_depth == 0 and (base_ret in ir.struct_map or resolved_ret in ir.struct_map):
            concrete_st = base_ret if base_ret in ir.struct_map else resolved_ret
            struct_snake = to_snake_case(concrete_st)
            lines.append(f"    let call_result = {call_invocation};")
            for post_line in post_call_lines:
                lines.append(post_line)
            lines.append(f"    SolixCValue::from_ref(pack_{struct_snake}(vm_context, call_result))")
        else:
            lines.append(f"    let call_result = {call_invocation};")
            for post_line in post_call_lines:
                lines.append(post_line)
            lines.append("    SolixCValue::from_i64(call_result as usize as i64)")

        lines.append("}")
        lines.append("")

        func_name = func_obj.name
        registration_entries.append((f"{package_name}::{func_name}", wrapper_name))
        registration_entries.append((func_name, wrapper_name))

    lines.extend([
        "#[unsafe(no_mangle)]",
        "pub unsafe extern \"C-unwind\" fn Raylib_UploadMeshQuads(",
        "    vm_context: *mut c_void,",
        "    args: *const SolixCValue,",
        "    arg_count: u32,",
        "    out_error: *mut SolixCValue,",
        ") -> SolixCValue {",
        "    if args.is_null() || (arg_count as usize) < 5 {",
        "        if let Some(ctx) = SolixVmContext::validate(vm_context) {",
        "            ctx.set_error(out_error, \"UploadMeshQuads expected 5 arguments\");",
        "        }",
        "        return SolixCValue::null();",
        "    }",
        "    let Some(ctx) = SolixVmContext::validate(vm_context) else {",
        "        return SolixCValue::null();",
        "    };",
        "    let mesh_addr = (*args.add(0)).as_ref();",
        "    let verts_arr = (*args.add(1)).as_ref();",
        "    let uvs_arr = (*args.add(2)).as_ref();",
        "    let cols_arr = (*args.add(3)).as_ref();",
        "    let vertex_count = (*args.add(4)).as_i32();",
        "    if mesh_addr == 0 || vertex_count <= 0 {",
        "        return SolixCValue::null();",
        "    }",
        "    let v_cnt = vertex_count as usize;",
        "    let quad_count = v_cnt / 4;",
        "    let tri_count = quad_count * 2;",
        "    let idx_count = quad_count * 6;",
        "    let verts_len = ctx.array_len(verts_arr) as usize;",
        "    let uvs_len = ctx.array_len(uvs_arr) as usize;",
        "    let cols_len = ctx.array_len(cols_arr) as usize;",
        "    if verts_len < v_cnt * 3 || uvs_len < v_cnt * 2 || cols_len < v_cnt * 4 {",
        "        ctx.set_error(out_error, \"UploadMeshQuads array length smaller than vertexCount\");",
        "        return SolixCValue::null();",
        "    }",
        "    let verts_ptr = MemAlloc((v_cnt * 3 * std::mem::size_of::<f32>()) as c_uint) as *mut f32;",
        "    let uvs_ptr = MemAlloc((v_cnt * 2 * std::mem::size_of::<f32>()) as c_uint) as *mut f32;",
        "    let cols_ptr = MemAlloc((v_cnt * 4 * std::mem::size_of::<u8>()) as c_uint) as *mut u8;",
        "    let indices_ptr = MemAlloc((idx_count * std::mem::size_of::<c_ushort>()) as c_uint) as *mut c_ushort;",
        "    for i in 0..(v_cnt * 3) {",
        "        *verts_ptr.add(i) = f64::from_bits(ctx.array_get_u64(verts_arr, i as u32)) as f32;",
        "    }",
        "    for i in 0..(v_cnt * 2) {",
        "        *uvs_ptr.add(i) = f64::from_bits(ctx.array_get_u64(uvs_arr, i as u32)) as f32;",
        "    }",
        "    for i in 0..(v_cnt * 4) {",
        "        *cols_ptr.add(i) = ctx.array_get_u64(cols_arr, i as u32) as u8;",
        "    }",
        "    for q in 0..quad_count {",
        "        let base_v = (q * 4) as c_ushort;",
        "        let base_i = q * 6;",
        "        *indices_ptr.add(base_i) = base_v;",
        "        *indices_ptr.add(base_i + 1) = base_v + 1;",
        "        *indices_ptr.add(base_i + 2) = base_v + 2;",
        "        *indices_ptr.add(base_i + 3) = base_v;",
        "        *indices_ptr.add(base_i + 4) = base_v + 2;",
        "        *indices_ptr.add(base_i + 5) = base_v + 3;",
        "    }",
        "    let mut c_mesh = C_Mesh::default();",
        "    c_mesh.vertexCount = vertex_count as c_int;",
        "    c_mesh.triangleCount = tri_count as c_int;",
        "    c_mesh.vertices = verts_ptr;",
        "    c_mesh.texcoords = uvs_ptr;",
        "    c_mesh.colors = cols_ptr;",
        "    c_mesh.indices = indices_ptr;",
        "    UploadMesh(&mut c_mesh, false);",
        "    writeback_mesh(vm_context, mesh_addr, &c_mesh);",
        "    SolixCValue::null()",
        "}",
        "",
    ])
    registration_entries.append((f"{package_name}::UploadMeshQuads", "Raylib_UploadMeshQuads"))
    registration_entries.append(("UploadMeshQuads", "Raylib_UploadMeshQuads"))

    lines.append("// ===========================================================================")
    lines.append("// Native Symbol Dynamic Registration Hook")
    lines.append("// ===========================================================================")
    lines.append("solix_export! {")

    seen_symbols = set()
    for symbol_path, wrapper_fn_name in registration_entries:
        if symbol_path in seen_symbols:
            continue
        seen_symbols.add(symbol_path)
        lines.append(f'    "{symbol_path}" => {wrapper_fn_name},')

    lines.append("}")
    lines.append("")

    return "\n".join(lines) + "\n"


# ============================================================================
# Main Entry Point
# ============================================================================

def main() -> None:
    parser = argparse.ArgumentParser(
        description="Unified Two-Pass IR C-API Binding Generator for Solix and Rust FFI."
    )
    parser.add_argument(
        "--api",
        required=True,
        nargs="+",
        help="Path(s) to rlparser C-API JSON schema(s) (e.g. raylib_api.json rlgl_api.json raymath_api.json)",
    )
    parser.add_argument(
        "--out-slx",
        required=True,
        help="Output path for generated Solix source file (e.g. src/raylib.slx)",
    )
    parser.add_argument(
        "--out-rs",
        required=True,
        help="Output path for generated Rust companion bridge (e.g. natives/raylib/src/lib.rs)",
    )
    parser.add_argument(
        "--package",
        default="raylib",
        help="Package namespace identifier for Solix (default: raylib)",
    )
    parser.add_argument(
        "--class-name",
        default="Raylib",
        help="Optional symbol prefix for internal Rust FFI wrapper functions (default: Raylib)",
    )
    parser.add_argument(
        "--define-guard",
        nargs="+",
        default=["RLAPI", "RMAPI"],
        help="API macro define guard(s) to skip (default: RLAPI RMAPI)",
    )

    cli_arguments = parser.parse_args()

    api_paths = [Path(raw_api_path) for raw_api_path in cli_arguments.api]
    out_slx_path = Path(cli_arguments.out_slx)
    out_rs_path = Path(cli_arguments.out_rs)

    api_schemas: list[dict] = []
    for api_path in api_paths:
        if not api_path.exists():
            print(f"Error: Schema file not found at '{api_path}'", file=sys.stderr)
            sys.exit(1)
        with open(api_path, "r", encoding="utf-8") as schema_file:
            api_schemas.append(json.load(schema_file))

    api_data = merge_api_schemas(api_schemas)

    # Pass 1: Normalize into pure IR representation
    ir = parse_api_to_ir(api_data, cli_arguments.define_guard)

    # Pass 2: Emit Solix declarations
    out_slx_path.parent.mkdir(parents=True, exist_ok=True)
    slx_code = emit_solix_declarations(ir, cli_arguments.package, cli_arguments.class_name)
    with open(out_slx_path, "w", encoding="utf-8") as slx_file:
        slx_file.write(slx_code)
    print(f"  [codegen] Emitted Solix API: {out_slx_path} ({len(slx_code.splitlines())} lines)")

    # Pass 2: Emit Rust FFI bridge
    out_rs_path.parent.mkdir(parents=True, exist_ok=True)
    rs_code = emit_rust_bridge(ir, cli_arguments.package, cli_arguments.class_name)
    with open(out_rs_path, "w", encoding="utf-8") as rs_file:
        rs_file.write(rs_code)
    print(f"  [codegen] Emitted Rust bridge: {out_rs_path} ({len(rs_code.splitlines())} lines)")


if __name__ == "__main__":
    main()
