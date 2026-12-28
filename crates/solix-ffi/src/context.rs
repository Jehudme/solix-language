//! Virtual machine context accessor and heap allocator function pointers.

use std::ffi::{c_char, c_void};

/// Magic identifier validating a valid `SolixVmContext` table (`"SOLIXVMC"`).
pub const SOLIX_VM_CONTEXT_MAGIC: u64 = 0x534F_4C49_5856_4D43;

/// Canonical ABI version for `SolixVmContext`.
pub const SOLIX_FFI_ABI_VERSION: u32 = 1;

/// Element tag for `int8[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_I8: u8 = 1;
/// Element tag for `int16[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_I16: u8 = 2;
/// Element tag for `int32[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_I32: u8 = 3;
/// Element tag for `int64[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_I64: u8 = 4;
/// Element tag for `uint8[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_U8: u8 = 5;
/// Element tag for `uint16[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_U16: u8 = 6;
/// Element tag for `uint32[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_U32: u8 = 7;
/// Element tag for `uint64[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_U64: u8 = 8;
/// Element tag for `float32[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_F32: u8 = 9;
/// Element tag for `float64[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_F64: u8 = 10;
/// Element tag for `bool[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_BOOL: u8 = 11;
/// Element tag for `char[]` arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_CHAR: u8 = 12;
/// Element tag for `string[]` / reference arrays passed to [`SolixVmContext::alloc_array`].
pub const SOLIX_ARRAY_TAG_REF: u8 = 13;

/// C-ABI function pointer table passed to native extension callbacks.
#[repr(C)]
pub struct SolixVmContext {
    /// Validation magic number (`SOLIX_VM_CONTEXT_MAGIC`).
    pub magic: u64,
    /// Canonical C-ABI version (`SOLIX_FFI_ABI_VERSION`).
    pub abi_version: u32,
    /// Byte size of the `SolixVmContext` struct (`size_of::<SolixVmContext>() as u32`).
    pub struct_size: u32,
    /// Opaque pointer to the host `VirtualMachine` instance.
    pub vm_ptr: *mut c_void,
    /// Reads a 32-bit integer field from an object at the given offset.
    pub get_field_i32:
        unsafe extern "C" fn(vm_ptr: *mut c_void, object_address: u32, field_index: u32) -> i32,
    /// Writes a 32-bit integer field to an object at the given offset.
    pub set_field_i32: unsafe extern "C" fn(
        vm_ptr: *mut c_void,
        object_address: u32,
        field_index: u32,
        value: i32,
    ),
    /// Reads raw bytes from a heap buffer or string into `out_buffer`.
    pub read_bytes: unsafe extern "C" fn(
        vm_ptr: *mut c_void,
        address: u32,
        out_buffer: *mut u8,
        capacity: u32,
    ) -> u32,
    /// Allocates an immutable string object on the ARC heap from UTF-8 bytes.
    pub alloc_string:
        unsafe extern "C" fn(vm_ptr: *mut c_void, pointer: *const u8, length: u32) -> u32,
    /// Allocates a mutable character buffer on the ARC heap.
    pub alloc_chars:
        unsafe extern "C" fn(vm_ptr: *mut c_void, pointer: *const u8, length: u32) -> u32,
    /// Allocates a raw byte array on the ARC heap.
    pub alloc_byte_array:
        unsafe extern "C" fn(vm_ptr: *mut c_void, pointer: *const u8, length: u32) -> u32,
    /// Allocates an array of the given length and element type tag.
    pub alloc_array: unsafe extern "C" fn(vm_ptr: *mut c_void, length: u32, type_tag: u8) -> u32,
    /// Returns the length of an array object.
    pub array_len: unsafe extern "C" fn(vm_ptr: *mut c_void, array_address: u32) -> u32,
    /// Reads an element from an array as a 64-bit raw value.
    pub array_get_u64:
        unsafe extern "C" fn(vm_ptr: *mut c_void, array_address: u32, index: u32) -> u64,
    /// Writes an element to an array as a 64-bit raw value.
    pub array_set_u64:
        unsafe extern "C" fn(vm_ptr: *mut c_void, array_address: u32, index: u32, raw_value: u64),
    /// Allocates an instance of a nominal class object with the specified vtable.
    pub alloc_object:
        unsafe extern "C" fn(vm_ptr: *mut c_void, class_vtable_id: u32, field_count: u32) -> u32,
    /// Reads an arbitrary 64-bit field from an object instance.
    pub read_field_u64:
        unsafe extern "C" fn(vm_ptr: *mut c_void, object_address: u32, offset: u32) -> u64,
    /// Writes an arbitrary 64-bit field to an object instance.
    pub write_field_u64:
        unsafe extern "C" fn(vm_ptr: *mut c_void, object_address: u32, offset: u32, raw_value: u64),
    /// Resolves the vtable ID for a class by name.
    pub get_class_vtable_id:
        unsafe extern "C" fn(vm_ptr: *mut c_void, name_pointer: *const c_char) -> u32,
    /// Evaluates a runtime execution or environment metric by identifier (0..=55).
    pub get_vm_metric: unsafe extern "C" fn(vm_ptr: *mut c_void, metric_id: u32) -> u64,
    /// Triggers synchronous cycle collection across the ARC heap and returns count of collected objects.
    pub collect_cycles: unsafe extern "C" fn(vm_ptr: *mut c_void) -> u64,
    /// Updates the cycle collector candidate threshold.
    pub set_cycle_threshold: unsafe extern "C" fn(vm_ptr: *mut c_void, threshold: u32),
    /// Reads a 32-bit signed integer field from an object instance by explicit 0-based index.
    pub get_field_i32_by_index:
        unsafe extern "C" fn(vm_ptr: *mut c_void, object_address: u32, field_index: u32) -> i32,
    /// Writes a 32-bit signed integer field to an object instance by explicit 0-based index.
    pub set_field_i32_by_index: unsafe extern "C" fn(
        vm_ptr: *mut c_void,
        object_address: u32,
        field_index: u32,
        value: i32,
    ),
    /// Reads a 32-bit signed integer field from an object instance by explicit byte offset.
    pub get_field_i32_by_offset:
        unsafe extern "C" fn(vm_ptr: *mut c_void, object_address: u32, byte_offset: u32) -> i32,
    /// Writes a 32-bit signed integer field to an object instance by explicit byte offset.
    pub set_field_i32_by_offset: unsafe extern "C" fn(
        vm_ptr: *mut c_void,
        object_address: u32,
        byte_offset: u32,
        value: i32,
    ),
    /// Reads a 64-bit (or sub-64-bit normalized) field by explicit 0-based index.
    pub read_field_u64_by_index:
        unsafe extern "C" fn(vm_ptr: *mut c_void, object_address: u32, field_index: u32) -> u64,
    /// Writes a 64-bit (or sub-64-bit normalized) field by explicit 0-based index.
    pub write_field_u64_by_index: unsafe extern "C" fn(
        vm_ptr: *mut c_void,
        object_address: u32,
        field_index: u32,
        raw_value: u64,
    ),
    /// Reads a 64-bit (or sub-64-bit normalized) field by explicit byte offset.
    pub read_field_u64_by_offset:
        unsafe extern "C" fn(vm_ptr: *mut c_void, object_address: u32, byte_offset: u32) -> u64,
    /// Writes a 64-bit (or sub-64-bit normalized) field by explicit byte offset.
    pub write_field_u64_by_offset: unsafe extern "C" fn(
        vm_ptr: *mut c_void,
        object_address: u32,
        byte_offset: u32,
        raw_value: u64,
    ),
    /// Returns `1` if the calling VM thread has a pending stop/abort request, else `0`.
    pub is_stop_requested: unsafe extern "C" fn(vm_ptr: *mut c_void) -> i32,
    /// Returns `1` if the calling VM task is running inside a stackful fiber, else `0`.
    pub is_fiber_mode: unsafe extern "C" fn(vm_ptr: *mut c_void) -> i32,
    /// Cooperatively yields the calling fiber (or calls `thread::yield_now()` in OS mode).
    pub fiber_yield: unsafe extern "C" fn(vm_ptr: *mut c_void),
    /// Suspends the calling fiber for `millis` ms (or sleeps the OS thread in OS mode).
    pub fiber_sleep_ms: unsafe extern "C" fn(vm_ptr: *mut c_void, millis: u64),
    /// Executes a blocking native callback on the lazy worker pool in fiber mode (inline in OS mode).
    pub run_blocking: unsafe extern "C" fn(
        vm_ptr: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
        user_data: *mut c_void,
    ),
}

impl SolixVmContext {
    /// Safely reads a UTF-8 string from the virtual machine heap.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn read_string(&self, heap_address: u32) -> Option<String> {
        if heap_address == 0 {
            return None;
        }
        let mut buffer = vec![0u8; 1024];
        let bytes_read = unsafe {
            (self.read_bytes)(
                self.vm_ptr,
                heap_address,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
            )
        };
        if bytes_read == u32::MAX {
            return None;
        }
        if bytes_read as usize > buffer.len() {
            buffer.resize(bytes_read as usize, 0);
            let actual = unsafe {
                (self.read_bytes)(self.vm_ptr, heap_address, buffer.as_mut_ptr(), bytes_read)
            };
            if actual == u32::MAX {
                return None;
            }
            buffer.truncate((actual.min(bytes_read)) as usize);
        } else {
            buffer.truncate(bytes_read as usize);
        }
        String::from_utf8(buffer).ok()
    }

    /// Allocates a new UTF-8 string on the virtual machine ARC heap.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn alloc_string(&self, text: &str) -> u32 {
        unsafe { (self.alloc_string)(self.vm_ptr, text.as_ptr(), text.len() as u32) }
    }

    /// Reads raw bytes from a heap address into `destination_buffer`.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn read_bytes(&self, heap_address: u32, destination_buffer: &mut [u8]) -> usize {
        let count = unsafe {
            (self.read_bytes)(
                self.vm_ptr,
                heap_address,
                destination_buffer.as_mut_ptr(),
                destination_buffer.len() as u32,
            )
        };
        count as usize
    }

    /// Safely evaluates a VM runtime metric by its 0-indexed identifier (0..=55).
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn get_vm_metric(&self, metric_id: u32) -> u64 {
        unsafe { (self.get_vm_metric)(self.vm_ptr, metric_id) }
    }

    /// Safely triggers cycle collection and returns the number of reclaimed objects.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn collect_cycles(&self) -> u64 {
        unsafe { (self.collect_cycles)(self.vm_ptr) }
    }

    /// Safely sets the cycle collector candidate threshold.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn set_cycle_threshold(&self, threshold: u32) {
        unsafe { (self.set_cycle_threshold)(self.vm_ptr, threshold) }
    }

    /// Validates an opaque `vm_context` pointer received from the Solix VM.
    ///
    /// # Safety
    /// If non-null, `raw_context` must point to a valid initialized `SolixVmContext`.
    pub unsafe fn validate<'ctx>(raw_context: *mut c_void) -> Option<&'ctx Self> {
        if raw_context.is_null() {
            return None;
        }
        let typed_ptr = raw_context as *const Self;
        if !typed_ptr.is_aligned() {
            return None;
        }
        let context_ref = unsafe { &*typed_ptr };
        if context_ref.magic == SOLIX_VM_CONTEXT_MAGIC
            && context_ref.abi_version == SOLIX_FFI_ABI_VERSION
            && (context_ref.struct_size as usize) >= std::mem::size_of::<Self>()
            && !context_ref.vm_ptr.is_null()
        {
            Some(context_ref)
        } else {
            None
        }
    }

    /// Reads a 32-bit signed integer field from an object instance.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn get_field_i32(&self, object_address: u32, field_index: u32) -> i32 {
        unsafe { (self.get_field_i32)(self.vm_ptr, object_address, field_index) }
    }

    /// Writes a 32-bit signed integer field to an object instance.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn set_field_i32(&self, object_address: u32, field_index: u32, field_value: i32) {
        unsafe { (self.set_field_i32)(self.vm_ptr, object_address, field_index, field_value) }
    }

    /// Allocates a mutable `char[]` array on the guest heap from UTF-8 bytes.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn alloc_chars(&self, text: &str) -> u32 {
        unsafe { (self.alloc_chars)(self.vm_ptr, text.as_ptr(), text.len() as u32) }
    }

    /// Allocates an `int8[]` array on the guest heap from raw bytes.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn alloc_byte_array(&self, raw_bytes: &[u8]) -> u32 {
        unsafe { (self.alloc_byte_array)(self.vm_ptr, raw_bytes.as_ptr(), raw_bytes.len() as u32) }
    }

    /// Allocates an `ArrayRef` of `element_count` slots with the specified `type_tag`.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn alloc_array(&self, element_count: u32, type_tag: u8) -> u32 {
        unsafe { (self.alloc_array)(self.vm_ptr, element_count, type_tag) }
    }

    /// Returns the element length of a guest array or byte length of a guest string.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn array_len(&self, array_address: u32) -> u32 {
        unsafe { (self.array_len)(self.vm_ptr, array_address) }
    }

    /// Reads an element from a guest array as raw 64-bit bits.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn array_get_u64(&self, array_address: u32, element_index: u32) -> u64 {
        unsafe { (self.array_get_u64)(self.vm_ptr, array_address, element_index) }
    }

    /// Writes a 64-bit raw value into a guest array element slot.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn array_set_u64(&self, array_address: u32, element_index: u32, raw_value: u64) {
        unsafe { (self.array_set_u64)(self.vm_ptr, array_address, element_index, raw_value) }
    }

    /// Looks up a registered class VTable identifier by qualified or simple class name.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn get_class_vtable_id(&self, class_name: &str) -> u32 {
        let Ok(c_name) = std::ffi::CString::new(class_name) else {
            return 0;
        };
        unsafe { (self.get_class_vtable_id)(self.vm_ptr, c_name.as_ptr()) }
    }

    /// Allocates an object instance for `class_vtable_id` with `field_count` field slots.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn alloc_object(&self, class_vtable_id: u32, field_count: u32) -> u32 {
        unsafe { (self.alloc_object)(self.vm_ptr, class_vtable_id, field_count) }
    }

    /// Reads an arbitrary 64-bit field slot from an object instance.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn read_field_u64(&self, object_address: u32, field_offset: u32) -> u64 {
        unsafe { (self.read_field_u64)(self.vm_ptr, object_address, field_offset) }
    }

    /// Writes an arbitrary 64-bit field slot into an object instance.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn write_field_u64(&self, object_address: u32, field_offset: u32, raw_value: u64) {
        unsafe { (self.write_field_u64)(self.vm_ptr, object_address, field_offset, raw_value) }
    }

    /// Reads a 32-bit signed integer field from an object instance by explicit 0-based field index.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn get_field_i32_by_index(&self, object_address: u32, field_index: u32) -> i32 {
        unsafe { (self.get_field_i32_by_index)(self.vm_ptr, object_address, field_index) }
    }

    /// Writes a 32-bit signed integer field to an object instance by explicit 0-based field index.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn set_field_i32_by_index(
        &self,
        object_address: u32,
        field_index: u32,
        field_value: i32,
    ) {
        unsafe {
            (self.set_field_i32_by_index)(self.vm_ptr, object_address, field_index, field_value);
        }
    }

    /// Reads a 32-bit signed integer field from an object instance by explicit byte offset.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn get_field_i32_by_offset(&self, object_address: u32, byte_offset: u32) -> i32 {
        unsafe { (self.get_field_i32_by_offset)(self.vm_ptr, object_address, byte_offset) }
    }

    /// Writes a 32-bit signed integer field to an object instance by explicit byte offset.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn set_field_i32_by_offset(
        &self,
        object_address: u32,
        byte_offset: u32,
        field_value: i32,
    ) {
        unsafe {
            (self.set_field_i32_by_offset)(self.vm_ptr, object_address, byte_offset, field_value);
        }
    }

    /// Reads a 64-bit (or width-normalized sub-64-bit) field by explicit 0-based field index.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn read_field_u64_by_index(&self, object_address: u32, field_index: u32) -> u64 {
        unsafe { (self.read_field_u64_by_index)(self.vm_ptr, object_address, field_index) }
    }

    /// Writes a 64-bit (or width-normalized sub-64-bit) field by explicit 0-based field index.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn write_field_u64_by_index(
        &self,
        object_address: u32,
        field_index: u32,
        raw_value: u64,
    ) {
        unsafe {
            (self.write_field_u64_by_index)(self.vm_ptr, object_address, field_index, raw_value);
        }
    }

    /// Reads a 64-bit (or width-normalized sub-64-bit) field by explicit byte offset.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn read_field_u64_by_offset(&self, object_address: u32, byte_offset: u32) -> u64 {
        unsafe { (self.read_field_u64_by_offset)(self.vm_ptr, object_address, byte_offset) }
    }

    /// Writes a 64-bit (or width-normalized sub-64-bit) field by explicit byte offset.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn write_field_u64_by_offset(
        &self,
        object_address: u32,
        byte_offset: u32,
        raw_value: u64,
    ) {
        unsafe {
            (self.write_field_u64_by_offset)(self.vm_ptr, object_address, byte_offset, raw_value);
        }
    }

    /// Returns `true` if the calling VM thread has a pending cooperative stop or forced abort.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    #[must_use]
    pub unsafe fn is_stop_requested(&self) -> bool {
        unsafe { (self.is_stop_requested)(self.vm_ptr) != 0 }
    }

    /// Returns `true` if the active task is executing inside a `corosensei` stackful fiber.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    #[must_use]
    pub unsafe fn is_fiber_mode(&self) -> bool {
        unsafe { (self.is_fiber_mode)(self.vm_ptr) != 0 }
    }

    /// Cooperatively yields the active fiber (or yields the OS thread in OS mode).
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn fiber_yield(&self) {
        unsafe { (self.fiber_yield)(self.vm_ptr) }
    }

    /// Suspends the active fiber for `millis` milliseconds (or sleeps the OS thread in OS mode).
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance.
    pub unsafe fn fiber_sleep_ms(&self, millis: u64) {
        unsafe { (self.fiber_sleep_ms)(self.vm_ptr, millis) }
    }

    /// Invokes a raw C blocking callback on the lazy worker pool in fiber mode (inline in OS mode).
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance. `work` must not access
    /// `SolixVmContext` or VM heap memory, and `user_data` must stay valid until `work` returns.
    pub unsafe fn run_blocking_raw(
        &self,
        work: unsafe extern "C" fn(*mut c_void),
        user_data: *mut c_void,
    ) {
        unsafe { (self.run_blocking)(self.vm_ptr, work, user_data) }
    }

    /// Executes a blocking Rust closure off the fiber thread when in fiber mode, returning its
    /// output once the fiber resumes. Runs inline with zero allocation in OS thread mode.
    ///
    /// Returns `None` only if the closure panicked on the blocking worker thread.
    ///
    /// # Safety
    /// `self.vm_ptr` must point to a valid, live VM instance, and `work` must not touch
    /// `SolixVmContext` or VM heap memory.
    pub unsafe fn run_blocking<Output, WorkFn>(&self, work: WorkFn) -> Option<Output>
    where
        WorkFn: FnOnce() -> Output + Send + 'static,
        Output: Send + 'static,
    {
        if !unsafe { self.is_fiber_mode() } {
            return Some(work());
        }

        struct BlockingSlot<WorkFn, Output> {
            work: Option<WorkFn>,
            output: Option<Output>,
        }

        unsafe extern "C" fn trampoline<WorkFn, Output>(raw_slot: *mut c_void)
        where
            WorkFn: FnOnce() -> Output + Send + 'static,
            Output: Send + 'static,
        {
            if raw_slot.is_null() {
                return;
            }
            let slot_arc = unsafe {
                std::sync::Arc::from_raw(
                    raw_slot.cast::<std::sync::Mutex<BlockingSlot<WorkFn, Output>>>(),
                )
            };
            let work_opt = slot_arc
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .work
                .take();
            if let Some(work_fn) = work_opt
                && let Ok(value) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work_fn))
            {
                slot_arc
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .output = Some(value);
            }
        }

        let slot = std::sync::Arc::new(std::sync::Mutex::new(BlockingSlot {
            work: Some(work),
            output: None,
        }));
        let worker_ptr =
            std::sync::Arc::into_raw(std::sync::Arc::clone(&slot)).cast::<c_void>() as *mut c_void;
        unsafe {
            (self.run_blocking)(self.vm_ptr, trampoline::<WorkFn, Output>, worker_ptr);
        }
        let result = slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .output
            .take();
        result
    }

    /// Allocates an error string on the VM heap and populates `*out_error`.
    /// Falls back to a non-null boolean tag if heap allocation returns `0`.
    ///
    /// # Safety
    /// If non-null, `out_error` must point to writable `SolixCValue` storage.
    pub unsafe fn set_error(&self, out_error: *mut crate::value::SolixCValue, message: &str) {
        if out_error.is_null() {
            return;
        }
        let msg_addr = unsafe { self.alloc_string(message) };
        unsafe {
            *out_error = if msg_addr != 0 {
                crate::value::SolixCValue::from_ref(msg_addr)
            } else {
                crate::value::SolixCValue::from_bool(false)
            };
        }
    }
}
