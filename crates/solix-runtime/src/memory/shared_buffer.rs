//! Fixed-address shared heap byte buffer and atomic ARC header operations.
//!
//! This isolated leaf module is the single memory-storage boundary shared across VM worker
//! threads. The backing allocation has a fixed capacity for its entire lifetime so raw base
//! pointers cached by the interpreter and Cranelift JIT remain valid without reallocation.

#![deny(unsafe_op_in_unsafe_fn)]

use crate::exceptions::RuntimeError;
use crate::memory::layout::{BlockTag, GcColor, HEADER_SIZE, MAX_REF_COUNT};
use std::cell::UnsafeCell;
use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering};

struct SharedBufferStorage {
    data: UnsafeCell<Box<[u8]>>,
    /// Lock-free atomic bitset (1 bit per 8-byte aligned address) tracking whether a
    /// `payload_addr` has been freed and not yet reallocated at the same address.
    /// Prevents stale `purple_buffer` entries from misinterpreting freed/reused memory
    /// as live `BlockHeader`s during cycle collection.
    freed_bits: Box<[AtomicU64]>,
}

// SAFETY: `SharedBufferStorage` has a fixed heap address and length for its entire lifetime.
// Disjoint thread-local allocations (TLABs) and atomic `BlockHeader` refcount updates ensure
// VM-internal invariants remain memory-safe across threads; guest-level data races on shared
// mutable fields are explicitly scoped to guest synchronization primitives.
unsafe impl Send for SharedBufferStorage {}
// SAFETY: Same invariant as `Send` — the backing slice never reallocates or moves.
unsafe impl Sync for SharedBufferStorage {}

/// Cloneable handle to a fixed-address, thread-shared virtual heap byte buffer.
///
/// Mutation through indexing is intentionally unavailable because cloned handles share storage:
///
/// ```compile_fail
/// use solix_runtime::memory::SharedHeapBuffer;
///
/// let mut buffer = SharedHeapBuffer::new_zeroed(8);
/// buffer[0] = 1;
/// ```
#[derive(Clone)]
pub struct SharedHeapBuffer {
    storage: Arc<SharedBufferStorage>,
    length: usize,
}

impl std::fmt::Debug for SharedHeapBuffer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SharedHeapBuffer")
            .field("length", &self.length)
            .finish()
    }
}

impl SharedHeapBuffer {
    /// Allocates a new zero-initialized fixed-address buffer of `byte_len` bytes.
    #[must_use]
    pub fn new_zeroed(byte_len: usize) -> Self {
        let backing = vec![0u8; byte_len].into_boxed_slice();
        let bit_words = (byte_len >> 3).div_ceil(64);
        // Allocate via `vec![0u64; ...]` (`alloc_zeroed` / `calloc`) so OS zero pages stay
        // demand-paged instead of faulting the entire bitmap into RSS at VM startup.
        const {
            assert!(size_of::<AtomicU64>() == size_of::<u64>());
            assert!(align_of::<AtomicU64>() == align_of::<u64>());
        }
        let zero_words = vec![0u64; bit_words].into_boxed_slice();
        let word_count = zero_words.len();
        let raw_words = Box::into_raw(zero_words).cast::<AtomicU64>();
        // SAFETY: `AtomicU64` is guaranteed to have the same size and alignment as `u64`,
        // all-zero bit patterns are valid `AtomicU64::new(0)` values, and `raw_words`
        // came directly from `Box::into_raw` on a `Box<[u64]>` of length `word_count`.
        let freed_bits =
            unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(raw_words, word_count)) };
        Self {
            storage: Arc::new(SharedBufferStorage {
                data: UnsafeCell::new(backing),
                freed_bits,
            }),
            length: byte_len,
        }
    }

    /// Marks `payload_addr` as freed in the lock-free freed-block bitmap.
    #[inline(always)]
    pub fn mark_freed(&self, payload_addr: u32) {
        let bit_idx = (payload_addr as usize) >> 3;
        let word_idx = bit_idx >> 6;
        if let Some(word) = self.storage.freed_bits.get(word_idx) {
            word.fetch_or(1u64 << (bit_idx & 63), Ordering::Release);
        }
    }

    /// Single-threaded variant of `mark_freed` using `Ordering::Relaxed`.
    ///
    /// Caller must ensure no concurrent threads observe `freed_bits`.
    #[inline(always)]
    pub fn mark_freed_relaxed(&self, payload_addr: u32) {
        let bit_idx = (payload_addr as usize) >> 3;
        let word_idx = bit_idx >> 6;
        if let Some(word) = self.storage.freed_bits.get(word_idx) {
            let mask = 1u64 << (bit_idx & 63);
            let cur = word.load(Ordering::Relaxed);
            word.store(cur | mask, Ordering::Relaxed);
        }
    }

    /// Clears the freed bit for `payload_addr` when that exact address is reallocated.
    #[inline(always)]
    pub fn clear_freed(&self, payload_addr: u32) {
        let bit_idx = (payload_addr as usize) >> 3;
        let word_idx = bit_idx >> 6;
        if let Some(word) = self.storage.freed_bits.get(word_idx) {
            word.fetch_and(!(1u64 << (bit_idx & 63)), Ordering::Release);
        }
    }

    /// Single-threaded variant of `clear_freed` using `Ordering::Relaxed`.
    ///
    /// Caller must ensure no concurrent threads observe `freed_bits`.
    #[inline(always)]
    pub fn clear_freed_relaxed(&self, payload_addr: u32) {
        let bit_idx = (payload_addr as usize) >> 3;
        let word_idx = bit_idx >> 6;
        if let Some(word) = self.storage.freed_bits.get(word_idx) {
            let mask = !(1u64 << (bit_idx & 63));
            let cur = word.load(Ordering::Relaxed);
            word.store(cur & mask, Ordering::Relaxed);
        }
    }

    /// Clears all freed bits for 8-byte-aligned addresses in `[start, start + len)` when a
    /// coalesced free-list slab is reclaimed as a fresh TLAB bump region.
    pub fn clear_freed_range(&self, start: usize, len: usize) {
        if len == 0 {
            return;
        }
        let end = start.saturating_add(len).min(self.length);
        if start >= end {
            return;
        }
        let first_bit = start >> 3;
        let last_bit = end.saturating_add(7) >> 3;
        let first_word = first_bit >> 6;
        let last_word = last_bit.saturating_sub(1) >> 6;
        for word_idx in first_word..=last_word {
            let Some(word) = self.storage.freed_bits.get(word_idx) else {
                break;
            };
            let word_bit_start = word_idx << 6;
            let lo = first_bit.saturating_sub(word_bit_start).min(64);
            let hi = last_bit.saturating_sub(word_bit_start).min(64);
            let mask = if hi >= 64 {
                u64::MAX << lo
            } else {
                ((1u64 << hi) - 1) & (u64::MAX << lo)
            };
            if mask != 0 {
                word.fetch_and(!mask, Ordering::Release);
            }
        }
    }

    /// Returns `true` if `payload_addr` was freed and has not been reallocated at that address.
    #[inline(always)]
    #[must_use]
    pub fn is_freed(&self, payload_addr: u32) -> bool {
        let bit_idx = (payload_addr as usize) >> 3;
        let word_idx = bit_idx >> 6;
        self.storage
            .freed_bits
            .get(word_idx)
            .is_some_and(|word| (word.load(Ordering::Acquire) & (1u64 << (bit_idx & 63))) != 0)
    }

    /// Returns a stable pointer to the lock-free `freed_bits` word array for JIT inline clearing.
    #[inline(always)]
    #[must_use]
    pub fn freed_bits_ptr(&self) -> *mut u64 {
        self.storage.freed_bits.as_ptr() as *mut u64
    }

    /// Returns the fixed byte length of this buffer.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.length
    }

    /// Returns `true` if the buffer has zero bytes.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Returns a raw immutable pointer to the start of the buffer.
    #[must_use]
    #[inline(always)]
    pub fn as_ptr(&self) -> *const u8 {
        // SAFETY: `self.storage.data` holds a fixed-address `Box<[u8]>` alive for `Arc` lifetime.
        unsafe { (*self.storage.data.get()).as_ptr() }
    }

    /// Returns a raw mutable pointer to the start of the buffer.
    #[must_use]
    #[inline(always)]
    pub fn as_mut_ptr(&mut self) -> *mut u8 {
        // SAFETY: `self.storage.data` holds a fixed-address `Box<[u8]>` alive for `Arc` lifetime.
        unsafe { (*self.storage.data.get()).as_mut_ptr() }
    }

    /// Copies bytes into a range without creating a mutable slice over shared storage.
    ///
    /// Callers must ensure that writes to the target range are exclusive or synchronized with
    /// every other access to that range.
    #[inline]
    pub(crate) fn write_at(&mut self, offset: usize, bytes: &[u8]) -> Result<(), RuntimeError> {
        if offset > self.length || bytes.len() > self.length - offset {
            return Err(RuntimeError::NullReferenceAccess);
        }
        // SAFETY: Bounds are checked above. This does not create a Rust reference to the shared
        // backing bytes; callers preserve the heap's range-ownership/synchronization invariant.
        unsafe {
            std::ptr::copy(bytes.as_ptr(), self.as_mut_ptr().add(offset), bytes.len());
        }
        Ok(())
    }

    /// Fills a range without creating a mutable slice over shared storage.
    ///
    /// Callers must ensure that writes to the target range are exclusive or synchronized with
    /// every other access to that range.
    pub(crate) fn fill_at(
        &mut self,
        offset: usize,
        len: usize,
        value: u8,
    ) -> Result<(), RuntimeError> {
        if offset > self.length || len > self.length - offset {
            return Err(RuntimeError::NullReferenceAccess);
        }
        // SAFETY: Bounds are checked above. This does not create a Rust reference to the shared
        // backing bytes; callers preserve the heap's range-ownership/synchronization invariant.
        unsafe {
            std::ptr::write_bytes(self.as_mut_ptr().add(offset), value, len);
        }
        Ok(())
    }

    /// Reads a single byte at `offset` via raw pointer without creating an aliasing `&[u8]`.
    #[inline]
    pub(crate) fn read_u8_at(&self, offset: usize) -> Result<u8, RuntimeError> {
        if offset >= self.length {
            return Err(RuntimeError::NullReferenceAccess);
        }
        // SAFETY: `offset < self.length` verified above.
        Ok(unsafe { self.as_ptr().add(offset).read() })
    }

    /// Reads a little-endian `u16` at `offset` via raw pointer without creating an aliasing `&[u8]`.
    #[inline]
    pub(crate) fn read_u16_le_at(&self, offset: usize) -> Result<u16, RuntimeError> {
        if offset > self.length || 2 > self.length - offset {
            return Err(RuntimeError::NullReferenceAccess);
        }
        // SAFETY: `offset + 2 <= self.length` verified above.
        Ok(unsafe { std::ptr::read_unaligned(self.as_ptr().add(offset).cast::<u16>()).to_le() })
    }

    /// Reads a little-endian `u32` at `offset` via raw pointer without creating an aliasing `&[u8]`.
    #[inline]
    pub(crate) fn read_u32_le_at(&self, offset: usize) -> Result<u32, RuntimeError> {
        if offset > self.length || 4 > self.length - offset {
            return Err(RuntimeError::NullReferenceAccess);
        }
        // SAFETY: `offset + 4 <= self.length` verified above.
        Ok(unsafe { std::ptr::read_unaligned(self.as_ptr().add(offset).cast::<u32>()).to_le() })
    }

    /// Reads a little-endian `u64` at `offset` via raw pointer without creating an aliasing `&[u8]`.
    #[inline]
    pub(crate) fn read_u64_le_at(&self, offset: usize) -> Result<u64, RuntimeError> {
        if offset > self.length || 8 > self.length - offset {
            return Err(RuntimeError::NullReferenceAccess);
        }
        // SAFETY: `offset + 8 <= self.length` verified above.
        Ok(unsafe { std::ptr::read_unaligned(self.as_ptr().add(offset).cast::<u64>()).to_le() })
    }

    /// Copies `dst.len()` bytes from `offset` into `dst` via raw pointer without creating an aliasing `&[u8]`.
    #[inline]
    pub(crate) fn copy_bytes_to(&self, offset: usize, dst: &mut [u8]) -> Result<(), RuntimeError> {
        if offset > self.length || dst.len() > self.length - offset {
            return Err(RuntimeError::NullReferenceAccess);
        }
        if !dst.is_empty() {
            // SAFETY: Bounds verified above; `dst` is an exclusive caller buffer disjoint from shared heap storage.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    self.as_ptr().add(offset),
                    dst.as_mut_ptr(),
                    dst.len(),
                );
            }
        }
        Ok(())
    }

    /// Compares two `len`-byte ranges via raw pointers without creating aliasing `&[u8]` slices.
    #[inline]
    pub(crate) fn bytes_equal(
        &self,
        left_offset: usize,
        right_offset: usize,
        len: usize,
    ) -> Result<bool, RuntimeError> {
        if left_offset > self.length
            || right_offset > self.length
            || len > self.length - left_offset
            || len > self.length - right_offset
        {
            return Err(RuntimeError::NullReferenceAccess);
        }
        if len == 0 || left_offset == right_offset {
            return Ok(true);
        }
        // SAFETY: Both ranges are within `0..self.length` and read word-by-word/byte-by-byte without creating `&[u8]`.
        let base_ptr = self.as_ptr();
        let mut cursor = 0usize;
        unsafe {
            while cursor + 8 <= len {
                let left_word =
                    std::ptr::read_unaligned(base_ptr.add(left_offset + cursor).cast::<u64>());
                let right_word =
                    std::ptr::read_unaligned(base_ptr.add(right_offset + cursor).cast::<u64>());
                if left_word != right_word {
                    return Ok(false);
                }
                cursor += 8;
            }
            while cursor < len {
                if base_ptr.add(left_offset + cursor).read()
                    != base_ptr.add(right_offset + cursor).read()
                {
                    return Ok(false);
                }
                cursor += 1;
            }
        }
        Ok(true)
    }

    /// Reads an 8-byte `BlockHeader` at `header_offset` using an `Acquire` load on the
    /// `tag_and_ref` word and raw-pointer read on `size`, avoiding aliasing `&[u8]` slices.
    #[inline]
    pub(crate) fn read_header_atomic(&self, header_offset: usize) -> Result<[u8; 8], RuntimeError> {
        if header_offset > self.length || 8 > self.length - header_offset {
            return Err(RuntimeError::NullReferenceAccess);
        }
        let size = self.read_u32_le_at(header_offset)?;
        let tag_and_ref = self
            .atomic_u32_ref(header_offset + 4)?
            .load(Ordering::Acquire);
        let mut out = [0u8; 8];
        out[0..4].copy_from_slice(&size.to_le_bytes());
        out[4..8].copy_from_slice(&tag_and_ref.to_le_bytes());
        Ok(out)
    }

    /// Returns a shared `&AtomicU8` view at `abs_offset`.
    ///
    /// # Errors
    /// Returns [`RuntimeError::InvalidOperand`] if `abs_offset` is out of bounds.
    #[inline]
    pub fn atomic_u8_ref(&self, abs_offset: usize) -> Result<&AtomicU8, RuntimeError> {
        if abs_offset >= self.length {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_u8_ref",
                reason: format!("atomic_u8 offset {abs_offset} out of bounds"),
            });
        }
        // SAFETY: `abs_offset < self.length` and `AtomicU8` has 1-byte alignment.
        Ok(unsafe { &*(self.as_ptr().add(abs_offset) as *const AtomicU8) })
    }

    /// Returns a shared `&AtomicU16` view at `abs_offset`.
    ///
    /// # Errors
    /// Returns [`RuntimeError::InvalidOperand`] if `abs_offset` is out of bounds or unaligned.
    #[inline]
    pub fn atomic_u16_ref(&self, abs_offset: usize) -> Result<&AtomicU16, RuntimeError> {
        if abs_offset > self.length || 2 > self.length - abs_offset {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_u16_ref",
                reason: format!("atomic_u16 offset {abs_offset} out of bounds"),
            });
        }
        let raw_ptr = unsafe { self.as_ptr().add(abs_offset) };
        if !(raw_ptr as usize).is_multiple_of(std::mem::align_of::<AtomicU16>()) {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_u16_ref",
                reason: format!("atomic_u16 offset {abs_offset} is unaligned"),
            });
        }
        // SAFETY: Bounds and alignment verified above; buffer has a fixed address.
        Ok(unsafe { &*(raw_ptr as *const AtomicU16) })
    }

    /// Returns a shared `&AtomicU32` view at `abs_offset`.
    ///
    /// # Errors
    /// Returns [`RuntimeError::InvalidOperand`] if `abs_offset` is out of bounds or unaligned.
    #[inline]
    pub fn atomic_u32_ref(&self, abs_offset: usize) -> Result<&AtomicU32, RuntimeError> {
        if abs_offset > self.length || 4 > self.length - abs_offset {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_u32_ref",
                reason: format!("atomic_u32 offset {abs_offset} out of bounds"),
            });
        }
        let raw_ptr = unsafe { self.as_ptr().add(abs_offset) };
        if !(raw_ptr as usize).is_multiple_of(std::mem::align_of::<AtomicU32>()) {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_u32_ref",
                reason: format!("atomic_u32 offset {abs_offset} is unaligned"),
            });
        }
        // SAFETY: Bounds and alignment verified above; buffer has a fixed address.
        Ok(unsafe { &*(raw_ptr as *const AtomicU32) })
    }

    /// Returns a shared `&AtomicU64` view at `abs_offset`.
    ///
    /// # Errors
    /// Returns [`RuntimeError::InvalidOperand`] if `abs_offset` is out of bounds or unaligned.
    #[inline]
    pub fn atomic_u64_ref(&self, abs_offset: usize) -> Result<&AtomicU64, RuntimeError> {
        if abs_offset > self.length || 8 > self.length - abs_offset {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_u64_ref",
                reason: format!("atomic_u64 offset {abs_offset} out of bounds"),
            });
        }
        let raw_ptr = unsafe { self.as_ptr().add(abs_offset) };
        if !(raw_ptr as usize).is_multiple_of(std::mem::align_of::<AtomicU64>()) {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_u64_ref",
                reason: format!("atomic_u64 offset {abs_offset} is unaligned"),
            });
        }
        // SAFETY: Bounds and alignment verified above; buffer has a fixed address.
        Ok(unsafe { &*(raw_ptr as *const AtomicU64) })
    }

    /// Atomically increments the 26-bit reference count in the 8-byte `BlockHeader` preceding
    /// `payload_addr`.
    ///
    /// # Errors
    /// Returns [`RuntimeError::HeapMemoryCorruption`] if `payload_addr` is out of bounds or
    /// unaligned, or [`RuntimeError::InvalidOperand`] if the reference count overflows.
    /// Atomically swaps an 8-byte aligned `u64` slot in the shared heap buffer, returning the previous value.
    #[inline(always)]
    pub fn atomic_swap_u64(&self, byte_offset: usize, new_val: u64) -> Result<u64, RuntimeError> {
        if byte_offset
            .checked_add(8)
            .is_none_or(|end| end > self.length)
        {
            return Err(RuntimeError::NullReferenceAccess);
        }
        if !byte_offset.is_multiple_of(8) {
            static UNALIGNED_SWAP_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _guard = UNALIGNED_SWAP_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            // SAFETY: `byte_offset + 8 <= self.length` is checked above, and `_guard`
            // serializes concurrent unaligned 64-bit slot swaps across VM threads.
            unsafe {
                let ptr = self.as_ptr().add(byte_offset).cast_mut().cast::<u64>();
                let old = u64::from_le(std::ptr::read_unaligned(ptr));
                std::ptr::write_unaligned(ptr, new_val.to_le());
                return Ok(old);
            }
        }
        // SAFETY: `byte_offset..byte_offset + 8` is within `0..self.length` and 8-byte aligned.
        let atomic_slot = unsafe {
            &*(self
                .as_ptr()
                .add(byte_offset)
                .cast::<std::sync::atomic::AtomicU64>())
        };
        Ok(u64::from_le(
            atomic_slot.swap(new_val.to_le(), Ordering::AcqRel),
        ))
    }

    #[inline]
    pub fn atomic_inc_ref(&self, payload_addr: u32) -> Result<u32, RuntimeError> {
        let addr_usize = payload_addr as usize;
        if addr_usize < HEADER_SIZE || addr_usize > self.length {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_inc_ref",
                reason: format!(
                    "heap address {payload_addr} out of bounds (buffer len {})",
                    self.length
                ),
            });
        }
        let header_word_offset = addr_usize - 4;
        if !header_word_offset.is_multiple_of(4) {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_inc_ref",
                reason: format!("unaligned block header at {header_word_offset}"),
            });
        }

        // SAFETY: `header_word_offset` is 4-byte aligned and within `0..self.length - 4`.
        // The backing `Box<[u8]>` is fixed-address for the lifetime of `self`.
        let atomic_word = unsafe { &*(self.as_ptr().add(header_word_offset).cast::<AtomicU32>()) };

        let mut current = atomic_word.load(Ordering::Relaxed);
        loop {
            let ref_count = current & MAX_REF_COUNT;
            if ref_count == MAX_REF_COUNT {
                return Ok(MAX_REF_COUNT);
            }
            if ref_count == 0 {
                return Err(RuntimeError::InvalidOperand {
                    operation: "atomic_inc_ref",
                    reason: format!(
                        "attempted atomic_inc_ref on zero-refcount object at {payload_addr}"
                    ),
                });
            }
            if ref_count >= MAX_REF_COUNT - 1 {
                return Err(RuntimeError::TypeMismatch {
                    expected: "ref count < MAX_REF_COUNT".to_string(),
                    found: format!("ref count overflowed {ref_count}"),
                });
            }
            let next_rc = ref_count + 1;
            let updated = (current & !MAX_REF_COUNT) | next_rc;
            match atomic_word.compare_exchange_weak(
                current,
                updated,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Ok(next_rc),
                Err(observed) => current = observed,
            }
        }
    }

    /// Atomically decrements the 26-bit reference count in the 8-byte `BlockHeader` preceding
    /// `payload_addr`.
    ///
    /// Returns `(new_ref_count, payload_size, block_tag, became_purple)`.
    /// Only the thread that observes `new_ref_count == 0` owns final destruction/deallocation.
    ///
    /// # Errors
    /// Returns [`RuntimeError::InvalidOperand`] if `payload_addr` is out of bounds or unaligned.
    #[inline]
    pub fn atomic_dec_ref(
        &self,
        payload_addr: u32,
        mark_purple_if_gc: bool,
    ) -> Result<(u32, u32, BlockTag, bool), RuntimeError> {
        let addr_usize = payload_addr as usize;
        if addr_usize < HEADER_SIZE || addr_usize > self.length {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_dec_ref",
                reason: format!(
                    "heap address {payload_addr} out of bounds (buffer len {})",
                    self.length
                ),
            });
        }
        let header_offset = addr_usize - HEADER_SIZE;
        let header_word_offset = addr_usize - 4;
        if !header_word_offset.is_multiple_of(4) {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_dec_ref",
                reason: format!("unaligned block header at {header_word_offset}"),
            });
        }

        // SAFETY: `header_offset..header_offset + 8` is within `0..self.length` and 4-byte aligned.
        let (payload_size, atomic_word) = unsafe {
            let decoded_size =
                std::ptr::read_unaligned(self.as_ptr().add(header_offset).cast::<u32>()).to_le();
            let word_ref = &*(self.as_ptr().add(header_word_offset).cast::<AtomicU32>());
            (decoded_size, word_ref)
        };

        let mut current = atomic_word.load(Ordering::Acquire);
        loop {
            let tag = BlockTag::from_nibble(((current >> 28) & 0x0F) as u8);
            let ref_count = current & MAX_REF_COUNT;
            if ref_count == MAX_REF_COUNT {
                return Ok((MAX_REF_COUNT, payload_size, tag, false));
            }
            if ref_count == 0 {
                return Err(RuntimeError::InvalidOperand {
                    operation: "atomic_dec_ref",
                    reason: format!(
                        "attempted atomic_dec_ref on zero-refcount object at {payload_addr}"
                    ),
                });
            }

            let next_rc = ref_count - 1;
            let mut updated = (current & !MAX_REF_COUNT) | next_rc;
            let mut became_purple = false;
            if next_rc > 0
                && mark_purple_if_gc
                && crate::memory::layout::can_contain_references(tag)
            {
                let old_color = GcColor::from_bits(((current >> 26) & 0x03) as u8);
                if old_color != GcColor::Purple {
                    updated = (updated & !(0x03 << 26)) | ((GcColor::Purple.to_u8() as u32) << 26);
                    became_purple = true;
                }
            }

            match atomic_word.compare_exchange_weak(
                current,
                updated,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok((next_rc, payload_size, tag, became_purple)),
                Err(observed) => current = observed,
            }
        }
    }

    /// Atomically decrements an object's refcount, but leaves `ref_count == 1` intact if it is
    /// already 1 so the caller can acquire the MT destructor claim lock and finalize safely.
    ///
    /// Returns:
    /// - `Ok(Some((new_rc, payload_size, tag, became_purple)))` if decremented from `>= 2` (or immortal).
    /// - `Ok(None)` if `ref_count` was observed as `1` (caller must invoke `claim_mt_destructor`).
    #[inline]
    pub fn atomic_dec_ref_if_gt_one(
        &self,
        payload_addr: u32,
        mark_purple_if_gc: bool,
    ) -> Result<Option<(u32, u32, BlockTag, bool)>, RuntimeError> {
        let addr_usize = payload_addr as usize;
        if addr_usize < HEADER_SIZE || addr_usize > self.length {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_dec_ref_if_gt_one",
                reason: format!(
                    "heap address {payload_addr} out of bounds (buffer len {})",
                    self.length
                ),
            });
        }
        let header_offset = addr_usize - HEADER_SIZE;
        let header_word_offset = addr_usize - 4;
        if !header_word_offset.is_multiple_of(4) {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_dec_ref_if_gt_one",
                reason: format!("unaligned block header at {header_word_offset}"),
            });
        }

        // SAFETY: `header_offset..header_offset + 8` is within `0..self.length` and 4-byte aligned.
        let (payload_size, atomic_word) = unsafe {
            let decoded_size =
                std::ptr::read_unaligned(self.as_ptr().add(header_offset).cast::<u32>()).to_le();
            let word_ref = &*(self.as_ptr().add(header_word_offset).cast::<AtomicU32>());
            (decoded_size, word_ref)
        };

        let mut current = atomic_word.load(Ordering::Acquire);
        loop {
            let tag = BlockTag::from_nibble(((current >> 28) & 0x0F) as u8);
            let ref_count = current & MAX_REF_COUNT;
            if ref_count == MAX_REF_COUNT {
                return Ok(Some((MAX_REF_COUNT, payload_size, tag, false)));
            }
            if ref_count == 0 {
                return Err(RuntimeError::InvalidOperand {
                    operation: "atomic_dec_ref_if_gt_one",
                    reason: format!(
                        "attempted atomic_dec_ref on zero-refcount object at {payload_addr}"
                    ),
                });
            }
            if ref_count == 1 {
                return Ok(None);
            }

            let next_rc = ref_count - 1;
            let mut updated = (current & !MAX_REF_COUNT) | next_rc;
            let mut became_purple = false;
            if mark_purple_if_gc && crate::memory::layout::can_contain_references(tag) {
                let old_color = GcColor::from_bits(((current >> 26) & 0x03) as u8);
                if old_color != GcColor::Purple {
                    updated = (updated & !(0x03 << 26)) | ((GcColor::Purple.to_u8() as u32) << 26);
                    became_purple = true;
                }
            }

            match atomic_word.compare_exchange_weak(
                current,
                updated,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok(Some((next_rc, payload_size, tag, became_purple))),
                Err(observed) => current = observed,
            }
        }
    }

    /// Atomically adds `delta` to an object's refcount, skipping immortal `MAX_REF_COUNT` blocks
    /// and saturating at `MAX_REF_COUNT - 1`.
    #[inline]
    pub fn atomic_add_ref(&self, payload_addr: u32, delta: u32) -> Result<u32, RuntimeError> {
        if delta == 0 {
            return Ok(0);
        }
        let addr_usize = payload_addr as usize;
        if addr_usize < HEADER_SIZE || addr_usize > self.length {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_add_ref",
                reason: format!(
                    "heap address {payload_addr} out of bounds (buffer len {})",
                    self.length
                ),
            });
        }
        let header_word_offset = addr_usize - 4;
        if !header_word_offset.is_multiple_of(4) {
            return Err(RuntimeError::InvalidOperand {
                operation: "atomic_add_ref",
                reason: format!("unaligned block header at {header_word_offset}"),
            });
        }
        // SAFETY: `header_word_offset..header_word_offset + 4` is within `0..self.length` and 4-byte aligned.
        let atomic_word = unsafe { &*(self.as_ptr().add(header_word_offset).cast::<AtomicU32>()) };
        let mut current = atomic_word.load(Ordering::Acquire);
        loop {
            let ref_count = current & MAX_REF_COUNT;
            if ref_count == MAX_REF_COUNT {
                return Ok(MAX_REF_COUNT);
            }
            let next_rc = ref_count
                .saturating_add(delta)
                .min(MAX_REF_COUNT.saturating_sub(1));
            let updated = (current & !MAX_REF_COUNT) | next_rc;
            match atomic_word.compare_exchange_weak(
                current,
                updated,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok(next_rc),
                Err(observed) => current = observed,
            }
        }
    }

    /// Returns all non-zero 4 KB pages `(page_index, bytes)` for compact heap snapshots.
    pub(crate) fn snapshot_sparse_pages(&self) -> Vec<(u32, Vec<u8>)> {
        const PAGE_SIZE: usize = 4096;
        let mut pages = Vec::new();
        let total = self.length;
        let mut offset = 0usize;
        let mut page_idx = 0u32;
        while offset < total {
            let chunk_len = (total - offset).min(PAGE_SIZE);
            // SAFETY: `offset..offset + chunk_len` is within bounds; caller ensures VM is paused.
            let slice = unsafe { std::slice::from_raw_parts(self.as_ptr().add(offset), chunk_len) };
            if slice.iter().any(|&byte| byte != 0) {
                pages.push((page_idx, slice.to_vec()));
            }
            offset += PAGE_SIZE;
            page_idx = page_idx.saturating_add(1);
        }
        pages
    }

    /// Restores sparse 4 KB pages into a freshly zeroed `SharedHeapBuffer`.
    pub(crate) fn restore_sparse_pages(
        &mut self,
        pages: &[(u32, Vec<u8>)],
    ) -> Result<(), RuntimeError> {
        const PAGE_SIZE: usize = 4096;
        for (page_idx, bytes) in pages {
            let offset = (*page_idx as usize).checked_mul(PAGE_SIZE).ok_or_else(|| {
                RuntimeError::BinaryLoadError {
                    reason: format!("Snapshot heap page index {page_idx} overflows offset"),
                }
            })?;
            if bytes.len() > PAGE_SIZE || offset.saturating_add(bytes.len()) > self.length {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot heap page {page_idx} (len {}) exceeds buffer length {}",
                        bytes.len(),
                        self.length
                    ),
                });
            }
            self.write_at(offset, bytes)?;
        }
        Ok(())
    }

    /// Returns all non-zero `freed_bits` bitmap words `(word_index, bits)`.
    pub(crate) fn snapshot_sparse_freed_bits(&self) -> Vec<(u32, u64)> {
        let mut out = Vec::new();
        for (idx, word) in self.storage.freed_bits.iter().enumerate() {
            let val = word.load(Ordering::Acquire);
            if val != 0 {
                out.push((idx as u32, val));
            }
        }
        out
    }

    /// Restores non-zero `freed_bits` bitmap words into a freshly zeroed `SharedHeapBuffer`.
    pub(crate) fn restore_sparse_freed_bits(
        &self,
        words: &[(u32, u64)],
    ) -> Result<(), RuntimeError> {
        for &(idx, val) in words {
            let Some(slot) = self.storage.freed_bits.get(idx as usize) else {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot freed_bits word index {idx} out of bounds (len {})",
                        self.storage.freed_bits.len()
                    ),
                });
            };
            slot.store(val, Ordering::Release);
        }
        Ok(())
    }
}

impl Deref for SharedHeapBuffer {
    type Target = [u8];

    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        // SAFETY: `self.storage.data` holds a fixed-length slice alive for the `Arc` lifetime.
        unsafe { std::slice::from_raw_parts(self.as_ptr(), self.length) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::layout::BlockHeader;

    #[test]
    fn test_positive_atomic_inc_and_dec_ref_across_threads() {
        let mut buffer = SharedHeapBuffer::new_zeroed(64);
        let payload_addr: u32 = 16;
        let header = BlockHeader::new(24, BlockTag::Object, 1);
        buffer
            .write_at(8, &header.to_bytes())
            .expect("write header");

        let worker_count = 4usize;
        let iterations = 500usize;
        let mut handles = Vec::with_capacity(worker_count);
        for _worker in 0..worker_count {
            let shared_buf = buffer.clone();
            handles.push(std::thread::spawn(move || {
                for _step in 0..iterations {
                    shared_buf.atomic_inc_ref(payload_addr).expect("inc");
                }
                for _step in 0..iterations {
                    let (new_rc, _size, _tag, _purple) =
                        shared_buf.atomic_dec_ref(payload_addr, false).expect("dec");
                    assert!(new_rc >= 1);
                }
            }));
        }
        for handle in handles {
            handle.join().expect("join");
        }

        let (final_rc, payload_size, tag, _purple) = buffer
            .atomic_dec_ref(payload_addr, false)
            .expect("final dec");
        assert_eq!(final_rc, 0);
        assert_eq!(payload_size, 24);
        assert_eq!(tag, BlockTag::Object);
    }

    #[test]
    fn test_negative_atomic_inc_ref_out_of_bounds_returns_error() {
        let buffer = SharedHeapBuffer::new_zeroed(32);
        let result = buffer.atomic_inc_ref(128);
        assert!(result.is_err());
    }

    #[test]
    fn atomic_views_reject_overflowing_and_truncated_ranges() {
        let buffer = SharedHeapBuffer::new_zeroed(32);

        assert!(buffer.atomic_u16_ref(usize::MAX).is_err());
        assert!(buffer.atomic_u32_ref(usize::MAX).is_err());
        assert!(buffer.atomic_u64_ref(usize::MAX).is_err());
        assert!(buffer.atomic_u16_ref(31).is_err());
        assert!(buffer.atomic_u32_ref(29).is_err());
        assert!(buffer.atomic_u64_ref(25).is_err());
    }

    #[test]
    fn cloned_buffers_write_disjoint_ranges_without_mutable_slices() {
        let buffer = SharedHeapBuffer::new_zeroed(32);
        let left = buffer.clone();
        let right = buffer.clone();

        let left_handle = std::thread::spawn(move || {
            let mut left = left;
            left.write_at(0, &[1; 16]).expect("left range");
        });
        let right_handle = std::thread::spawn(move || {
            let mut right = right;
            right.fill_at(16, 16, 2).expect("right range");
        });
        left_handle.join().expect("left thread");
        right_handle.join().expect("right thread");

        assert_eq!(&buffer[0..16], &[1; 16]);
        assert_eq!(&buffer[16..32], &[2; 16]);
    }

    #[test]
    fn writes_reject_ranges_outside_fixed_buffer() {
        let mut buffer = SharedHeapBuffer::new_zeroed(8);

        assert!(buffer.write_at(7, &[1, 2]).is_err());
        assert!(buffer.fill_at(usize::MAX, 1, 0).is_err());
        assert_eq!(&buffer[..], &[0; 8]);
    }

    #[test]
    fn atomic_inc_and_dec_ref_reject_zero_and_overflow() {
        let mut buffer = SharedHeapBuffer::new_zeroed(32);

        // rc == 0 must error on both inc_ref and dec_ref (prevents double-free / resurrection).
        let zero_header = BlockHeader::new(8, BlockTag::Object, 0);
        buffer.write_at(0, &zero_header.to_bytes()).expect("write");
        assert!(buffer.atomic_inc_ref(8).is_err());
        assert!(buffer.atomic_dec_ref(8, false).is_err());

        // rc == MAX_REF_COUNT - 1 must return an overflow error instead of latching immortal.
        let near_max_header = BlockHeader::new(8, BlockTag::Object, MAX_REF_COUNT - 1);
        buffer
            .write_at(0, &near_max_header.to_bytes())
            .expect("write");
        assert!(matches!(
            buffer.atomic_inc_ref(8),
            Err(RuntimeError::TypeMismatch { .. })
        ));
    }

    #[test]
    fn demand_paged_freed_bits_starts_zero_and_tracks_ranges() {
        let buffer = SharedHeapBuffer::new_zeroed(4096);
        for offset in (0..4096).step_by(8) {
            assert!(!buffer.is_freed(offset as u32));
        }
        buffer.mark_freed(16);
        buffer.mark_freed(520);
        assert!(buffer.is_freed(16));
        assert!(buffer.is_freed(520));
        buffer.clear_freed(16);
        assert!(!buffer.is_freed(16));
        assert!(buffer.is_freed(520));
        buffer.clear_freed_range(512, 64);
        assert!(!buffer.is_freed(520));
    }
}
