// Copyright (C) 2026 the Kelvaroq contributors.
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Ported from Kelvaroq 0.3.1-test.46 (`memory/hybrid/direct_reads.rs`).

//! `LARP_DIRECT_READS` (on; `0` turns it off): while the card is short of
//! room, the buffer objects the CPU writes and shaders have not read for a
//! while are read by the card in the title's own memory, over the bus,
//! instead of from a copy in the card's memory. They get a copy again once
//! they are read often or there is room.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;

pub(crate) const K64: u64 = 64 << 10;

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_DIRECT_READS").map_or(true, |v| v.trim() != "0");
        if on {
            tracing::info!("direct reads on: cold buffer objects are read in the title's memory while the card is short of room (LARP_DIRECT_READS)");
        }
        on
    })
}

/// Starts the thread that moves buffer objects, once a second. Call each
/// frame: only the first call does anything.
pub(crate) fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        if !on() {
            return;
        }
        let made = std::thread::Builder::new().name("halflight-direct-reads".to_owned()).spawn(|| {
            use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
            // SAFETY: this thread's own handle.
            unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
            for second in 1u64.. {
                std::thread::sleep(std::time::Duration::from_secs(1));
                crate::shadow::direct_pass();
                if second.is_multiple_of(30) {
                    log_activity();
                }
            }
        });
        if let Err(error) = made {
            tracing::warn!(%error, "direct reads: the thread could not be made; every buffer object keeps its copy");
        }
    });
}

static ALIVE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static OPENED: AtomicU64 = AtomicU64::new(0);
/// Refused: in the pager's window, memory the GPU owns, not private memory
/// committed whole, by the host.
static REFUSED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn device13() -> Option<&'static ID3D12Device13> {
    static DEVICE13: OnceLock<Option<ID3D12Device13>> = OnceLock::new();
    if let Some(device) = DEVICE13.get() {
        return device.as_ref();
    }
    let host = crate::host::host()?;
    DEVICE13
        .get_or_init(|| {
            let device = host.device.cast::<ID3D12Device13>().ok();
            if device.is_none() {
                tracing::warn!("direct reads: the runtime has no ID3D12Device13: objects are copied");
            }
            device
        })
        .as_ref()
}

/// Whether `[start, start + len)` is private memory, committed whole under
/// one protection: what the host can open as a heap.
fn private_committed(start: usize, len: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
    };
    let end = start + len;
    let (mut at, mut protect) = (start, None);
    while at < end {
        // SAFETY: plain data, filled by the call.
        let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: the query reads no memory at `at`.
        if unsafe { VirtualQuery(at as *const _, &mut m, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0
            || m.State != MEM_COMMIT
            || m.Type != MEM_PRIVATE
            || m.Protect & (PAGE_GUARD | PAGE_NOACCESS) != 0
            || *protect.get_or_insert(m.Protect) != m.Protect
        {
            return false;
        }
        let next = m.BaseAddress as usize + m.RegionSize;
        if next <= at {
            return false;
        }
        at = next;
    }
    true
}

/// Title memory opened as a buffer; counted while it lives.
pub(crate) struct Opened {
    pub(crate) buffer: ID3D12Resource,
    _heap: ID3D12Heap,
    len: u64,
}

impl Drop for Opened {
    fn drop(&mut self) {
        ALIVE[0].fetch_sub(1, Relaxed);
        ALIVE[1].fetch_sub(self.len, Relaxed);
    }
}

/// The 64 KiB lines that hold `[start, start + len)`: their start and bytes.
pub(crate) fn lines(start: u64, len: u64) -> (u64, u64) {
    let base = start & !(K64 - 1);
    (base, (start + len).next_multiple_of(K64) - base)
}

/// Opens title memory `[base, base + bytes)` (whole 64 KiB lines) that
/// holds the buffer object `(start, len)`. `None`: it keeps a copy.
pub(crate) fn open(base: u64, bytes: u64, (start, len): (u64, u64)) -> Option<Opened> {
    debug_assert!(base.is_multiple_of(K64) && bytes.is_multiple_of(K64) && bytes != 0);
    let refused = if crate::pager::meets_window(start, len) {
        Some(0)
    } else if crate::regions::touches_owned(start as usize, len as usize) || crate::regions::touches_taken(start as usize, len as usize) {
        Some(1)
    } else if !private_committed(base as usize, bytes as usize) {
        Some(2)
    } else {
        None
    };
    if let Some(why) = refused {
        REFUSED[why].fetch_add(1, Relaxed);
        return None;
    }
    let made = (|| -> windows::core::Result<(ID3D12Heap, ID3D12Resource)> {
        let device13 = device13().ok_or_else(windows::core::Error::empty)?;
        let host = crate::host::host().ok_or_else(windows::core::Error::empty)?;
        // SAFETY: committed memory, whole 64 KiB lines (checked above); the
        // host keeps its pages while the heap lives.
        let heap: ID3D12Heap = unsafe { device13.OpenExistingHeapFromAddress1(base as *const _, bytes as usize)? };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: the heap holds `bytes` bytes.
        unsafe { host.device.CreatePlacedResource(&heap, 0, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer)? };
        Ok((heap, buffer.ok_or_else(windows::core::Error::empty)?))
    })();
    match made {
        Ok((heap, buffer)) => {
            ALIVE[0].fetch_add(1, Relaxed);
            ALIVE[1].fetch_add(bytes, Relaxed);
            if OPENED.fetch_add(1, Relaxed) == 0 {
                tracing::info!(start = format_args!("{base:#x}"), bytes, "direct reads: the first buffer object read in place");
            }
            Some(Opened { buffer, _heap: heap, len: bytes })
        }
        Err(error) => {
            if REFUSED[3].fetch_add(1, Relaxed) < 4 {
                tracing::warn!(start = format_args!("{base:#x}"), bytes, %error, "direct reads: the host would not open title memory; a copy instead (said 4 times)");
            }
            None
        }
    }
}

/// Shaders wrote `len` bytes at `address` of title memory in place: the
/// layer's watches are told, as for bytes the layer puts back itself.
pub(crate) fn written(address: usize, len: usize) {
    if len == 0 {
        return;
    }
    crate::watch::our_write(address, len, || {
        let end = address + len;
        let mut at = address;
        while at < end {
            // SAFETY: memory of an open heap. Adding nothing marks the page
            // written and leaves the byte as the card or title left it.
            unsafe { std::sync::atomic::AtomicU8::from_ptr(at as *mut u8).fetch_or(0, Relaxed) };
            at = (at & !0xFFF) + 0x1000;
        }
    });
}

fn log_activity() {
    let opened = OPENED.load(Relaxed);
    if opened == 0 {
        return;
    }
    let [demoted, promoted] = crate::shadow::direct_moves();
    tracing::info!(
        "direct reads: {} buffer objects in place ({} MB), {opened} opened since the start; refused {:?} (pager, GPU's, not committed, host); moved in place {demoted}, back {promoted}",
        ALIVE[0].load(Relaxed),
        ALIVE[1].load(Relaxed) >> 20,
        REFUSED.each_ref().map(|n| n.load(Relaxed)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_cover_the_object_whole() {
        assert_eq!(lines(0x10000, 0x10000), (0x10000, 0x10000));
        assert_eq!(lines(0x1FFF0, 0x20), (0x10000, 0x20000));
        assert_eq!(lines(0x10010, 1), (0x10000, 0x10000));
    }

    #[test]
    fn only_memory_committed_whole_is_opened() {
        use windows_sys::Win32::System::Memory::*;
        // SAFETY: a reservation of this test's own, freed at its end.
        unsafe {
            let at = VirtualAlloc(std::ptr::null(), 0x20000, MEM_RESERVE, PAGE_READWRITE);
            assert!(!at.is_null());
            VirtualAlloc(at, 0x10000, MEM_COMMIT, PAGE_READWRITE);
            assert!(private_committed(at as usize, 0x10000));
            assert!(!private_committed(at as usize, 0x20000));
            VirtualFree(at, 0, MEM_RELEASE);
        }
    }
}
