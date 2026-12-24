//! Compiled flat-arena binary dictionary bundle (`JYUTIME2`) + zero-copy lookup helpers.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Cursor, Read, Write};
use std::path::Path;

pub const BUNDLE_MAGIC: &[u8; 8] = b"JYUTIME2";
pub const PHRASE_FLAG_PURE_CJK: u8 = 1 << 0;

/// Target canonical syllable pointed to by a derived surface spelling.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyllableTarget {
    /// Canonical untoned Jyutping syllable (e.g. `"seoi"`, `"m"`, `"ngo"`).
    pub canonical: String,
    /// Tone constraint if the user typed a tone key (`1..=6`), else `0`.
    pub tone: u8,
    /// True if matched via HK fuzzy `ei -> ee` or `i -> ee`.
    pub is_fuzzy_ee: bool,
}

/// Group header pointing to a contiguous slice of same-code `CompactPhrase` entries (sorted by `weight DESC`).
#[derive(Debug, Clone, Copy, Default)]
pub struct CodeGroup {
    pub code_off: u32,
    pub code_len: u16,
    pub count: u16,
    pub start: u32,
}

/// Compact 16-byte phrase record referencing `text_arena` with bit-packed tones (3 bits/syl, up to 10 syls).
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

/// Compact 16-byte English dictionary record referencing `en_arena`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CompactEnglish {
    pub key_off: u32,
    pub key_len: u16,
    pub text_len: u16,
    pub text_off: u32,
    pub weight: u32,
}

/// Compact 16-byte 2–3 char initial-abbreviation record referencing `abbrev_arena`.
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct BundleMeta {
    syllable_map: HashMap<String, Vec<SyllableTarget>>,
    custom_phrases: HashMap<String, Vec<(String, u32)>>,
    hk_places: HashMap<String, Vec<(String, u32)>>,
    emoji_map: HashMap<String, Vec<String>>,
    hk_variants: HashMap<char, char>,
    hk_predict: HashMap<String, Vec<String>>,
    bigram_predict: HashMap<String, Vec<String>>,
    symbols: HashMap<String, Vec<String>>,
    canonical_toned_syllables: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CompiledBundle {
    // Flat arenas + compact sorted tables (zero per-entry heap allocations)
    pub code_arena: Vec<u8>,
    pub text_arena: Vec<u8>,
    pub code_groups: Vec<CodeGroup>,
    pub phrases: Vec<CompactPhrase>,
    pub en_arena: Vec<u8>,
    pub english: Vec<CompactEnglish>,
    pub abbrev_arena: Vec<u8>,
    pub abbrev_phrases: Vec<CompactAbbrev>,

    // O(1) HashMap metadata tables
    pub syllable_map: HashMap<String, Vec<SyllableTarget>>,
    pub custom_phrases: HashMap<String, Vec<(String, u32)>>,
    pub hk_places: HashMap<String, Vec<(String, u32)>>,
    pub emoji_map: HashMap<String, Vec<String>>,
    pub hk_variants: HashMap<char, char>,
    pub hk_predict: HashMap<String, Vec<String>>,
    pub bigram_predict: HashMap<String, Vec<String>>,
    pub symbols: HashMap<String, Vec<String>>,
    /// Known canonical toned syllables (stored for algebra auditing/diagnostics).
    pub canonical_toned_syllables: Vec<String>,
    /// Pre-indexed canonical syllables grouped by initial ASCII letter (`0..26`, built at load time).
    pub canonical_inits_by_letter: Vec<Vec<String>>,
    /// Pre-indexed derived syllables grouped by initial ASCII letter (`0..26`, built at load time).
    pub derived_inits_by_letter: Vec<Vec<String>>,
}

fn write_bytes<W: Write>(w: &mut W, data: &[u8]) -> Result<(), String> {
    let len = u32::try_from(data.len()).map_err(|_| "arena exceeds u32 max".to_string())?;
    w.write_all(&len.to_le_bytes())
        .map_err(|e| format!("write error: {e}"))?;
    w.write_all(data).map_err(|e| format!("write error: {e}"))
}

fn read_bytes<R: Read>(r: &mut R) -> Result<Vec<u8>, String> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf)
        .map_err(|e| format!("read len error: {e}"))?;
    let len = u32::from_le_bytes(len_buf) as usize;
    let mut out = vec![0u8; len];
    r.read_exact(&mut out)
        .map_err(|e| format!("read bytes error: {e}"))?;
    if std::str::from_utf8(&out).is_err() {
        return Err("invalid UTF-8 in dictionary arena".to_string());
    }
    Ok(out)
}

fn write_u32<W: Write>(w: &mut W, v: u32) -> Result<(), String> {
    w.write_all(&v.to_le_bytes())
        .map_err(|e| format!("write u32: {e}"))
}

fn read_u32<R: Read>(r: &mut R) -> Result<u32, String> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b).map_err(|e| format!("read u32: {e}"))?;
    Ok(u32::from_le_bytes(b))
}

fn cmp_prefix_space(code: &str, prefix: &str) -> std::cmp::Ordering {
    let cb = code.as_bytes();
    let pb = prefix.as_bytes();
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
fn starts_with_prefix_space(code: &str, prefix: &str) -> bool {
    let cb = code.as_bytes();
    let pb = prefix.as_bytes();
    cb.len() > pb.len() && cb[..pb.len()] == *pb && cb[pb.len()] == b' '
}

impl CompiledBundle {
    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir error: {e}"))?;
        }
        let tmp = path.with_extension("dat.tmp");
        let file = File::create(&tmp).map_err(|e| format!("create error: {e}"))?;
        let mut w = BufWriter::with_capacity(256 * 1024, file);

        w.write_all(BUNDLE_MAGIC)
            .map_err(|e| format!("write magic: {e}"))?;

        write_bytes(&mut w, &self.code_arena)?;
        write_bytes(&mut w, &self.text_arena)?;

        write_u32(&mut w, self.code_groups.len() as u32)?;
        for g in &self.code_groups {
            let mut buf = [0u8; 12];
            buf[0..4].copy_from_slice(&g.code_off.to_le_bytes());
            buf[4..6].copy_from_slice(&g.code_len.to_le_bytes());
            buf[6..8].copy_from_slice(&g.count.to_le_bytes());
            buf[8..12].copy_from_slice(&g.start.to_le_bytes());
            w.write_all(&buf)
                .map_err(|e| format!("write code_group: {e}"))?;
        }

        write_u32(&mut w, self.phrases.len() as u32)?;
        for p in &self.phrases {
            let mut buf = [0u8; 16];
            buf[0..4].copy_from_slice(&p.text_off.to_le_bytes());
            buf[4..6].copy_from_slice(&p.text_len.to_le_bytes());
            buf[6] = p.flags;
            buf[7] = p.tone_len;
            buf[8..12].copy_from_slice(&p.weight.to_le_bytes());
            buf[12..16].copy_from_slice(&p.tones_packed.to_le_bytes());
            w.write_all(&buf)
                .map_err(|e| format!("write phrase: {e}"))?;
        }

        write_bytes(&mut w, &self.en_arena)?;
        write_u32(&mut w, self.english.len() as u32)?;
        for e in &self.english {
            let mut buf = [0u8; 16];
            buf[0..4].copy_from_slice(&e.key_off.to_le_bytes());
            buf[4..6].copy_from_slice(&e.key_len.to_le_bytes());
            buf[6..8].copy_from_slice(&e.text_len.to_le_bytes());
            buf[8..12].copy_from_slice(&e.text_off.to_le_bytes());
            buf[12..16].copy_from_slice(&e.weight.to_le_bytes());
            w.write_all(&buf)
                .map_err(|err| format!("write english: {err}"))?;
        }

        write_bytes(&mut w, &self.abbrev_arena)?;
        write_u32(&mut w, self.abbrev_phrases.len() as u32)?;
        for a in &self.abbrev_phrases {
            let mut buf = [0u8; 16];
            buf[0..3].copy_from_slice(&a.abbrev);
            buf[3] = a.abbrev_len;
            buf[4..8].copy_from_slice(&a.text_off.to_le_bytes());
            buf[8..10].copy_from_slice(&a.text_len.to_le_bytes());
            buf[10..12].copy_from_slice(&a._pad.to_le_bytes());
            buf[12..16].copy_from_slice(&a.weight.to_le_bytes());
            w.write_all(&buf)
                .map_err(|err| format!("write abbrev: {err}"))?;
        }

        let meta = BundleMeta {
            syllable_map: self.syllable_map.clone(),
            custom_phrases: self.custom_phrases.clone(),
            hk_places: self.hk_places.clone(),
            emoji_map: self.emoji_map.clone(),
            hk_variants: self.hk_variants.clone(),
            hk_predict: self.hk_predict.clone(),
            bigram_predict: self.bigram_predict.clone(),
            symbols: self.symbols.clone(),
            canonical_toned_syllables: self.canonical_toned_syllables.clone(),
        };
        let meta_bytes =
            bincode::serialize(&meta).map_err(|e| format!("serialize meta error: {e}"))?;
        write_u32(&mut w, meta_bytes.len() as u32)?;
        w.write_all(&meta_bytes)
            .map_err(|e| format!("write meta: {e}"))?;
        w.flush().map_err(|e| format!("flush error: {e}"))?;
        drop(w);
        fs::rename(&tmp, path).map_err(|e| format!("rename error: {e}"))?;
        Ok(())
    }

    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("open error ({}): {e}", path.display()))?;
        let mut r = BufReader::with_capacity(256 * 1024, file);
        Self::load_from_reader(&mut r)
    }

    pub fn load_from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut cur = Cursor::new(bytes);
        Self::load_from_reader(&mut cur)
    }

    fn load_from_reader<R: Read>(r: &mut R) -> Result<Self, String> {
        let mut magic = [0u8; 8];
        r.read_exact(&mut magic)
            .map_err(|e| format!("read magic error: {e}"))?;
        if &magic != BUNDLE_MAGIC {
            return Err("invalid jyutime.dat magic header (expected JYUTIME2)".to_string());
        }

        let code_arena = read_bytes(r)?;
        let text_arena = read_bytes(r)?;

        let ng = read_u32(r)? as usize;
        let mut code_groups = Vec::with_capacity(ng);
        let mut g_bytes = vec![0u8; ng * 12];
        r.read_exact(&mut g_bytes)
            .map_err(|e| format!("read code_groups: {e}"))?;
        for chunk in g_bytes.chunks_exact(12) {
            let code_off = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            let code_len = u16::from_le_bytes([chunk[4], chunk[5]]);
            let count = u16::from_le_bytes([chunk[6], chunk[7]]);
            let start = u32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
            if (code_off as usize).saturating_add(code_len as usize) > code_arena.len() {
                return Err("code_group offset out of bounds".to_string());
            }
            code_groups.push(CodeGroup {
                code_off,
                code_len,
                count,
                start,
            });
        }
        drop(g_bytes);

        let np = read_u32(r)? as usize;
        let mut phrases = Vec::with_capacity(np);
        let mut p_bytes = vec![0u8; np * 16];
        r.read_exact(&mut p_bytes)
            .map_err(|e| format!("read phrases: {e}"))?;
        for chunk in p_bytes.chunks_exact(16) {
            let text_off = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            let text_len = u16::from_le_bytes([chunk[4], chunk[5]]);
            let flags = chunk[6];
            let tone_len = chunk[7];
            let weight = u32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
            let tones_packed = u32::from_le_bytes([chunk[12], chunk[13], chunk[14], chunk[15]]);
            if (text_off as usize).saturating_add(text_len as usize) > text_arena.len() {
                return Err("phrase offset out of bounds".to_string());
            }
            phrases.push(CompactPhrase {
                text_off,
                text_len,
                flags,
                tone_len,
                weight,
                tones_packed,
            });
        }
        drop(p_bytes);

        for g in &code_groups {
            if (g.start as usize).saturating_add(g.count as usize) > phrases.len() {
                return Err("code_group phrase range out of bounds".to_string());
            }
        }

        let en_arena = read_bytes(r)?;
        let ne = read_u32(r)? as usize;
        let mut english = Vec::with_capacity(ne);
        let mut e_bytes = vec![0u8; ne * 16];
        r.read_exact(&mut e_bytes)
            .map_err(|e| format!("read english: {e}"))?;
        for chunk in e_bytes.chunks_exact(16) {
            let key_off = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            let key_len = u16::from_le_bytes([chunk[4], chunk[5]]);
            let text_len = u16::from_le_bytes([chunk[6], chunk[7]]);
            let text_off = u32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
            let weight = u32::from_le_bytes([chunk[12], chunk[13], chunk[14], chunk[15]]);
            if (key_off as usize).saturating_add(key_len as usize) > en_arena.len()
                || (text_off as usize).saturating_add(text_len as usize) > en_arena.len()
            {
                return Err("english offset out of bounds".to_string());
            }
            english.push(CompactEnglish {
                key_off,
                key_len,
                text_len,
                text_off,
                weight,
            });
        }
        drop(e_bytes);

        let abbrev_arena = read_bytes(r)?;
        let na = read_u32(r)? as usize;
        let mut abbrev_phrases = Vec::with_capacity(na);
        let mut a_bytes = vec![0u8; na * 16];
        r.read_exact(&mut a_bytes)
            .map_err(|e| format!("read abbrev_phrases: {e}"))?;
        for chunk in a_bytes.chunks_exact(16) {
            let abbrev = [chunk[0], chunk[1], chunk[2]];
            let abbrev_len = chunk[3];
            let text_off = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            let text_len = u16::from_le_bytes([chunk[8], chunk[9]]);
            let _pad = u16::from_le_bytes([chunk[10], chunk[11]]);
            let weight = u32::from_le_bytes([chunk[12], chunk[13], chunk[14], chunk[15]]);
            if abbrev_len > 3
                || std::str::from_utf8(&abbrev[..abbrev_len as usize]).is_err()
                || (text_off as usize).saturating_add(text_len as usize) > abbrev_arena.len()
            {
                return Err("abbrev offset out of bounds".to_string());
            }
            abbrev_phrases.push(CompactAbbrev {
                abbrev,
                abbrev_len,
                text_off,
                text_len,
                _pad,
                weight,
            });
        }
        drop(a_bytes);

        let meta_len = read_u32(r)? as usize;
        let mut meta_bytes = vec![0u8; meta_len];
        r.read_exact(&mut meta_bytes)
            .map_err(|e| format!("read meta error: {e}"))?;
        let meta: BundleMeta =
            bincode::deserialize(&meta_bytes).map_err(|e| format!("deserialize meta error: {e}"))?;

        let mut bundle = Self {
            code_arena,
            text_arena,
            code_groups,
            phrases,
            en_arena,
            english,
            abbrev_arena,
            abbrev_phrases,
            syllable_map: meta.syllable_map,
            custom_phrases: meta.custom_phrases,
            hk_places: meta.hk_places,
            emoji_map: meta.emoji_map,
            hk_variants: meta.hk_variants,
            hk_predict: meta.hk_predict,
            bigram_predict: meta.bigram_predict,
            symbols: meta.symbols,
            canonical_toned_syllables: meta.canonical_toned_syllables,
            canonical_inits_by_letter: Vec::new(),
            derived_inits_by_letter: Vec::new(),
        };
        bundle.build_initial_indexes();
        Ok(bundle)
    }

    /// Pre-index single-letter initials (`a`..`z`) in O(N) once at load time for O(1) first-key lookup.
    pub fn build_initial_indexes(&mut self) {
        use std::collections::HashSet;
        let mut canon_sets: Vec<HashSet<String>> = (0..26).map(|_| HashSet::new()).collect();
        let mut derived_sets: Vec<HashSet<String>> = (0..26).map(|_| HashSet::new()).collect();
        for (surf, targets) in &self.syllable_map {
            let Some(&first) = surf.as_bytes().first() else {
                continue;
            };
            if !first.is_ascii_lowercase() {
                continue;
            }
            let idx = (first - b'a') as usize;
            for t in targets {
                if t.tone != 0 {
                    continue;
                }
                if t.canonical.as_bytes().first() == Some(&first) {
                    canon_sets[idx].insert(t.canonical.clone());
                } else {
                    derived_sets[idx].insert(t.canonical.clone());
                }
            }
        }
        self.canonical_inits_by_letter = (0..26)
            .map(|i| {
                let mut v: Vec<String> = canon_sets[i].drain().collect();
                v.sort();
                v
            })
            .collect();
        self.derived_inits_by_letter = (0..26)
            .map(|i| {
                let cset: HashSet<&str> = self.canonical_inits_by_letter[i]
                    .iter()
                    .map(|s| s.as_str())
                    .collect();
                let mut v: Vec<String> = derived_sets[i]
                    .drain()
                    .filter(|s| !cset.contains(s.as_str()))
                    .collect();
                v.sort();
                v
            })
            .collect();
    }

    #[inline]
    pub fn group_code(&self, g: &CodeGroup) -> &str {
        let s = g.code_off as usize;
        let e = s + g.code_len as usize;
        std::str::from_utf8(&self.code_arena[s..e]).unwrap_or("")
    }

    #[inline]
    pub fn phrase_text(&self, p: &CompactPhrase) -> &str {
        let s = p.text_off as usize;
        let e = s + p.text_len as usize;
        std::str::from_utf8(&self.text_arena[s..e]).unwrap_or("")
    }

    #[inline]
    pub fn en_key(&self, e: &CompactEnglish) -> &str {
        let s = e.key_off as usize;
        let end = s + e.key_len as usize;
        std::str::from_utf8(&self.en_arena[s..end]).unwrap_or("")
    }

    #[inline]
    pub fn en_text(&self, e: &CompactEnglish) -> &str {
        let s = e.text_off as usize;
        let end = s + e.text_len as usize;
        std::str::from_utf8(&self.en_arena[s..end]).unwrap_or("")
    }

    #[inline]
    pub fn abbrev_text(&self, a: &CompactAbbrev) -> &str {
        let s = a.text_off as usize;
        let end = s + a.text_len as usize;
        std::str::from_utf8(&self.abbrev_arena[s..end]).unwrap_or("")
    }

    /// Range of phrases matching exact canonical untoned `code` (sorted by `weight DESC`).
    #[inline]
    pub fn exact_phrases(&self, code: &str) -> &[CompactPhrase] {
        match self
            .code_groups
            .binary_search_by(|g| self.group_code(g).cmp(code))
        {
            Ok(idx) => {
                let g = &self.code_groups[idx];
                let s = g.start as usize;
                &self.phrases[s..s + g.count as usize]
            }
            Err(_) => &[],
        }
    }

    /// Fast zero-allocation check whether any dictionary code starts with `"{prefix} "`.
    #[inline]
    pub fn has_code_prefix(&self, prefix: &str) -> bool {
        let start = self
            .code_groups
            .partition_point(|g| cmp_prefix_space(self.group_code(g), prefix).is_lt());
        self.code_groups
            .get(start)
            .is_some_and(|g| starts_with_prefix_space(self.group_code(g), prefix))
    }

    /// Up to `limit` highest-weighted phrases whose code starts with `"{prefix} "`.
    /// Scans all matching groups (safety cap 512 groups) instead of cutting off early.
    pub fn prefix_phrases(&self, prefix: &str, limit: usize) -> Vec<(&str, &CompactPhrase)> {
        let start = self
            .code_groups
            .partition_point(|g| cmp_prefix_space(self.group_code(g), prefix).is_lt());
        let mut out: Vec<(&str, &CompactPhrase)> = Vec::new();
        for g in self.code_groups[start..].iter().take(512) {
            let code = self.group_code(g);
            if !starts_with_prefix_space(code, prefix) {
                break;
            }
            let s = g.start as usize;
            let e = s + g.count as usize;
            for p in self.phrases[s..e].iter().take(2) {
                out.push((code, p));
            }
        }
        out.sort_by(|a, b| b.1.weight.cmp(&a.1.weight));
        out.truncate(limit);
        out
    }

    /// Range of pre-indexed 2–3 char initial-abbreviation phrases.
    #[inline]
    pub fn abbrev_phrases(&self, abbrev: &str) -> &[CompactAbbrev] {
        let start = self
            .abbrev_phrases
            .partition_point(|p| p.abbrev_str() < abbrev);
        let mut end = start;
        while end < self.abbrev_phrases.len() && self.abbrev_phrases[end].abbrev_str() == abbrev {
            end += 1;
        }
        &self.abbrev_phrases[start..end]
    }

    /// Range of English entries matching exact lowercased key.
    #[inline]
    pub fn exact_english(&self, key_lower: &str) -> &[CompactEnglish] {
        let start = self
            .english
            .partition_point(|e| self.en_key(e) < key_lower);
        let mut end = start;
        while end < self.english.len() && self.en_key(&self.english[end]) == key_lower {
            end += 1;
        }
        &self.english[start..end]
    }

    /// Top `limit` English prefix completions whose `key_lower` strictly starts with `prefix`.
    /// Scans all matching entries (safety cap 2,000) so high-frequency words are never cut off early.
    pub fn prefix_english(&self, prefix: &str, limit: usize) -> Vec<&CompactEnglish> {
        let start = self.english.partition_point(|e| self.en_key(e) < prefix);
        let mut out = Vec::new();
        for e in self.english[start..].iter().take(2000) {
            let k = self.en_key(e);
            if !k.starts_with(prefix) {
                break;
            }
            if k != prefix {
                out.push(e);
            }
        }
        out.sort_by(|a, b| {
            b.weight
                .cmp(&a.weight)
                .then_with(|| a.text_len.cmp(&b.text_len))
        });
        out.truncate(limit);
        out
    }

    pub fn convert_hk_variants(&self, text: &str) -> String {
        if self.hk_variants.is_empty() {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        for ch in text.chars() {
            out.push(*self.hk_variants.get(&ch).unwrap_or(&ch));
        }
        out
    }

    pub fn lookup_emoji(&self, key: &str) -> Option<&[String]> {
        if let Some(v) = self.emoji_map.get(key) {
            return Some(v.as_slice());
        }
        if key.bytes().any(|b| b.is_ascii_uppercase()) {
            let lower = key.to_lowercase();
            return self.emoji_map.get(&lower).map(|v| v.as_slice());
        }
        None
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
