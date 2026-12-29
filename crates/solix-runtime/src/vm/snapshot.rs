//! Versioned, SHA-256-checksummed VM snapshot & restore serialization.
//!
//! Captures a paused [`VirtualMachine`] and its [`RuntimeControlState`] into a
//! self-contained byte buffer so embedded hosts can persist mid-execution state
//! to disk, tear down the original VM, restore into a fresh [`VirtualMachine`] /
//! [`ManagedRuntime`], re-register native callbacks, and resume from the exact
//! paused bytecode instruction.

#![forbid(unsafe_code)]

use crate::context::RuntimeContext;
use crate::exceptions::RuntimeError;
use crate::frame::CallFrame;
use crate::memory::VirtualHeap;
use crate::memory::heap::{HeapSnapshot, WeakTrackerSnapshot};
use crate::options::{JitMode, RuntimeOptions, ThreadMode};
use crate::value::Value;
use crate::vm::control::RuntimeControlState;
use crate::vm::engine::{MeteringState, VirtualMachine};
use solix_common::bytecode::BinaryProgram;
use solix_common::hash::sha256_bytes;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

/// Magic header identifying a Solix VM snapshot buffer.
pub const SNAPSHOT_MAGIC: [u8; 8] = *b"SLXSNAP\0";

/// Current binary wire format version for VM snapshots.
pub const SNAPSHOT_VERSION: u32 = 2;

/// Fixed byte length of the snapshot header:
/// `magic(8) + version(4) + flags(4) + payload_len(8) + sha256(32) = 56`.
pub const SNAPSHOT_HEADER_SIZE: usize = 56;

/// Little-endian bounds-checked binary writer for snapshot payloads.
struct SnapshotWriter {
    buf: Vec<u8>,
}

impl SnapshotWriter {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(4096),
        }
    }

    fn write_u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    fn write_bool(&mut self, value: bool) {
        self.write_u8(u8::from(value));
    }

    fn write_u16(&mut self, value: u16) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    fn write_u32(&mut self, value: u32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    fn write_i32(&mut self, value: i32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    fn write_u64(&mut self, value: u64) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    fn write_i64(&mut self, value: i64) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_u64(bytes.len() as u64);
        self.buf.extend_from_slice(bytes);
    }

    fn write_str(&mut self, text: &str) {
        self.write_bytes(text.as_bytes());
    }

    fn write_opt_str(&mut self, opt: Option<&str>) {
        match opt {
            Some(val) => {
                self.write_bool(true);
                self.write_str(val);
            }
            None => self.write_bool(false),
        }
    }

    fn write_opt_u64(&mut self, opt: Option<u64>) {
        match opt {
            Some(val) => {
                self.write_bool(true);
                self.write_u64(val);
            }
            None => self.write_bool(false),
        }
    }

    fn write_opt_i32(&mut self, opt: Option<i32>) {
        match opt {
            Some(val) => {
                self.write_bool(true);
                self.write_i32(val);
            }
            None => self.write_bool(false),
        }
    }

    fn write_opt_u8(&mut self, opt: Option<u8>) {
        match opt {
            Some(val) => {
                self.write_bool(true);
                self.write_u8(val);
            }
            None => self.write_bool(false),
        }
    }

    fn write_value(&mut self, value: &Value) {
        let (tag, payload) = value.to_tagged_parts();
        self.write_u8(tag as u8);
        self.write_u64(payload);
    }

    fn write_values(&mut self, values: &[Value]) {
        self.write_u64(values.len() as u64);
        for value in values {
            self.write_value(value);
        }
    }

    fn finish(self) -> Vec<u8> {
        let payload_len = self.buf.len() as u64;
        let digest = sha256_bytes(&self.buf);
        let mut out = Vec::with_capacity(SNAPSHOT_HEADER_SIZE + self.buf.len());
        out.extend_from_slice(&SNAPSHOT_MAGIC);
        out.extend_from_slice(&SNAPSHOT_VERSION.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // flags
        out.extend_from_slice(&payload_len.to_le_bytes());
        out.extend_from_slice(&digest);
        out.extend_from_slice(&self.buf);
        out
    }
}

/// Little-endian bounds-checked binary reader for snapshot payloads.
struct SnapshotReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> SnapshotReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], RuntimeError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| RuntimeError::BinaryLoadError {
                reason: "Snapshot reader offset overflow".to_string(),
            })?;
        if end > self.data.len() {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot payload truncated at offset {} (needed {n} bytes, {} remaining)",
                    self.pos,
                    self.data.len().saturating_sub(self.pos)
                ),
            });
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, RuntimeError> {
        Ok(self.take(1)?[0])
    }

    fn read_bool(&mut self) -> Result<bool, RuntimeError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(RuntimeError::BinaryLoadError {
                reason: format!("Invalid boolean byte {other} in snapshot"),
            }),
        }
    }

    fn read_u16(&mut self) -> Result<u16, RuntimeError> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, RuntimeError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_i32(&mut self) -> Result<i32, RuntimeError> {
        let bytes = self.take(4)?;
        Ok(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_u64(&mut self) -> Result<u64, RuntimeError> {
        let bytes = self.take(8)?;
        Ok(u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn read_i64(&mut self) -> Result<i64, RuntimeError> {
        let bytes = self.take(8)?;
        Ok(i64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn read_usize(&mut self) -> Result<usize, RuntimeError> {
        let raw = self.read_u64()?;
        usize::try_from(raw).map_err(|_| RuntimeError::BinaryLoadError {
            reason: format!("Snapshot size value {raw} does not fit in usize"),
        })
    }

    fn read_bytes(&mut self) -> Result<Vec<u8>, RuntimeError> {
        let len = self.read_usize()?;
        Ok(self.take(len)?.to_vec())
    }

    fn read_str(&mut self) -> Result<String, RuntimeError> {
        let bytes = self.read_bytes()?;
        String::from_utf8(bytes).map_err(|err| RuntimeError::BinaryLoadError {
            reason: format!("Invalid UTF-8 string in snapshot: {err}"),
        })
    }

    fn read_opt_str(&mut self) -> Result<Option<String>, RuntimeError> {
        if self.read_bool()? {
            Ok(Some(self.read_str()?))
        } else {
            Ok(None)
        }
    }

    fn read_opt_u64(&mut self) -> Result<Option<u64>, RuntimeError> {
        if self.read_bool()? {
            Ok(Some(self.read_u64()?))
        } else {
            Ok(None)
        }
    }

    fn read_opt_i32(&mut self) -> Result<Option<i32>, RuntimeError> {
        if self.read_bool()? {
            Ok(Some(self.read_i32()?))
        } else {
            Ok(None)
        }
    }

    fn read_opt_u8(&mut self) -> Result<Option<u8>, RuntimeError> {
        if self.read_bool()? {
            Ok(Some(self.read_u8()?))
        } else {
            Ok(None)
        }
    }

    fn read_value(&mut self) -> Result<Value, RuntimeError> {
        let tag = self.read_u8()?;
        let payload = self.read_u64()?;
        Ok(Value::from_tagged_parts(u64::from(tag), payload))
    }

    fn capped_capacity(&self, count: usize, min_elem_bytes: usize) -> usize {
        let remaining = self.data.len().saturating_sub(self.pos);
        if min_elem_bytes == 0 {
            return count.min(65_536);
        }
        count.min(remaining / min_elem_bytes)
    }

    fn read_values(&mut self) -> Result<Vec<Value>, RuntimeError> {
        let len = self.read_usize()?;
        let mut out = Vec::with_capacity(self.capped_capacity(len, 9));
        for _ in 0..len {
            out.push(self.read_value()?);
        }
        Ok(out)
    }

    fn finish(self) -> Result<(), RuntimeError> {
        if self.pos != self.data.len() {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot has {} unexpected trailing bytes",
                    self.data.len() - self.pos
                ),
            });
        }
        Ok(())
    }
}

fn encode_jit_mode(mode: JitMode) -> u8 {
    match mode {
        JitMode::Off => 0,
        JitMode::Tiered => 1,
        JitMode::Eager => 2,
    }
}

fn decode_jit_mode(raw: u8) -> JitMode {
    match raw {
        1 => JitMode::Tiered,
        2 => JitMode::Eager,
        _ => JitMode::Off,
    }
}

fn encode_thread_mode(mode: ThreadMode) -> u8 {
    match mode {
        ThreadMode::Os => 0,
        ThreadMode::Fiber => 1,
    }
}

fn decode_thread_mode(raw: u8) -> ThreadMode {
    match raw {
        1 => ThreadMode::Fiber,
        _ => ThreadMode::Os,
    }
}

fn write_heap_snapshot(w: &mut SnapshotWriter, heap: &HeapSnapshot) {
    w.write_u64(heap.static_size as u64);
    w.write_u64(heap.dynamic_capacity as u64);
    w.write_bool(heap.safe_mode);
    w.write_u64(heap.bump_cursor as u64);
    w.write_u64(heap.tlab_limit as u64);
    w.write_u64(heap.tlab_id);
    w.write_u64(heap.tlab_epoch);
    w.write_bool(heap.tlab_is_fresh);
    for &ql in &heap.quick_lists {
        w.write_u32(ql);
    }
    for &qc in &heap.quick_list_counts {
        w.write_u16(qc);
    }
    w.write_u64(heap.local_alloc_count);
    w.write_u64(heap.local_dealloc_count);
    w.write_i64(heap.local_live_delta as i64);
    w.write_i64(heap.local_bytes_delta as i64);
    w.write_i64(heap.local_peak_delta as i64);
    w.write_u64(heap.global_bump_cursor as u64);
    w.write_i64(heap.current_allocated_bytes as i64);
    w.write_u64(heap.peak_allocated_bytes as u64);
    w.write_u64(heap.total_allocations_count);
    w.write_u64(heap.total_deallocations_count);
    w.write_i64(heap.active_live_objects as i64);

    w.write_u64(heap.free_by_offset.len() as u64);
    for &(off, sz) in &heap.free_by_offset {
        w.write_u64(off as u64);
        w.write_u64(sz as u64);
    }
    w.write_u64(heap.unsplit_block_sizes.len() as u64);
    for &(addr, sz) in &heap.unsplit_block_sizes {
        w.write_u32(addr);
        w.write_u64(sz as u64);
    }
    w.write_bool(heap.has_unsplit_or_weak);
    w.write_u64(heap.active_tlabs.len() as u64);
    for &(id, start, limit) in &heap.active_tlabs {
        w.write_u64(id);
        w.write_u64(start as u64);
        w.write_u64(limit as u64);
    }
    w.write_u64(heap.next_tlab_id);

    match &heap.weak_tracker {
        Some(wt) => {
            w.write_bool(true);
            w.write_u64(wt.next_generation);
            w.write_u64(wt.live_targets.len() as u64);
            for &(addr, generation) in &wt.live_targets {
                w.write_u32(addr);
                w.write_u64(generation);
            }
            w.write_u64(wt.slot_generations.len() as u64);
            for &(slot, addr, generation) in &wt.slot_generations {
                w.write_u32(slot);
                w.write_u32(addr);
                w.write_u64(generation);
            }
            w.write_u64(wt.slots_by_owner.len() as u64);
            for (owner, slots) in &wt.slots_by_owner {
                w.write_u32(*owner);
                w.write_u64(slots.len() as u64);
                for &slot in slots {
                    w.write_u32(slot);
                }
            }
        }
        None => w.write_bool(false),
    }

    w.write_u64(heap.weak_or_unsplit_count as u64);

    w.write_u64(heap.sparse_pages.len() as u64);
    for (page_idx, bytes) in &heap.sparse_pages {
        w.write_u32(*page_idx);
        w.write_bytes(bytes);
    }
    w.write_u64(heap.sparse_freed_bits.len() as u64);
    for &(word_idx, bits) in &heap.sparse_freed_bits {
        w.write_u32(word_idx);
        w.write_u64(bits);
    }
}

fn read_heap_snapshot(reader: &mut SnapshotReader<'_>) -> Result<HeapSnapshot, RuntimeError> {
    let static_size = reader.read_usize()?;
    let dynamic_capacity = reader.read_usize()?;
    let safe_mode = reader.read_bool()?;
    let bump_cursor = reader.read_usize()?;
    let tlab_limit = reader.read_usize()?;
    let tlab_id = reader.read_u64()?;
    let tlab_epoch = reader.read_u64()?;
    let tlab_is_fresh = reader.read_bool()?;
    let mut quick_lists = [0u32; 32];
    for slot in &mut quick_lists {
        *slot = reader.read_u32()?;
    }
    let mut quick_list_counts = [0u16; 32];
    for slot in &mut quick_list_counts {
        *slot = reader.read_u16()?;
    }
    let local_alloc_count = reader.read_u64()?;
    let local_dealloc_count = reader.read_u64()?;
    let local_live_delta = reader.read_i64()? as isize;
    let local_bytes_delta = reader.read_i64()? as isize;
    let local_peak_delta = reader.read_i64()? as isize;
    let global_bump_cursor = reader.read_usize()?;
    let current_allocated_bytes = reader.read_i64()? as isize;
    let peak_allocated_bytes = reader.read_usize()?;
    let total_allocations_count = reader.read_u64()?;
    let total_deallocations_count = reader.read_u64()?;
    let active_live_objects = reader.read_i64()? as isize;

    let free_len = reader.read_usize()?;
    let mut free_by_offset = Vec::with_capacity(free_len.min(65_536));
    for _ in 0..free_len {
        free_by_offset.push((reader.read_usize()?, reader.read_usize()?));
    }
    let unsplit_len = reader.read_usize()?;
    let mut unsplit_block_sizes = Vec::with_capacity(unsplit_len.min(65_536));
    for _ in 0..unsplit_len {
        unsplit_block_sizes.push((reader.read_u32()?, reader.read_usize()?));
    }
    let has_unsplit_or_weak = reader.read_bool()?;
    let tlabs_len = reader.read_usize()?;
    let mut active_tlabs = Vec::with_capacity(tlabs_len.min(1024));
    for _ in 0..tlabs_len {
        active_tlabs.push((
            reader.read_u64()?,
            reader.read_usize()?,
            reader.read_usize()?,
        ));
    }
    let next_tlab_id = reader.read_u64()?;

    let weak_tracker = if reader.read_bool()? {
        let next_generation = reader.read_u64()?;
        let live_len = reader.read_usize()?;
        let mut live_targets = Vec::with_capacity(reader.capped_capacity(live_len, 12));
        for _ in 0..live_len {
            live_targets.push((reader.read_u32()?, reader.read_u64()?));
        }
        let gen_len = reader.read_usize()?;
        let mut slot_generations = Vec::with_capacity(reader.capped_capacity(gen_len, 16));
        for _ in 0..gen_len {
            slot_generations.push((reader.read_u32()?, reader.read_u32()?, reader.read_u64()?));
        }
        let owners_len = reader.read_usize()?;
        let mut slots_by_owner = Vec::with_capacity(reader.capped_capacity(owners_len, 12));
        for _ in 0..owners_len {
            let owner = reader.read_u32()?;
            let slen = reader.read_usize()?;
            let mut slots = Vec::with_capacity(reader.capped_capacity(slen, 4));
            for _ in 0..slen {
                slots.push(reader.read_u32()?);
            }
            slots_by_owner.push((owner, slots));
        }
        Some(WeakTrackerSnapshot {
            next_generation,
            live_targets,
            slot_generations,
            slots_by_owner,
        })
    } else {
        None
    };

    let weak_or_unsplit_count = reader.read_usize()?;

    let page_count = reader.read_usize()?;
    let mut sparse_pages = Vec::with_capacity(reader.capped_capacity(page_count, 12));
    for _ in 0..page_count {
        let page_idx = reader.read_u32()?;
        let bytes = reader.read_bytes()?;
        sparse_pages.push((page_idx, bytes));
    }
    let word_count = reader.read_usize()?;
    let mut sparse_freed_bits = Vec::with_capacity(reader.capped_capacity(word_count, 12));
    for _ in 0..word_count {
        sparse_freed_bits.push((reader.read_u32()?, reader.read_u64()?));
    }

    Ok(HeapSnapshot {
        static_size,
        dynamic_capacity,
        safe_mode,
        bump_cursor,
        tlab_limit,
        tlab_id,
        tlab_epoch,
        tlab_is_fresh,
        quick_lists,
        quick_list_counts,
        local_alloc_count,
        local_dealloc_count,
        local_live_delta,
        local_bytes_delta,
        local_peak_delta,
        global_bump_cursor,
        current_allocated_bytes,
        peak_allocated_bytes,
        total_allocations_count,
        total_deallocations_count,
        active_live_objects,
        free_by_offset,
        unsplit_block_sizes,
        has_unsplit_or_weak,
        active_tlabs,
        next_tlab_id,
        weak_tracker,
        weak_or_unsplit_count,
        sparse_pages,
        sparse_freed_bits,
    })
}

impl VirtualMachine {
    /// Captures a versioned, SHA-256-checksummed snapshot of this VM and `control`.
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadStateError`] if multiple concurrent threads are live or
    /// the VM is running with un-serializable live host state.
    pub(crate) fn capture_snapshot_with_control(
        &self,
        control: &RuntimeControlState,
    ) -> Result<Vec<u8>, RuntimeError> {
        if self.heap.is_multithreaded() || control.active_handle_count() > 1 {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot snapshot VM while multiple concurrent threads are active"
                    .to_string(),
            });
        }
        if !self.active_destructors.is_empty() {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot snapshot VM while a destructor is actively executing".to_string(),
            });
        }
        if !self.context.shared_libraries.is_empty() {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot snapshot VM with live dynamically loaded shared libraries"
                    .to_string(),
            });
        }

        let mut w = SnapshotWriter::new();

        // 1. Loaded binaries (.slxb bytes)
        let source_binaries = &self.context.options.binaries;
        if source_binaries.is_empty() {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot snapshot VM without in-memory BinaryProgram sources".to_string(),
            });
        }
        w.write_u64(source_binaries.len() as u64);
        for program in source_binaries {
            let bytes = program
                .try_to_bytes()
                .map_err(|err| RuntimeError::BinaryLoadError {
                    reason: format!("Failed to serialize binary for snapshot: {err}"),
                })?;
            w.write_bytes(&bytes);
        }

        // 2. Runtime options subset
        let opts = &self.context.options;
        w.write_opt_str(opts.entry_point.as_deref());
        w.write_u64(opts.heap_size as u64);
        w.write_bool(opts.heap_size_explicit);
        w.write_opt_u8(self.jit_mode.map(encode_jit_mode));
        w.write_bool(self.cycle_collector_enabled);
        w.write_u8(encode_thread_mode(self.entry_thread_mode));
        w.write_opt_u8(Some(encode_thread_mode(self.guest_thread_mode)));
        w.write_u64(opts.args.len() as u64);
        for arg in &opts.args {
            w.write_str(arg);
        }
        w.write_bool(self.safe_mode);
        w.write_bool(self.track_metrics);
        w.write_bool(opts.sandboxed);
        w.write_bool(opts.controllable);
        w.write_opt_u64(opts.instruction_budget);
        w.write_opt_u64(opts.rate_limit);

        // 3. Controller state
        w.write_bool(control.is_enabled());
        w.write_bool(control.budget_enabled());
        w.write_u64(control.budget_limit());
        w.write_u64(control.budget_remaining_arc().load(Ordering::Acquire));
        w.write_u64(control.rate_limit_ops_per_sec().unwrap_or(0));
        w.write_u64(control.rate_limit_generation());
        w.write_u64(control.executed_instructions_raw());
        w.write_u64(control.heap_used_bytes_raw());

        // 4. Heap snapshot
        let heap_snap = self.heap.capture_snapshot()?;
        write_heap_snapshot(&mut w, &heap_snap);

        // 5. VM execution state
        w.write_values(&self.static_slots);
        w.write_u64(self.interned_string_addrs.len() as u64);
        for &addr in &self.interned_string_addrs {
            w.write_u32(addr);
        }
        w.write_values(&self.register_stack);
        w.write_u64(self.call_frames.len() as u64);
        for frame in &self.call_frames {
            w.write_u32(frame.function_id);
            w.write_u32(frame.pc);
            w.write_u32(frame.register_base);
            w.write_u32(frame.register_count);
            w.write_u32(frame.active_closure.map_or(0, NonZeroU32::get));
            w.write_u16(frame.binary_id);
            w.write_u16(frame.caller_dst);
        }
        w.write_bool(self.halted);
        w.write_bool(self.statics_initialized);
        w.write_bool(self.is_shut_down);
        w.write_opt_i32(self.exit_code);
        w.write_value(&self.last_return_value);
        w.write_u64(self.stdout.len() as u64);
        for line in &self.stdout {
            w.write_str(line);
        }
        w.write_u64(self.instructions_dispatched);
        w.write_u64(self.peak_call_stack_depth as u64);
        w.write_u64(self.native_calls_count);
        w.write_u64(self.quickened_instructions_count);
        w.write_u64(self.purple_buffer.len() as u64);
        for &addr in &self.purple_buffer {
            w.write_u32(addr);
        }
        w.write_i64(self.gas_remaining);

        match &self.metering {
            Some(metering) => {
                w.write_bool(true);
                w.write_opt_u64(metering.instruction_budget);
                w.write_u64(metering.executed_instructions);
                w.write_opt_u64(metering.rate_limit_ops_per_sec);
                w.write_u64(metering.window_ops);
                w.write_u64(metering.slice_size);
                w.write_u64(metering.reserved_budget);
                w.write_u64(metering.current_slice_ops);
                w.write_u64(metering.observed_rate_gen);
            }
            None => w.write_bool(false),
        }

        // 6. Native suspend/resume payloads (added in snapshot version 2).
        w.write_u64(self.native_payloads.len() as u64);
        for (&(thread_id, call_depth), payload) in &self.native_payloads {
            w.write_u64(thread_id);
            w.write_u32(call_depth);
            w.write_bytes(payload);
        }

        Ok(w.finish())
    }

    /// Restores a paused [`VirtualMachine`], its [`RuntimeContext`], and a paused
    /// [`RuntimeControlState`] from snapshot bytes produced by [`Self::capture_snapshot_with_control`].
    ///
    /// # Errors
    /// Returns [`RuntimeError::BinaryLoadError`] on malformed, truncated, wrong-version,
    /// checksum-mismatched, or structurally invalid snapshot bytes.
    pub(crate) fn restore_from_snapshot(
        bytes: &[u8],
    ) -> Result<(Self, Arc<RuntimeContext>, Arc<RuntimeControlState>), RuntimeError> {
        if bytes.len() < SNAPSHOT_HEADER_SIZE {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot buffer too small: {} bytes (minimum header is {SNAPSHOT_HEADER_SIZE})",
                    bytes.len()
                ),
            });
        }
        if bytes[0..8] != SNAPSHOT_MAGIC {
            return Err(RuntimeError::BinaryLoadError {
                reason: "Invalid snapshot magic header (expected SLXSNAP)".to_string(),
            });
        }
        let version = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        if version != 1 && version != SNAPSHOT_VERSION {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Unsupported snapshot version {version} (expected 1 or {SNAPSHOT_VERSION})"
                ),
            });
        }
        let header_flags = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        if header_flags != 0 {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!("Unsupported snapshot header flags: 0x{header_flags:08x}"),
            });
        }
        let payload_len = u64::from_le_bytes([
            bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23],
        ]);
        let expected_len = SNAPSHOT_HEADER_SIZE
            .checked_add(usize::try_from(payload_len).map_err(|_| {
                RuntimeError::BinaryLoadError {
                    reason: "Snapshot payload length overflows usize".to_string(),
                }
            })?)
            .ok_or_else(|| RuntimeError::BinaryLoadError {
                reason: "Snapshot total length overflows usize".to_string(),
            })?;
        if bytes.len() < expected_len {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot truncated: got {} bytes, header specifies {expected_len}",
                    bytes.len()
                ),
            });
        }
        if bytes.len() > expected_len {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot has {} unexpected trailing bytes",
                    bytes.len() - expected_len
                ),
            });
        }
        let expected_digest = &bytes[24..56];
        let payload = &bytes[SNAPSHOT_HEADER_SIZE..expected_len];
        let actual_digest = sha256_bytes(payload);
        if actual_digest.as_slice() != expected_digest {
            return Err(RuntimeError::BinaryLoadError {
                reason: "Snapshot SHA-256 checksum mismatch".to_string(),
            });
        }

        let mut reader = SnapshotReader::new(payload);

        // 1. Loaded binaries
        let bin_count = reader.read_usize()?;
        if bin_count == 0 {
            return Err(RuntimeError::BinaryLoadError {
                reason: "Snapshot contains zero loaded binaries".to_string(),
            });
        }
        let mut binaries = Vec::with_capacity(bin_count.min(256));
        for _ in 0..bin_count {
            let raw = reader.read_bytes()?;
            let prog =
                BinaryProgram::from_bytes(&raw).map_err(|err| RuntimeError::BinaryLoadError {
                    reason: format!("Failed to decode .slxb binary inside snapshot: {err}"),
                })?;
            binaries.push(prog);
        }

        // 2. Runtime options
        let entry_point = reader.read_opt_str()?;
        let heap_size = reader.read_usize()?;
        let heap_size_explicit = reader.read_bool()?;
        let jit_mode = reader.read_opt_u8()?.map(decode_jit_mode);
        let cycle_collector = reader.read_bool()?;
        let entry_thread_mode = decode_thread_mode(reader.read_u8()?);
        let guest_thread_mode = reader.read_opt_u8()?.map(decode_thread_mode);
        let arg_count = reader.read_usize()?;
        let mut args = Vec::with_capacity(arg_count.min(4096));
        for _ in 0..arg_count {
            args.push(reader.read_str()?);
        }
        let safe_mode = reader.read_bool()?;
        let track_metrics = reader.read_bool()?;
        let sandboxed = reader.read_bool()?;
        let controllable = reader.read_bool()?;
        let instruction_budget = reader.read_opt_u64()?;
        let rate_limit = reader.read_opt_u64()?;

        let mut opts = RuntimeOptions::new();
        opts.entry_point = entry_point;
        opts.binaries = binaries;
        opts.heap_size = heap_size;
        opts.heap_size_explicit = heap_size_explicit;
        opts.jit_mode = jit_mode;
        opts.cycle_collector = cycle_collector;
        opts.entry_thread_mode = entry_thread_mode;
        opts.guest_thread_mode = guest_thread_mode;
        opts.args = args;
        opts.safe_mode = safe_mode;
        opts.track_metrics = track_metrics;
        opts.sandboxed = sandboxed;
        opts.controllable = controllable;
        opts.instruction_budget = instruction_budget;
        opts.rate_limit = rate_limit;
        opts.rate_limit_explicit = rate_limit.is_some();

        // 3. Controller state
        let ctrl_enabled = reader.read_bool()?;
        let budget_enabled = reader.read_bool()?;
        let budget_limit = reader.read_u64()?;
        let budget_remaining = reader.read_u64()?;
        let ctrl_rate_limit = reader.read_u64()?;
        let ctrl_rate_gen = reader.read_u64()?;
        let ctrl_executed = reader.read_u64()?;
        let ctrl_heap_used = reader.read_u64()?;

        // 4. Heap snapshot
        let heap_snap = read_heap_snapshot(&mut reader)?;

        // 5. VM execution state
        let static_slots = reader.read_values()?;
        let interned_len = reader.read_usize()?;
        let mut interned_string_addrs = Vec::with_capacity(interned_len.min(65_536));
        for _ in 0..interned_len {
            interned_string_addrs.push(reader.read_u32()?);
        }
        let register_stack = reader.read_values()?;
        let frame_count = reader.read_usize()?;
        let mut raw_frames = Vec::with_capacity(frame_count.min(65_536));
        for _ in 0..frame_count {
            raw_frames.push((
                reader.read_u32()?,
                reader.read_u32()?,
                reader.read_u32()?,
                reader.read_u32()?,
                reader.read_u32()?,
                reader.read_u16()?,
                reader.read_u16()?,
            ));
        }
        let halted = reader.read_bool()?;
        let statics_initialized = reader.read_bool()?;
        let is_shut_down = reader.read_bool()?;
        let exit_code = reader.read_opt_i32()?;
        let last_return_value = reader.read_value()?;
        let stdout_len = reader.read_usize()?;
        let mut stdout = Vec::with_capacity(stdout_len.min(65_536));
        for _ in 0..stdout_len {
            stdout.push(reader.read_str()?);
        }
        let instructions_dispatched = reader.read_u64()?;
        let peak_call_stack_depth = reader.read_usize()?;
        let native_calls_count = reader.read_u64()?;
        let quickened_instructions_count = reader.read_u64()?;
        let purple_len = reader.read_usize()?;
        let mut purple_buffer = Vec::with_capacity(reader.capped_capacity(purple_len, 4));
        for _ in 0..purple_len {
            purple_buffer.push(reader.read_u32()?);
        }
        let gas_remaining = reader.read_i64()?;
        let metering_raw = if reader.read_bool()? {
            Some((
                reader.read_opt_u64()?,
                reader.read_u64()?,
                reader.read_opt_u64()?,
                reader.read_u64()?,
                reader.read_u64()?,
                reader.read_u64()?,
                reader.read_u64()?,
                reader.read_u64()?,
            ))
        } else {
            None
        };

        let mut restored_native_payloads = std::collections::BTreeMap::new();
        if version >= 2 {
            let payload_count = reader.read_usize()?;
            let max_entries = reader.capped_capacity(payload_count, 20);
            if payload_count > max_entries {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot native_payloads count {payload_count} exceeds remaining payload bytes"
                    ),
                });
            }
            for _ in 0..payload_count {
                let thread_id = reader.read_u64()?;
                let call_depth = reader.read_u32()?;
                let payload_bytes = reader.read_bytes()?;
                restored_native_payloads.insert((thread_id, call_depth), payload_bytes);
            }
        }

        reader.finish()?;

        // Construct RuntimeContext, RuntimeControlState, VirtualMachine.
        let context = Arc::new(RuntimeContext::new(opts)?);
        let control = Arc::new(RuntimeControlState::restore_paused(
            ctrl_enabled,
            budget_enabled,
            budget_limit,
            budget_remaining,
            ctrl_rate_limit,
            ctrl_rate_gen,
            ctrl_executed,
            ctrl_heap_used,
        ));

        let mut vm = Self::try_new_with_control(Arc::clone(&context), Arc::clone(&control))?;

        // Validate and restore heap.
        let expected_static_size = vm.heap.static_size();
        if heap_snap.static_size != expected_static_size {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot static_size {} does not match binary static_size {expected_static_size}",
                    heap_snap.static_size
                ),
            });
        }
        vm.heap = VirtualHeap::restore_from_snapshot(&heap_snap)?;

        // Validate static slot count.
        if static_slots.len() != vm.static_slots.len() {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot static_slots length {} does not match binary static slot count {}",
                    static_slots.len(),
                    vm.static_slots.len()
                ),
            });
        }
        vm.static_slots = static_slots;
        vm.interned_string_addrs = interned_string_addrs;
        vm.register_stack = register_stack;

        // Rebuild call frames with validated function IDs, PCs, and register windows.
        let mut frames = Vec::with_capacity(raw_frames.len());
        let binary_count = vm.context.options.binaries.len();
        for (func_id, pc, reg_base, reg_count, closure_raw, binary_id, caller_dst) in raw_frames {
            if (binary_id as usize) >= binary_count {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot call frame binary_id {binary_id} exceeds loaded binary count {binary_count}"
                    ),
                });
            }
            let Some(span) = vm.func_code.get(func_id as usize) else {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!("Snapshot call frame references invalid function_id {func_id}"),
                });
            };
            if binary_id != span.binary_id {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot call frame binary_id {binary_id} does not match function #{func_id} binary_id {}",
                        span.binary_id
                    ),
                });
            }
            if (pc as usize) > span.inst_len {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot call frame pc {pc} exceeds function #{func_id} length {}",
                        span.inst_len
                    ),
                });
            }
            let reg_end = (reg_base as usize)
                .checked_add(reg_count as usize)
                .ok_or_else(|| RuntimeError::BinaryLoadError {
                    reason: "Snapshot call frame register range overflow".to_string(),
                })?;
            if reg_end > vm.register_stack.len() {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot call frame register range {reg_base}..{reg_end} exceeds stack len {}",
                        vm.register_stack.len()
                    ),
                });
            }
            frames.push(CallFrame {
                function_id: func_id,
                pc,
                register_base: reg_base,
                register_count: reg_count,
                inst_ptr: span.inst_ptr,
                active_closure: NonZeroU32::new(closure_raw),
                binary_id,
                caller_dst,
            });
        }
        vm.call_frames = frames;
        vm.halted = halted;
        vm.statics_initialized = statics_initialized;
        vm.is_shut_down = is_shut_down;
        vm.exit_code = exit_code;
        vm.last_return_value = last_return_value;
        vm.stdout = stdout;
        vm.instructions_dispatched = instructions_dispatched;
        vm.peak_call_stack_depth = peak_call_stack_depth;
        vm.native_calls_count = native_calls_count;
        vm.quickened_instructions_count = quickened_instructions_count;
        vm.purple_seen = purple_buffer.iter().copied().collect();
        vm.purple_buffer = purple_buffer;
        vm.gas_remaining = gas_remaining;
        vm.native_payloads = restored_native_payloads;

        vm.metering = metering_raw.map(
            |(
                instruction_budget,
                executed_instructions,
                rate_limit_ops_per_sec,
                window_ops,
                slice_size,
                reserved_budget,
                current_slice_ops,
                observed_rate_gen,
            )| MeteringState {
                instruction_budget,
                budget_remaining: Some(control.budget_remaining_arc()),
                executed_instructions,
                rate_limit_ops_per_sec,
                window_start: Instant::now(),
                window_ops,
                slice_size,
                reserved_budget,
                current_slice_ops,
                observed_rate_gen,
                observed_budget_gen: control.budget_generation(),
            },
        );

        Ok((vm, context, control))
    }

    /// Resumes execution of a VM restored from a snapshot.
    ///
    /// If the host has not yet called [`RuntimeController::resume`](crate::RuntimeController::resume),
    /// this blocks cleanly in the paused state until resumed or stopped.
    ///
    /// # Errors
    /// Returns [`RuntimeError`] if execution traps or is stopped.
    pub(crate) fn resume_from_snapshot(&mut self) -> Result<Value, RuntimeError> {
        let _active_guard =
            crate::vm::thread::ActiveThreadScopeGuard::push(Arc::clone(&self.thread_handle));
        self.control.register_handle(&self.thread_handle);
        if self.control.pause_requested() {
            self.control
                .wait_if_host_paused_with_vm(&self.thread_handle, self);
        }
        if self.control.stop_requested() {
            let err = RuntimeError::ThreadAborted {
                thread_id: self.thread_handle.thread_id,
                reason: "Execution stopped by RuntimeController".to_string(),
            };
            self.exit_code = Some(err.error_code().as_i32());
            self.halted = true;
            self.control.mark_finished(false);
            return Err(err);
        }
        if self.halted || self.call_frames.is_empty() {
            self.control.mark_finished(true);
            return Ok(self.exit_code.map_or(self.last_return_value, Value::I32));
        }

        let res = self.run_loop(0);
        match res {
            Ok(()) => {
                self.control.mark_finished(true);
                Ok(self.exit_code.map_or(self.last_return_value, Value::I32))
            }
            Err(err) => {
                self.exit_code = Some(err.error_code().as_i32());
                self.halted = true;
                self.control.mark_finished(false);
                Err(err)
            }
        }
    }
}
