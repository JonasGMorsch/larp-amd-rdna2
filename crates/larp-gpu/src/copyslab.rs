//! Host copies of buffer objects placed in shared heaps (`LARP_COPY_SLAB=1`).
//!
//! A host copy of a buffer object (`crate::shadow`'s uploaded copies) was one
//! committed buffer each: the driver took 330 to 1300 µs to make it, in the
//! thread that preparing a submission's pass over the view heap
//! (`crate::draw`) runs on, so 2,575 of them at a heap's first pass took a
//! second, and a hundred in a frame of play made it 30 to 190 ms (the hitches
//! of the run's frame times). Here the copies are placed in 64 MiB heaps of
//! buffers, in first-fit ranges: placing takes microseconds. A range goes
//! back when the host destroys its buffer (a minimal COM object in the
//! buffer's private data, as `crate::hostmem` counts bytes), so the memory
//! is never reused while the card or the layer may still use the buffer.
//!
//! A placed buffer is not zeroed as a committed one is: only for copies whose
//! every byte up to their length goes up from title memory before it is read
//! (`Shadow::uploaded_copy`'s); where no upload memory can be made for that
//! first upload, `lookup` makes a committed (zeroed) copy instead.
//! Memory of heaps is counted into the copies' pool whole, as the card takes
//! it.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

/// Bytes of a heap made for more copies (capped at 16 MiB on `tight_vram()` cards).
const SLAB: u64 = 64 << 20;
const SLAB_TIGHT: u64 = 16 << 20;
/// Ranges are on this (a buffer's placement alignment).
const ALIGN: u64 = 64 << 10;

fn slab_bytes() -> u64 {
    if crate::cardmem::tight_vram() { SLAB_TIGHT } else { SLAB }
}

fn under_vram_pressure() -> bool {
    crate::cardmem::tight_vram()
        || crate::cardmem::figures().is_some_and(|f| f.used > f.target())
}

/// `LARP_COPY_SLAB=1`: uploaded host copies are placed in shared heaps.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_COPY_SLAB").is_ok_and(|v| !matches!(v.trim(), "" | "0")))
}

struct FreeRanges {
    bytes: u64,
    free_bytes: u64,
    /// Free ranges: offset to length, apart and not touching.
    free: BTreeMap<u64, u64>,
}

impl FreeRanges {
    fn new(bytes: u64) -> Self {
        Self { bytes, free_bytes: bytes, free: BTreeMap::from([(0, bytes)]) }
    }

    fn empty(&self) -> bool {
        self.free_bytes == self.bytes
    }

    fn take(&mut self, size: u64) -> Option<u64> {
        let found = self.free.iter().find(|&(_, &len)| len >= size).map(|(&at, &len)| (at, len));
        let (at, len) = found?;
        self.free.remove(&at);
        if len > size {
            self.free.insert(at + size, len - size);
        }
        self.free_bytes -= size;
        Some(at)
    }

    fn give(&mut self, mut at: u64, mut size: u64) {
        self.free_bytes += size;
        if let Some((&before, &len)) = self.free.range(..at).next_back()
            && before + len == at
        {
            self.free.remove(&before);
            (at, size) = (before, len + size);
        }
        if let Some(&len) = self.free.get(&(at + size)) {
            self.free.remove(&(at + size));
            size += len;
        }
        self.free.insert(at, size);
    }
}

struct Slab {
    heap: ID3D12Heap,
    ranges: FreeRanges,
}

impl Slab {
    fn empty(&self) -> bool {
        self.ranges.empty()
    }

    fn take(&mut self, size: u64) -> Option<u64> {
        self.ranges.take(size)
    }

    fn give(&mut self, at: u64, size: u64) {
        self.ranges.give(at, size);
    }
}

static SLABS: Mutex<Vec<Option<Slab>>> = Mutex::new(Vec::new());

/// Counts: buffers placed, ranges given back, heaps made, placements refused.
pub(crate) static COUNT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// A range of heap `slab` of `size` bytes, taken first-fit.
fn take(slabs: &mut [Option<Slab>], size: u64) -> Option<(usize, u64)> {
    for (n, slot) in slabs.iter_mut().enumerate() {
        if let Some(slab) = slot.as_mut()
            && let Some(at) = slab.take(size)
        {
            return Some((n, at));
        }
    }
    None
}

fn give(slab_idx: usize, at: u64, size: u64) {
    let released = {
        let mut slabs = SLABS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(Some(slab)) = slabs.get_mut(slab_idx) else { return };
        slab.give(at, size);
        let is_empty = slab.empty();
        if is_empty {
            let drop_spare = under_vram_pressure();
            let other_empty = slabs
                .iter()
                .enumerate()
                .any(|(i, s)| i != slab_idx && s.as_ref().is_some_and(Slab::empty));
            if drop_spare || other_empty {
                slabs[slab_idx].take()
            } else {
                None
            }
        } else {
            None
        }
    };
    // Drop the `ID3D12Heap` outside `SLABS` so COM release never blocks other threads.
    drop(released);
    COUNT[1].fetch_add(1, Ordering::Relaxed);
}

/// Drops empty copy slabs during periodic sweeps when VRAM is tight or above target.
pub(crate) fn trim_idle() {
    if !on() {
        return;
    }
    let keep_one = !under_vram_pressure();
    let released: Vec<Slab> = {
        let mut slabs = SLABS.lock().unwrap_or_else(|e| e.into_inner());
        let mut kept_empty = false;
        let mut out = Vec::new();
        for slot in slabs.iter_mut() {
            if slot.as_ref().is_some_and(Slab::empty) {
                if keep_one && !kept_empty {
                    kept_empty = true;
                } else if let Some(s) = slot.take() {
                    out.push(s);
                }
            }
        }
        out
    };
    drop(released);
}

/// A buffer of `size` bytes (a multiple of 64 KiB) placed in a shared heap,
/// as `Host::uav_buffer` describes it; `None` where it cannot be made (the
/// caller makes a committed one).
pub(crate) fn buffer(device: &ID3D12Device, size: u64) -> Option<ID3D12Resource> {
    let size = size.max(1).next_multiple_of(ALIGN);
    let bytes = slab_bytes();
    // Oversized buffers fall back to a dedicated committed buffer instead of
    // pinning an oversized slab in VRAM.
    if size > bytes {
        return None;
    }
    let (slab, at, heap) = {
        let existing = {
            let mut slabs = SLABS.lock().unwrap_or_else(|e| e.into_inner());
            take(&mut slabs, size).map(|(idx, at)| (idx, at, slabs[idx].as_ref().unwrap().heap.clone()))
        };
        if let Some(found) = existing {
            found
        } else {
            // Respect the card's VRAM budget before allocating another slab;
            // when tight, let the caller make a small committed buffer instead.
            if !crate::cardmem::may_place(bytes) {
                COUNT[3].fetch_add(1, Ordering::Relaxed);
                return None;
            }
            // Create the heap outside `SLABS` so driver allocation does not stall `give()`.
            let mut desc = D3D12_HEAP_DESC {
                SizeInBytes: bytes,
                Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                Alignment: 0,
                Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS | D3D12_HEAP_FLAG_CREATE_NOT_ZEROED,
            };
            let mut heap: Option<ID3D12Heap> = None;
            // SAFETY: plain creation.
            let mut made = unsafe { device.CreateHeap(&desc, &mut heap) };
            if made.is_err() {
                desc.Flags = D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS;
                heap = None;
                // SAFETY: plain creation fallback without CREATE_NOT_ZEROED.
                made = unsafe { device.CreateHeap(&desc, &mut heap) };
            }
            if made.is_err() {
                COUNT[3].fetch_add(1, Ordering::Relaxed);
                return None;
            }
            let heap = heap?;
            crate::hostmem::heap(crate::hostmem::Pool::Copies, &heap);
            COUNT[2].fetch_add(1, Ordering::Relaxed);
            let mut fresh = Slab {
                heap: heap.clone(),
                ranges: FreeRanges::new(bytes),
            };
            let at = fresh.take(size).expect("fresh slab fits size <= bytes");
            let mut slabs = SLABS.lock().unwrap_or_else(|e| e.into_inner());
            let idx = if let Some(pos) = slabs.iter().position(Option::is_none) {
                slabs[pos] = Some(fresh);
                pos
            } else {
                slabs.push(Some(fresh));
                slabs.len() - 1
            };
            (idx, at, heap)
        }
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: plain placement in a live heap, on a range no live buffer holds.
    let made = unsafe { device.CreatePlacedResource(&heap, at, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer) };
    let Some(buffer) = made.ok().and(buffer) else {
        give(slab, at, size);
        COUNT[3].fetch_add(1, Ordering::Relaxed);
        return None;
    };
    // The range goes back when the host destroys the buffer.
    let range = Box::into_raw(Box::new(Range { methods: &METHODS, refs: AtomicU32::new(1), slab, at, size }));
    // SAFETY: a COM object of ours, its first field its method table.
    let unknown = unsafe { IUnknown::from_raw(range.cast()) };
    // SAFETY: a plain call on a live object; the host takes a reference of its
    // own and releases it when it destroys the buffer.
    if unsafe { buffer.SetPrivateDataInterface(&KEY, &unknown) }.is_err() {
        // `unknown` goes here and gives the range back with the buffer
        // still alive: the buffer is let go, not used.
        drop(buffer);
        COUNT[3].fetch_add(1, Ordering::Relaxed);
        return None;
    }
    COUNT[0].fetch_add(1, Ordering::Relaxed);
    Some(buffer)
}

/// A placed buffer's range: private data of the buffer, a minimal COM object
/// (its first field the table of `IUnknown`'s three methods) whose last
/// release gives the range back.
#[repr(C)]
struct Range {
    methods: &'static Methods,
    refs: AtomicU32,
    slab: usize,
    at: u64,
    size: u64,
}

#[repr(C)]
struct Methods {
    query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

static METHODS: Methods = Methods { query: Range::query, add_ref: Range::add_ref, release: Range::release };

/// The key of a [`Range`] in a buffer's private data.
const KEY: GUID = GUID::from_u128(0x6d1c_a05e_7b94_4f20_8e3a_b2c9_41f7_d6a8);

impl Range {
    unsafe extern "system" fn query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
        if out.is_null() {
            return windows::Win32::Foundation::E_POINTER;
        }
        // SAFETY: the caller's pointers; `this` is a live `Range`.
        unsafe {
            if !iid.is_null() && *iid == IUnknown::IID {
                Range::add_ref(this);
                *out = this;
                windows::Win32::Foundation::S_OK
            } else {
                *out = std::ptr::null_mut();
                windows::Win32::Foundation::E_NOINTERFACE
            }
        }
    }

    unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
        // SAFETY: a live `Range`.
        unsafe { &*this.cast::<Range>() }.refs.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: *mut c_void) -> u32 {
        // SAFETY: a live `Range`.
        let left = unsafe { &*this.cast::<Range>() }.refs.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            // SAFETY: the last reference: made by `Box::into_raw` in `buffer`.
            let range = unsafe { Box::from_raw(this.cast::<Range>()) };
            give(range.slab, range.at, range.size);
        }
        left
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_ranges_coalesce_and_detect_empty_slab() {
        let mut r = FreeRanges::new(SLAB_TIGHT);
        assert!(r.empty());
        let a = r.take(4 << 20).unwrap();
        let b = r.take(8 << 20).unwrap();
        let c = r.take(4 << 20).unwrap();
        assert_eq!((a, b, c), (0, 4 << 20, 12 << 20));
        assert!(!r.empty());
        assert_eq!(r.take(ALIGN), None);

        // Return out of order and confirm full coalescing back to empty.
        r.give(c, 4 << 20);
        assert!(!r.empty());
        r.give(a, 4 << 20);
        assert!(!r.empty());
        r.give(b, 8 << 20);
        assert!(r.empty());
        assert_eq!(r.free.len(), 1);
        assert_eq!(r.free.get(&0), Some(&SLAB_TIGHT));
    }
}
