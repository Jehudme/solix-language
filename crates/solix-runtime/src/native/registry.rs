//! Native foreign function interface and host Rust callback registry.

#![deny(unsafe_op_in_unsafe_fn)]

use crate::exceptions::RuntimeError;
use crate::native::ffi::{NativeCFunctionPtr, SuspendableNativeSpec};
use crate::value::Value;
use crate::vm::engine::VirtualMachine;
use std::collections::HashMap;

/// Native callback representation for C-ABI function pointers.
#[derive(Clone, Copy, Debug)]
pub enum NativeCallback {
    /// Dynamic C-ABI function pointer callback.
    CAbi(NativeCFunctionPtr),
    /// Suspendable C-ABI callback executed via `run_blocking_suspendable`.
    SuspendableC(SuspendableNativeSpec),
}

impl NativeCallback {
    /// Invokes the native callback with virtual machine context and arguments.
    pub fn invoke(
        &self,
        vm: &mut VirtualMachine,
        arguments: &[Value],
    ) -> Result<Value, RuntimeError> {
        match self {
            Self::CAbi(c_function) => {
                crate::native::ffi::invoke_c_native(*c_function, vm, arguments)
            }
            Self::SuspendableC(spec) => {
                crate::native::ffi::invoke_suspendable_c_native(*spec, vm, arguments)
            }
        }
    }
}

impl From<NativeCFunctionPtr> for NativeCallback {
    fn from(c_function: NativeCFunctionPtr) -> Self {
        Self::CAbi(c_function)
    }
}

/// Scalar/void/reference C-ABI types supported by the zero-boxing unboxed native fast path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnboxedAbiType {
    Void,
    Bool,
    I32,
    I64,
    F32,
    F64,
    /// Raw 32-bit VM heap reference handle (`0` = `null`).
    Ref,
    /// NaN-boxed 64-bit `Value` bits (accepts any runtime type).
    Any,
}

/// Unboxed C-ABI signature for direct `call_indirect` native functions without `SolixCValue` boxing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnboxedNativeSignature {
    pub params: Vec<UnboxedAbiType>,
    pub ret: UnboxedAbiType,
    /// When `true`, prepends `*mut SolixVmContext` as the first C-ABI argument.
    pub takes_vm_ctx: bool,
    /// When `true`, prepends `this_ref: u32` (`0` for static functions, `arg 0` for instance methods).
    pub passes_this_ref: bool,
    /// When `true` (and `passes_this_ref` is `true`), `arg 0` of the Solix call is `this_ref`.
    pub is_instance: bool,
}

impl UnboxedNativeSignature {
    /// Creates an unboxed signature without `SolixVmContext*` or `this_ref` prefixes.
    #[must_use]
    pub fn new(params: Vec<UnboxedAbiType>, ret: UnboxedAbiType) -> Self {
        Self {
            params,
            ret,
            takes_vm_ctx: false,
            passes_this_ref: false,
            is_instance: false,
        }
    }

    /// Marks this unboxed signature as expecting `*mut SolixVmContext` as its first argument.
    #[must_use]
    pub fn with_vm_ctx(mut self) -> Self {
        self.takes_vm_ctx = true;
        self
    }

    /// Uses the uniform `(vm_ctx, this_ref, ...args...)` C-ABI convention.
    ///
    /// For static functions (`is_instance = false`), `this_ref = 0` is passed automatically.
    /// For instance methods (`is_instance = true`), `arg 0` of the Solix call is passed as `this_ref`.
    #[must_use]
    pub fn with_uniform_c_abi(mut self, is_instance: bool) -> Self {
        self.takes_vm_ctx = true;
        self.passes_this_ref = true;
        self.is_instance = is_instance;
        self
    }
}

/// Central repository of host native callbacks and core language builtins.
#[derive(Default, Clone, Debug)]
pub struct NativeRegistry {
    /// Maps canonical native symbol name to its dynamic C-ABI callback (builtins & unowned host libs).
    pub functions: HashMap<String, NativeCallback>,
    /// Optional unboxed C-ABI entry points (`(fn_ptr_addr, signature)`) for zero-boxing JIT calls.
    pub unboxed_c_functions: HashMap<String, (usize, UnboxedNativeSignature)>,
    /// Optional JIT intrinsics registered by native libraries (e.g., `solix-standart`).
    pub jit_intrinsics: HashMap<String, crate::context::JitIntrinsic>,
    /// Per-binary scoped dynamic C-ABI callbacks so multiple versions of the same package never collide.
    pub scoped_functions: HashMap<usize, HashMap<String, NativeCallback>>,
    /// Per-binary scoped unboxed C-ABI entry points.
    pub scoped_unboxed_c: HashMap<usize, HashMap<String, (usize, UnboxedNativeSignature)>>,
    /// Per-binary scoped JIT intrinsics.
    pub scoped_jit_intrinsics: HashMap<usize, HashMap<String, crate::context::JitIntrinsic>>,
}

impl NativeRegistry {
    /// Creates a new empty `NativeRegistry`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            functions: HashMap::new(),
            unboxed_c_functions: HashMap::new(),
            jit_intrinsics: HashMap::new(),
            scoped_functions: HashMap::new(),
            scoped_unboxed_c: HashMap::new(),
            scoped_jit_intrinsics: HashMap::new(),
        }
    }

    /// Registers a C-ABI native callback.
    pub fn register(&mut self, symbol: impl Into<String>, callback: NativeCFunctionPtr) {
        self.functions
            .insert(symbol.into(), NativeCallback::CAbi(callback));
    }

    /// Registers a dynamic C-ABI callback.
    pub fn register_c(&mut self, symbol: impl Into<String>, callback: NativeCFunctionPtr) {
        self.register(symbol, callback);
    }

    /// Registers a suspendable C-ABI callback executed via `run_blocking_suspendable`.
    pub fn register_suspendable_c(
        &mut self,
        symbol: impl Into<String>,
        spec: SuspendableNativeSpec,
    ) {
        self.functions
            .insert(symbol.into(), NativeCallback::SuspendableC(spec));
    }

    /// Registers an unboxed scalar/void C-ABI entry point for zero-boxing JIT calls.
    pub fn register_unboxed_c(
        &mut self,
        symbol: impl Into<String>,
        function_ptr: *const u8,
        signature: UnboxedNativeSignature,
    ) {
        self.unboxed_c_functions
            .insert(symbol.into(), (function_ptr as usize, signature));
    }

    /// Resolves an unboxed scalar/void C-ABI entry point by symbol.
    #[must_use]
    pub fn resolve_unboxed_c(
        &self,
        symbol: &str,
        allow_unqualified_fallback: bool,
    ) -> Option<(usize, &UnboxedNativeSignature)> {
        resolve_map_symbol(
            &self.unboxed_c_functions,
            symbol,
            allow_unqualified_fallback,
        )
        .map(|(ptr_addr, sig)| (*ptr_addr, sig))
    }

    /// Registers a JIT intrinsic mapping for `symbol`.
    pub fn register_jit_intrinsic(
        &mut self,
        symbol: impl Into<String>,
        intrinsic: crate::context::JitIntrinsic,
    ) {
        self.jit_intrinsics.insert(symbol.into(), intrinsic);
    }

    /// Resolves a JIT intrinsic classification by symbol name.
    #[must_use]
    pub fn resolve_jit_intrinsic(&self, symbol: &str) -> Option<crate::context::JitIntrinsic> {
        let base_name = symbol.split('(').next().unwrap_or(symbol);
        resolve_map_symbol(&self.jit_intrinsics, base_name, false).copied()
    }

    /// Registers a generic native callback.
    pub fn register_callback(&mut self, symbol: impl Into<String>, callback: NativeCallback) {
        self.functions.insert(symbol.into(), callback);
    }

    /// Looks up a registered host callback by symbol.
    #[must_use]
    pub fn get(&self, symbol: &str) -> Option<&NativeCallback> {
        self.functions.get(symbol)
    }

    /// Registers a dynamic C-ABI callback scoped to `binary_id`.
    pub fn register_c_for_binary(
        &mut self,
        binary_id: usize,
        symbol: impl Into<String>,
        callback: NativeCFunctionPtr,
    ) {
        self.scoped_functions
            .entry(binary_id)
            .or_default()
            .insert(symbol.into(), NativeCallback::CAbi(callback));
    }

    /// Registers an unboxed scalar/void C-ABI entry point scoped to `binary_id`.
    pub fn register_unboxed_c_for_binary(
        &mut self,
        binary_id: usize,
        symbol: impl Into<String>,
        function_ptr: *const u8,
        signature: UnboxedNativeSignature,
    ) {
        self.scoped_unboxed_c
            .entry(binary_id)
            .or_default()
            .insert(symbol.into(), (function_ptr as usize, signature));
    }

    /// Registers a JIT intrinsic mapping scoped to `binary_id`.
    pub fn register_jit_intrinsic_for_binary(
        &mut self,
        binary_id: usize,
        symbol: impl Into<String>,
        intrinsic: crate::context::JitIntrinsic,
    ) {
        self.scoped_jit_intrinsics
            .entry(binary_id)
            .or_default()
            .insert(symbol.into(), intrinsic);
    }

    /// Resolves an unboxed C-ABI entry point preferring `binary_id`'s scoped registry.
    #[must_use]
    pub fn resolve_unboxed_c_for_binary(
        &self,
        binary_id: usize,
        symbol: &str,
        allow_unqualified_fallback: bool,
    ) -> Option<(usize, &UnboxedNativeSignature)> {
        if let Some(scoped) = self.scoped_unboxed_c.get(&binary_id)
            && let Some((ptr_addr, sig)) =
                resolve_map_symbol(scoped, symbol, allow_unqualified_fallback)
        {
            return Some((*ptr_addr, sig));
        }
        // Do not fall back to a global unboxed entry if this binary overrides the symbol dynamically.
        if let Some(scoped_dyn) = self.scoped_functions.get(&binary_id)
            && resolve_map_symbol(scoped_dyn, symbol, allow_unqualified_fallback).is_some()
        {
            return None;
        }
        self.resolve_unboxed_c(symbol, allow_unqualified_fallback)
    }

    /// Resolves a JIT intrinsic preferring `binary_id`'s scoped registry.
    #[must_use]
    pub fn resolve_jit_intrinsic_for_binary(
        &self,
        binary_id: usize,
        symbol: &str,
    ) -> Option<crate::context::JitIntrinsic> {
        let base_name = symbol.split('(').next().unwrap_or(symbol);
        if let Some(scoped) = self.scoped_jit_intrinsics.get(&binary_id)
            && let Some(intrinsic) = resolve_map_symbol(scoped, base_name, false)
        {
            return Some(*intrinsic);
        }
        self.resolve_jit_intrinsic(symbol)
    }

    /// Resolves a registered host or C callback preferring `binary_id`'s scoped registry.
    #[must_use]
    pub fn resolve_symbol_for_binary(
        &self,
        binary_id: usize,
        symbol: &str,
        allow_unqualified_fallback: bool,
    ) -> Option<NativeCallback> {
        if let Some(scoped) = self.scoped_functions.get(&binary_id)
            && let Some(callback) = resolve_map_symbol(scoped, symbol, allow_unqualified_fallback)
        {
            return Some(*callback);
        }
        self.resolve_symbol(symbol, allow_unqualified_fallback)
    }

    /// Resolves a registered host or C callback using exact, unhashed,
    /// underscore-mangled, class-qualified tail (`Class::method` / `Class_method`),
    /// and (when unqualified or `allow_unqualified_fallback` is true) simple names.
    #[must_use]
    pub fn resolve_symbol(
        &self,
        symbol: &str,
        allow_unqualified_fallback: bool,
    ) -> Option<NativeCallback> {
        resolve_map_symbol(&self.functions, symbol, allow_unqualified_fallback).copied()
    }

    /// Creates a registry pre-populated with standard built-in functions.
    #[must_use]
    pub fn with_builtins() -> Self {
        let mut registry = Self::new();
        crate::native::builtins::register_all_builtins(&mut registry);
        registry
    }
}

fn resolve_map_symbol<'a, Val>(
    map: &'a HashMap<String, Val>,
    symbol: &str,
    allow_unqualified_fallback: bool,
) -> Option<&'a Val> {
    if let Some(val) = map.get(symbol) {
        return Some(val);
    }
    let clean = symbol.split(['(', '/']).next().unwrap_or(symbol);
    if let Some(val) = map.get(clean) {
        return Some(val);
    }

    let unhashed_str = solix_common::strip_hashed_symbol_prefixes(clean);
    let unhashed = unhashed_str.as_str();
    if unhashed != clean
        && let Some(val) = map.get(unhashed)
    {
        return Some(val);
    }

    let mangled = unhashed.replace("::", "_");
    if let Some(val) = map.get(&mangled) {
        return Some(val);
    }

    if let Some(tail) = two_segment_tail(unhashed) {
        if let Some(val) = map.get(tail) {
            return Some(val);
        }
        let tail_mangled = tail.replace("::", "_");
        if let Some(val) = map.get(&tail_mangled) {
            return Some(val);
        }
    }

    if unhashed.contains('<') {
        let ungeneric = strip_generic_type_args(unhashed);
        if let Some(val) = map.get(ungeneric.as_str()) {
            return Some(val);
        }
        if let Some(tail) = two_segment_tail(ungeneric.as_str())
            && let Some(val) = map.get(tail)
        {
            return Some(val);
        }
    }

    if allow_unqualified_fallback || (!unhashed.contains("::") && !unhashed.contains('.')) {
        let simple = unhashed.rsplit(['.', ':']).next().unwrap_or(unhashed);
        if let Some(val) = map.get(simple) {
            return Some(val);
        }
    }

    None
}

fn two_segment_tail(qualified: &str) -> Option<&str> {
    let last_sep = qualified.rfind("::")?;
    let prefix = &qualified[..last_sep];
    let prev_sep = prefix.rfind("::")?;
    Some(&qualified[prev_sep + 2..])
}

fn strip_generic_type_args(symbol: &str) -> String {
    let mut output = String::with_capacity(symbol.len());
    let mut angle_depth: usize = 0;
    for ch_val in symbol.chars() {
        match ch_val {
            '<' => angle_depth += 1,
            '>' => angle_depth = angle_depth.saturating_sub(1),
            _ if angle_depth == 0 => output.push(ch_val),
            _ => {}
        }
    }
    output
}
