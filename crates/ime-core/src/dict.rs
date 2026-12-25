//! Zero-copy `mmap`-backed flat-arena binary dictionary bundle (`JYUTIME3`).
//! Eliminates heap copies of arenas, phrase/english/abbrev tables, and metadata `HashMap`s
//! so runtime memory footprint drops from ~81 MB to ~15–22 MB and cold start drops to < 2 ms.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
#[cfg(not(any(unix, windows)))]
use std::io::Read;
use std::io::{BufWriter, Write};
use std::ops::Range;
use std::path::Path;
use std::sync::OnceLock;

pub const BUNDLE_MAGIC: &[u8; 8] = b"JYUTIME3";
pub const PHRASE_FLAG_PURE_CJK: u8 = 1 << 0;

/// Header layout: 8-byte magic + 25 section descriptors × (offset: u64, count_or_len: u64) = 408 bytes.
const NUM_SECTIONS: usize = 25;
const HEADER_SIZE: usize = 8 + NUM_SECTIONS * 16;

// Section indices
const SEC_CODE_ARENA: usize = 0;
const SEC_TEXT_ARENA: usize = 1;
const SEC_CODE_GROUPS: usize = 2; // 12 B each: code_off u32, code_len u16, count u16, start u32
const SEC_PHRASES: usize = 3; // 16 B each: text_off u32, text_len u16, flags u8, tone_len u8, weight u32, tones_packed u32
const SEC_EN_ARENA: usize = 4;
const SEC_ENGLISH: usize = 5; // 16 B each: key_off u32, key_len u16, text_len u16, text_off u32, weight u32
const SEC_ABBREV_ARENA: usize = 6;
const SEC_ABBREV: usize = 7; // 16 B each: abbrev [u8;3], abbrev_len u8, text_off u32, text_len u16, _pad u16, weight u32
const SEC_META_ARENA: usize = 8; // Shared deduplicated UTF-8 arena for all metadata keys & values
const SEC_SYL_GROUPS: usize = 9; // 12 B each: key_off u32, key_len u16, count u16, start u32
const SEC_SYL_TARGETS: usize = 10; // 8 B each: canon_off u32, canon_len u8, tone u8, is_fuzzy_ee u8, _pad u8
const SEC_INIT_CANON_HDR: usize = 11; // 26 × 8 B: start u32, count u32
const SEC_INIT_CANON_ENT: usize = 12; // 8 B each: off u32, len u16, _pad u16
const SEC_INIT_DER_HDR: usize = 13; // 26 × 8 B: start u32, count u32
const SEC_INIT_DER_ENT: usize = 14; // 8 B each: off u32, len u16, _pad u16
const SEC_EMOJI_GROUPS: usize = 15; // 12 B each (into SEC_STR_VALS)
const SEC_HK_PRED_GROUPS: usize = 16; // 12 B each (into SEC_STR_VALS)
const SEC_BG_PRED_GROUPS: usize = 17; // 12 B each (into SEC_STR_VALS)
const SEC_SYM_GROUPS: usize = 18; // 12 B each (into SEC_STR_VALS)
const SEC_STR_VALS: usize = 19; // 8 B each: off u32, len u16, _pad u16
const SEC_CUSTOM_GROUPS: usize = 20; // 12 B each (into SEC_WT_VALS)
const SEC_PLACE_GROUPS: usize = 21; // 12 B each (into SEC_WT_VALS)
const SEC_WT_VALS: usize = 22; // 12 B each: off u32, len u16, _pad u16, weight u32
const SEC_HK_VARIANTS: usize = 23; // 8 B each: src u32, dst u32 (sorted by src)
const SEC_CANON_TONED: usize = 24; // newline-delimited UTF-8 canonical toned syllables (for auditing)

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyllableTarget {
    pub canonical: String,
    pub tone: u8,
    pub is_fuzzy_ee: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CodeGroup {
    pub code_off: u32,
    pub code_len: u16,
    pub count: u16,
    pub start: u32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CompactPhrase {
    pub text_off: u32,
    pub text_len: u16,
    pub flags: u8,
    pub tone_len: u8,
    pub weight: u32,
    pub tones_packed: u32,
}

impl CompactPhrase {
    #[inline]
    pub fn pack_tones(tones: &[u8]) -> (u8, u32) {
        let mut packed = 0u32;
        for (i, &t) in tones.iter().take(10).enumerate() {
            packed |= ((t & 0x7) as u32) << (i * 3);
        }
        (tones.len().min(255) as u8, packed)
    }

    #[inline]
    pub fn tone_at(&self, idx: usize) -> u8 {
        if idx >= 10 || idx >= self.tone_len as usize {
            0
        } else {
            ((self.tones_packed >> (idx * 3)) & 0x7) as u8
        }
    }

    #[inline]
    pub fn is_pure_cjk(&self) -> bool {
        (self.flags & PHRASE_FLAG_PURE_CJK) != 0
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CompactEnglish {
    pub key_off: u32,
    pub key_len: u16,
    pub text_len: u16,
    pub text_off: u32,
    pub weight: u32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CompactAbbrev {
    pub abbrev: [u8; 3],
    pub abbrev_len: u8,
    pub text_off: u32,
    pub text_len: u16,
    pub _pad: u16,
    pub weight: u32,
}

impl CompactAbbrev {
    #[inline]
    pub fn abbrev_str(&self) -> &str {
        let len = (self.abbrev_len as usize).min(3);
        std::str::from_utf8(&self.abbrev[..len]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SylTargetRef<'a> {
    pub canonical: &'a str,
    pub tone: u8,
    pub is_fuzzy_ee: bool,
}

// ---------------------------------------------------------------------------
// Zero-dependency read-only backing storage (`mmap` on Unix, `Vec` on Windows/bytes)
// ---------------------------------------------------------------------------

enum BackingBytes {
    #[cfg(unix)]
    Mmap { ptr: *mut u8, len: usize },
    #[cfg(windows)]
    WinMmap {
        ptr: *const u8,
        len: usize,
        mapping: isize,
    },
    Owned(Vec<u8>),
}

unsafe impl Send for BackingBytes {}
unsafe impl Sync for BackingBytes {}

impl BackingBytes {
    #[inline]
    fn as_slice(&self) -> &[u8] {
        match self {
            #[cfg(unix)]
            BackingBytes::Mmap { ptr, len } => unsafe { std::slice::from_raw_parts(*ptr, *len) },
            #[cfg(windows)]
            BackingBytes::WinMmap { ptr, len, .. } => unsafe {
                std::slice::from_raw_parts(*ptr, *len)
            },
            BackingBytes::Owned(v) => v.as_slice(),
        }
    }

    #[cfg(windows)]
    fn map_file_win(file: &File, len: usize) -> Result<Self, String> {
        use std::ffi::c_void;
        use std::os::windows::io::AsRawHandle;

        const PAGE_READONLY: u32 = 0x02;
        const FILE_MAP_READ: u32 = 0x0004;

        extern "system" {
            fn CreateFileMappingW(
                hfile: isize,
                attrs: *const c_void,
                protect: u32,
                max_high: u32,
                max_low: u32,
                name: *const u16,
            ) -> isize;
            fn MapViewOfFile(
                hmap: isize,
                access: u32,
                off_high: u32,
                off_low: u32,
                bytes: usize,
            ) -> *const c_void;
            fn UnmapViewOfFile(addr: *const c_void) -> i32;
            fn CloseHandle(h: isize) -> i32;
        }

        let handle = file.as_raw_handle() as isize;
        let mapping = unsafe {
            CreateFileMappingW(handle, std::ptr::null(), PAGE_READONLY, 0, 0, std::ptr::null())
        };
        if mapping == 0 {
            return Err(format!(
                "CreateFileMappingW failed ({})",
                std::io::Error::last_os_error()
            ));
        }
        let ptr = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, len) };
        if ptr.is_null() {
            let err = std::io::Error::last_os_error();
            unsafe {
                CloseHandle(mapping);
            }
            return Err(format!("MapViewOfFile failed ({err})"));
        }
        let _ = UnmapViewOfFile as unsafe extern "system" fn(*const c_void) -> i32;
        Ok(BackingBytes::WinMmap {
            ptr: ptr as *const u8,
            len,
            mapping,
        })
    }

    #[cfg(unix)]
    fn map_file(file: &File, len: usize) -> Result<Self, String> {
        use std::ffi::c_void;
        use std::os::unix::io::AsRawFd;

        extern "C" {
            fn mmap(
                addr: *mut c_void,
                len: usize,
                prot: i32,
                flags: i32,
                fd: i32,
                offset: i64,
            ) -> *mut c_void;
        }
        const PROT_READ: i32 = 1;
        const MAP_PRIVATE: i32 = 0x0002;
        const MAP_FAILED: *mut c_void = !0usize as *mut c_void;

        let ptr = unsafe { mmap(std::ptr::null_mut(), len, PROT_READ, MAP_PRIVATE, file.as_raw_fd(), 0) };
        if ptr == MAP_FAILED || ptr.is_null() {
            return Err(format!("mmap failed ({})", std::io::Error::last_os_error()));
        }
        Ok(BackingBytes::Mmap {
            ptr: ptr as *mut u8,
            len,
        })
    }
}

impl Drop for BackingBytes {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let BackingBytes::Mmap { ptr, len } = *self {
            use std::ffi::c_void;
            extern "C" {
                fn munmap(addr: *mut c_void, len: usize) -> i32;
            }
            unsafe {
                munmap(ptr as *mut c_void, len);
            }
        }
        #[cfg(windows)]
        if let BackingBytes::WinMmap { ptr, mapping, .. } = *self {
            use std::ffi::c_void;
            extern "system" {
                fn UnmapViewOfFile(addr: *const c_void) -> i32;
                fn CloseHandle(h: isize) -> i32;
            }
            unsafe {
                UnmapViewOfFile(ptr as *const c_void);
                CloseHandle(mapping);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Safe zero-copy little-endian helpers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default)]
struct SectionSpan {
    off: usize,
    count: usize,
}

#[inline]
fn u16_at(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([bytes[off], bytes[off + 1]])
}

#[inline]
fn u32_at(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

#[inline]
fn u64_at(bytes: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        bytes[off],
        bytes[off + 1],
        bytes[off + 2],
        bytes[off + 3],
        bytes[off + 4],
        bytes[off + 5],
        bytes[off + 6],
        bytes[off + 7],
    ])
}

#[inline]
fn bytes_at(arena: &[u8], off: u32, len: u16) -> &[u8] {
    let s = off as usize;
    let e = s.saturating_add(len as usize);
    if e <= arena.len() {
        &arena[s..e]
    } else {
        &[]
    }
}

#[inline]
fn str_at(arena: &[u8], off: u32, len: u16) -> &str {
    std::str::from_utf8(bytes_at(arena, off, len)).unwrap_or("")
}

#[inline]
fn str_at_u8(arena: &[u8], off: u32, len: u8) -> &str {
    str_at(arena, off, len as u16)
}

#[inline]
fn cmp_prefix_space_bytes(cb: &[u8], pb: &[u8]) -> std::cmp::Ordering {
    let min_len = cb.len().min(pb.len());
    match cb[..min_len].cmp(&pb[..min_len]) {
        std::cmp::Ordering::Equal => {
            if cb.len() <= pb.len() {
                std::cmp::Ordering::Less
            } else {
                cb[pb.len()].cmp(&b' ')
            }
        }
        ord => ord,
    }
}

#[inline]
fn starts_with_prefix_space_bytes(cb: &[u8], pb: &[u8]) -> bool {
    cb.len() > pb.len() && cb[..pb.len()] == *pb && cb[pb.len()] == b' '
}

#[inline]
fn second_byte_rank(b: &[u8]) -> usize {
    if b.len() < 2 || b[1] < b'a' {
        0
    } else if b[1] <= b'z' {
        1 + (b[1] - b'a') as usize
    } else {
        27
    }
}

#[inline]
fn binary_search_group_range(
    bytes: &[u8],
    groups: SectionSpan,
    arena: &[u8],
    target: &str,
    mut lo: usize,
    mut hi: usize,
) -> Option<Range<usize>> {
    let tb = target.as_bytes();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let g_off = groups.off + mid * 12;
        let key_off = u32_at(bytes, g_off);
        let key_len = u16_at(bytes, g_off + 4);
        let key = bytes_at(arena, key_off, key_len);
        match key.cmp(tb) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => {
                let count = u16_at(bytes, g_off + 6) as usize;
                let start = u32_at(bytes, g_off + 8) as usize;
                return Some(start..(start + count));
            }
        }
    }
    None
}

#[inline]
fn binary_search_group(
    bytes: &[u8],
    groups: SectionSpan,
    arena: &[u8],
    target: &str,
) -> Option<(usize, usize)> {
    binary_search_group_range(bytes, groups, arena, target, 0, groups.count)
        .map(|r| (r.start, r.end - r.start))
}

const HK_VAR_TABLE_SIZE: usize = 128; // power of 2, > 2x 61 entries

// ---------------------------------------------------------------------------
// Zero-copy runtime dictionary (`CompiledBundle`)
// ---------------------------------------------------------------------------

pub struct CompiledBundle {
    backing: BackingBytes,
    secs: [SectionSpan; NUM_SECTIONS],
    /// Monotonic first-byte bounds `[a..=z]` + end sentinel for O(1) range narrowing.
    code_1b: [u32; 27],
    /// Lazy 2-byte sub-bounds per first letter `'a'..='z'` inside `SEC_CODE_GROUPS`.
    code_2b: [OnceLock<Box<[u32; 29]>>; 26],
    en_1b: [u32; 27],
    syl_1b: [u32; 27],
    abbrev_1b: [u32; 27],
    /// Open-addressed L1-resident table for `SEC_HK_VARIANTS` (0 key = empty slot).
    hk_var_table: [(u32, u32); HK_VAR_TABLE_SIZE],
    hk_var_min: u32,
    hk_var_max: u32,
}

impl CompiledBundle {
    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        #[allow(unused_mut)]
        let mut file =
            File::open(path).map_err(|e| format!("open error ({}): {e}", path.display()))?;
        let file_len = file
            .metadata()
            .map_err(|e| format!("stat error: {e}"))?
            .len() as usize;
        if file_len < HEADER_SIZE {
            return Err("jyutime.dat truncated (smaller than header)".to_string());
        }
        #[cfg(unix)]
        let backing = BackingBytes::map_file(&file, file_len)?;
        #[cfg(windows)]
        let backing = BackingBytes::map_file_win(&file, file_len)?;
        #[cfg(not(any(unix, windows)))]
        let backing = {
            let mut buf = Vec::with_capacity(file_len);
            file.read_to_end(&mut buf)
                .map_err(|e| format!("read error: {e}"))?;
            BackingBytes::Owned(buf)
        };
        Self::from_backing(backing)
    }

    pub fn load_from_bytes(bytes: &[u8]) -> Result<Self, String> {
        Self::from_backing(BackingBytes::Owned(bytes.to_vec()))
    }

    fn from_backing(backing: BackingBytes) -> Result<Self, String> {
        let buf = backing.as_slice();
        if buf.len() < HEADER_SIZE {
            return Err("jyutime.dat truncated".to_string());
        }
        if &buf[0..8] != BUNDLE_MAGIC {
            return Err("invalid jyutime.dat magic header (expected JYUTIME3)".to_string());
        }
        let mut secs = [SectionSpan::default(); NUM_SECTIONS];
        for (i, sec) in secs.iter_mut().enumerate() {
            let h_off = 8 + i * 16;
            let off = u64_at(buf, h_off) as usize;
            let count = u64_at(buf, h_off + 8) as usize;
            let elem_size = section_elem_size(i);
            let byte_len = count
                .checked_mul(elem_size)
                .ok_or_else(|| format!("section {i} overflow"))?;
            let end = off
                .checked_add(byte_len)
                .ok_or_else(|| format!("section {i} bounds overflow"))?;
            if end > buf.len() {
                return Err(format!("section {i} out of bounds ({end} > {})", buf.len()));
            }
            *sec = SectionSpan { off, count };
        }
        // Build O(1) first-byte index tables (purely in-memory, zero file format change)
        let build_1b_group = |groups: SectionSpan, arena_sec: SectionSpan| -> [u32; 27] {
            let arena = &buf[arena_sec.off..arena_sec.off + arena_sec.count];
            let mut tbl = [0u32; 27];
            let mut prev = 0usize;
            for (i, slot) in tbl.iter_mut().enumerate() {
                let target = b'a' + i as u8;
                let mut lo = prev;
                let mut hi = groups.count;
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    let g_off = groups.off + mid * 12;
                    let key = bytes_at(arena, u32_at(buf, g_off), u16_at(buf, g_off + 4));
                    let fb = key.first().copied().unwrap_or(0);
                    if fb < target {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                *slot = lo as u32;
                prev = lo;
            }
            tbl
        };
        let code_1b = build_1b_group(secs[SEC_CODE_GROUPS], secs[SEC_CODE_ARENA]);
        let syl_1b = build_1b_group(secs[SEC_SYL_GROUPS], secs[SEC_META_ARENA]);

        let en_1b = {
            let groups = secs[SEC_ENGLISH];
            let arena = &buf[secs[SEC_EN_ARENA].off..secs[SEC_EN_ARENA].off + secs[SEC_EN_ARENA].count];
            let mut tbl = [0u32; 27];
            let mut prev = 0usize;
            for (i, slot) in tbl.iter_mut().enumerate() {
                let target = b'a' + i as u8;
                let mut lo = prev;
                let mut hi = groups.count;
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    let e_off = groups.off + mid * 16;
                    let key = bytes_at(arena, u32_at(buf, e_off), u16_at(buf, e_off + 4));
                    let fb = key.first().copied().unwrap_or(0);
                    if fb < target {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                *slot = lo as u32;
                prev = lo;
            }
            tbl
        };

        let abbrev_1b = {
            let groups = secs[SEC_ABBREV];
            let mut tbl = [0u32; 27];
            let mut prev = 0usize;
            for (i, slot) in tbl.iter_mut().enumerate() {
                let target = b'a' + i as u8;
                let mut lo = prev;
                let mut hi = groups.count;
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    let a_off = groups.off + mid * 16;
                    let fb = if buf[a_off + 3] > 0 { buf[a_off] } else { 0 };
                    if fb < target {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                *slot = lo as u32;
                prev = lo;
            }
            tbl
        };

        let mut hk_var_table = [(0u32, 0u32); HK_VAR_TABLE_SIZE];
        let mut hk_var_min = u32::MAX;
        let mut hk_var_max = 0u32;
        let var_sec = secs[SEC_HK_VARIANTS];
        for i in 0..var_sec.count {
            let o = var_sec.off + i * 8;
            let src = u32_at(buf, o);
            let dst = u32_at(buf, o + 4);
            if src == 0 {
                continue;
            }
            if src < hk_var_min {
                hk_var_min = src;
            }
            if src > hk_var_max {
                hk_var_max = src;
            }
            let mut idx = (src.wrapping_mul(0x9E37_79B1) as usize) & (HK_VAR_TABLE_SIZE - 1);
            loop {
                if hk_var_table[idx].0 == 0 || hk_var_table[idx].0 == src {
                    hk_var_table[idx] = (src, dst);
                    break;
                }
                idx = (idx + 1) & (HK_VAR_TABLE_SIZE - 1);
            }
        }

        let code_2b = std::array::from_fn(|_| OnceLock::new());
        Ok(Self {
            backing,
            secs,
            code_1b,
            code_2b,
            en_1b,
            syl_1b,
            abbrev_1b,
            hk_var_table,
            hk_var_min,
            hk_var_max,
        })
    }

    #[inline]
    fn code_search_bounds(&self, tb: &[u8]) -> (usize, usize) {
        let total = self.secs[SEC_CODE_GROUPS].count;
        let Some(&b0) = tb.first() else {
            return (0, total);
        };
        if !b0.is_ascii_lowercase() {
            return (0, total);
        }
        let i0 = (b0 - b'a') as usize;
        let lo0 = self.code_1b[i0] as usize;
        let hi0 = self.code_1b[i0 + 1] as usize;
        if lo0 >= hi0 || tb.len() < 2 {
            return (lo0, hi0);
        }
        let sub = self.code_2b[i0].get_or_init(|| {
            let b = self.bytes();
            let g_base = self.secs[SEC_CODE_GROUPS].off;
            let arena = self.sec_bytes(SEC_CODE_ARENA);
            let mut tbl = Box::new([0u32; 29]);
            tbl[0] = lo0 as u32;
            tbl[28] = hi0 as u32;
            let mut prev = lo0;
            for r in 1..28usize {
                let mut lo = prev;
                let mut hi = hi0;
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    let g_off = g_base + mid * 12;
                    let key = bytes_at(arena, u32_at(b, g_off), u16_at(b, g_off + 4));
                    if second_byte_rank(key) < r {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                tbl[r] = lo as u32;
                prev = lo;
            }
            tbl
        });
        let r = second_byte_rank(tb);
        (sub[r] as usize, sub[r + 1] as usize)
    }

    #[inline]
    fn bytes(&self) -> &[u8] {
        self.backing.as_slice()
    }

    #[inline]
    fn sec_bytes(&self, idx: usize) -> &[u8] {
        let s = self.secs[idx];
        let b = self.bytes();
        &b[s.off..s.off + s.count]
    }

    #[inline]
    pub fn phrase_count(&self) -> usize {
        self.secs[SEC_PHRASES].count
    }

    #[inline]
    pub fn english_count(&self) -> usize {
        self.secs[SEC_ENGLISH].count
    }

    #[inline]
    pub fn read_phrase(&self, idx: usize) -> CompactPhrase {
        let b = self.bytes();
        let off = self.secs[SEC_PHRASES].off + idx * 16;
        CompactPhrase {
            text_off: u32_at(b, off),
            text_len: u16_at(b, off + 4),
            flags: b[off + 6],
            tone_len: b[off + 7],
            weight: u32_at(b, off + 8),
            tones_packed: u32_at(b, off + 12),
        }
    }

    #[inline]
    pub fn read_english(&self, idx: usize) -> CompactEnglish {
        let b = self.bytes();
        let off = self.secs[SEC_ENGLISH].off + idx * 16;
        CompactEnglish {
            key_off: u32_at(b, off),
            key_len: u16_at(b, off + 4),
            text_len: u16_at(b, off + 6),
            text_off: u32_at(b, off + 8),
            weight: u32_at(b, off + 12),
        }
    }

    #[inline]
    pub fn read_abbrev(&self, idx: usize) -> CompactAbbrev {
        let b = self.bytes();
        let off = self.secs[SEC_ABBREV].off + idx * 16;
        CompactAbbrev {
            abbrev: [b[off], b[off + 1], b[off + 2]],
            abbrev_len: b[off + 3],
            text_off: u32_at(b, off + 4),
            text_len: u16_at(b, off + 8),
            _pad: u16_at(b, off + 10),
            weight: u32_at(b, off + 12),
        }
    }

    #[inline]
    fn group_code_bytes_at(&self, idx: usize) -> &[u8] {
        let b = self.bytes();
        let off = self.secs[SEC_CODE_GROUPS].off + idx * 12;
        bytes_at(self.sec_bytes(SEC_CODE_ARENA), u32_at(b, off), u16_at(b, off + 4))
    }

    #[inline]
    pub fn group_code_str(&self, idx: usize) -> &str {
        std::str::from_utf8(self.group_code_bytes_at(idx)).unwrap_or("")
    }

    #[inline]
    pub fn phrase_text(&self, p: &CompactPhrase) -> &str {
        str_at(self.sec_bytes(SEC_TEXT_ARENA), p.text_off, p.text_len)
    }

    #[inline]
    pub fn en_key(&self, e: &CompactEnglish) -> &str {
        str_at(self.sec_bytes(SEC_EN_ARENA), e.key_off, e.key_len)
    }

    #[inline]
    pub fn en_text(&self, e: &CompactEnglish) -> &str {
        str_at(self.sec_bytes(SEC_EN_ARENA), e.text_off, e.text_len)
    }

    #[inline]
    pub fn abbrev_text(&self, a: &CompactAbbrev) -> &str {
        str_at(self.sec_bytes(SEC_ABBREV_ARENA), a.text_off, a.text_len)
    }

    /// Zero-alloc range of phrases matching exact canonical untoned `code` (sorted by `weight DESC`).
    #[inline]
    pub fn exact_phrase_range(&self, code: &str) -> Range<usize> {
        let (lo, hi) = self.code_search_bounds(code.as_bytes());
        match binary_search_group_range(
            self.bytes(),
            self.secs[SEC_CODE_GROUPS],
            self.sec_bytes(SEC_CODE_ARENA),
            code,
            lo,
            hi,
        ) {
            Some(r) => {
                let end = r.end.min(self.secs[SEC_PHRASES].count);
                r.start..end
            }
            None => 0..0,
        }
    }

    /// Zero-alloc check whether any dictionary code starts with `"{prefix} "`.
    #[inline]
    pub fn has_code_prefix(&self, prefix: &str) -> bool {
        let pb = prefix.as_bytes();
        let (mut lo, mut hi) = if pb.len() == 1 && pb[0].is_ascii_lowercase() {
            // "{x} " has second byte ' ' (rank 0)
            let i0 = (pb[0] - b'a') as usize;
            let lo0 = self.code_1b[i0] as usize;
            let hi0 = self.code_1b[i0 + 1] as usize;
            if let Some(sub) = self.code_2b[i0].get() {
                (sub[0] as usize, sub[1] as usize)
            } else {
                (lo0, hi0)
            }
        } else {
            self.code_search_bounds(pb)
        };
        let end_hi = hi;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if cmp_prefix_space_bytes(self.group_code_bytes_at(mid), pb).is_lt() {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo < end_hi && starts_with_prefix_space_bytes(self.group_code_bytes_at(lo), pb)
    }

    /// Up to `limit` highest-weighted `(group_idx, phrase_idx)` pairs whose code starts with `"{prefix} "`.
    pub fn prefix_phrase_indices(&self, prefix: &str, limit: usize) -> Vec<(u32, u32)> {
        if limit == 0 {
            return Vec::new();
        }
        let pb = prefix.as_bytes();
        let (mut lo, mut hi) = self.code_search_bounds(pb);
        let total = self.secs[SEC_CODE_GROUPS].count;
        let scan_end = hi.min(total);
        let b = self.bytes();
        let g_base = self.secs[SEC_CODE_GROUPS].off;
        let p_base = self.secs[SEC_PHRASES].off;
        let arena = self.sec_bytes(SEC_CODE_ARENA);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let g_off = g_base + mid * 12;
            let code_b = bytes_at(arena, u32_at(b, g_off), u16_at(b, g_off + 4));
            if cmp_prefix_space_bytes(code_b, pb).is_lt() {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut out: Vec<(u32, u32, u32)> = Vec::with_capacity(limit.min(16)); // (group_idx, phrase_idx, weight)
        for gi in lo..scan_end.min(lo + 512) {
            let g_off = g_base + gi * 12;
            let code_b = bytes_at(arena, u32_at(b, g_off), u16_at(b, g_off + 4));
            if !starts_with_prefix_space_bytes(code_b, pb) {
                break;
            }
            let cnt = u16_at(b, g_off + 6) as usize;
            let start = u32_at(b, g_off + 8) as usize;
            for pi in start..(start + cnt).min(start + 2) {
                let wt = u32_at(b, p_base + pi * 16 + 8);
                if out.len() == limit && wt <= out[limit - 1].2 {
                    continue;
                }
                let pos = out.partition_point(|x| x.2 >= wt);
                if pos < limit {
                    if out.len() == limit {
                        out.pop();
                    }
                    out.insert(pos, (gi as u32, pi as u32, wt));
                }
            }
        }
        out.into_iter().map(|(gi, pi, _)| (gi, pi)).collect()
    }

    /// Up to `limit` highest-weighted phrases whose code starts with `"{prefix} "`.
    pub fn prefix_phrases(&self, prefix: &str, limit: usize) -> Vec<(&str, CompactPhrase)> {
        self.prefix_phrase_indices(prefix, limit)
            .into_iter()
            .map(|(gi, pi)| (self.group_code_str(gi as usize), self.read_phrase(pi as usize)))
            .collect()
    }

    /// Zero-alloc range of pre-indexed 2–3 char initial-abbreviation phrases.
    #[inline]
    pub fn abbrev_range(&self, abbrev: &str) -> Range<usize> {
        let ab = abbrev.as_bytes();
        let total = self.secs[SEC_ABBREV].count;
        let (mut lo, mut hi) = if let Some(&b0) = ab.first() {
            if b0.is_ascii_lowercase() {
                let i0 = (b0 - b'a') as usize;
                (self.abbrev_1b[i0] as usize, self.abbrev_1b[i0 + 1] as usize)
            } else {
                (0, total)
            }
        } else {
            return 0..0;
        };
        let bound_hi = hi;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let a = self.read_abbrev(mid);
            let len = (a.abbrev_len as usize).min(3);
            if &a.abbrev[..len] < ab {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut end = lo;
        while end < bound_hi {
            let a = self.read_abbrev(end);
            let len = (a.abbrev_len as usize).min(3);
            if &a.abbrev[..len] != ab {
                break;
            }
            end += 1;
        }
        lo..end
    }

    #[inline]
    fn en_search_bounds(&self, kb: &[u8]) -> (usize, usize) {
        let total = self.secs[SEC_ENGLISH].count;
        if let Some(&b0) = kb.first() {
            if b0.is_ascii_lowercase() {
                let i0 = (b0 - b'a') as usize;
                return (self.en_1b[i0] as usize, self.en_1b[i0 + 1] as usize);
            }
        }
        (0, total)
    }

    #[inline]
    fn en_key_bytes(&self, e: &CompactEnglish) -> &[u8] {
        bytes_at(self.sec_bytes(SEC_EN_ARENA), e.key_off, e.key_len)
    }

    /// Zero-alloc range of English entries matching exact lowercased key.
    #[inline]
    pub fn exact_english_range(&self, key_lower: &str) -> Range<usize> {
        let kb = key_lower.as_bytes();
        let (mut lo, mut hi) = self.en_search_bounds(kb);
        let bound_hi = hi;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let e = self.read_english(mid);
            if self.en_key_bytes(&e) < kb {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut end = lo;
        while end < bound_hi {
            let e = self.read_english(end);
            if self.en_key_bytes(&e) != kb {
                break;
            }
            end += 1;
        }
        lo..end
    }

    /// Combined single-binary-search exact range + bounded top-`completion_limit` prefix completions.
    pub fn english_lookup_both(
        &self,
        key_lower: &str,
        completion_limit: usize,
    ) -> (Range<usize>, Vec<CompactEnglish>) {
        let kb = key_lower.as_bytes();
        let (mut lo, mut hi) = self.en_search_bounds(kb);
        let bound_hi = hi;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let e = self.read_english(mid);
            if self.en_key_bytes(&e) < kb {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut end = lo;
        while end < bound_hi {
            let e = self.read_english(end);
            if self.en_key_bytes(&e) != kb {
                break;
            }
            end += 1;
        }
        let exact = lo..end;
        if completion_limit == 0 {
            return (exact, Vec::new());
        }
        let out = self.collect_prefix_english(kb, end, bound_hi, completion_limit);
        (exact, out)
    }

    fn collect_prefix_english(
        &self,
        pb: &[u8],
        start: usize,
        bound_hi: usize,
        limit: usize,
    ) -> Vec<CompactEnglish> {
        let total = self.secs[SEC_ENGLISH].count;
        let scan_end = bound_hi.min(total).min(start + 2000);
        let mut out: Vec<CompactEnglish> = Vec::with_capacity(limit.min(16));
        for ei in start..scan_end {
            let e = self.read_english(ei);
            let k = self.en_key_bytes(&e);
            if !k.starts_with(pb) {
                break;
            }
            if k == pb {
                continue;
            }
            // Skip single-letter ASCII entries before capping
            if e.text_len == 1 {
                let tb = bytes_at(self.sec_bytes(SEC_EN_ARENA), e.text_off, e.text_len);
                if tb.first().is_some_and(|b| b.is_ascii_alphabetic()) {
                    continue;
                }
            }
            if out.len() == limit {
                let last = &out[limit - 1];
                if e.weight < last.weight || (e.weight == last.weight && e.text_len >= last.text_len)
                {
                    continue;
                }
            }
            let pos = out.partition_point(|x| {
                x.weight > e.weight || (x.weight == e.weight && x.text_len <= e.text_len)
            });
            if pos < limit {
                if out.len() == limit {
                    out.pop();
                }
                out.insert(pos, e);
            }
        }
        out
    }

    /// Top `limit` English prefix completions whose `key_lower` strictly starts with `prefix`.
    pub fn prefix_english(&self, prefix: &str, limit: usize) -> Vec<CompactEnglish> {
        if limit == 0 {
            return Vec::new();
        }
        let pb = prefix.as_bytes();
        let (mut lo, mut hi) = self.en_search_bounds(pb);
        let bound_hi = hi;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let e = self.read_english(mid);
            if self.en_key_bytes(&e) < pb {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        self.collect_prefix_english(pb, lo, bound_hi, limit)
    }

    /// Zero-alloc lookup into `syllable_map` (`surface` -> slice of `SylTargetRef`).
    #[inline]
    pub fn syllable_targets(&self, surface: &str) -> Range<usize> {
        let sb = surface.as_bytes();
        let (lo, hi) = if let Some(&b0) = sb.first() {
            if b0.is_ascii_lowercase() {
                let i0 = (b0 - b'a') as usize;
                (self.syl_1b[i0] as usize, self.syl_1b[i0 + 1] as usize)
            } else {
                (0, self.secs[SEC_SYL_GROUPS].count)
            }
        } else {
            return 0..0;
        };
        match binary_search_group_range(
            self.bytes(),
            self.secs[SEC_SYL_GROUPS],
            self.sec_bytes(SEC_META_ARENA),
            surface,
            lo,
            hi,
        ) {
            Some(r) => {
                let end = r.end.min(self.secs[SEC_SYL_TARGETS].count);
                r.start..end
            }
            None => 0..0,
        }
    }

    #[inline]
    pub fn read_syl_target(&self, idx: usize) -> SylTargetRef<'_> {
        let b = self.bytes();
        let off = self.secs[SEC_SYL_TARGETS].off + idx * 8;
        let canon = str_at_u8(self.sec_bytes(SEC_META_ARENA), u32_at(b, off), b[off + 4]);
        SylTargetRef {
            canonical: canon,
            tone: b[off + 5],
            is_fuzzy_ee: b[off + 6] != 0,
        }
    }

    /// Zero-alloc O(1) pre-indexed canonical syllables starting with ASCII lowercase letter.
    #[inline]
    pub fn init_canonical(&self, letter: u8) -> impl Iterator<Item = &str> {
        self.init_list(SEC_INIT_CANON_HDR, SEC_INIT_CANON_ENT, letter)
    }

    /// Zero-alloc O(1) pre-indexed derived syllables starting with ASCII lowercase letter.
    #[inline]
    pub fn init_derived(&self, letter: u8) -> impl Iterator<Item = &str> {
        self.init_list(SEC_INIT_DER_HDR, SEC_INIT_DER_ENT, letter)
    }

    #[inline]
    fn init_list(&self, hdr_sec: usize, ent_sec: usize, letter: u8) -> impl Iterator<Item = &str> {
        let b = self.bytes();
        let meta = self.sec_bytes(SEC_META_ARENA);
        let (start, count) = if letter.is_ascii_lowercase() && self.secs[hdr_sec].count == 26 {
            let idx = (letter - b'a') as usize;
            let h_off = self.secs[hdr_sec].off + idx * 8;
            (u32_at(b, h_off) as usize, u32_at(b, h_off + 4) as usize)
        } else {
            (0, 0)
        };
        let end = (start + count).min(self.secs[ent_sec].count);
        let e_base = self.secs[ent_sec].off;
        (start..end).map(move |i| {
            let o = e_base + i * 8;
            str_at(meta, u32_at(b, o), u16_at(b, o + 4))
        })
    }

    #[inline]
    fn lookup_str_list(&self, group_sec: usize, key: &str) -> impl Iterator<Item = &str> {
        let b = self.bytes();
        let meta = self.sec_bytes(SEC_META_ARENA);
        let (start, count) = binary_search_group(b, self.secs[group_sec], meta, key).unwrap_or((0, 0));
        let end = (start + count).min(self.secs[SEC_STR_VALS].count);
        let v_base = self.secs[SEC_STR_VALS].off;
        (start..end).map(move |i| {
            let o = v_base + i * 8;
            str_at(meta, u32_at(b, o), u16_at(b, o + 4))
        })
    }

    #[inline]
    fn lookup_wt_list(&self, group_sec: usize, key: &str) -> impl Iterator<Item = (&str, u32)> {
        let b = self.bytes();
        let meta = self.sec_bytes(SEC_META_ARENA);
        let (start, count) = binary_search_group(b, self.secs[group_sec], meta, key).unwrap_or((0, 0));
        let end = (start + count).min(self.secs[SEC_WT_VALS].count);
        let v_base = self.secs[SEC_WT_VALS].off;
        (start..end).map(move |i| {
            let o = v_base + i * 12;
            (str_at(meta, u32_at(b, o), u16_at(b, o + 4)), u32_at(b, o + 8))
        })
    }

    #[inline]
    pub fn emoji_range(&self, key: &str) -> Option<Range<usize>> {
        let b = self.bytes();
        let meta = self.sec_bytes(SEC_META_ARENA);
        let (start, count) = binary_search_group(b, self.secs[SEC_EMOJI_GROUPS], meta, key)?;
        let end = (start + count).min(self.secs[SEC_STR_VALS].count);
        if start < end {
            Some(start..end)
        } else {
            None
        }
    }

    #[inline]
    pub fn emoji_for(&self, key: &str) -> Option<Vec<&str>> {
        if let Some(r) = self.emoji_range(key) {
            return Some(self.str_val_iter(r).collect());
        }
        if key.bytes().any(|b| b.is_ascii_uppercase()) {
            let lower = key.to_lowercase();
            if let Some(r) = self.emoji_range(&lower) {
                return Some(self.str_val_iter(r).collect());
            }
        }
        None
    }

    #[inline]
    pub fn str_val_iter(&self, range: Range<usize>) -> impl Iterator<Item = &str> {
        let b = self.bytes();
        let meta = self.sec_bytes(SEC_META_ARENA);
        let v_base = self.secs[SEC_STR_VALS].off;
        range.map(move |i| {
            let o = v_base + i * 8;
            str_at(meta, u32_at(b, o), u16_at(b, o + 4))
        })
    }

    #[inline]
    pub fn hk_predict_range(&self, key: &str) -> Option<Range<usize>> {
        let (start, count) = binary_search_group(
            self.bytes(),
            self.secs[SEC_HK_PRED_GROUPS],
            self.sec_bytes(SEC_META_ARENA),
            key,
        )?;
        let end = (start + count).min(self.secs[SEC_STR_VALS].count);
        Some(start..end)
    }

    #[inline]
    pub fn hk_predict_iter(&self, key: &str) -> impl Iterator<Item = &str> {
        self.lookup_str_list(SEC_HK_PRED_GROUPS, key)
    }

    #[inline]
    pub fn hk_predict_has(&self, key: &str) -> bool {
        self.hk_predict_range(key).is_some()
    }

    #[inline]
    pub fn bigram_predict_range(&self, key: &str) -> Option<Range<usize>> {
        let (start, count) = binary_search_group(
            self.bytes(),
            self.secs[SEC_BG_PRED_GROUPS],
            self.sec_bytes(SEC_META_ARENA),
            key,
        )?;
        let end = (start + count).min(self.secs[SEC_STR_VALS].count);
        Some(start..end)
    }

    #[inline]
    pub fn bigram_predict_iter(&self, key: &str) -> impl Iterator<Item = &str> {
        self.lookup_str_list(SEC_BG_PRED_GROUPS, key)
    }

    #[inline]
    pub fn bigram_predict_has(&self, key: &str) -> bool {
        self.bigram_predict_range(key).is_some()
    }

    #[inline]
    pub fn symbols_iter(&self, key: &str) -> impl Iterator<Item = &str> {
        self.lookup_str_list(SEC_SYM_GROUPS, key)
    }

    #[inline]
    pub fn custom_phrases_iter(&self, key_lower: &str) -> impl Iterator<Item = (&str, u32)> {
        self.lookup_wt_list(SEC_CUSTOM_GROUPS, key_lower)
    }

    #[inline]
    pub fn hk_places_iter(&self, key_lower: &str) -> impl Iterator<Item = (&str, u32)> {
        self.lookup_wt_list(SEC_PLACE_GROUPS, key_lower)
    }

    #[inline]
    pub fn hk_variant_char(&self, ch: char) -> char {
        let target = ch as u32;
        if target < self.hk_var_min || target > self.hk_var_max {
            return ch;
        }
        let mut idx = (target.wrapping_mul(0x9E37_79B1) as usize) & (HK_VAR_TABLE_SIZE - 1);
        loop {
            let (k, v) = self.hk_var_table[idx];
            if k == 0 {
                return ch;
            }
            if k == target {
                return char::from_u32(v).unwrap_or(ch);
            }
            idx = (idx + 1) & (HK_VAR_TABLE_SIZE - 1);
        }
    }

    #[inline]
    pub fn convert_hk_variants_cow<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if self.hk_var_min > self.hk_var_max {
            return Cow::Borrowed(text);
        }
        if !text.chars().any(|ch| self.hk_variant_char(ch) != ch) {
            return Cow::Borrowed(text);
        }
        let mut out = String::with_capacity(text.len());
        for ch in text.chars() {
            out.push(self.hk_variant_char(ch));
        }
        Cow::Owned(out)
    }

    #[inline]
    pub fn convert_hk_display_cow<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if !text
            .chars()
            .any(|ch| colloquial_hk_char(self.hk_variant_char(ch)) != ch)
        {
            return Cow::Borrowed(text);
        }
        let mut out = String::with_capacity(text.len());
        for ch in text.chars() {
            out.push(colloquial_hk_char(self.hk_variant_char(ch)));
        }
        Cow::Owned(out)
    }

    pub fn convert_hk_variants(&self, text: &str) -> String {
        self.convert_hk_variants_cow(text).into_owned()
    }

    pub fn convert_hk_display(&self, text: &str) -> String {
        self.convert_hk_display_cow(text).into_owned()
    }

    pub fn canonical_toned_syllables_iter(&self) -> impl Iterator<Item = &str> {
        let raw = std::str::from_utf8(self.sec_bytes(SEC_CANON_TONED)).unwrap_or("");
        raw.lines().filter(|l| !l.is_empty())
    }
}

#[inline]
pub fn colloquial_hk_char(ch: char) -> char {
    match ch {
        '噉' => '咁',
        '喥' => '度',
        _ => ch,
    }
}

/// Fast zero-alloc colloquial HK display normalization (`噉 -> 咁`, `喥 -> 度`).
#[inline]
pub fn normalize_colloquial_hk(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains(['噉', '喥']) {
        std::borrow::Cow::Borrowed(text)
    } else {
        std::borrow::Cow::Owned(text.chars().map(colloquial_hk_char).collect())
    }
}

fn section_elem_size(sec_idx: usize) -> usize {
    match sec_idx {
        SEC_CODE_ARENA | SEC_TEXT_ARENA | SEC_EN_ARENA | SEC_ABBREV_ARENA | SEC_META_ARENA
        | SEC_CANON_TONED => 1,
        SEC_CODE_GROUPS | SEC_SYL_GROUPS | SEC_EMOJI_GROUPS | SEC_HK_PRED_GROUPS
        | SEC_BG_PRED_GROUPS | SEC_SYM_GROUPS | SEC_CUSTOM_GROUPS | SEC_PLACE_GROUPS
        | SEC_WT_VALS => 12,
        SEC_PHRASES | SEC_ENGLISH | SEC_ABBREV => 16,
        SEC_SYL_TARGETS | SEC_INIT_CANON_HDR | SEC_INIT_CANON_ENT | SEC_INIT_DER_HDR
        | SEC_INIT_DER_ENT | SEC_STR_VALS | SEC_HK_VARIANTS => 8,
        _ => 1,
    }
}

// ---------------------------------------------------------------------------
// Offline Compiler Builder (`BundleBuilder` -> writes `JYUTIME3`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct BundleBuilder {
    pub code_arena: Vec<u8>,
    pub text_arena: Vec<u8>,
    pub code_groups: Vec<CodeGroup>,
    pub phrases: Vec<CompactPhrase>,
    pub en_arena: Vec<u8>,
    pub english: Vec<CompactEnglish>,
    pub abbrev_arena: Vec<u8>,
    pub abbrev_phrases: Vec<CompactAbbrev>,
    pub syllable_map: HashMap<String, Vec<SyllableTarget>>,
    pub custom_phrases: HashMap<String, Vec<(String, u32)>>,
    pub hk_places: HashMap<String, Vec<(String, u32)>>,
    pub emoji_map: HashMap<String, Vec<String>>,
    pub hk_variants: HashMap<char, char>,
    pub hk_predict: HashMap<String, Vec<String>>,
    pub bigram_predict: HashMap<String, Vec<String>>,
    pub symbols: HashMap<String, Vec<String>>,
    pub canonical_toned_syllables: Vec<String>,
}

struct ArenaInterner {
    arena: Vec<u8>,
    map: HashMap<String, (u32, u16)>,
}

impl ArenaInterner {
    fn new() -> Self {
        Self {
            arena: Vec::with_capacity(512 * 1024),
            map: HashMap::new(),
        }
    }

    fn intern(&mut self, s: &str) -> (u32, u16) {
        if let Some(&pair) = self.map.get(s) {
            return pair;
        }
        let off = self.arena.len() as u32;
        let len = s.len().min(u16::MAX as usize) as u16;
        self.arena.extend_from_slice(&s.as_bytes()[..len as usize]);
        self.map.insert(s.to_string(), (off, len));
        (off, len)
    }
}

fn pack_str_list_map(
    map: &HashMap<String, Vec<String>>,
    interner: &mut ArenaInterner,
    vals_out: &mut Vec<u8>,
    val_count: &mut usize,
) -> (Vec<u8>, usize) {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    let mut groups_out = Vec::with_capacity(keys.len() * 12);
    let mut gcount = 0usize;
    for k in keys {
        let items = &map[k];
        if items.is_empty() {
            continue;
        }
        let (k_off, k_len) = interner.intern(k);
        let start = *val_count as u32;
        let mut cnt = 0usize;
        for v in items {
            if v.len() > u16::MAX as usize || cnt >= u16::MAX as usize {
                continue;
            }
            let (v_off, v_len) = interner.intern(v);
            vals_out.extend_from_slice(&v_off.to_le_bytes());
            vals_out.extend_from_slice(&v_len.to_le_bytes());
            vals_out.extend_from_slice(&0u16.to_le_bytes());
            *val_count += 1;
            cnt += 1;
        }
        if cnt > 0 {
            groups_out.extend_from_slice(&k_off.to_le_bytes());
            groups_out.extend_from_slice(&k_len.to_le_bytes());
            groups_out.extend_from_slice(&(cnt as u16).to_le_bytes());
            groups_out.extend_from_slice(&start.to_le_bytes());
            gcount += 1;
        }
    }
    (groups_out, gcount)
}

fn pack_wt_list_map(
    map: &HashMap<String, Vec<(String, u32)>>,
    interner: &mut ArenaInterner,
    vals_out: &mut Vec<u8>,
    val_count: &mut usize,
) -> (Vec<u8>, usize) {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    let mut groups_out = Vec::with_capacity(keys.len() * 12);
    let mut gcount = 0usize;
    for k in keys {
        let items = &map[k];
        if items.is_empty() {
            continue;
        }
        let (k_off, k_len) = interner.intern(k);
        let start = *val_count as u32;
        let mut cnt = 0usize;
        for (v, wt) in items {
            if v.len() > u16::MAX as usize || cnt >= u16::MAX as usize {
                continue;
            }
            let (v_off, v_len) = interner.intern(v);
            vals_out.extend_from_slice(&v_off.to_le_bytes());
            vals_out.extend_from_slice(&v_len.to_le_bytes());
            vals_out.extend_from_slice(&0u16.to_le_bytes());
            vals_out.extend_from_slice(&wt.to_le_bytes());
            *val_count += 1;
            cnt += 1;
        }
        if cnt > 0 {
            groups_out.extend_from_slice(&k_off.to_le_bytes());
            groups_out.extend_from_slice(&k_len.to_le_bytes());
            groups_out.extend_from_slice(&(cnt as u16).to_le_bytes());
            groups_out.extend_from_slice(&start.to_le_bytes());
            gcount += 1;
        }
    }
    (groups_out, gcount)
}

impl BundleBuilder {
    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir error: {e}"))?;
        }
        let mut interner = ArenaInterner::new();

        // Serialize code_groups, phrases, english, abbrev
        let mut cg_bytes = Vec::with_capacity(self.code_groups.len() * 12);
        for g in &self.code_groups {
            cg_bytes.extend_from_slice(&g.code_off.to_le_bytes());
            cg_bytes.extend_from_slice(&g.code_len.to_le_bytes());
            cg_bytes.extend_from_slice(&g.count.to_le_bytes());
            cg_bytes.extend_from_slice(&g.start.to_le_bytes());
        }
        let mut ph_bytes = Vec::with_capacity(self.phrases.len() * 16);
        for p in &self.phrases {
            ph_bytes.extend_from_slice(&p.text_off.to_le_bytes());
            ph_bytes.extend_from_slice(&p.text_len.to_le_bytes());
            ph_bytes.push(p.flags);
            ph_bytes.push(p.tone_len);
            ph_bytes.extend_from_slice(&p.weight.to_le_bytes());
            ph_bytes.extend_from_slice(&p.tones_packed.to_le_bytes());
        }
        let mut en_bytes = Vec::with_capacity(self.english.len() * 16);
        for e in &self.english {
            en_bytes.extend_from_slice(&e.key_off.to_le_bytes());
            en_bytes.extend_from_slice(&e.key_len.to_le_bytes());
            en_bytes.extend_from_slice(&e.text_len.to_le_bytes());
            en_bytes.extend_from_slice(&e.text_off.to_le_bytes());
            en_bytes.extend_from_slice(&e.weight.to_le_bytes());
        }
        let mut ab_bytes = Vec::with_capacity(self.abbrev_phrases.len() * 16);
        for a in &self.abbrev_phrases {
            ab_bytes.extend_from_slice(&a.abbrev);
            ab_bytes.push(a.abbrev_len);
            ab_bytes.extend_from_slice(&a.text_off.to_le_bytes());
            ab_bytes.extend_from_slice(&a.text_len.to_le_bytes());
            ab_bytes.extend_from_slice(&a._pad.to_le_bytes());
            ab_bytes.extend_from_slice(&a.weight.to_le_bytes());
        }

        // Pack syllable_map + pre-indexed 26-letter initial buckets
        let mut syl_keys: Vec<&String> = self.syllable_map.keys().collect();
        syl_keys.sort();
        let mut syl_groups = Vec::with_capacity(syl_keys.len() * 12);
        let mut syl_targets = Vec::new();
        let mut syl_target_count = 0usize;
        let mut canon_sets: Vec<HashSet<String>> = (0..26).map(|_| HashSet::new()).collect();
        let mut derived_sets: Vec<HashSet<String>> = (0..26).map(|_| HashSet::new()).collect();

        for surf in syl_keys {
            let targets = &self.syllable_map[surf];
            if targets.is_empty() {
                continue;
            }
            let (s_off, s_len) = interner.intern(surf);
            let start = syl_target_count as u32;
            let mut cnt = 0usize;
            let first = surf.as_bytes().first().copied().unwrap_or(0);
            for t in targets {
                if t.canonical.len() > u8::MAX as usize || cnt >= u16::MAX as usize {
                    continue;
                }
                let (c_off, c_len) = interner.intern(&t.canonical);
                syl_targets.extend_from_slice(&c_off.to_le_bytes());
                syl_targets.push(c_len as u8);
                syl_targets.push(t.tone);
                syl_targets.push(if t.is_fuzzy_ee { 1 } else { 0 });
                syl_targets.push(0);
                syl_target_count += 1;
                cnt += 1;

                if t.tone == 0 && first.is_ascii_lowercase() {
                    let li = (first - b'a') as usize;
                    if t.canonical.as_bytes().first() == Some(&first) {
                        canon_sets[li].insert(t.canonical.clone());
                    } else {
                        derived_sets[li].insert(t.canonical.clone());
                    }
                }
            }
            if cnt > 0 {
                syl_groups.extend_from_slice(&s_off.to_le_bytes());
                syl_groups.extend_from_slice(&s_len.to_le_bytes());
                syl_groups.extend_from_slice(&(cnt as u16).to_le_bytes());
                syl_groups.extend_from_slice(&start.to_le_bytes());
            }
        }
        let syl_group_count = syl_groups.len() / 12;

        let mut init_canon_hdr = Vec::with_capacity(26 * 8);
        let mut init_canon_ent = Vec::new();
        let mut init_canon_count = 0usize;
        let mut init_der_hdr = Vec::with_capacity(26 * 8);
        let mut init_der_ent = Vec::new();
        let mut init_der_count = 0usize;
        for i in 0..26 {
            let mut cv: Vec<String> = canon_sets[i].drain().collect();
            cv.sort();
            let cset: HashSet<&str> = cv.iter().map(|s| s.as_str()).collect();
            let c_start = init_canon_count as u32;
            for s in &cv {
                let (off, len) = interner.intern(s);
                init_canon_ent.extend_from_slice(&off.to_le_bytes());
                init_canon_ent.extend_from_slice(&len.to_le_bytes());
                init_canon_ent.extend_from_slice(&0u16.to_le_bytes());
                init_canon_count += 1;
            }
            init_canon_hdr.extend_from_slice(&c_start.to_le_bytes());
            init_canon_hdr.extend_from_slice(&(cv.len() as u32).to_le_bytes());

            let mut dv: Vec<String> = derived_sets[i]
                .drain()
                .filter(|s| !cset.contains(s.as_str()))
                .collect();
            dv.sort();
            let d_start = init_der_count as u32;
            for s in &dv {
                let (off, len) = interner.intern(s);
                init_der_ent.extend_from_slice(&off.to_le_bytes());
                init_der_ent.extend_from_slice(&len.to_le_bytes());
                init_der_ent.extend_from_slice(&0u16.to_le_bytes());
                init_der_count += 1;
            }
            init_der_hdr.extend_from_slice(&d_start.to_le_bytes());
            init_der_hdr.extend_from_slice(&(dv.len() as u32).to_le_bytes());
        }

        // Pack string-list & weighted-list maps
        let mut str_vals = Vec::new();
        let mut str_val_count = 0usize;
        let (emoji_g, emoji_gc) =
            pack_str_list_map(&self.emoji_map, &mut interner, &mut str_vals, &mut str_val_count);
        let (hk_pred_g, hk_pred_gc) =
            pack_str_list_map(&self.hk_predict, &mut interner, &mut str_vals, &mut str_val_count);
        let (bg_pred_g, bg_pred_gc) =
            pack_str_list_map(&self.bigram_predict, &mut interner, &mut str_vals, &mut str_val_count);
        let (sym_g, sym_gc) =
            pack_str_list_map(&self.symbols, &mut interner, &mut str_vals, &mut str_val_count);

        let mut wt_vals = Vec::new();
        let mut wt_val_count = 0usize;
        let (custom_g, custom_gc) =
            pack_wt_list_map(&self.custom_phrases, &mut interner, &mut wt_vals, &mut wt_val_count);
        let (place_g, place_gc) =
            pack_wt_list_map(&self.hk_places, &mut interner, &mut wt_vals, &mut wt_val_count);

        // Pack sorted hk_variants
        let mut var_pairs: Vec<(u32, u32)> = self
            .hk_variants
            .iter()
            .map(|(&k, &v)| (k as u32, v as u32))
            .collect();
        var_pairs.sort_by_key(|p| p.0);
        let mut var_bytes = Vec::with_capacity(var_pairs.len() * 8);
        for (s, d) in &var_pairs {
            var_bytes.extend_from_slice(&s.to_le_bytes());
            var_bytes.extend_from_slice(&d.to_le_bytes());
        }

        // Pack canonical toned syllables (newline-separated for audit test)
        let canon_toned_bytes = self.canonical_toned_syllables.join("\n").into_bytes();

        // Assemble aligned sections
        let sections: [(&[u8], usize); NUM_SECTIONS] = [
            (&self.code_arena, self.code_arena.len()),
            (&self.text_arena, self.text_arena.len()),
            (&cg_bytes, self.code_groups.len()),
            (&ph_bytes, self.phrases.len()),
            (&self.en_arena, self.en_arena.len()),
            (&en_bytes, self.english.len()),
            (&self.abbrev_arena, self.abbrev_arena.len()),
            (&ab_bytes, self.abbrev_phrases.len()),
            (&interner.arena, interner.arena.len()),
            (&syl_groups, syl_group_count),
            (&syl_targets, syl_target_count),
            (&init_canon_hdr, 26),
            (&init_canon_ent, init_canon_count),
            (&init_der_hdr, 26),
            (&init_der_ent, init_der_count),
            (&emoji_g, emoji_gc),
            (&hk_pred_g, hk_pred_gc),
            (&bg_pred_g, bg_pred_gc),
            (&sym_g, sym_gc),
            (&str_vals, str_val_count),
            (&custom_g, custom_gc),
            (&place_g, place_gc),
            (&wt_vals, wt_val_count),
            (&var_bytes, var_pairs.len()),
            (&canon_toned_bytes, canon_toned_bytes.len()),
        ];

        let mut header = [0u8; HEADER_SIZE];
        header[0..8].copy_from_slice(BUNDLE_MAGIC);
        let mut cursor = HEADER_SIZE as u64;
        let mut pads = [0usize; NUM_SECTIONS];
        for (i, (data, count)) in sections.iter().enumerate() {
            let align = (8 - (cursor % 8)) % 8;
            pads[i] = align as usize;
            cursor += align;
            let h_off = 8 + i * 16;
            header[h_off..h_off + 8].copy_from_slice(&cursor.to_le_bytes());
            header[h_off + 8..h_off + 16].copy_from_slice(&(*count as u64).to_le_bytes());
            cursor += data.len() as u64;
        }

        let tmp = path.with_extension("dat.tmp");
        let file = File::create(&tmp).map_err(|e| format!("create error: {e}"))?;
        let mut w = BufWriter::with_capacity(256 * 1024, file);
        w.write_all(&header).map_err(|e| format!("write header: {e}"))?;
        let zeros = [0u8; 8];
        for (i, (data, _)) in sections.iter().enumerate() {
            if pads[i] > 0 {
                w.write_all(&zeros[..pads[i]]).map_err(|e| format!("write pad: {e}"))?;
            }
            w.write_all(data).map_err(|e| format!("write section {i}: {e}"))?;
        }
        w.flush().map_err(|e| format!("flush error: {e}"))?;
        drop(w);
        fs::rename(&tmp, path).map_err(|e| format!("rename error: {e}"))?;
        Ok(())
    }
}

/// Returns true if `s` contains any CJK Unified, Compatibility, Ext-A..I, or Kana/Bopomofo char.
pub fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| {
        let u = c as u32;
        (0x3000..=0x9FFF).contains(&u)
            || (0xF900..=0xFAFF).contains(&u)
            || (0x20000..=0x3FFFF).contains(&u)
    })
}

/// Returns true if `s` is non-empty and consists only of emoji/symbols (no CJK, no ASCII alnum).
pub fn is_emoji_or_symbol_only(s: &str) -> bool {
    !s.is_empty() && !has_cjk(s) && !s.chars().any(|c| c.is_ascii_alphanumeric())
}
