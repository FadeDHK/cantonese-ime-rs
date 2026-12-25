//! Zero-allocation lattice segmenter, parent-arena beam search, incremental cached
//! context-aware 1–4 syl bigram Viterbi builder, single-letter initial lookup, and abbrev lookup.

use crate::dict::{has_cjk, normalize_colloquial_hk, CompactPhrase, CompiledBundle};
use crate::hk_priority::{
    hk_char_priority_rank, hk_codeswitch_tail_override, hk_demoted_wrong_reading,
    hk_priority_abbrev, hk_priority_chars, hk_priority_phrase, is_hk_final_particle,
    is_hk_final_particle_syl,
};
use crate::predict::{bigram_transition_bonus, is_mandarin_pred};
use crate::userdb::UserDb;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Minimal inline FxHasher (zero external dependency, ~5x faster than SipHash on short keys)
// ---------------------------------------------------------------------------

const FX_SEED: u64 = 0x517c_c1b7_2722_0a95;

#[derive(Default)]
pub(crate) struct FxHasher(u64);

impl FxHasher {
    #[inline]
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(FX_SEED);
    }
}

impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        while bytes.len() >= 8 {
            let w = u64::from_ne_bytes(bytes[..8].try_into().unwrap());
            self.add(w);
            bytes = &bytes[8..];
        }
        if bytes.len() >= 4 {
            let w = u32::from_ne_bytes(bytes[..4].try_into().unwrap()) as u64;
            self.add(w);
            bytes = &bytes[4..];
        }
        if bytes.len() >= 2 {
            let w = u16::from_ne_bytes(bytes[..2].try_into().unwrap()) as u64;
            self.add(w);
            bytes = &bytes[2..];
        }
        if let Some(&b) = bytes.first() {
            self.add(b as u64);
        }
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(i as u64);
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.add(i as u64);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add(i as u64);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add(i);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }
}

pub(crate) type FxHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
pub(crate) type FxHashSet<K> = HashSet<K, BuildHasherDefault<FxHasher>>;

#[inline]
fn fx_mix_u64(a: u64, b: u64) -> u64 {
    (a.rotate_left(5) ^ b).wrapping_mul(FX_SEED)
}

#[inline]
fn fx_hash_str_tone(s: &str, tone: u8) -> u64 {
    let mut h = FxHasher(tone as u64);
    h.write(s.as_bytes());
    h.finish()
}

// ---------------------------------------------------------------------------
// Public match types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CantMatchKind {
    /// Exact full-span dictionary phrase or single char.
    Phrase,
    /// Prefix completion extending the full typed syllable sequence (e.g. `mhouyisi` -> `唔好意思呀`).
    Completion,
    /// 1–3 char initial abbreviation (e.g. `k` -> `佢`, `hh` -> `學校`, `ss` -> `笑死`).
    Abbrev,
    /// Stitched multi-phrase Viterbi sentence (high-confidence sentences beat English in Chinese mode).
    Sentence,
    /// Partial prefix match (`0..k` where `k < n`).
    Partial,
}

#[derive(Debug, Clone)]
pub struct CantMatch {
    pub text: String,
    /// Canonical space-separated untoned Jyutping (used for userdb key).
    pub code: String,
    /// Display preedit (e.g. `"mee ting"`, `"ji gaa"`, `"yi g"` — never drops typed letters).
    pub preedit: String,
    pub kind: CantMatchKind,
    /// Effective ranking score (base weight + userdb boost + tone bonus + context bonus).
    pub score: u64,
    /// True if multi-syllable match relied on fuzzy `ei -> ee` or `i -> ee`.
    pub is_fuzzy_ee_multi: bool,
    /// True if a stitched Viterbi sentence has strong attested bigram/weight support.
    pub is_high_confidence_sent: bool,
    /// True if single-char, strong attested multi-syl phrase (`weight >= 3_500`), UserDB/tone boosted, or bigram-recovered.
    pub is_strong_phrase: bool,
    /// Byte length of raw input consumed.
    pub matched_len: usize,
}

/// Internal zero-clone match sharing `bundle`-borrowed text and `Arc<str>` code/preedit.
pub(crate) struct FastCantMatch<'a> {
    pub text: Cow<'a, str>,
    pub code: Arc<str>,
    pub preedit: Arc<str>,
    pub kind: CantMatchKind,
    pub score: u64,
    pub is_fuzzy_ee_multi: bool,
    pub is_high_confidence_sent: bool,
    pub is_strong_phrase: bool,
    pub matched_len: usize,
}

// ---------------------------------------------------------------------------
// Fuzzy classification helpers
// ---------------------------------------------------------------------------

const EDGE_FLAG_FUZZY_EE: u8 = 1 << 0;
const EDGE_FLAG_BAD_FUZZY: u8 = 1 << 1;
const EDGE_FLAG_NG_DROP: u8 = 1 << 2;

const MAX_SYL_LEN: usize = 8;
const BEAM_WIDTH: usize = 28;
const NO_PARENT: u32 = u32::MAX;
const NO_PHRASE: u32 = u32::MAX;

const MAX_CJK_CACHE: usize = 4096;
const MAX_PREFIX_CACHE: usize = 4096;
const MAX_BIGRAM_CACHE: usize = 8192;
const MAX_EXACT_RANGE_CACHE: usize = 4096;
const MAX_PREFIX_PHRASES_CACHE: usize = 2048;
const MAX_RECOVER_2CHAR_CACHE: usize = 1024;

#[inline]
fn is_hypercorrect_ng(surface: &str, canon: &str) -> bool {
    surface.starts_with("ng") && !canon.starts_with("ng")
}

#[inline]
fn is_ng_drop(surface: &str, canon: &str) -> bool {
    !surface.starts_with("ng") && canon.starts_with("ng")
}

#[inline]
fn is_fuzzy_ow(surface: &str, canon: &str) -> bool {
    surface.ends_with("ow") && !canon.ends_with("ow")
}

#[inline]
fn is_bad_fuzzy(surface: &str, canon: &str) -> bool {
    is_hypercorrect_ng(surface, canon) || is_fuzzy_ow(surface, canon)
}

#[inline]
fn edge_flags(is_fuzzy_ee: bool, bad_fuzzy: bool, ng_drop: bool) -> u8 {
    (if is_fuzzy_ee { EDGE_FLAG_FUZZY_EE } else { 0 })
        | (if bad_fuzzy { EDGE_FLAG_BAD_FUZZY } else { 0 })
        | (if ng_drop { EDGE_FLAG_NG_DROP } else { 0 })
}

// ---------------------------------------------------------------------------
// Compact `'static` cache keys & arena structures (ZERO `unsafe`, ZERO per-step heap allocs)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct SpanKey {
    len: u8,
    buf: [u8; 35],
}

impl SpanKey {
    #[inline]
    fn from_str(s: &str) -> Option<Self> {
        let b = s.as_bytes();
        if b.len() > 35 {
            return None;
        }
        let mut buf = [0u8; 35];
        buf[..b.len()].copy_from_slice(b);
        Some(Self {
            len: b.len() as u8,
            buf,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CodeKey {
    span: SpanKey,
    tones: [u8; 4],
}

impl CodeKey {
    #[inline]
    fn from_parts(code: &str, req_tones: &[u8]) -> Option<Self> {
        let span = SpanKey::from_str(code)?;
        let mut tones = [0u8; 4];
        for (i, &t) in req_tones.iter().take(4).enumerate() {
            tones[i] = t;
        }
        Some(Self { span, tones })
    }
}

#[derive(Clone, Copy)]
struct CachedEdge {
    start: u16,
    end: u16,
    target_idx: u32,
    flags: u8,
}

impl CachedEdge {
    #[inline]
    fn is_fuzzy_ee(self) -> bool {
        (self.flags & EDGE_FLAG_FUZZY_EE) != 0
    }
    #[inline]
    fn is_bad_fuzzy(self) -> bool {
        (self.flags & EDGE_FLAG_BAD_FUZZY) != 0
    }
    #[inline]
    fn is_ng_drop(self) -> bool {
        (self.flags & EDGE_FLAG_NG_DROP) != 0
    }
}

#[derive(Clone, Copy)]
struct BeamNode {
    parent: u32,
    target_idx: u32,
    surface_start: u16,
    surface_len: u8,
    tone: u8,
}

#[derive(Clone, Copy)]
struct BeamEntry {
    node: u32,
    hash: u64,
    len: u16,
    fuzzy_ee_count: u16,
    bad_fuzzy_count: u16,
    ng_drop_count: u16,
}

impl BeamEntry {
    #[inline]
    fn penalty(self) -> (u8, u16, u16, u16, u16) {
        (
            u8::from(self.fuzzy_ee_count > 0),
            self.bad_fuzzy_count,
            self.ng_drop_count,
            self.len,
            self.fuzzy_ee_count,
        )
    }
}

#[derive(Clone, Copy)]
struct ViterbiEntry {
    score: f64,
    prev_pos: u16,
    phrase_idx: u32,
    span_len: u8,
    edges: [CachedEdge; 4],
    fuzzy_ee: bool,
    bad_fuzzy: bool,
    ng_drop: bool,
    has_attested_bigram: bool,
    min_tok_weight: u32,
}

/// Reusable incremental segmenter cache owned by `Engine`.
/// Pure bundle-derived lookup caches (`cjk_cache`, `prefix_cache`, `bigram_cache`) persist
/// across keystrokes and compositions and are cleared only on dictionary swap or cap.
/// Incremental lattice / beam / Viterbi DP state persists across contiguous appends.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct TwoSylKey {
    s1: [u8; 10],
    s2: [u8; 10],
    l1: u8,
    l2: u8,
    t1: u8,
    t2: u8,
}

impl TwoSylKey {
    #[inline]
    fn from_parts(s1: &str, s2: &str, t1: u8, t2: u8) -> Option<Self> {
        if s1.len() > 10 || s2.len() > 10 {
            return None;
        }
        let mut a = [0u8; 10];
        let mut b = [0u8; 10];
        a[..s1.len()].copy_from_slice(s1.as_bytes());
        b[..s2.len()].copy_from_slice(s2.as_bytes());
        Some(Self {
            s1: a,
            s2: b,
            l1: s1.len() as u8,
            l2: s2.len() as u8,
            t1,
            t2,
        })
    }
}

pub struct SegmenterCache {
    bundle_ptr: usize,
    cjk_cache: FxHashMap<CodeKey, Option<(u32, u64)>>,
    prefix_cache: FxHashMap<SpanKey, bool>,
    exact_range_cache: FxHashMap<SpanKey, (u32, u32)>,
    prefix_phrases_cache: FxHashMap<SpanKey, Vec<(u32, u32)>>,
    recover_2char_cache: FxHashMap<TwoSylKey, Vec<(String, u64)>>,
    single_init_cache: [Option<Vec<(String, u32, u32)>>; 26], // (code, phrase_idx, weight)
    bigram_cache: FxHashMap<(u32, u32), u8>,
    cached_input: String,
    edges: Vec<Vec<CachedEdge>>,
    rev_edges: Vec<Vec<CachedEdge>>,
    beam_nodes: Vec<BeamNode>,
    beam_dp: Vec<Vec<BeamEntry>>,
    viterbi_dp: Vec<Option<ViterbiEntry>>,
    viterbi_now: i64,
    viterbi_valid: bool,
}

impl Default for SegmenterCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SegmenterCache {
    pub fn new() -> Self {
        Self {
            bundle_ptr: 0,
            cjk_cache: FxHashMap::with_capacity_and_hasher(128, BuildHasherDefault::default()),
            prefix_cache: FxHashMap::with_capacity_and_hasher(128, BuildHasherDefault::default()),
            exact_range_cache: FxHashMap::with_capacity_and_hasher(128, BuildHasherDefault::default()),
            prefix_phrases_cache: FxHashMap::with_capacity_and_hasher(64, BuildHasherDefault::default()),
            recover_2char_cache: FxHashMap::with_capacity_and_hasher(32, BuildHasherDefault::default()),
            single_init_cache: std::array::from_fn(|_| None),
            bigram_cache: FxHashMap::with_capacity_and_hasher(256, BuildHasherDefault::default()),
            cached_input: String::new(),
            edges: Vec::new(),
            rev_edges: Vec::new(),
            beam_nodes: Vec::new(),
            beam_dp: Vec::new(),
            viterbi_dp: Vec::new(),
            viterbi_now: 0,
            viterbi_valid: false,
        }
    }

    #[inline]
    pub fn clear_incremental(&mut self) {
        self.cached_input.clear();
        self.edges.clear();
        self.rev_edges.clear();
        self.beam_nodes.clear();
        self.beam_dp.clear();
        self.viterbi_dp.clear();
        self.viterbi_valid = false;
    }

    #[inline]
    pub fn invalidate_viterbi(&mut self) {
        self.viterbi_dp.clear();
        self.viterbi_valid = false;
        self.cached_input.clear();
    }

    pub fn clear_all(&mut self) {
        self.bundle_ptr = 0;
        self.cjk_cache.clear();
        self.prefix_cache.clear();
        self.exact_range_cache.clear();
        self.prefix_phrases_cache.clear();
        self.recover_2char_cache.clear();
        self.single_init_cache.fill(None);
        self.bigram_cache.clear();
        self.clear_incremental();
    }

    #[inline]
    fn cached_exact_phrase_range(
        &mut self,
        bundle: &CompiledBundle,
        code: &str,
    ) -> std::ops::Range<usize> {
        if let Some(key) = SpanKey::from_str(code) {
            if let Some(&(s, e)) = self.exact_range_cache.get(&key) {
                return s as usize..e as usize;
            }
            let r = bundle.exact_phrase_range(code);
            if self.exact_range_cache.len() >= MAX_EXACT_RANGE_CACHE {
                self.exact_range_cache.clear();
            }
            self.exact_range_cache
                .insert(key, (r.start as u32, r.end as u32));
            r
        } else {
            bundle.exact_phrase_range(code)
        }
    }

    #[inline]
    fn cached_prefix_phrases(
        &mut self,
        bundle: &CompiledBundle,
        prefix: &str,
        limit: usize,
    ) -> Vec<(u32, u32)> {
        if limit == 4 {
            if let Some(key) = SpanKey::from_str(prefix) {
                if let Some(v) = self.prefix_phrases_cache.get(&key) {
                    return v.clone();
                }
                let v = bundle.prefix_phrase_indices(prefix, 4);
                if self.prefix_phrases_cache.len() >= MAX_PREFIX_PHRASES_CACHE {
                    self.prefix_phrases_cache.clear();
                }
                self.prefix_phrases_cache.insert(key, v.clone());
                return v;
            }
        }
        bundle.prefix_phrase_indices(prefix, limit)
    }

    #[inline]
    fn ensure_bundle(&mut self, bundle: &CompiledBundle) {
        let ptr = bundle as *const CompiledBundle as usize;
        if self.bundle_ptr != ptr {
            self.clear_all();
            self.bundle_ptr = ptr;
        }
    }

    #[inline]
    fn cached_has_code_prefix(&mut self, bundle: &CompiledBundle, prefix: &str) -> bool {
        if let Some(key) = SpanKey::from_str(prefix) {
            if let Some(&v) = self.prefix_cache.get(&key) {
                return v;
            }
            let v = bundle.has_code_prefix(prefix);
            if self.prefix_cache.len() >= MAX_PREFIX_CACHE {
                self.prefix_cache.clear();
            }
            self.prefix_cache.insert(key, v);
            v
        } else {
            bundle.has_code_prefix(prefix)
        }
    }

    #[inline]
    fn cached_bigram_bonus(
        &mut self,
        bundle: &CompiledBundle,
        prev_idx: u32,
        next_idx: u32,
    ) -> f64 {
        if prev_idx == NO_PHRASE || next_idx == NO_PHRASE {
            return 0.0;
        }
        let pair = (prev_idx, next_idx);
        if let Some(&v) = self.bigram_cache.get(&pair) {
            return match v {
                25 => 2.5,
                15 => 1.5,
                _ => 0.0,
            };
        }
        let prev_p = bundle.read_phrase(prev_idx as usize);
        let next_p = bundle.read_phrase(next_idx as usize);
        let prev_t = bundle.phrase_text(&prev_p);
        let next_t = bundle.phrase_text(&next_p);
        let mut b = bigram_transition_bonus(bundle, prev_t, next_t);
        if b == 0.0 && prev_t == "咁" {
            b = bigram_transition_bonus(bundle, "噉", next_t);
        } else if b == 0.0 && next_t == "咁" {
            b = bigram_transition_bonus(bundle, prev_t, "噉");
        }
        let code = if b >= 2.0 {
            25
        } else if b >= 1.0 {
            15
        } else {
            0
        };
        if self.bigram_cache.len() >= MAX_BIGRAM_CACHE {
            self.bigram_cache.clear();
        }
        self.bigram_cache.insert(pair, code);
        b
    }

    #[inline]
    fn find_best_pure_cjk(
        &mut self,
        bundle: &CompiledBundle,
        code: &str,
        req_tones: &[u8],
    ) -> Option<(u32, u64)> {
        let key_opt = CodeKey::from_parts(code, req_tones);
        if let Some(key) = key_opt {
            if let Some(&cached) = self.cjk_cache.get(&key) {
                return cached;
            }
        }
        let is_single_syl = !code.contains(' ');
        let mut found: Option<(u32, CompactPhrase)> = None;
        if is_single_syl {
            if let Some(prio) = hk_priority_chars(code) {
                let mut best_rank = usize::MAX;
                for pi in bundle.exact_phrase_range(code) {
                    let p = bundle.read_phrase(pi);
                    if !p.is_pure_cjk() || tone_match_bonus_compact(req_tones, &p).is_none() {
                        continue;
                    }
                    let text = bundle.phrase_text(&p);
                    if let Some(r) = prio.iter().position(|&c| c == text) {
                        if r < best_rank {
                            best_rank = r;
                            found = Some((pi as u32, p));
                            if r == 0 {
                                break;
                            }
                        }
                    }
                }
            }
        } else {
            let mut syls = [""; 5];
            let mut sc = 0usize;
            for part in code.split(' ') {
                if sc == 5 {
                    sc = 6;
                    break;
                }
                syls[sc] = part;
                sc += 1;
            }
            if (2..=5).contains(&sc) {
                if let Some(prio) = hk_priority_phrase(&syls[..sc]) {
                    let mut best_rank = usize::MAX;
                    for pi in bundle.exact_phrase_range(code) {
                        let p = bundle.read_phrase(pi);
                        if !p.is_pure_cjk() || tone_match_bonus_compact(req_tones, &p).is_none() {
                            continue;
                        }
                        let text = bundle.phrase_text(&p);
                        if let Some(r) = prio.iter().position(|&c| c == text) {
                            if r < best_rank {
                                best_rank = r;
                                found = Some((pi as u32, p));
                                if r == 0 {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
        if found.is_none() {
            for pi in bundle.exact_phrase_range(code) {
                let p = bundle.read_phrase(pi);
                if !p.is_pure_cjk() || tone_match_bonus_compact(req_tones, &p).is_none() {
                    continue;
                }
                if is_single_syl && hk_demoted_wrong_reading(code, bundle.phrase_text(&p)) {
                    continue;
                }
                found = Some((pi as u32, p));
                break;
            }
        }
        let result = found.map(|(pi, p)| {
            let eff_weight = if is_single_syl {
                let tok_text = bundle.phrase_text(&p);
                char_weight_for_syl(bundle, code, tok_text).max(p.weight as u64)
            } else {
                let mut w = p.weight as u64;
                let mut syls = [""; 5];
                let mut sc = 0usize;
                for part in code.split(' ') {
                    if sc == 5 {
                        sc = 6;
                        break;
                    }
                    syls[sc] = part;
                    sc += 1;
                }
                if (2..=5).contains(&sc) {
                    if let Some(prio) = hk_priority_phrase(&syls[..sc]) {
                        let tok_text = bundle.phrase_text(&p);
                        if prio.first() == Some(&tok_text) {
                            w = w.max(300_000);
                        }
                    }
                }
                w
            };
            (pi, eff_weight)
        });
        if let Some(key) = key_opt {
            if self.cjk_cache.len() >= MAX_CJK_CACHE {
                self.cjk_cache.clear();
            }
            self.cjk_cache.insert(key, result);
        }
        result
    }
}

// ---------------------------------------------------------------------------
// Scoring helpers
// ---------------------------------------------------------------------------

fn char_weight_for_syl(bundle: &CompiledBundle, syl: &str, ch: &str) -> u64 {
    if hk_demoted_wrong_reading(syl, ch) {
        return 0;
    }
    let mut found = 0u64;
    for pi in bundle.exact_phrase_range(syl) {
        let p = bundle.read_phrase(pi);
        if !p.is_pure_cjk() {
            continue;
        }
        let t = bundle.phrase_text(&p);
        if t == ch || (syl == "gam" && ch == "咁" && t == "噉") {
            found = found.max(p.weight as u64);
        }
    }
    if let Some(rank) = hk_char_priority_rank(syl, ch) {
        found = found.max(300_000u64.saturating_sub(rank as u64 * 25_000));
    }
    found
}

fn compositional_2char_prior(bundle: &CompiledBundle, s1: &str, s2: &str, text: &str) -> u64 {
    let mut ci = text.char_indices();
    let Some((_, c1_ch)) = ci.next() else {
        return 0;
    };
    let Some((i2, c2_ch)) = ci.next() else {
        return 0;
    };
    if ci.next().is_some() {
        return 0;
    }
    let c1 = &text[..i2];
    let c2 = &text[i2..];
    if !has_cjk(c1) || !has_cjk(c2) || c1_ch == ' ' || c2_ch == ' ' {
        return 0;
    }
    let w1 = char_weight_for_syl(bundle, s1, c1);
    let w2 = char_weight_for_syl(bundle, s2, c2);
    let min_w = w1.min(w2);
    if min_w < 80_000 {
        return 0;
    }
    let mut bg = bigram_transition_bonus(bundle, c1, c2);
    if bg == 0.0 && c1 == "咁" {
        bg = bigram_transition_bonus(bundle, "噉", c2);
    } else if bg == 0.0 && c2 == "咁" {
        bg = bigram_transition_bonus(bundle, c1, "噉");
    }
    if bg == 0.0 && min_w < 200_000 && !is_hk_final_particle(c2) {
        return 0;
    }
    let bg_pts = if bg >= 2.0 {
        1_200
    } else if bg >= 1.0 {
        600
    } else {
        0
    };
    900 + (min_w / 1_000).min(1_500) + bg_pts
}

#[inline]
fn tone_match_bonus_compact(req_tones: &[u8], entry: &CompactPhrase) -> Option<u64> {
    let mut has_any = false;
    for (i, &rt) in req_tones.iter().enumerate() {
        if rt != 0 {
            has_any = true;
            if entry.tone_at(i) != rt {
                return None;
            }
        }
    }
    Some(if has_any { 150_000 } else { 0 })
}

#[inline]
fn context_score_bonus(
    bundle: &CompiledBundle,
    userdb: &UserDb,
    prev_commit: Option<&str>,
    text: &str,
    now_epoch: i64,
) -> u64 {
    let Some(prev) = prev_commit else {
        return 0;
    };
    if prev.is_empty() || !has_cjk(prev) {
        return 0;
    }
    let bg = bigram_transition_bonus(bundle, prev, text);
    let dict_bonus = if bg >= 2.0 {
        350_000
    } else if bg >= 1.0 {
        180_000
    } else {
        0
    };
    dict_bonus + userdb.bigram_boost(prev, text, now_epoch)
}

#[inline]
fn kind_rank(k: CantMatchKind) -> u8 {
    match k {
        CantMatchKind::Phrase => 0,
        CantMatchKind::Abbrev => 1,
        CantMatchKind::Sentence => 2,
        CantMatchKind::Completion => 3,
        CantMatchKind::Partial => 4,
    }
}

// ---------------------------------------------------------------------------
// Zero-alloc `eui -> eoi` alias helper
// ---------------------------------------------------------------------------

#[inline]
fn eui_to_eoi_alias_buf(slice: &str, buf: &mut [u8; 16]) -> Option<usize> {
    let bytes = slice.as_bytes();
    if bytes.is_empty() || bytes.len() > 16 {
        return None;
    }
    let (body, tone_len) = if (b'1'..=b'6').contains(&bytes[bytes.len() - 1]) {
        (&bytes[..bytes.len() - 1], 1usize)
    } else {
        (bytes, 0usize)
    };
    if body.len() >= 4 && body.ends_with(b"eui") {
        let len = bytes.len();
        buf[..len].copy_from_slice(bytes);
        // Replace 'u' in "eui" with 'o' -> "eoi"
        buf[body.len() - 2] = b'o';
        let _ = tone_len;
        Some(len)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// BeamPath (materialized only for small final path set)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct BeamPath<'a> {
    canon: Vec<&'a str>,
    tones: Vec<u8>,
    surfaces: Vec<&'a str>,
    fuzzy_ee_count: usize,
    bad_fuzzy_count: usize,
    ng_drop_count: usize,
}

impl<'a> BeamPath<'a> {
    fn write_code(&self, buf: &mut String) {
        buf.clear();
        for (i, c) in self.canon.iter().enumerate() {
            if i > 0 {
                buf.push(' ');
            }
            buf.push_str(c);
        }
    }

    fn write_preedit(&self, buf: &mut String) {
        buf.clear();
        for (i, s) in self.surfaces.iter().enumerate() {
            if i > 0 {
                buf.push(' ');
            }
            buf.push_str(s);
        }
    }

    fn preedit(&self) -> String {
        let mut s = String::with_capacity(self.surfaces.len() * 5);
        self.write_preedit(&mut s);
        s
    }

    #[inline]
    fn penalty(&self) -> (u8, usize, usize, usize, usize) {
        (
            u8::from(self.fuzzy_ee_count > 0),
            self.bad_fuzzy_count,
            self.ng_drop_count,
            self.canon.len(),
            self.fuzzy_ee_count,
        )
    }
}

fn materialize_beam_path<'a>(
    bundle: &'a CompiledBundle,
    s: &'a str,
    nodes: &[BeamNode],
    entry: BeamEntry,
) -> BeamPath<'a> {
    let n = entry.len as usize;
    let mut canon = Vec::with_capacity(n);
    let mut tones = Vec::with_capacity(n);
    let mut surfaces = Vec::with_capacity(n);
    let mut cur = entry.node;
    while cur != NO_PARENT {
        let node = nodes[cur as usize];
        let t = bundle.read_syl_target(node.target_idx as usize);
        canon.push(t.canonical);
        tones.push(node.tone);
        let st = node.surface_start as usize;
        surfaces.push(&s[st..st + node.surface_len as usize]);
        cur = node.parent;
    }
    canon.reverse();
    tones.reverse();
    surfaces.reverse();
    BeamPath {
        canon,
        tones,
        surfaces,
        fuzzy_ee_count: entry.fuzzy_ee_count as usize,
        bad_fuzzy_count: entry.bad_fuzzy_count as usize,
        ng_drop_count: entry.ng_drop_count as usize,
    }
}

fn beam_paths_equal(bundle: &CompiledBundle, nodes: &[BeamNode], a: u32, b: u32) -> bool {
    let mut ca = a;
    let mut cb = b;
    while ca != NO_PARENT && cb != NO_PARENT {
        if ca == cb {
            return true;
        }
        let na = nodes[ca as usize];
        let nb = nodes[cb as usize];
        if na.tone != nb.tone {
            return false;
        }
        if na.target_idx != nb.target_idx {
            let ta = bundle.read_syl_target(na.target_idx as usize);
            let tb = bundle.read_syl_target(nb.target_idx as usize);
            if ta.canonical != tb.canonical {
                return false;
            }
        }
        ca = na.parent;
        cb = nb.parent;
    }
    ca == cb
}

fn prune_beam_arena(bundle: &CompiledBundle, nodes: &[BeamNode], bucket: &mut Vec<BeamEntry>) {
    if bucket.len() <= BEAM_WIDTH {
        bucket.sort_unstable_by_key(|p| p.penalty());
        return;
    }
    bucket.sort_unstable_by_key(|p| p.penalty());
    let mut kept_hashes = [0u64; BEAM_WIDTH];
    let mut kept_nodes = [0u32; BEAM_WIDTH];
    let mut kept_entries = [BeamEntry {
        node: NO_PARENT,
        hash: 0,
        len: 0,
        fuzzy_ee_count: 0,
        bad_fuzzy_count: 0,
        ng_drop_count: 0,
    }; BEAM_WIDTH];
    let mut kept = 0usize;
    for &cand in bucket.iter() {
        let mut dup = false;
        for k in 0..kept {
            if kept_hashes[k] == cand.hash
                && kept_entries[k].len == cand.len
                && beam_paths_equal(bundle, nodes, kept_nodes[k], cand.node)
            {
                dup = true;
                break;
            }
        }
        if !dup {
            kept_hashes[kept] = cand.hash;
            kept_nodes[kept] = cand.node;
            kept_entries[kept] = cand;
            kept += 1;
            if kept == BEAM_WIDTH {
                break;
            }
        }
    }
    bucket.clear();
    bucket.extend_from_slice(&kept_entries[..kept]);
}

// ---------------------------------------------------------------------------
// Incremental lattice + beam + Viterbi update
// ---------------------------------------------------------------------------

#[inline]
fn push_unique_edge(
    bundle: &CompiledBundle,
    edges_i: &mut Vec<CachedEdge>,
    rev_edges: &mut [Vec<CachedEdge>],
    edge: CachedEdge,
) {
    let t = bundle.read_syl_target(edge.target_idx as usize);
    for &ex in edges_i.iter() {
        if ex.end == edge.end {
            let et = bundle.read_syl_target(ex.target_idx as usize);
            if et.tone == t.tone && et.canonical == t.canonical {
                return;
            }
        }
    }
    edges_i.push(edge);
    rev_edges[edge.end as usize].push(edge);
}

fn extend_edges(
    bundle: &CompiledBundle,
    s: &str,
    old_len: usize,
    edges: &mut Vec<Vec<CachedEdge>>,
    rev_edges: &mut Vec<Vec<CachedEdge>>,
) {
    let n = s.len();
    edges.resize_with(n, Vec::new);
    rev_edges.resize_with(n + 1, Vec::new);

    let mut alias_buf = [0u8; 16];
    let dirty_start = old_len.saturating_sub(MAX_SYL_LEN - 1);
    for i in dirty_start..n {
        let max_j = (i + MAX_SYL_LEN).min(n);
        let j_start = if i < old_len { old_len + 1 } else { i + 1 };
        if j_start > max_j {
            continue;
        }
        for j in j_start..=max_j {
            let slice = &s[i..j];
            let range = bundle.syllable_targets(slice);
            if !range.is_empty() {
                for ti in range {
                    let t = bundle.read_syl_target(ti);
                    let edge = CachedEdge {
                        start: i as u16,
                        end: j as u16,
                        target_idx: ti as u32,
                        flags: edge_flags(
                            t.is_fuzzy_ee,
                            is_bad_fuzzy(slice, t.canonical),
                            is_ng_drop(slice, t.canonical),
                        ),
                    };
                    push_unique_edge(bundle, &mut edges[i], rev_edges, edge);
                }
            } else if let Some(alen) = eui_to_eoi_alias_buf(slice, &mut alias_buf) {
                if let Ok(alt) = std::str::from_utf8(&alias_buf[..alen]) {
                    for ti in bundle.syllable_targets(alt) {
                        let t = bundle.read_syl_target(ti);
                        let edge = CachedEdge {
                            start: i as u16,
                            end: j as u16,
                            target_idx: ti as u32,
                            flags: edge_flags(
                                t.is_fuzzy_ee,
                                is_bad_fuzzy(alt, t.canonical),
                                is_ng_drop(alt, t.canonical),
                            ),
                        };
                        push_unique_edge(bundle, &mut edges[i], rev_edges, edge);
                    }
                }
            }
        }
    }
}

fn extend_beam(
    bundle: &CompiledBundle,
    s: &str,
    old_len: usize,
    rev_edges: &[Vec<CachedEdge>],
    nodes: &mut Vec<BeamNode>,
    beam_dp: &mut Vec<Vec<BeamEntry>>,
) {
    let n = s.len();
    if beam_dp.is_empty() {
        beam_dp.push(vec![BeamEntry {
            node: NO_PARENT,
            hash: 0,
            len: 0,
            fuzzy_ee_count: 0,
            bad_fuzzy_count: 0,
            ng_drop_count: 0,
        }]);
    }
    beam_dp.resize_with(n + 1, Vec::new);
    for pos in (old_len + 1)..=n {
        let mut bucket = std::mem::take(&mut beam_dp[pos]);
        bucket.clear();
        for &e in &rev_edges[pos] {
            let src = e.start as usize;
            if beam_dp[src].is_empty() {
                continue;
            }
            let t = bundle.read_syl_target(e.target_idx as usize);
            let step_hash = fx_hash_str_tone(t.canonical, t.tone);
            let add_fee = u16::from(e.is_fuzzy_ee());
            let add_bf = u16::from(e.is_bad_fuzzy());
            let add_ng = u16::from(e.is_ng_drop());
            let slen = (e.end - e.start) as u8;
            for &p in &beam_dp[src] {
                let node_id = nodes.len() as u32;
                nodes.push(BeamNode {
                    parent: p.node,
                    target_idx: e.target_idx,
                    surface_start: e.start,
                    surface_len: slen,
                    tone: t.tone,
                });
                bucket.push(BeamEntry {
                    node: node_id,
                    hash: fx_mix_u64(p.hash, step_hash),
                    len: p.len + 1,
                    fuzzy_ee_count: p.fuzzy_ee_count + add_fee,
                    bad_fuzzy_count: p.bad_fuzzy_count + add_bf,
                    ng_drop_count: p.ng_drop_count + add_ng,
                });
            }
        }
        prune_beam_arena(bundle, nodes, &mut bucket);
        beam_dp[pos] = bucket;
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn try_relax_cached(
    cache: &mut SegmenterCache,
    bundle: &CompiledBundle,
    userdb: &UserDb,
    end_pos: usize,
    edge_slice: &[CachedEdge],
    code_span: &str,
    req_tones: &[u8],
    span_fuzzy: bool,
    span_bad_fuzzy: bool,
    span_ng_drop: bool,
    cohesion: f64,
    now_epoch: i64,
) {
    let start_pos = edge_slice[0].start as usize;
    let Some(base) = cache.viterbi_dp[start_pos] else {
        return;
    };
    let Some((best_idx, eff_weight)) = cache.find_best_pure_cjk(bundle, code_span, req_tones)
    else {
        return;
    };
    let best_p = bundle.read_phrase(best_idx as usize);
    let tok_text = bundle.phrase_text(&best_p);
    let uboost = userdb.boost(code_span, tok_text, now_epoch);
    let bg_bonus = cache.cached_bigram_bonus(bundle, base.phrase_idx, best_idx);
    let log_prob = ((eff_weight + uboost) as f64 + 1.0).ln() - 16.0;
    let tok_score = log_prob
        + cohesion
        + bg_bonus
        + if span_fuzzy { -0.8 } else { 0.0 }
        + if span_bad_fuzzy { -4.5 } else { 0.0 }
        + if span_ng_drop { -2.0 } else { 0.0 };
    let cand_score = base.score + tok_score;
    let update = match cache.viterbi_dp[end_pos] {
        None => true,
        Some(cur) => cand_score > cur.score,
    };
    if update {
        let mut edges = [CachedEdge {
            start: 0,
            end: 0,
            target_idx: 0,
            flags: 0,
        }; 4];
        edges[..edge_slice.len()].copy_from_slice(edge_slice);
        cache.viterbi_dp[end_pos] = Some(ViterbiEntry {
            score: cand_score,
            prev_pos: start_pos as u16,
            phrase_idx: best_idx,
            span_len: edge_slice.len() as u8,
            edges,
            fuzzy_ee: base.fuzzy_ee || span_fuzzy,
            bad_fuzzy: base.bad_fuzzy || span_bad_fuzzy,
            ng_drop: base.ng_drop || span_ng_drop,
            has_attested_bigram: base.has_attested_bigram || bg_bonus > 0.0,
            min_tok_weight: base
                .min_tok_weight
                .min(eff_weight.min(u32::MAX as u64) as u32),
        });
    }
}

fn extend_viterbi(
    cache: &mut SegmenterCache,
    bundle: &CompiledBundle,
    userdb: &UserDb,
    s: &str,
    old_len: usize,
    now_epoch: i64,
) {
    let n = s.len();
    if cache.viterbi_dp.is_empty() {
        cache.viterbi_dp.push(Some(ViterbiEntry {
            score: 0.0,
            prev_pos: 0,
            phrase_idx: NO_PHRASE,
            span_len: 0,
            edges: [CachedEdge {
                start: 0,
                end: 0,
                target_idx: 0,
                flags: 0,
            }; 4],
            fuzzy_ee: false,
            bad_fuzzy: false,
            ng_drop: false,
            has_attested_bigram: false,
            min_tok_weight: u32::MAX,
        }));
    }
    cache.viterbi_dp.resize(n + 1, None);
    let mut code_buf = String::with_capacity(40);
    // Work on raw reverse-edge snapshots via indices so `cache` can be borrowed mutably.
    for pos in (old_len + 1)..=n {
        let rev4_len = cache.rev_edges[pos].len();
        for i4 in 0..rev4_len {
            let e4 = cache.rev_edges[pos][i4];
            let t4 = bundle.read_syl_target(e4.target_idx as usize);
            let f4_only = e4.is_fuzzy_ee();
            let bf4_only = e4.is_bad_fuzzy();
            let ng4_only = e4.is_ng_drop();

            // 1-syllable span: [e4]
            let particle_cohesion =
                if pos == n && e4.start > 0 && is_hk_final_particle_syl(t4.canonical) {
                    -2.4
                } else {
                    -3.0
                };
            try_relax_cached(
                cache,
                bundle,
                userdb,
                pos,
                &[e4],
                t4.canonical,
                &[t4.tone],
                f4_only,
                bf4_only,
                ng4_only,
                particle_cohesion,
                now_epoch,
            );

            let p3 = e4.start as usize;
            if p3 == 0 {
                continue;
            }
            let rev3_len = cache.rev_edges[p3].len();
            for i3 in 0..rev3_len {
                let e3 = cache.rev_edges[p3][i3];
                let t3 = bundle.read_syl_target(e3.target_idx as usize);
                code_buf.clear();
                code_buf.push_str(t3.canonical);
                code_buf.push(' ');
                code_buf.push_str(t4.canonical);
                let f34 = e3.is_fuzzy_ee() || f4_only;
                let bf34 = e3.is_bad_fuzzy() || bf4_only;
                let ng34 = e3.is_ng_drop() || ng4_only;

                // 2-syllable span: [e3, e4]
                try_relax_cached(
                    cache,
                    bundle,
                    userdb,
                    pos,
                    &[e3, e4],
                    &code_buf,
                    &[t3.tone, t4.tone],
                    f34,
                    bf34,
                    ng34,
                    -4.0,
                    now_epoch,
                );

                let p2 = e3.start as usize;
                if p2 == 0 {
                    continue;
                }
                let rev2_len = cache.rev_edges[p2].len();
                for i2 in 0..rev2_len {
                    let e2 = cache.rev_edges[p2][i2];
                    let t2 = bundle.read_syl_target(e2.target_idx as usize);
                    code_buf.clear();
                    code_buf.push_str(t2.canonical);
                    code_buf.push(' ');
                    code_buf.push_str(t3.canonical);
                    if !cache.cached_has_code_prefix(bundle, &code_buf) {
                        continue;
                    }
                    let len23 = code_buf.len();
                    code_buf.push(' ');
                    code_buf.push_str(t4.canonical);
                    let f234 = e2.is_fuzzy_ee() || f34;
                    let bf234 = e2.is_bad_fuzzy() || bf34;
                    let ng234 = e2.is_ng_drop() || ng34;

                    // 3-syllable span: [e2, e3, e4]
                    try_relax_cached(
                        cache,
                        bundle,
                        userdb,
                        pos,
                        &[e2, e3, e4],
                        &code_buf,
                        &[t2.tone, t3.tone, t4.tone],
                        f234,
                        bf234,
                        ng234,
                        -5.0,
                        now_epoch,
                    );

                    let p1 = e2.start as usize;
                    if p1 == 0 {
                        continue;
                    }
                    let rev1_len = cache.rev_edges[p1].len();
                    for i1 in 0..rev1_len {
                        let e1 = cache.rev_edges[p1][i1];
                        let t1 = bundle.read_syl_target(e1.target_idx as usize);
                        code_buf.clear();
                        code_buf.push_str(t1.canonical);
                        code_buf.push(' ');
                        code_buf.push_str(t2.canonical);
                        if !cache.cached_has_code_prefix(bundle, &code_buf) {
                            continue;
                        }
                        code_buf.push(' ');
                        code_buf.push_str(t3.canonical);
                        if !cache.cached_has_code_prefix(bundle, &code_buf) {
                            continue;
                        }
                        code_buf.push(' ');
                        code_buf.push_str(t4.canonical);
                        let _ = len23;
                        try_relax_cached(
                            cache,
                            bundle,
                            userdb,
                            pos,
                            &[e1, e2, e3, e4],
                            &code_buf,
                            &[t1.tone, t2.tone, t3.tone, t4.tone],
                            e1.is_fuzzy_ee() || f234,
                            e1.is_bad_fuzzy() || bf234,
                            e1.is_ng_drop() || ng234,
                            -6.0,
                            now_epoch,
                        );
                    }
                }
            }
        }
    }
}

struct SentResult {
    text: String,
    code: String,
    preedit: String,
    score: u64,
    is_fuzzy_ee_multi: bool,
    is_bad_fuzzy: bool,
    ng_drop: bool,
    is_high_confidence: bool,
}

fn reconstruct_viterbi_sentence(
    bundle: &CompiledBundle,
    s: &str,
    viterbi_dp: &[Option<ViterbiEntry>],
) -> Option<SentResult> {
    let n = s.len();
    let best = (*viterbi_dp.get(n)?)?;
    let mut chain: Vec<ViterbiEntry> = Vec::with_capacity(8);
    let mut pos = n;
    while pos > 0 {
        let entry = (*viterbi_dp.get(pos)?)?;
        if entry.span_len == 0 {
            break;
        }
        chain.push(entry);
        pos = entry.prev_pos as usize;
    }
    chain.reverse();

    let mut text = String::with_capacity(chain.len() * 6);
    let mut code = String::with_capacity(n + chain.len() * 2);
    let mut preedit = String::with_capacity(n + chain.len() * 2);
    for entry in &chain {
        let p = bundle.read_phrase(entry.phrase_idx as usize);
        text.push_str(bundle.phrase_text(&p));
        for &e in &entry.edges[..entry.span_len as usize] {
            let t = bundle.read_syl_target(e.target_idx as usize);
            if !code.is_empty() {
                code.push(' ');
            }
            code.push_str(t.canonical);
            if !preedit.is_empty() {
                preedit.push(' ');
            }
            preedit.push_str(&s[e.start as usize..e.end as usize]);
        }
    }

    let min_w = if best.min_tok_weight == u32::MAX {
        0
    } else {
        best.min_tok_weight
    };
    let is_high_confidence = n >= 4
        && !best.fuzzy_ee
        && !best.bad_fuzzy
        && !best.ng_drop
        && min_w >= 50_000
        && best.has_attested_bigram;
    Some(SentResult {
        text,
        code,
        preedit,
        score: ((best.score + 200.0).max(0.0) * 100.0) as u64,
        is_fuzzy_ee_multi: best.fuzzy_ee,
        is_bad_fuzzy: best.bad_fuzzy,
        ng_drop: best.ng_drop,
        is_high_confidence,
    })
}

fn collect_partial_prefixes<'a>(
    bundle: &'a CompiledBundle,
    s: &'a str,
    nodes: &[BeamNode],
    beam_dp: &[Vec<BeamEntry>],
    full: &[BeamPath<'a>],
) -> Vec<(usize, Vec<BeamPath<'a>>)> {
    let n = s.len();
    let mut partial_prefixes = Vec::new();
    let mut code_buf = String::with_capacity(32);

    if !full.is_empty() {
        let mut boundaries: Vec<usize> = Vec::with_capacity(8);
        let mut seed_count = 0usize;
        for p in full
            .iter()
            .filter(|p| p.bad_fuzzy_count == 0 && p.fuzzy_ee_count == 0)
            .take(3)
        {
            seed_count += 1;
            if p.surfaces.len() >= 2 {
                let mut acc = 0usize;
                for surf in &p.surfaces[..p.surfaces.len() - 1] {
                    acc += surf.len();
                    if acc > 0 && acc < n && !boundaries.contains(&acc) {
                        boundaries.push(acc);
                    }
                }
            }
        }
        if seed_count == 0 {
            for p in full.iter().take(3) {
                if p.surfaces.len() >= 2 {
                    let mut acc = 0usize;
                    for surf in &p.surfaces[..p.surfaces.len() - 1] {
                        acc += surf.len();
                        if acc > 0 && acc < n && !boundaries.contains(&acc) {
                            boundaries.push(acc);
                        }
                    }
                }
            }
        }
        boundaries.sort_unstable_by_key(|&b| std::cmp::Reverse(b));
        for k in boundaries {
            if !beam_dp[k].is_empty() {
                let paths = beam_dp[k]
                    .iter()
                    .take(4)
                    .map(|&e| materialize_beam_path(bundle, s, nodes, e))
                    .collect();
                partial_prefixes.push((k, paths));
            }
        }
    } else {
        for k in (1..n).rev() {
            if !beam_dp[k].is_empty() {
                let mut any_hit = false;
                for &entry in beam_dp[k].iter().take(4) {
                    let p = materialize_beam_path(bundle, s, nodes, entry);
                    p.write_code(&mut code_buf);
                    if !bundle.exact_phrase_range(&code_buf).is_empty() {
                        any_hit = true;
                        break;
                    }
                }
                if any_hit {
                    let paths: Vec<BeamPath<'a>> = beam_dp[k]
                        .iter()
                        .take(4)
                        .map(|&e| materialize_beam_path(bundle, s, nodes, e))
                        .collect();
                    let top_surfaces_lens: Vec<usize> =
                        paths[0].surfaces.iter().map(|sf| sf.len()).collect();
                    partial_prefixes.push((k, paths));
                    if top_surfaces_lens.len() >= 2 {
                        let mut shorter = Vec::new();
                        let mut acc = 0usize;
                        for sl in &top_surfaces_lens[..top_surfaces_lens.len() - 1] {
                            acc += sl;
                            if acc > 0 && acc < k && !shorter.contains(&acc) {
                                shorter.push(acc);
                            }
                        }
                        shorter.sort_unstable_by_key(|&b| std::cmp::Reverse(b));
                        for k2 in shorter {
                            if !beam_dp[k2].is_empty() {
                                let p2 = beam_dp[k2]
                                    .iter()
                                    .take(4)
                                    .map(|&e| materialize_beam_path(bundle, s, nodes, e))
                                    .collect();
                                partial_prefixes.push((k2, p2));
                            }
                        }
                    }
                    break;
                }
            }
        }
    }
    partial_prefixes
}

struct BeamResult<'a> {
    full: Vec<BeamPath<'a>>,
    partial_prefixes: Vec<(usize, Vec<BeamPath<'a>>)>,
    sent: Option<SentResult>,
}

fn run_cached_beam_and_viterbi<'a>(
    bundle: &'a CompiledBundle,
    userdb: &UserDb,
    s: &'a str,
    now_epoch: i64,
    cache: &mut SegmenterCache,
) -> BeamResult<'a> {
    cache.ensure_bundle(bundle);
    if !s.is_ascii() || s.len() > u16::MAX as usize {
        return BeamResult {
            full: vec![],
            partial_prefixes: vec![],
            sent: None,
        };
    }

    let can_extend = !cache.cached_input.is_empty()
        && s.len() >= cache.cached_input.len()
        && s.starts_with(cache.cached_input.as_str())
        && cache.viterbi_valid
        && cache.viterbi_now == now_epoch;

    let old_len = if can_extend {
        cache.cached_input.len()
    } else {
        cache.clear_incremental();
        cache.viterbi_now = now_epoch;
        cache.viterbi_valid = true;
        0
    };

    if s.len() > old_len {
        extend_edges(bundle, s, old_len, &mut cache.edges, &mut cache.rev_edges);
        extend_beam(
            bundle,
            s,
            old_len,
            &cache.rev_edges,
            &mut cache.beam_nodes,
            &mut cache.beam_dp,
        );
        if s.len() >= 2 {
            extend_viterbi(cache, bundle, userdb, s, old_len, now_epoch);
        }
        cache.cached_input.clear();
        cache.cached_input.push_str(s);
    }

    let n = s.len();
    let full: Vec<BeamPath<'a>> = cache.beam_dp[n]
        .iter()
        .map(|&e| materialize_beam_path(bundle, s, &cache.beam_nodes, e))
        .collect();
    let partial_prefixes =
        collect_partial_prefixes(bundle, s, &cache.beam_nodes, &cache.beam_dp, &full);
    let sent = if !full.is_empty() && n >= 2 {
        reconstruct_viterbi_sentence(bundle, s, &cache.viterbi_dp)
    } else {
        None
    };

    BeamResult {
        full,
        partial_prefixes,
        sent,
    }
}

fn build_explicit_paths<'a>(bundle: &'a CompiledBundle, s: &'a str) -> BeamResult<'a> {
    let mut parts: Vec<(&'a str, usize)> = Vec::new();
    let mut offset = 0usize;
    for chunk in s.split('\'') {
        let end = offset + chunk.len();
        if !chunk.is_empty() {
            parts.push((chunk, end));
        }
        offset = end + 1;
    }
    if parts.is_empty() {
        return BeamResult {
            full: vec![],
            partial_prefixes: vec![],
            sent: None,
        };
    }

    let mut paths = vec![BeamPath {
        canon: Vec::new(),
        tones: Vec::new(),
        surfaces: Vec::new(),
        fuzzy_ee_count: 0,
        bad_fuzzy_count: 0,
        ng_drop_count: 0,
    }];
    let mut partial_prefixes: Vec<(usize, Vec<BeamPath<'a>>)> = Vec::new();
    let mut edges = Vec::new();
    let mut rev_edges = Vec::new();
    let mut nodes = Vec::new();
    let mut beam_dp = Vec::new();
    let last_idx = parts.len() - 1;
    let mut seen_dedup = FxHashSet::default();
    let mut key_buf = String::with_capacity(32);

    for (idx, &(part, end_byte)) in parts.iter().enumerate() {
        if !part.is_ascii() || part.len() > u16::MAX as usize {
            return BeamResult {
                full: vec![],
                partial_prefixes,
                sent: None,
            };
        }
        edges.clear();
        rev_edges.clear();
        nodes.clear();
        beam_dp.clear();
        extend_edges(bundle, part, 0, &mut edges, &mut rev_edges);
        extend_beam(bundle, part, 0, &rev_edges, &mut nodes, &mut beam_dp);
        let sub_full: Vec<BeamPath<'a>> = beam_dp[part.len()]
            .iter()
            .take(6)
            .map(|&e| materialize_beam_path(bundle, part, &nodes, e))
            .collect();
        if sub_full.is_empty() {
            return BeamResult {
                full: vec![],
                partial_prefixes,
                sent: None,
            };
        }
        let mut next = Vec::with_capacity(paths.len() * sub_full.len());
        for p in &paths {
            for sp in &sub_full {
                let mut np = p.clone();
                np.canon.extend_from_slice(&sp.canon);
                np.tones.extend_from_slice(&sp.tones);
                np.surfaces.extend_from_slice(&sp.surfaces);
                np.fuzzy_ee_count += sp.fuzzy_ee_count;
                np.bad_fuzzy_count += sp.bad_fuzzy_count;
                np.ng_drop_count += sp.ng_drop_count;
                next.push(np);
            }
        }
        next.sort_unstable_by_key(|p| p.penalty());
        if next.len() > BEAM_WIDTH {
            seen_dedup.clear();
            next.retain(|p| {
                key_buf.clear();
                for (i, c) in p.canon.iter().enumerate() {
                    if i > 0 {
                        key_buf.push(' ');
                    }
                    key_buf.push_str(c);
                }
                key_buf.push('|');
                for &t in &p.tones {
                    key_buf.push((b'0' + t) as char);
                }
                if seen_dedup.contains(key_buf.as_str()) {
                    false
                } else {
                    seen_dedup.insert(key_buf.clone());
                    true
                }
            });
            next.truncate(BEAM_WIDTH);
        }
        if idx < last_idx && !next.is_empty() {
            partial_prefixes.push((end_byte, next.clone()));
        }
        paths = next;
    }
    partial_prefixes.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    let sent = if parts.len() >= 2 && !paths.is_empty() {
        let top = &paths[0];
        let mut text = String::with_capacity(parts.len() * 6);
        let mut code = String::with_capacity(s.len() + parts.len());
        let mut preedit = String::with_capacity(s.len() + parts.len());
        let mut ok = true;
        let mut min_w = u32::MAX;
        for (i, (&canon, &surf)) in top.canon.iter().zip(top.surfaces.iter()).enumerate() {
            let mut found_ch: Option<(&str, u32)> = None;
            if let Some(prio) = hk_priority_chars(canon) {
                for pi in bundle.exact_phrase_range(canon) {
                    let p = bundle.read_phrase(pi);
                    if !p.is_pure_cjk() || tone_match_bonus_compact(&[top.tones[i]], &p).is_none()
                    {
                        continue;
                    }
                    let txt = bundle.phrase_text(&p);
                    if prio.first() == Some(&txt) {
                        found_ch = Some((txt, p.weight));
                        break;
                    }
                }
            }
            if found_ch.is_none() {
                for pi in bundle.exact_phrase_range(canon) {
                    let p = bundle.read_phrase(pi);
                    if !p.is_pure_cjk() || tone_match_bonus_compact(&[top.tones[i]], &p).is_none()
                    {
                        continue;
                    }
                    let txt = bundle.phrase_text(&p);
                    if hk_demoted_wrong_reading(canon, txt) {
                        continue;
                    }
                    found_ch = Some((txt, p.weight));
                    break;
                }
            }
            let Some((ch, wt)) = found_ch else {
                ok = false;
                break;
            };
            text.push_str(ch);
            min_w = min_w.min(wt);
            if i > 0 {
                code.push(' ');
                preedit.push(' ');
            }
            code.push_str(canon);
            preedit.push_str(surf);
        }
        if ok && text.chars().count() >= 2 {
            Some(SentResult {
                text,
                code,
                preedit,
                score: 18_000,
                is_fuzzy_ee_multi: top.fuzzy_ee_count > 0,
                is_bad_fuzzy: top.bad_fuzzy_count > 0,
                ng_drop: top.ng_drop_count > 0,
                is_high_confidence: top.bad_fuzzy_count == 0
                    && top.fuzzy_ee_count == 0
                    && min_w >= 50_000,
            })
        } else {
            None
        }
    } else {
        None
    };
    BeamResult {
        full: paths,
        partial_prefixes,
        sent,
    }
}

// ---------------------------------------------------------------------------
// Bigram-guided 2-char recovery
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn recover_bigram_2char_phrases<'a, 'p>(
    bundle: &'a CompiledBundle,
    userdb: &UserDb,
    cache: &mut SegmenterCache,
    paths: &[BeamPath<'p>],
    has_clean_full: bool,
    has_no_ng_drop_full: bool,
    prev_commit: Option<&str>,
    now_epoch: i64,
    raw_len: usize,
    userdb_has_entries: bool,
    has_prev_cjk: bool,
    seen_exact: &mut FxHashSet<Cow<'a, str>>,
    out: &mut Vec<FastCantMatch<'a>>,
) {
    let mut checked_pairs: [(&str, &str); 3] = [("", ""); 3];
    let mut checked_len = 0usize;
    let mut code_buf = String::with_capacity(24);
    let mut word_buf = String::with_capacity(16);

    for path in paths {
        if path.canon.len() != 2
            || (has_clean_full && path.bad_fuzzy_count > 0)
            || (has_no_ng_drop_full && path.ng_drop_count > 0)
        {
            continue;
        }
        let s1 = path.canon[0];
        let s2 = path.canon[1];
        if checked_pairs[..checked_len].contains(&(s1, s2)) {
            continue;
        }
        if checked_len >= 3 {
            break;
        }
        checked_pairs[checked_len] = (s1, s2);
        checked_len += 1;

        let t1 = path.tones[0];
        let t2 = path.tones[1];
        let is_fuzzy_ee_multi = path.fuzzy_ee_count > 0;
        code_buf.clear();
        code_buf.push_str(s1);
        code_buf.push(' ');
        code_buf.push_str(s2);

        let key_opt = TwoSylKey::from_parts(s1, s2, t1, t2);
        let recovered: Vec<(String, u64)> = if let Some(cached) =
            key_opt.and_then(|k| cache.recover_2char_cache.get(&k))
        {
            if cached.is_empty() {
                continue;
            }
            cached.clone()
        } else {
            let exact_r = cache.cached_exact_phrase_range(bundle, &code_buf);
            let list = if !exact_r.is_empty() && bundle.read_phrase(exact_r.start).weight >= 2_000 {
                Vec::new()
            } else {
                let mut c1_list: Vec<(&str, u32)> = Vec::with_capacity(32);
                for pi in cache.cached_exact_phrase_range(bundle, s1) {
                    let p = bundle.read_phrase(pi);
                    if !p.is_pure_cjk() || (t1 != 0 && p.tone_at(0) != t1) {
                        continue;
                    }
                    let txt = bundle.phrase_text(&p);
                    if txt.chars().count() == 1 {
                        c1_list.push((txt, p.weight));
                        if c1_list.len() >= 32 {
                            break;
                        }
                    }
                }
                if c1_list.is_empty() {
                    Vec::new()
                } else {
                    let mut c2_map: FxHashMap<&str, u32> =
                        FxHashMap::with_capacity_and_hasher(32, BuildHasherDefault::default());
                    for pi in cache.cached_exact_phrase_range(bundle, s2) {
                        let p = bundle.read_phrase(pi);
                        if !p.is_pure_cjk() || (t2 != 0 && p.tone_at(0) != t2) {
                            continue;
                        }
                        let txt = bundle.phrase_text(&p);
                        if txt.chars().count() == 1 {
                            c2_map.entry(txt).or_insert(p.weight);
                            if c2_map.len() >= 32 {
                                break;
                            }
                        }
                    }
                    if c2_map.is_empty() {
                        Vec::new()
                    } else {
                        let mut acc: Vec<(String, u64)> = Vec::new();
                        let mut local_seen: FxHashSet<String> = FxHashSet::default();
                        let mut push_pair = |c1: &str, w1: u32, tail: &str, pred_bonus: u64| {
                            if is_mandarin_pred(tail) || tail.chars().count() != 1 {
                                return;
                            }
                            let Some(&w2) = c2_map.get(tail) else {
                                return;
                            };
                            word_buf.clear();
                            word_buf.push_str(c1);
                            word_buf.push_str(tail);
                            if local_seen.contains(word_buf.as_str()) {
                                return;
                            }
                            let word = word_buf.clone();
                            local_seen.insert(word.clone());
                            acc.push((word, (w1.min(w2) as u64) + pred_bonus));
                        };
                        for &(c1, w1) in &c1_list {
                            for (rank, tail) in bundle.hk_predict_iter(c1).take(8).enumerate() {
                                push_pair(c1, w1, tail, 24_000u64.saturating_sub(rank as u64 * 2_000));
                            }
                            for (rank, tail) in bundle.bigram_predict_iter(c1).take(4).enumerate() {
                                push_pair(c1, w1, tail, 16_000u64.saturating_sub(rank as u64 * 3_000));
                            }
                        }
                        acc
                    }
                }
            };
            if let Some(k) = key_opt {
                if cache.recover_2char_cache.len() >= MAX_RECOVER_2CHAR_CACHE {
                    cache.recover_2char_cache.clear();
                }
                cache.recover_2char_cache.insert(k, list.clone());
            }
            if list.is_empty() {
                continue;
            }
            list
        };

        let code_arc: Arc<str> = Arc::from(code_buf.as_str());
        let pre_arc: Arc<str> = Arc::from(path.preedit());
        for (word, base_score) in recovered {
            if seen_exact.contains(word.as_str()) {
                continue;
            }
            let uboost = if userdb_has_entries {
                userdb.boost(&code_buf, &word, now_epoch)
            } else {
                0
            };
            let cbonus = if has_prev_cjk {
                context_score_bonus(bundle, userdb, prev_commit, &word, now_epoch)
            } else {
                0
            };
            let mut score = base_score + uboost + cbonus;
            if is_fuzzy_ee_multi && score > 50 {
                score = score.saturating_sub(50);
            }
            seen_exact.insert(Cow::Owned(word.clone()));
            out.push(FastCantMatch {
                text: Cow::Owned(word),
                code: Arc::clone(&code_arc),
                preedit: Arc::clone(&pre_arc),
                kind: CantMatchKind::Phrase,
                score,
                is_fuzzy_ee_multi,
                is_high_confidence_sent: false,
                is_strong_phrase: true,
                matched_len: raw_len,
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Lightweight non-clobbering fallback lookup (for code-switch tails & typo recovery)
// ---------------------------------------------------------------------------

struct FallbackHit {
    text: String,
    code: String,
    preedit: String,
    score: u64,
    is_fuzzy_ee_multi: bool,
    is_strong: bool,
}

struct FallbackScratch {
    edges: Vec<Vec<CachedEdge>>,
    rev_edges: Vec<Vec<CachedEdge>>,
    nodes: Vec<BeamNode>,
    beam_dp: Vec<Vec<BeamEntry>>,
    code_buf: String,
    pre_buf: String,
}

impl FallbackScratch {
    fn new() -> Self {
        Self {
            edges: Vec::new(),
            rev_edges: Vec::new(),
            nodes: Vec::new(),
            beam_dp: Vec::new(),
            code_buf: String::with_capacity(32),
            pre_buf: String::with_capacity(32),
        }
    }

    fn clear(&mut self) {
        self.edges.clear();
        self.rev_edges.clear();
        self.nodes.clear();
        self.beam_dp.clear();
    }
}

fn lookup_clean_cjk_for_fallback(
    bundle: &CompiledBundle,
    cache: &mut SegmenterCache,
    cand: &str,
    allow_single_char: bool,
    scratch: &mut FallbackScratch,
) -> Option<FallbackHit> {
    if cand.is_empty() || !cand.is_ascii() || cand.len() > u16::MAX as usize {
        return None;
    }
    scratch.clear();
    extend_edges(bundle, cand, 0, &mut scratch.edges, &mut scratch.rev_edges);
    extend_beam(
        bundle,
        cand,
        0,
        &scratch.rev_edges,
        &mut scratch.nodes,
        &mut scratch.beam_dp,
    );
    let bucket = &scratch.beam_dp[cand.len()];
    if bucket.is_empty() {
        return None;
    }
    let mut best: Option<FallbackHit> = None;
    let max_paths = bucket.len().min(12);
    for &entry in &bucket[..max_paths] {
        let path = materialize_beam_path(bundle, cand, &scratch.nodes, entry);
        if path.bad_fuzzy_count > 0 {
            continue;
        }
        if !allow_single_char && path.canon.len() == 1 && path.fuzzy_ee_count > 0 {
            continue;
        }
        let n_syl = path.canon.len();
        if (2..=5).contains(&n_syl) {
            if let Some(words) = hk_priority_phrase(&path.canon) {
                path.write_code(&mut scratch.code_buf);
                path.write_preedit(&mut scratch.pre_buf);
                let score = 500_000u64 + (n_syl as u64) * 25_000;
                if best.as_ref().is_none_or(|b| score > b.score) {
                    best = Some(FallbackHit {
                        text: words[0].to_string(),
                        code: scratch.code_buf.clone(),
                        preedit: scratch.pre_buf.clone(),
                        score,
                        is_fuzzy_ee_multi: path.fuzzy_ee_count > 0,
                        is_strong: true,
                    });
                }
                continue;
            }
        }
        if n_syl == 1 && !allow_single_char {
            continue;
        }
        path.write_code(&mut scratch.code_buf);
        let range = cache.cached_exact_phrase_range(bundle, &scratch.code_buf);
        if range.is_empty() {
            continue;
        }
        for pi in range.take(8) {
            let p = bundle.read_phrase(pi);
            if !p.is_pure_cjk() || tone_match_bonus_compact(&path.tones, &p).is_none() {
                continue;
            }
            let txt = bundle.phrase_text(&p);
            if n_syl == 1 && hk_demoted_wrong_reading(&scratch.code_buf, txt) {
                continue;
            }
            let min_wt = if n_syl == 1 { 50_000 } else { 3_500 };
            if (p.weight as u64) < min_wt {
                continue;
            }
            let mut score = p.weight as u64;
            if n_syl == 1 {
                if let Some(rank) = hk_char_priority_rank(&scratch.code_buf, txt) {
                    score = score.max(300_000u64.saturating_sub(rank as u64 * 25_000));
                }
            }
            if best.as_ref().is_none_or(|b| score > b.score) {
                path.write_preedit(&mut scratch.pre_buf);
                best = Some(FallbackHit {
                    text: txt.to_string(),
                    code: scratch.code_buf.clone(),
                    preedit: scratch.pre_buf.clone(),
                    score,
                    is_fuzzy_ee_multi: n_syl >= 2 && path.fuzzy_ee_count > 0,
                    is_strong: true,
                });
            }
            break;
        }
    }
    best
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

pub fn lookup_cantonese(
    bundle: &CompiledBundle,
    userdb: &UserDb,
    raw_input: &str,
    prev_commit: Option<&str>,
    now_epoch: i64,
) -> Vec<CantMatch> {
    let mut cache = SegmenterCache::new();
    lookup_cantonese_cached(bundle, userdb, raw_input, prev_commit, now_epoch, &mut cache)
        .into_iter()
        .map(|m| CantMatch {
            text: m.text.into_owned(),
            code: m.code.to_string(),
            preedit: m.preedit.to_string(),
            kind: m.kind,
            score: m.score,
            is_fuzzy_ee_multi: m.is_fuzzy_ee_multi,
            is_high_confidence_sent: m.is_high_confidence_sent,
            is_strong_phrase: m.is_strong_phrase,
            matched_len: m.matched_len,
        })
        .collect()
}

pub(crate) fn lookup_cantonese_cached<'a>(
    bundle: &'a CompiledBundle,
    userdb: &UserDb,
    raw_input: &str,
    prev_commit: Option<&str>,
    now_epoch: i64,
    cache: &mut SegmenterCache,
) -> Vec<FastCantMatch<'a>> {
    let has_upper = raw_input.bytes().any(|b| b.is_ascii_uppercase());
    let lower_owned: String;
    let lower: &str = if has_upper {
        lower_owned = raw_input.to_lowercase();
        lower_owned.as_str()
    } else {
        raw_input
    };
    let lead_quotes = lower.len() - lower.trim_start_matches('\'').len();
    let trimmed = lower.trim_matches('\'');
    if trimmed.is_empty() {
        return vec![];
    }

    // Wait: `seen_exact` holds `bundle`-borrowed `&'a str` or `Cow::Owned`.
    // In `collect_iter` (4b), `canon` and `text` both come from `bundle` (`&'a str`).
    // In `BeamPath` (`'s`), `canon` comes from `bundle`, only `surfaces` comes from `trimmed`.
    let paths = if trimmed.contains('\'') {
        build_explicit_paths(bundle, trimmed)
    } else {
        run_cached_beam_and_viterbi(bundle, userdb, trimmed, now_epoch, cache)
    };

    let mut out: Vec<FastCantMatch<'a>> = Vec::with_capacity(48);
    let mut seen_exact: FxHashSet<Cow<'a, str>> =
        FxHashSet::with_capacity_and_hasher(64, BuildHasherDefault::default());
    let input_len = trimmed.len();
    let raw_len = raw_input.len();
    let has_full_paths = !paths.full.is_empty();
    let has_single_exact_canon = paths.full.iter().any(|p| {
        p.canon.len() == 1 && p.fuzzy_ee_count == 0 && p.bad_fuzzy_count == 0
    });
    let has_clean_full = paths.full.iter().any(|p| p.bad_fuzzy_count == 0);
    let has_no_ng_drop_full = paths
        .full
        .iter()
        .any(|p| p.bad_fuzzy_count == 0 && p.ng_drop_count == 0);
    let mut code_buf = String::with_capacity(32);
    let mut pre_buf = String::with_capacity(32);
    let userdb_has_entries = userdb.stats().0 > 0;
    let has_prev_cjk = prev_commit.is_some_and(|p| !p.is_empty() && has_cjk(p));

    // 1. Exact full-span phrases & single characters
    for path in &paths.full {
        path.write_code(&mut code_buf);
        path.write_preedit(&mut pre_buf);
        let is_fuzzy_ee_multi = path.canon.len() >= 2 && path.fuzzy_ee_count > 0;
        let is_single_char = path.canon.len() == 1;
        let is_spurious_split = has_single_exact_canon && path.canon.len() > 1;
        let is_bad_fuzzy_path = path.bad_fuzzy_count > 0;
        let range = cache.cached_exact_phrase_range(bundle, &code_buf);
        if range.is_empty() {
            continue;
        }
        let code_arc: Arc<str> = Arc::from(code_buf.as_str());
        let pre_arc: Arc<str> = Arc::from(pre_buf.as_str());
        let max_group_wt = bundle.read_phrase(range.start).weight as u64;
        let prio_chars = if is_single_char && !is_bad_fuzzy_path {
            hk_priority_chars(&code_buf)
        } else {
            None
        };
        for pi in range {
            let entry = bundle.read_phrase(pi);
            let Some(tbonus) = tone_match_bonus_compact(&path.tones, &entry) else {
                continue;
            };
            let text = bundle.phrase_text(&entry);
            if seen_exact.contains(text) {
                continue;
            }
            let (uboost, cbonus) = if userdb_has_entries || has_prev_cjk {
                let norm_text = normalize_colloquial_hk(text);
                let ub = if userdb_has_entries {
                    userdb
                        .boost(&code_buf, text, now_epoch)
                        .max(if norm_text.as_ref() != text {
                            userdb.boost(&code_buf, norm_text.as_ref(), now_epoch)
                        } else {
                            0
                        })
                } else {
                    0
                };
                let cb = if has_prev_cjk {
                    context_score_bonus(bundle, userdb, prev_commit, text, now_epoch).max(
                        if norm_text.as_ref() != text {
                            context_score_bonus(
                                bundle,
                                userdb,
                                prev_commit,
                                norm_text.as_ref(),
                                now_epoch,
                            )
                        } else {
                            0
                        },
                    )
                } else {
                    0
                };
                (ub, cb)
            } else {
                (0, 0)
            };
            let mut score = (entry.weight as u64) + uboost + tbonus + cbonus;
            if path.fuzzy_ee_count > 0 && score > 50 {
                score = score.saturating_sub(50);
            }
            let is_strong_phrase = if is_single_char {
                if score < 10 {
                    score = 10;
                }
                if hk_demoted_wrong_reading(&code_buf, text) {
                    score /= 100;
                } else if let Some(prio_list) = prio_chars {
                    if let Some(rank) = prio_list.iter().position(|&c| c == text) {
                        let prio =
                            max_group_wt + ((16usize.saturating_sub(rank)) as u64) * 60_000;
                        score = prio + uboost + tbonus + cbonus;
                    }
                }
                true
            } else {
                if has_no_ng_drop_full && path.ng_drop_count > 0 && path.canon[0] != "ngo" {
                    score /= 4;
                }
                if path.canon.len() == 2
                    && entry.weight < 3_500
                    && !is_fuzzy_ee_multi
                    && !is_bad_fuzzy_path
                    && path.ng_drop_count == 0
                {
                    let comp =
                        compositional_2char_prior(bundle, path.canon[0], path.canon[1], text);
                    if comp > 0 {
                        score = score.max(comp + uboost + tbonus + cbonus);
                    }
                }
                entry.weight >= 3_500 || uboost > 0 || tbonus > 0
            };
            let kind = if is_spurious_split || (has_clean_full && is_bad_fuzzy_path) {
                score /= 20;
                CantMatchKind::Completion
            } else {
                if is_bad_fuzzy_path {
                    score /= 20;
                }
                CantMatchKind::Phrase
            };
            seen_exact.insert(Cow::Borrowed(text));
            out.push(FastCantMatch {
                text: Cow::Borrowed(text),
                code: Arc::clone(&code_arc),
                preedit: Arc::clone(&pre_arc),
                kind,
                score,
                is_fuzzy_ee_multi,
                is_high_confidence_sent: false,
                is_strong_phrase: is_strong_phrase && kind == CantMatchKind::Phrase,
                matched_len: raw_len,
            });
        }
    }

    // 1b. Bigram-guided 2-char phrase recovery (catches missing high-frequency pairs like `yaufaa` -> `優化`)
    if has_full_paths && !has_single_exact_canon && input_len >= 3 {
        recover_bigram_2char_phrases(
            bundle,
            userdb,
            cache,
            &paths.full,
            has_clean_full,
            has_no_ng_drop_full,
            prev_commit,
            now_epoch,
            raw_len,
            userdb_has_entries,
            has_prev_cjk,
            &mut seen_exact,
            &mut out,
        );

        // 1c. Curated HK everyday 2/3/4/5-syllable phrases, A-not-A grammar & particle combos
        for path in paths.full.iter().take(16) {
            let n_syl = path.canon.len();
            if !(2..=5).contains(&n_syl) || (has_clean_full && path.bad_fuzzy_count > 0) {
                continue;
            }
            if has_no_ng_drop_full && path.ng_drop_count > 0 && path.canon[0] != "ngo" {
                continue;
            }
            if let Some(words) = hk_priority_phrase(&path.canon) {
                path.write_code(&mut code_buf);
                path.write_preedit(&mut pre_buf);
                let code_arc: Arc<str> = Arc::from(code_buf.as_str());
                let pre_arc: Arc<str> = Arc::from(pre_buf.as_str());
                for (rank, &word) in words.iter().enumerate() {
                    let uboost = if userdb_has_entries {
                        userdb.boost(&code_buf, word, now_epoch)
                    } else {
                        0
                    };
                    let cbonus = if has_prev_cjk {
                        context_score_bonus(bundle, userdb, prev_commit, word, now_epoch)
                    } else {
                        0
                    };
                    let target_score = 500_000u64
                        .saturating_add((n_syl as u64) * 25_000)
                        .saturating_sub(rank as u64 * 10_000)
                        + uboost
                        + cbonus;
                    if seen_exact.contains(word) {
                        if let Some(existing) = out.iter_mut().find(|m| m.text.as_ref() == word) {
                            existing.score = existing.score.max(target_score);
                            existing.is_strong_phrase = true;
                            existing.kind = CantMatchKind::Phrase;
                        }
                        continue;
                    }
                    seen_exact.insert(Cow::Borrowed(word));
                    out.push(FastCantMatch {
                        text: Cow::Borrowed(word),
                        code: Arc::clone(&code_arc),
                        preedit: Arc::clone(&pre_arc),
                        kind: CantMatchKind::Phrase,
                        score: target_score,
                        is_fuzzy_ee_multi: path.fuzzy_ee_count > 0,
                        is_high_confidence_sent: false,
                        is_strong_phrase: true,
                        matched_len: raw_len,
                    });
                }
            }
        }
    }

    // 2. Upgraded 1–4 syllable bigram-weighted Viterbi sentence builder
    if has_full_paths && !has_single_exact_canon && input_len >= 2 {
        if let Some(sent) = paths.sent {
            if sent.text.chars().count() >= 2 && !seen_exact.contains(sent.text.as_str()) {
                let uboost = if userdb_has_entries {
                    let norm_sent = normalize_colloquial_hk(&sent.text);
                    userdb
                        .boost(&sent.code, &sent.text, now_epoch)
                        .max(if norm_sent.as_ref() != sent.text.as_str() {
                            userdb.boost(&sent.code, norm_sent.as_ref(), now_epoch)
                        } else {
                            0
                        })
                } else {
                    0
                };
                let mut sent_score = sent.score;
                if sent.text.chars().count() == 2
                    && !sent.is_fuzzy_ee_multi
                    && !sent.is_bad_fuzzy
                    && !sent.ng_drop
                {
                    let mut syls = sent.code.split_whitespace();
                    if let (Some(s1), Some(s2), None) = (syls.next(), syls.next(), syls.next()) {
                        let comp = compositional_2char_prior(bundle, s1, s2, &sent.text);
                        if comp > 0 {
                            sent_score = comp;
                        }
                    }
                }
                let kind = if uboost > 0 {
                    CantMatchKind::Phrase
                } else {
                    CantMatchKind::Sentence
                };
                out.push(FastCantMatch {
                    text: Cow::Owned(sent.text),
                    code: Arc::from(sent.code),
                    preedit: Arc::from(sent.preedit),
                    kind,
                    score: sent_score + uboost,
                    is_fuzzy_ee_multi: sent.is_fuzzy_ee_multi,
                    is_high_confidence_sent: sent.is_high_confidence,
                    is_strong_phrase: uboost > 0,
                    matched_len: raw_len,
                });
            }
        }
    }

    // 3. Phrase prefix completions extending exact full-span canonical sequences
    let mut comp_seen: FxHashSet<&'a str> = FxHashSet::default();
    for path in paths.full.iter().take(3) {
        if path.bad_fuzzy_count > 0 || (has_single_exact_canon && path.canon.len() > 1) {
            continue;
        }
        if path.canon.len() >= 2 || input_len >= 4 {
            path.write_code(&mut code_buf);
            path.write_preedit(&mut pre_buf);
            let pre_arc: Arc<str> = Arc::from(pre_buf.as_str());
            let is_fuzzy_ee_multi = path.fuzzy_ee_count > 0;
            for (gi, pi) in cache.cached_prefix_phrases(bundle, &code_buf, 4) {
                let entry_code = bundle.group_code_str(gi as usize);
                let entry = bundle.read_phrase(pi as usize);
                let text = bundle.phrase_text(&entry);
                if !seen_exact.contains(text) && comp_seen.insert(text) {
                    let uboost = if userdb_has_entries {
                        let norm_text = normalize_colloquial_hk(text);
                        userdb
                            .boost(entry_code, text, now_epoch)
                            .max(if norm_text.as_ref() != text {
                                userdb.boost(entry_code, norm_text.as_ref(), now_epoch)
                            } else {
                                0
                            })
                    } else {
                        0
                    };
                    out.push(FastCantMatch {
                        text: Cow::Borrowed(text),
                        code: Arc::from(entry_code),
                        preedit: Arc::clone(&pre_arc),
                        kind: CantMatchKind::Completion,
                        score: (entry.weight as u64) + uboost,
                        is_fuzzy_ee_multi,
                        is_high_confidence_sent: false,
                        is_strong_phrase: false,
                        matched_len: raw_len,
                    });
                }
            }
        }
    }

    // 4. 2–5 char HK initials / abbreviations (`mgs`, `mhys`, `mmt`, `yg`, `mh`, `ms`, `mz`, `mm`, `dg`, `gmy`, `hh`, `ss`, ...)
    let mut has_hk_abbrev = false;
    if (2..=5).contains(&input_len) && trimmed.bytes().all(|b| b.is_ascii_lowercase()) {
        let ab_range = if input_len == 2 || input_len == 3 {
            bundle.abbrev_range(trimmed)
        } else {
            0..0
        };
        let mut max_ab_wt = 500_000u64;
        for ai in ab_range.clone() {
            max_ab_wt = max_ab_wt.max(bundle.read_abbrev(ai).weight as u64);
        }
        if !has_single_exact_canon {
            if let Some(prio_abbrs) = hk_priority_abbrev(trimmed) {
                has_hk_abbrev = true;
                pre_buf.clear();
                for (i, ch) in trimmed.chars().enumerate() {
                    if i > 0 {
                        pre_buf.push(' ');
                    }
                    pre_buf.push(ch);
                }
                let code_arc: Arc<str> = Arc::from(trimmed);
                let pre_arc: Arc<str> = Arc::from(pre_buf.as_str());
                for (rank, &text) in prio_abbrs.iter().enumerate() {
                    let uboost = if userdb_has_entries {
                        userdb.boost(trimmed, text, now_epoch)
                    } else {
                        0
                    };
                    let cbonus = if has_prev_cjk {
                        context_score_bonus(bundle, userdb, prev_commit, text, now_epoch)
                    } else {
                        0
                    };
                    let score = max_ab_wt
                        .saturating_add(100_000)
                        .saturating_sub(rank as u64 * 10_000)
                        + uboost
                        + cbonus;
                    if seen_exact.insert(Cow::Borrowed(text)) {
                        out.push(FastCantMatch {
                            text: Cow::Borrowed(text),
                            code: Arc::clone(&code_arc),
                            preedit: Arc::clone(&pre_arc),
                            kind: CantMatchKind::Abbrev,
                            score,
                            is_fuzzy_ee_multi: false,
                            is_high_confidence_sent: false,
                            is_strong_phrase: true,
                            matched_len: raw_len,
                        });
                    }
                }
            }
        }
        if !ab_range.is_empty() {
            pre_buf.clear();
            for (i, ch) in trimmed.chars().enumerate() {
                if i > 0 {
                    pre_buf.push(' ');
                }
                pre_buf.push(ch);
            }
            let code_arc: Arc<str> = Arc::from(trimmed);
            let pre_arc: Arc<str> = Arc::from(pre_buf.as_str());
            for ai in ab_range {
                let entry = bundle.read_abbrev(ai);
                let text = bundle.abbrev_text(&entry);
                if seen_exact.insert(Cow::Borrowed(text)) {
                    let uboost = if userdb_has_entries {
                        userdb.boost(trimmed, text, now_epoch)
                    } else {
                        0
                    };
                    let cbonus = if has_prev_cjk {
                        context_score_bonus(bundle, userdb, prev_commit, text, now_epoch)
                    } else {
                        0
                    };
                    out.push(FastCantMatch {
                        text: Cow::Borrowed(text),
                        code: Arc::clone(&code_arc),
                        preedit: Arc::clone(&pre_arc),
                        kind: CantMatchKind::Abbrev,
                        score: (entry.weight as u64) + uboost + cbonus,
                        is_fuzzy_ee_multi: false,
                        is_high_confidence_sent: false,
                        is_strong_phrase: true,
                        matched_len: raw_len,
                    });
                }
            }
        }
    }

    // 4c. Seamless HK English+Cantonese code-switching (`checkhaa -> check 吓`, `sendbeinei -> send 畀你`, `oklaa -> OK 啦`, ...)
    // Trigger ONLY when input has no clean strong Cantonese phrase, no high-confidence sentence, and no HK abbrev.
    let has_clean_exact_phrase = out.iter().any(|m| {
        m.kind == CantMatchKind::Phrase && m.is_strong_phrase && m.score >= 3_500
    });
    let has_high_conf_sent = out
        .iter()
        .any(|m| m.kind == CantMatchKind::Sentence && m.is_high_confidence_sent);
    let mut has_code_switch = false;
    if !trimmed.contains('\'')
        && input_len >= 3
        && !has_clean_exact_phrase
        && !has_high_conf_sent
        && !has_hk_abbrev
        && trimmed.bytes().all(|b| b.is_ascii_lowercase())
    {
        if let Some((en_display, prefix_len)) = crate::english::match_hk_codeswitch_prefix(trimmed)
        {
            let tail = &trimmed[prefix_len..];
            if !tail.is_empty() {
                let tail_match = hk_codeswitch_tail_override(tail)
                    .map(|cant| (cant.to_string(), tail.to_string(), tail.to_string()))
                    .or_else(|| {
                        let mut scratch = FallbackScratch::new();
                        lookup_clean_cjk_for_fallback(bundle, cache, tail, true, &mut scratch)
                            .map(|h| (h.text, h.code, h.preedit))
                    });
                if let Some((cant_text, cant_code, cant_preedit)) = tail_match {
                    has_code_switch = true;
                    let combined = format!("{en_display} {cant_text}");
                    if seen_exact.insert(Cow::Owned(combined.clone())) {
                        let code_str = format!("{} {}", &trimmed[..prefix_len], cant_code);
                        let pre_str = format!("{en_display} {cant_preedit}");
                        let uboost = if userdb_has_entries {
                            userdb.boost(&code_str, &combined, now_epoch)
                        } else {
                            0
                        };
                        out.push(FastCantMatch {
                            text: Cow::Owned(combined),
                            code: Arc::from(code_str),
                            preedit: Arc::from(pre_str),
                            kind: CantMatchKind::Phrase,
                            score: 520_000 + uboost,
                            is_fuzzy_ee_multi: false,
                            is_high_confidence_sent: false,
                            is_strong_phrase: true,
                            matched_len: raw_len,
                        });
                    }
                }
            }
        }
    }

    // 4d. Zero-pollution Cantonese typo / adjacent-transposition recovery fallback
    // Trigger ONLY when exact/fuzzy parse fails or fragments (`ngoseugn`, `mogi`, `heiu`, `sikfana`, `gmanei`, `seugnheui`, `haibni`, `yaumuo`).
    // Capped to `4..=12` bytes with reused scratch buffers so long mid-word incremental typing stays sub-millisecond.
    if !trimmed.contains('\'')
        && (4..=12).contains(&input_len)
        && !has_clean_exact_phrase
        && !has_high_conf_sent
        && !has_hk_abbrev
        && !has_code_switch
        && trimmed.bytes().all(|b| b.is_ascii_lowercase())
        && bundle.exact_english_range(trimmed).is_empty()
        && crate::english::hk_english_exact_display(trimmed).is_none()
    {
        let allow_single_char = !has_full_paths;
        let fixes = crate::algebra::generate_typo_fixes(trimmed, 8);
        let mut scratch = FallbackScratch::new();
        for (idx, fixed) in fixes.into_iter().enumerate() {
            if fixed == trimmed {
                continue;
            }
            // If the input already parses cleanly into full Cantonese syllables, only allow
            // same-length transpositions (`mogi -> mgoi`, `sikfana -> sikfaan`), never
            // truncating a valid trailing syllable (`ngogam -> ngoga`, `daka -> dak`, `ngom -> ngo`).
            if has_full_paths && fixed.len() != trimmed.len() {
                continue;
            }
            if let Some(hit) =
                lookup_clean_cjk_for_fallback(bundle, cache, &fixed, allow_single_char, &mut scratch)
            {
                if !hit.is_strong {
                    continue;
                }
                if seen_exact.insert(Cow::Owned(hit.text.clone())) {
                    // Penalized relative to genuine exact phrases, but above junk low-weight splits.
                    let typo_score = (hit.score / 2)
                        .clamp(12_000, 260_000)
                        .saturating_sub((idx as u64) * 5_000);
                    out.push(FastCantMatch {
                        text: Cow::Owned(hit.text),
                        code: Arc::from(hit.code),
                        preedit: Arc::from(hit.preedit),
                        kind: CantMatchKind::Phrase,
                        score: typo_score,
                        is_fuzzy_ee_multi: hit.is_fuzzy_ee_multi,
                        is_high_confidence_sent: false,
                        is_strong_phrase: true,
                        matched_len: raw_len,
                    });
                    break;
                }
            }
        }
    }

    // 4b. Single-letter initial fallback (`k`, `g`, `h`, `c`, `t`, `l`, `y`, ...)
    if input_len == 1 && out.len() < 8 && trimmed.as_bytes()[0].is_ascii_lowercase() {
        let init = trimmed.as_bytes()[0];
        let pre_arc: Arc<str> = Arc::from(trimmed);
        if !userdb_has_entries && !has_prev_cjk {
            let slot = (init - b'a') as usize;
            let cached_list = cache.single_init_cache[slot].get_or_insert_with(|| {
                let mut res: Vec<(String, u32, u32)> = Vec::with_capacity(16);
                let mut local_seen: FxHashSet<&str> = FxHashSet::default();
                fn collect_single_init_pure<'b>(
                    bundle: &'b CompiledBundle,
                    syls: impl Iterator<Item = &'b str>,
                    res: &mut Vec<(String, u32, u32)>,
                    local_seen: &mut FxHashSet<&'b str>,
                ) {
                    let mut cands: Vec<(&'b str, &'b str, u32, u32)> = Vec::with_capacity(64);
                    for canon in syls {
                        for pi in bundle.exact_phrase_range(canon).take(4) {
                            let entry = bundle.read_phrase(pi);
                            if !entry.is_pure_cjk() {
                                continue;
                            }
                            let text = bundle.phrase_text(&entry);
                            if text.chars().count() != 1 || local_seen.contains(text) {
                                continue;
                            }
                            cands.push((canon, text, pi as u32, entry.weight));
                        }
                    }
                    cands.sort_unstable_by_key(|a| std::cmp::Reverse(a.3));
                    for (canon, text, pi, wt) in cands {
                        if local_seen.insert(text) {
                            res.push((canon.to_string(), pi, wt));
                            if res.len() >= 16 {
                                break;
                            }
                        }
                    }
                }
                collect_single_init_pure(bundle, bundle.init_canonical(init), &mut res, &mut local_seen);
                if res.len() < 8 {
                    collect_single_init_pure(bundle, bundle.init_derived(init), &mut res, &mut local_seen);
                }
                res
            });
            for (canon, pi, wt) in cached_list.iter() {
                let entry = bundle.read_phrase(*pi as usize);
                let text = bundle.phrase_text(&entry);
                if seen_exact.insert(Cow::Borrowed(text)) {
                    out.push(FastCantMatch {
                        text: Cow::Borrowed(text),
                        code: Arc::from(canon.as_str()),
                        preedit: Arc::clone(&pre_arc),
                        kind: CantMatchKind::Abbrev,
                        score: *wt as u64,
                        is_fuzzy_ee_multi: false,
                        is_high_confidence_sent: false,
                        is_strong_phrase: true,
                        matched_len: raw_len,
                    });
                    if out.len() >= 16 {
                        break;
                    }
                }
            }
        } else {
            let collect_iter = |syls: &mut dyn Iterator<Item = &'a str>,
                                out: &mut Vec<FastCantMatch<'a>>,
                                seen: &mut FxHashSet<Cow<'a, str>>| {
                let mut cands: Vec<(&'a str, &'a str, u64)> = Vec::with_capacity(32);
                for canon in syls {
                    for pi in bundle.exact_phrase_range(canon).take(4) {
                        let entry = bundle.read_phrase(pi);
                        if !entry.is_pure_cjk() {
                            continue;
                        }
                        let text = bundle.phrase_text(&entry);
                        if text.chars().count() != 1 || seen.contains(text) {
                            continue;
                        }
                        let uboost = userdb
                            .boost(canon, text, now_epoch)
                            .max(userdb.boost(trimmed, text, now_epoch));
                        let cbonus =
                            context_score_bonus(bundle, userdb, prev_commit, text, now_epoch);
                        let score = (entry.weight as u64) + uboost + cbonus;
                        cands.push((canon, text, score));
                    }
                }
                cands.sort_unstable_by_key(|a| std::cmp::Reverse(a.2));
                for (canon, text, score) in cands {
                    if seen.insert(Cow::Borrowed(text)) {
                        out.push(FastCantMatch {
                            text: Cow::Borrowed(text),
                            code: Arc::from(canon),
                            preedit: Arc::clone(&pre_arc),
                            kind: CantMatchKind::Abbrev,
                            score,
                            is_fuzzy_ee_multi: false,
                            is_high_confidence_sent: false,
                            is_strong_phrase: true,
                            matched_len: raw_len,
                        });
                        if out.len() >= 16 {
                            break;
                        }
                    }
                }
            };

            let mut ci = bundle.init_canonical(init);
            collect_iter(&mut ci, &mut out, &mut seen_exact);
            if out.len() < 8 {
                let mut di = bundle.init_derived(init);
                collect_iter(&mut di, &mut out, &mut seen_exact);
            }
        }
    }

    // 5. Multi-prefix partial matches (`0..k`, descending by syllable boundary so `咁你` precedes `咁`)
    let mut local_scores: Vec<(usize, u64)> = Vec::with_capacity(32);
    for &(k, ref ppaths) in &paths.partial_prefixes {
        let tail = &trimmed[k..];
        let has_k_single_exact = ppaths.iter().any(|p| {
            p.canon.len() == 1 && p.fuzzy_ee_count == 0 && p.bad_fuzzy_count == 0
        });
        let per_k_cap = if has_k_single_exact { 12 } else { 4 };
        let mut pcount = 0;
        for path in ppaths.iter().take(4) {
            if path.bad_fuzzy_count > 0 || (has_k_single_exact && path.canon.len() > 1) {
                continue;
            }
            path.write_code(&mut code_buf);
            path.write_preedit(&mut pre_buf);
            if !tail.is_empty() {
                pre_buf.push(' ');
                pre_buf.push_str(tail);
            }
            if (2..=5).contains(&path.canon.len()) {
                if let Some(prio_words) = hk_priority_phrase(&path.canon) {
                    let code_arc: Arc<str> = Arc::from(code_buf.as_str());
                    let pre_arc: Arc<str> = Arc::from(pre_buf.as_str());
                    for (rank, &word) in prio_words.iter().enumerate() {
                        if seen_exact.insert(Cow::Borrowed(word)) {
                            let uboost = if userdb_has_entries {
                                userdb.boost(&code_buf, word, now_epoch)
                            } else {
                                0
                            };
                            let cbonus = if has_prev_cjk {
                                context_score_bonus(bundle, userdb, prev_commit, word, now_epoch)
                            } else {
                                0
                            };
                            out.push(FastCantMatch {
                                text: Cow::Borrowed(word),
                                code: Arc::clone(&code_arc),
                                preedit: Arc::clone(&pre_arc),
                                kind: CantMatchKind::Partial,
                                score: 500_000u64.saturating_sub(rank as u64 * 10_000)
                                    + uboost
                                    + cbonus,
                                is_fuzzy_ee_multi: false,
                                is_high_confidence_sent: false,
                                is_strong_phrase: false,
                                matched_len: lead_quotes + k,
                            });
                            pcount += 1;
                            if pcount >= per_k_cap {
                                break;
                            }
                        }
                    }
                }
            }
            let range = cache.cached_exact_phrase_range(bundle, &code_buf);
            if range.is_empty() {
                continue;
            }
            let max_group_wt = bundle.read_phrase(range.start).weight as u64;
            let prio_chars = if has_k_single_exact {
                hk_priority_chars(&code_buf)
            } else {
                None
            };
            let need_prio_sort = prio_chars.is_some();
            let scan_limit = if need_prio_sort { 32 } else { per_k_cap };
            local_scores.clear();
            for pi in range.take(scan_limit) {
                let entry = bundle.read_phrase(pi);
                if tone_match_bonus_compact(&path.tones, &entry).is_none() {
                    continue;
                }
                let text = bundle.phrase_text(&entry);
                if seen_exact.contains(text) {
                    continue;
                }
                let (uboost, cbonus) = if userdb_has_entries || has_prev_cjk {
                    let norm_text = normalize_colloquial_hk(text);
                    let ub = if userdb_has_entries {
                        userdb
                            .boost(&code_buf, text, now_epoch)
                            .max(if norm_text.as_ref() != text {
                                userdb.boost(&code_buf, norm_text.as_ref(), now_epoch)
                            } else {
                                0
                            })
                    } else {
                        0
                    };
                    let cb = if has_prev_cjk {
                        context_score_bonus(bundle, userdb, prev_commit, text, now_epoch).max(
                            if norm_text.as_ref() != text {
                                context_score_bonus(
                                    bundle,
                                    userdb,
                                    prev_commit,
                                    norm_text.as_ref(),
                                    now_epoch,
                                )
                            } else {
                                0
                            },
                        )
                    } else {
                        0
                    };
                    (ub, cb)
                } else {
                    (0, 0)
                };
                let mut pscore = (entry.weight as u64) + uboost + cbonus;
                if has_k_single_exact && path.canon.len() == 1 {
                    if hk_demoted_wrong_reading(&code_buf, text) {
                        pscore /= 100;
                    } else if let Some(prio_list) = prio_chars {
                        if let Some(rank) = prio_list.iter().position(|&c| c == text) {
                            let prio =
                                max_group_wt + ((16usize.saturating_sub(rank)) as u64) * 60_000;
                            pscore = prio + uboost + cbonus;
                        }
                    }
                }
                local_scores.push((pi, pscore));
            }
            if local_scores.is_empty() {
                continue;
            }
            if need_prio_sort {
                local_scores.sort_by_key(|a| std::cmp::Reverse(a.1));
            }
            let code_arc: Arc<str> = Arc::from(code_buf.as_str());
            let pre_arc: Arc<str> = Arc::from(pre_buf.as_str());
            for &(pi, pscore) in &local_scores {
                let entry = bundle.read_phrase(pi);
                let text = bundle.phrase_text(&entry);
                if seen_exact.insert(Cow::Borrowed(text)) {
                    out.push(FastCantMatch {
                        text: Cow::Borrowed(text),
                        code: Arc::clone(&code_arc),
                        preedit: Arc::clone(&pre_arc),
                        kind: CantMatchKind::Partial,
                        score: pscore,
                        is_fuzzy_ee_multi: false,
                        is_high_confidence_sent: false,
                        is_strong_phrase: false,
                        matched_len: lead_quotes + k,
                    });
                    pcount += 1;
                    if pcount >= per_k_cap {
                        break;
                    }
                }
            }
            if pcount >= per_k_cap {
                break;
            }
        }
    }

    // Sort within each kind bucket stably (longer partial prefixes precede shorter ones)
    out.sort_by(|a, b| {
        kind_rank(a.kind)
            .cmp(&kind_rank(b.kind))
            .then_with(|| {
                if a.kind == CantMatchKind::Partial {
                    b.matched_len.cmp(&a.matched_len)
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| b.score.cmp(&a.score))
    });
    out
}
