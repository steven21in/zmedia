//! Memory for DRAW.EXE and EDITOR.EXE (which builds this same file), and the few C functions Rust's core calls.
//!
//! Zarus OS never takes back what VirtualAlloc gave, so freed blocks are kept here
//! and used again. Small blocks come in powers of two from 1 MiB pieces. Large ones
//! (tiles, pictures) go back to a list and may be cut up or joined with neighbours,
//! so opening one photo after another doesn't need more and more.

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::ffi::c_void;

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn VirtualAlloc(addr: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut u8;
}

const SMALL: usize = 32 << 10;
/// Large blocks are whole multiples of this.
const UNIT: usize = 64 << 10;
/// Asked of the system at a time, at least.
const PIECE: usize = 16 << 20;
const RANGES: usize = 4096;

struct Heap {
    /// Freed small blocks by size (16 bytes << k), each holding the next's address.
    free: [usize; 12],
    /// The piece small blocks are cut from.
    at: usize,
    end: usize,
    /// Free large ranges (start, length), by address.
    ranges: [(usize, usize); RANGES],
    n: usize,
}

struct Memory(UnsafeCell<Heap>);

// SAFETY: both programs have one thread.
unsafe impl Sync for Memory {}

#[global_allocator]
static MEMORY: Memory = Memory(UnsafeCell::new(Heap { free: [0; 12], at: 0, end: 0, ranges: [(0, 0); RANGES], n: 0 }));

impl Heap {
    fn large(&mut self, len: usize) -> usize {
        for grown in [false, true] {
            // The smallest range that fits.
            let mut best: Option<usize> = None;
            for i in 0..self.n {
                let l = self.ranges[i].1;
                if l >= len && best.is_none_or(|b| l < self.ranges[b].1) {
                    best = Some(i);
                }
            }
            if let Some(i) = best {
                let (s, l) = self.ranges[i];
                if l == len {
                    self.ranges.copy_within(i + 1..self.n, i);
                    self.n -= 1;
                } else {
                    self.ranges[i] = (s + len, l - len);
                }
                return s;
            }
            if grown {
                break;
            }
            let size = len.max(PIECE);
            // MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE
            // SAFETY: a new area of our own.
            let mut p = unsafe { VirtualAlloc(core::ptr::null_mut(), size, 0x3000, 4) } as usize;
            let mut got = size;
            if p == 0 && size > len {
                // SAFETY: as above.
                p = unsafe { VirtualAlloc(core::ptr::null_mut(), len, 0x3000, 4) } as usize;
                got = len;
            }
            if p == 0 {
                return 0;
            }
            self.give(p, got);
        }
        0
    }

    /// Put a large range back, joined with its neighbours.
    fn give(&mut self, start: usize, len: usize) {
        let i = self.ranges[..self.n].partition_point(|r| r.0 < start);
        let joins_before = i > 0 && self.ranges[i - 1].0 + self.ranges[i - 1].1 == start;
        let joins_after = i < self.n && start + len == self.ranges[i].0;
        match (joins_before, joins_after) {
            (true, true) => {
                self.ranges[i - 1].1 += len + self.ranges[i].1;
                self.ranges.copy_within(i + 1..self.n, i);
                self.n -= 1;
            }
            (true, false) => self.ranges[i - 1].1 += len,
            (false, true) => self.ranges[i] = (start, len + self.ranges[i].1),
            (false, false) if self.n < RANGES => {
                self.ranges.copy_within(i..self.n, i + 1);
                self.ranges[i] = (start, len);
                self.n += 1;
            }
            _ => {} // no room to remember it: lost until we end
        }
    }
}

fn class(l: &Layout) -> Option<usize> {
    let n = l.size().max(l.align()).max(16).next_power_of_two();
    (n <= SMALL).then(|| n.trailing_zeros() as usize - 4)
}

// SAFETY: blocks are never handed out twice; one thread (see `Memory`).
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        unsafe {
            let h = &mut *self.0.get();
            let Some(k) = class(&l) else {
                return h.large(l.size().next_multiple_of(UNIT)) as *mut u8;
            };
            if h.free[k] != 0 {
                let p = h.free[k];
                h.free[k] = *(p as *const usize);
                return p as *mut u8;
            }
            let size = 16usize << k;
            let mut at = h.at.next_multiple_of(size);
            if h.at == 0 || at + size > h.end {
                let p = h.large(1 << 20);
                if p == 0 {
                    return core::ptr::null_mut();
                }
                h.end = p + (1 << 20);
                at = p;
            }
            h.at = at + size;
            at as *mut u8
        }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe {
            let h = &mut *self.0.get();
            match class(&l) {
                Some(k) => {
                    *(p as *mut usize) = h.free[k];
                    h.free[k] = p as usize;
                }
                None => h.give(p as usize, l.size().next_multiple_of(UNIT)),
            }
        }
    }
}

#[unsafe(no_mangle)]
pub static _fltused: i32 = 0;

/// Named by the unwinding tables of Rust's own ready-built code; panics end the
/// program, so nothing ever calls it.
#[unsafe(no_mangle)]
pub extern "C" fn __CxxFrameHandler3() {}

/// The stack is all there from the start: nothing to probe.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __chkstk() {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn memcpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    unsafe { core::arch::asm!("rep movsb", inout("rcx") n => _, inout("rdi") d => _, inout("rsi") s => _, options(nostack, preserves_flags)) };
    d
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn memmove(to: *mut c_void, from: *const c_void, n: usize) -> *mut c_void {
    let (d, s) = (to as *mut u8, from as *const u8);
    unsafe {
        if (d as usize).wrapping_sub(s as usize) >= n {
            return memcpy(to, from, n);
        }
        // Overlapping, going up: from the end, eight bytes at a time.
        let mut i = n;
        while i >= 8 {
            i -= 8;
            let v = (s.add(i) as *const u64).read_unaligned();
            (d.add(i) as *mut u64).write_unaligned(v);
        }
        while i > 0 {
            i -= 1;
            core::ptr::write_volatile(d.add(i), *s.add(i));
        }
    }
    to
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn memset(d: *mut c_void, c: i32, n: usize) -> *mut c_void {
    unsafe { core::arch::asm!("rep stosb", inout("rcx") n => _, inout("rdi") d => _, in("al") c as u8, options(nostack, preserves_flags)) };
    d
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let (a, b) = (a as *const u8, b as *const u8);
    for i in 0..n {
        // SAFETY: the caller's buffers are n bytes long.
        let (x, y) = unsafe { (core::ptr::read_volatile(a.add(i)), core::ptr::read_volatile(b.add(i))) };
        if x != y {
            return x as i32 - y as i32;
        }
    }
    0
}
