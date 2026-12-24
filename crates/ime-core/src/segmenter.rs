//! Zero-allocation lattice segmenter, beam search, context-aware 1–4 syl bigram Viterbi builder,
//! single-letter initial lookup, and abbrev lookup.

use crate::dict::{has_cjk, normalize_colloquial_hk, CompactPhrase, CompiledBundle};
use crate::hk_priority::{
    hk_char_priority_bonus, hk_char_priority_rank, hk_demoted_wrong_reading, hk_priority_chars,
};
use crate::predict::{bigram_transition_bonus, is_mandarin_pred};
use crate::userdb::UserDb;
use std::collections::{HashMap, HashSet};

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

    fn preedit(&self) -> String {
        self.surfaces.join(" ")
    }

    #[inline]
    fn penalty(&self) -> (usize, usize, usize, usize, usize) {
        let used_fuzzy = if self.fuzzy_ee_count > 0 { 1 } else { 0 };
        (
            used_fuzzy,
            self.bad_fuzzy_count,
            self.ng_drop_count,
            self.canon.len(),
            self.fuzzy_ee_count,
        )
    }
}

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

fn is_hk_final_particle(ch: &str) -> bool {
    matches!(
        ch,
        "呀" | "啊"
            | "吖"
            | "啦"
            | "喇"
            | "嘞"
            | "囉"
            | "喎"
            | "㗎"
            | "啫"
            | "咩"
            | "咪"
            | "呢"
            | "嘛"
    )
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

pub fn lookup_cantonese(
    bundle: &CompiledBundle,
    userdb: &UserDb,
    raw_input: &str,
    prev_commit: Option<&str>,
    now_epoch: i64,
) -> Vec<CantMatch> {
    let lower = raw_input.to_lowercase();
    let lead_quotes = lower.len() - lower.trim_start_matches('\'').len();
    let trimmed = lower.trim_matches('\'');
    if trimmed.is_empty() {
        return vec![];
    }

    // Handle explicit apostrophe syllable boundaries (e.g. `m'hou` or `ji'gaa`)
    let paths = if trimmed.contains('\'') {
        build_explicit_paths(bundle, trimmed)
    } else {
        build_beam_paths(bundle, trimmed)
    };

    let mut out = Vec::new();
    let mut seen_exact: HashSet<String> = HashSet::new();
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

    // 1. Exact full-span phrases & single characters
    for path in &paths.full {
        path.write_code(&mut code_buf);
        let preedit = path.preedit();
        let is_fuzzy_ee_multi = path.canon.len() >= 2 && path.fuzzy_ee_count > 0;
        let is_single_char = path.canon.len() == 1;
        let is_spurious_split = has_single_exact_canon && path.canon.len() > 1;
        let is_bad_fuzzy_path = path.bad_fuzzy_count > 0;
        let range = bundle.exact_phrase_range(&code_buf);
        let max_group_wt = if !range.is_empty() {
            bundle.read_phrase(range.start).weight as u64
        } else {
            0
        };
        for pi in range {
            let entry = bundle.read_phrase(pi);
            let Some(tbonus) = tone_match_bonus_compact(&path.tones, &entry) else {
                continue;
            };
            let text = bundle.phrase_text(&entry);
            let norm_text = normalize_colloquial_hk(text);
            let uboost = userdb
                .boost(&code_buf, text, now_epoch)
                .max(if norm_text.as_ref() != text {
                    userdb.boost(&code_buf, norm_text.as_ref(), now_epoch)
                } else {
                    0
                });
            let cbonus = context_score_bonus(bundle, userdb, prev_commit, text, now_epoch)
                .max(if norm_text.as_ref() != text {
                    context_score_bonus(bundle, userdb, prev_commit, norm_text.as_ref(), now_epoch)
                } else {
                    0
                });
            let mut score = (entry.weight as u64) + uboost + tbonus + cbonus;
            if path.fuzzy_ee_count > 0 && score > 50 {
                score = score.saturating_sub(50);
            }
            let is_strong_phrase;
            if is_single_char {
                if score < 10 {
                    score = 10;
                }
                if hk_demoted_wrong_reading(&code_buf, text) {
                    score /= 100;
                } else if !is_bad_fuzzy_path {
                    let prio = hk_char_priority_bonus(&code_buf, text, max_group_wt);
                    if prio > 0 {
                        score = prio + uboost + tbonus + cbonus;
                    }
                }
                is_strong_phrase = true;
            } else {
                if has_no_ng_drop_full
                    && path.ng_drop_count > 0
                    && path.canon[0] != "ngo"
                {
                    score /= 4;
                }
                if path.canon.len() == 2
                    && entry.weight < 3_500
                    && !is_fuzzy_ee_multi
                    && !is_bad_fuzzy_path
                    && path.ng_drop_count == 0
                {
                    let comp = compositional_2char_prior(
                        bundle,
                        path.canon[0],
                        path.canon[1],
                        text,
                    );
                    if comp > 0 {
                        score = score.max(comp + uboost + tbonus + cbonus);
                    }
                }
                is_strong_phrase = entry.weight >= 3_500 || uboost > 0 || tbonus > 0;
            }
            let kind = if is_spurious_split || (has_clean_full && is_bad_fuzzy_path) {
                score /= 20;
                CantMatchKind::Completion
            } else {
                if is_bad_fuzzy_path {
                    score /= 20;
                }
                CantMatchKind::Phrase
            };
            if !seen_exact.contains(text) {
                let text_owned = text.to_string();
                seen_exact.insert(text_owned.clone());
                out.push(CantMatch {
                    text: text_owned,
                    code: code_buf.clone(),
                    preedit: preedit.clone(),
                    kind,
                    score,
                    is_fuzzy_ee_multi,
                    is_high_confidence_sent: false,
                    is_strong_phrase: is_strong_phrase && kind == CantMatchKind::Phrase,
                    matched_len: raw_len,
                });
            }
        }
    }

    // 1b. Bigram-guided 2-char phrase recovery (catches missing high-frequency pairs like `yaufaa` -> `優化`)
    if has_full_paths && !has_single_exact_canon && input_len >= 3 {
        recover_bigram_2char_phrases(
            bundle,
            userdb,
            &paths.full,
            has_clean_full,
            has_no_ng_drop_full,
            prev_commit,
            now_epoch,
            raw_len,
            &mut seen_exact,
            &mut out,
        );
    }

    // 2. Upgraded 1–4 syllable bigram-weighted Viterbi sentence builder
    if has_full_paths && !has_single_exact_canon && !trimmed.contains('\'') && input_len >= 2 {
        if let Some(sent) =
            build_viterbi_sentence(bundle, userdb, trimmed, &paths.edges, now_epoch)
        {
            if sent.text.chars().count() >= 2 && !seen_exact.contains(&sent.text) {
                let norm_sent = normalize_colloquial_hk(&sent.text);
                let uboost = userdb
                    .boost(&sent.code, &sent.text, now_epoch)
                    .max(if norm_sent.as_ref() != sent.text.as_str() {
                        userdb.boost(&sent.code, norm_sent.as_ref(), now_epoch)
                    } else {
                        0
                    });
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
                out.push(CantMatch {
                    text: sent.text,
                    code: sent.code,
                    preedit: sent.preedit,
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
    let mut comp_seen: HashSet<String> = HashSet::new();
    for path in paths.full.iter().take(3) {
        if path.bad_fuzzy_count > 0 || (has_single_exact_canon && path.canon.len() > 1) {
            continue;
        }
        if path.canon.len() >= 2 || input_len >= 4 {
            path.write_code(&mut code_buf);
            let preedit = path.preedit();
            let is_fuzzy_ee_multi = path.fuzzy_ee_count > 0;
            for (entry_code, entry) in bundle.prefix_phrases(&code_buf, 4) {
                let text = bundle.phrase_text(&entry);
                if !seen_exact.contains(text) && !comp_seen.contains(text) {
                    let text_owned = text.to_string();
                    comp_seen.insert(text_owned.clone());
                    let norm_text = normalize_colloquial_hk(text);
                    let uboost = userdb
                        .boost(entry_code, text, now_epoch)
                        .max(if norm_text.as_ref() != text {
                            userdb.boost(entry_code, norm_text.as_ref(), now_epoch)
                        } else {
                            0
                        });
                    out.push(CantMatch {
                        text: text_owned,
                        code: entry_code.to_string(),
                        preedit: preedit.clone(),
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

    // 4. 2–3 char initial abbreviations (`hh`, `ss`, `yl`, `mk`, `tst`...)
    if (input_len == 2 || input_len == 3) && trimmed.bytes().all(|b| b.is_ascii_lowercase()) {
        let ab_range = bundle.abbrev_range(trimmed);
        if !ab_range.is_empty() {
            let preedit = trimmed
                .chars()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            for ai in ab_range {
                let entry = bundle.read_abbrev(ai);
                let text = bundle.abbrev_text(&entry);
                if !seen_exact.contains(text) {
                    let text_owned = text.to_string();
                    seen_exact.insert(text_owned.clone());
                    let uboost = userdb.boost(trimmed, text, now_epoch);
                    let cbonus = context_score_bonus(bundle, userdb, prev_commit, text, now_epoch);
                    out.push(CantMatch {
                        text: text_owned,
                        code: trimmed.to_string(),
                        preedit: preedit.clone(),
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

    // 4b. Single-letter initial fallback (`k`, `g`, `h`, `c`, `t`, `l`, `y`, ...)
    // Uses zero-copy pre-indexed O(1) buckets directly inside the `mmap` dictionary.
    if input_len == 1 && out.len() < 8 && trimmed.as_bytes()[0].is_ascii_lowercase() {
        let init = trimmed.as_bytes()[0];
        let canon_refs: Vec<&str> = bundle.init_canonical(init).collect();
        let derived_refs: Vec<&str> = bundle.init_derived(init).collect();

        let collect_from = |syls: &[&str], out: &mut Vec<CantMatch>, seen: &mut HashSet<String>| {
            let mut cands: Vec<(&str, &str, u64)> = Vec::new();
            for &canon in syls {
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
                    let cbonus = context_score_bonus(bundle, userdb, prev_commit, text, now_epoch);
                    let score = (entry.weight as u64) + uboost + cbonus;
                    cands.push((canon, text, score));
                }
            }
            cands.sort_by(|a, b| b.2.cmp(&a.2));
            for (canon, text, score) in cands {
                if seen.contains(text) {
                    continue;
                }
                let text_owned = text.to_string();
                seen.insert(text_owned.clone());
                out.push(CantMatch {
                    text: text_owned,
                    code: canon.to_string(),
                    preedit: trimmed.to_string(),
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
        };

        if !canon_refs.is_empty() {
            collect_from(&canon_refs, &mut out, &mut seen_exact);
        }
        if out.len() < 8 && !derived_refs.is_empty() {
            collect_from(&derived_refs, &mut out, &mut seen_exact);
        }
    }

    // 5. Multi-prefix partial matches (`0..k`, descending by syllable boundary so `咁你` precedes `咁`)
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
            let preedit = if tail.is_empty() {
                path.preedit()
            } else {
                format!("{} {tail}", path.preedit())
            };
            let range = bundle.exact_phrase_range(&code_buf);
            let max_group_wt = if !range.is_empty() {
                bundle.read_phrase(range.start).weight as u64
            } else {
                0
            };
            let scan_limit = if has_k_single_exact && hk_priority_chars(&code_buf).is_some() {
                32
            } else {
                per_k_cap
            };
            let mut local_partials: Vec<CantMatch> = Vec::with_capacity(scan_limit);
            for pi in range.take(scan_limit) {
                let entry = bundle.read_phrase(pi);
                if tone_match_bonus_compact(&path.tones, &entry).is_none() {
                    continue;
                }
                let text = bundle.phrase_text(&entry);
                if !seen_exact.contains(text) {
                    let norm_text = normalize_colloquial_hk(text);
                    let uboost = userdb
                        .boost(&code_buf, text, now_epoch)
                        .max(if norm_text.as_ref() != text {
                            userdb.boost(&code_buf, norm_text.as_ref(), now_epoch)
                        } else {
                            0
                        });
                    let cbonus = context_score_bonus(bundle, userdb, prev_commit, text, now_epoch)
                        .max(if norm_text.as_ref() != text {
                            context_score_bonus(
                                bundle,
                                userdb,
                                prev_commit,
                                norm_text.as_ref(),
                                now_epoch,
                            )
                        } else {
                            0
                        });
                    let mut pscore = (entry.weight as u64) + uboost + cbonus;
                    if has_k_single_exact && path.canon.len() == 1 {
                        if hk_demoted_wrong_reading(&code_buf, text) {
                            pscore /= 100;
                        } else {
                            let prio = hk_char_priority_bonus(&code_buf, text, max_group_wt);
                            if prio > 0 {
                                pscore = prio + uboost + cbonus;
                            }
                        }
                    }
                    local_partials.push(CantMatch {
                        text: text.to_string(),
                        code: code_buf.clone(),
                        preedit: preedit.clone(),
                        kind: CantMatchKind::Partial,
                        score: pscore,
                        is_fuzzy_ee_multi: false,
                        is_high_confidence_sent: false,
                        is_strong_phrase: false,
                        matched_len: lead_quotes + k,
                    });
                }
            }
            if has_k_single_exact && hk_priority_chars(&code_buf).is_some() {
                local_partials.sort_by(|a, b| b.score.cmp(&a.score));
            }
            for pm in local_partials {
                if seen_exact.insert(pm.text.clone()) {
                    out.push(pm);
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

#[derive(Clone, Copy)]
struct LatticeEdge<'a> {
    end: usize,
    canon: &'a str,
    tone: u8,
    surface: &'a str,
    is_fuzzy_ee: bool,
    is_bad_fuzzy: bool,
    is_ng_drop: bool,
}

struct BeamResult<'a> {
    full: Vec<BeamPath<'a>>,
    partial_prefixes: Vec<(usize, Vec<BeamPath<'a>>)>,
    edges: Vec<Vec<LatticeEdge<'a>>>,
}

const MAX_SYL_LEN: usize = 8;
const BEAM_WIDTH: usize = 28;

fn eui_to_eoi_alias(slice: &str) -> Option<String> {
    let bytes = slice.as_bytes();
    let (body, tone_str) = if let Some(&last) = bytes.last() {
        if (b'1'..=b'6').contains(&last) {
            (&slice[..slice.len() - 1], &slice[slice.len() - 1..])
        } else {
            (slice, "")
        }
    } else {
        return None;
    };
    if body.len() >= 4 && body.ends_with("eui") {
        Some(format!("{}eoi{tone_str}", &body[..body.len() - 3]))
    } else {
        None
    }
}

fn build_beam_paths<'a>(bundle: &'a CompiledBundle, s: &'a str) -> BeamResult<'a> {
    let n = s.len();
    let mut edges: Vec<Vec<LatticeEdge<'a>>> = vec![Vec::new(); n];
    if !s.is_ascii() {
        return BeamResult {
            full: vec![],
            partial_prefixes: vec![],
            edges: vec![],
        };
    }

    for i in 0..n {
        let max_j = (i + MAX_SYL_LEN).min(n);
        for j in (i + 1)..=max_j {
            let slice = &s[i..j];
            let before = edges[i].len();
            for ti in bundle.syllable_targets(slice) {
                let t = bundle.read_syl_target(ti);
                edges[i].push(LatticeEdge {
                    end: j,
                    canon: t.canonical,
                    tone: t.tone,
                    surface: slice,
                    is_fuzzy_ee: t.is_fuzzy_ee,
                    is_bad_fuzzy: is_bad_fuzzy(slice, t.canonical),
                    is_ng_drop: is_ng_drop(slice, t.canonical),
                });
            }
            if edges[i].len() == before {
                if let Some(alt) = eui_to_eoi_alias(slice) {
                    for ti in bundle.syllable_targets(&alt) {
                        let t = bundle.read_syl_target(ti);
                        edges[i].push(LatticeEdge {
                            end: j,
                            canon: t.canonical,
                            tone: t.tone,
                            surface: slice,
                            is_fuzzy_ee: t.is_fuzzy_ee,
                            is_bad_fuzzy: is_bad_fuzzy(&alt, t.canonical),
                            is_ng_drop: is_ng_drop(&alt, t.canonical),
                        });
                    }
                }
            }
        }
    }

    let mut dp: Vec<Vec<BeamPath<'a>>> = vec![Vec::new(); n + 1];
    dp[0].push(BeamPath {
        canon: Vec::new(),
        tones: Vec::new(),
        surfaces: Vec::new(),
        fuzzy_ee_count: 0,
        bad_fuzzy_count: 0,
        ng_drop_count: 0,
    });

    for i in 0..n {
        if dp[i].is_empty() {
            continue;
        }
        let cur = dp[i].clone();
        for e in &edges[i] {
            for p in &cur {
                let mut np = p.clone();
                np.canon.push(e.canon);
                np.tones.push(e.tone);
                np.surfaces.push(e.surface);
                if e.is_fuzzy_ee {
                    np.fuzzy_ee_count += 1;
                }
                if e.is_bad_fuzzy {
                    np.bad_fuzzy_count += 1;
                }
                if e.is_ng_drop {
                    np.ng_drop_count += 1;
                }
                dp[e.end].push(np);
            }
        }
        prune_beam(&mut dp[i + 1]);
    }

    let full = dp[n].clone();
    let mut partial_prefixes = Vec::new();
    let mut code_buf = String::with_capacity(32);

    if !full.is_empty() {
        let mut boundaries: Vec<usize> = Vec::new();
        let clean_iter: Vec<&BeamPath<'a>> = full
            .iter()
            .filter(|p| p.bad_fuzzy_count == 0 && p.fuzzy_ee_count == 0)
            .take(3)
            .collect();
        let seed_paths: Vec<&BeamPath<'a>> = if !clean_iter.is_empty() {
            clean_iter
        } else {
            full.iter().take(3).collect()
        };
        for p in seed_paths {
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
        boundaries.sort_unstable_by(|a, b| b.cmp(a));
        for k in boundaries {
            if !dp[k].is_empty() {
                partial_prefixes.push((k, dp[k].clone()));
            }
        }
    } else {
        for k in (1..n).rev() {
            if !dp[k].is_empty() {
                let any_hit = dp[k].iter().take(4).any(|p| {
                    p.write_code(&mut code_buf);
                    !bundle.exact_phrase_range(&code_buf).is_empty()
                });
                if any_hit {
                    let top_surfaces = dp[k][0].surfaces.clone();
                    partial_prefixes.push((k, dp[k].clone()));
                    if top_surfaces.len() >= 2 {
                        let mut shorter = Vec::new();
                        let mut acc = 0usize;
                        for surf in &top_surfaces[..top_surfaces.len() - 1] {
                            acc += surf.len();
                            if acc > 0 && acc < k && !shorter.contains(&acc) {
                                shorter.push(acc);
                            }
                        }
                        shorter.sort_unstable_by(|a, b| b.cmp(a));
                        for k2 in shorter {
                            if !dp[k2].is_empty() {
                                partial_prefixes.push((k2, dp[k2].clone()));
                            }
                        }
                    }
                    break;
                }
            }
        }
    }

    BeamResult {
        full,
        partial_prefixes,
        edges,
    }
}

fn prune_beam<'a>(bucket: &mut Vec<BeamPath<'a>>) {
    if bucket.len() <= BEAM_WIDTH {
        bucket.sort_by_key(|p| p.penalty());
        return;
    }
    bucket.sort_by_key(|p| p.penalty());
    let mut seen: HashSet<String> = HashSet::with_capacity(BEAM_WIDTH * 2);
    let mut buf = String::with_capacity(32);
    bucket.retain(|p| {
        buf.clear();
        for (i, c) in p.canon.iter().enumerate() {
            if i > 0 {
                buf.push(' ');
            }
            buf.push_str(c);
        }
        buf.push('|');
        for &t in &p.tones {
            buf.push((b'0' + t) as char);
        }
        if seen.contains(&buf) {
            false
        } else {
            seen.insert(buf.clone());
            true
        }
    });
    bucket.truncate(BEAM_WIDTH);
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
            edges: vec![],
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
    let last_idx = parts.len() - 1;
    for (idx, &(part, end_byte)) in parts.iter().enumerate() {
        let sub = build_beam_paths(bundle, part);
        if sub.full.is_empty() {
            return BeamResult {
                full: vec![],
                partial_prefixes,
                edges: vec![],
            };
        }
        let mut next = Vec::new();
        for p in &paths {
            for sp in sub.full.iter().take(6) {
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
        prune_beam(&mut next);
        if idx < last_idx && !next.is_empty() {
            partial_prefixes.push((end_byte, next.clone()));
        }
        paths = next;
    }
    partial_prefixes.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    BeamResult {
        full: paths,
        partial_prefixes,
        edges: vec![],
    }
}

#[allow(clippy::too_many_arguments)]
fn recover_bigram_2char_phrases(
    bundle: &CompiledBundle,
    userdb: &UserDb,
    paths: &[BeamPath<'_>],
    has_clean_full: bool,
    has_no_ng_drop_full: bool,
    prev_commit: Option<&str>,
    now_epoch: i64,
    raw_len: usize,
    seen_exact: &mut HashSet<String>,
    out: &mut Vec<CantMatch>,
) {
    let mut checked_pairs: Vec<(&str, &str)> = Vec::with_capacity(2);
    for path in paths {
        if path.canon.len() != 2
            || (has_clean_full && path.bad_fuzzy_count > 0)
            || (has_no_ng_drop_full && path.ng_drop_count > 0)
        {
            continue;
        }
        let s1 = path.canon[0];
        let s2 = path.canon[1];
        if checked_pairs.contains(&(s1, s2)) {
            continue;
        }
        checked_pairs.push((s1, s2));
        if checked_pairs.len() > 3 {
            break;
        }
        let t1 = path.tones[0];
        let t2 = path.tones[1];
        let is_fuzzy_ee_multi = path.fuzzy_ee_count > 0;
        let code = format!("{s1} {s2}");
        // Skip expensive bigram expansion if a strong dictionary phrase already exists for this exact code
        let exact_r = bundle.exact_phrase_range(&code);
        if !exact_r.is_empty() && bundle.read_phrase(exact_r.start).weight >= 2_000 {
            continue;
        }
        let preedit = path.preedit();

        let mut c1_list: Vec<(&str, u32)> = Vec::with_capacity(32);
        for pi in bundle.exact_phrase_range(s1) {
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
            continue;
        }

        let mut c2_map: Vec<(&str, u32)> = Vec::with_capacity(32);
        for pi in bundle.exact_phrase_range(s2) {
            let p = bundle.read_phrase(pi);
            if !p.is_pure_cjk() || (t2 != 0 && p.tone_at(0) != t2) {
                continue;
            }
            let txt = bundle.phrase_text(&p);
            if txt.chars().count() == 1 {
                c2_map.push((txt, p.weight));
                if c2_map.len() >= 32 {
                    break;
                }
            }
        }
        if c2_map.is_empty() {
            continue;
        }

        let mut emit_pair = |c1: &str, w1: u32, tail: &str, pred_bonus: u64| {
            if is_mandarin_pred(tail) || tail.chars().count() != 1 {
                return;
            }
            let Some(&(_, w2)) = c2_map.iter().find(|&&(t, _)| t == tail) else {
                return;
            };
            let word = format!("{c1}{tail}");
            if seen_exact.contains(&word) {
                return;
            }
            seen_exact.insert(word.clone());
            let uboost = userdb.boost(&code, &word, now_epoch);
            let cbonus = context_score_bonus(bundle, userdb, prev_commit, &word, now_epoch);
            let mut score = (w1.min(w2) as u64) + pred_bonus + uboost + cbonus;
            if is_fuzzy_ee_multi && score > 50 {
                score = score.saturating_sub(50);
            }
            out.push(CantMatch {
                text: word,
                code: code.clone(),
                preedit: preedit.clone(),
                kind: CantMatchKind::Phrase,
                score,
                is_fuzzy_ee_multi,
                is_high_confidence_sent: false,
                is_strong_phrase: true,
                matched_len: raw_len,
            });
        };

        for &(c1, w1) in &c1_list {
            for (rank, tail) in bundle.hk_predict_iter(c1).take(8).enumerate() {
                emit_pair(c1, w1, tail, 24_000u64.saturating_sub(rank as u64 * 2_000));
            }
            for (rank, tail) in bundle.bigram_predict_iter(c1).take(4).enumerate() {
                emit_pair(c1, w1, tail, 16_000u64.saturating_sub(rank as u64 * 3_000));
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

#[derive(Clone)]
struct ViterbiState {
    score: f64,
    text: String,
    code: String,
    preedit: String,
    fuzzy_ee: bool,
    bad_fuzzy: bool,
    ng_drop: bool,
    last_tok: String,
    has_attested_bigram: bool,
    min_tok_weight: u32,
}

#[inline]
fn find_best_pure_cjk<'a>(
    bundle: &'a CompiledBundle,
    code: &str,
    req_tones: &[u8],
    cache: &mut HashMap<(String, [u8; 4]), Option<CompactPhrase>>,
) -> Option<CompactPhrase> {
    let mut key_tones = [0u8; 4];
    for (i, &t) in req_tones.iter().take(4).enumerate() {
        key_tones[i] = t;
    }
    let key = (code.to_string(), key_tones);
    if let Some(&cached) = cache.get(&key) {
        return cached;
    }
    let is_single_syl = !code.contains(' ');
    let mut found = None;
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
                        found = Some(p);
                        if r == 0 {
                            break;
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
            found = Some(p);
            break;
        }
    }
    cache.insert(key, found);
    found
}

#[allow(clippy::too_many_arguments)]
fn try_relax(
    dp: &mut [Option<ViterbiState>],
    bundle: &CompiledBundle,
    userdb: &UserDb,
    cache: &mut HashMap<(String, [u8; 4]), Option<CompactPhrase>>,
    base: &ViterbiState,
    end_pos: usize,
    code_span: &str,
    pre_span: &str,
    req_tones: &[u8],
    span_fuzzy: bool,
    span_bad_fuzzy: bool,
    span_ng_drop: bool,
    cohesion: f64,
    now_epoch: i64,
) {
    let Some(best) = find_best_pure_cjk(bundle, code_span, req_tones, cache) else {
        return;
    };
    let tok_text = bundle.phrase_text(&best);
    let eff_weight = if !code_span.contains(' ') {
        char_weight_for_syl(bundle, code_span, tok_text).max(best.weight as u64)
    } else {
        best.weight as u64
    };
    let uboost = userdb.boost(code_span, tok_text, now_epoch);
    let bg_bonus = if !base.last_tok.is_empty() {
        let b = bigram_transition_bonus(bundle, &base.last_tok, tok_text);
        if b == 0.0 && base.last_tok == "咁" {
            bigram_transition_bonus(bundle, "噉", tok_text)
        } else if b == 0.0 && tok_text == "咁" {
            bigram_transition_bonus(bundle, &base.last_tok, "噉")
        } else {
            b
        }
    } else {
        0.0
    };
    let log_prob = ((eff_weight + uboost) as f64 + 1.0).ln() - 16.0;
    let tok_score = log_prob
        + cohesion
        + bg_bonus
        + if span_fuzzy { -0.8 } else { 0.0 }
        + if span_bad_fuzzy { -4.5 } else { 0.0 }
        + if span_ng_drop { -2.0 } else { 0.0 };
    let cand_score = base.score + tok_score;
    let update = match &dp[end_pos] {
        None => true,
        Some(cur) => cand_score > cur.score,
    };
    if update {
        let code = if base.code.is_empty() {
            code_span.to_string()
        } else {
            format!("{} {code_span}", base.code)
        };
        let preedit = if base.preedit.is_empty() {
            pre_span.to_string()
        } else {
            format!("{} {pre_span}", base.preedit)
        };
        dp[end_pos] = Some(ViterbiState {
            score: cand_score,
            text: format!("{}{tok_text}", base.text),
            code,
            preedit,
            fuzzy_ee: base.fuzzy_ee || span_fuzzy,
            bad_fuzzy: base.bad_fuzzy || span_bad_fuzzy,
            ng_drop: base.ng_drop || span_ng_drop,
            last_tok: tok_text.to_string(),
            has_attested_bigram: base.has_attested_bigram || bg_bonus > 0.0,
            min_tok_weight: base.min_tok_weight.min(eff_weight.min(u32::MAX as u64) as u32),
        });
    }
}

/// 1–4 syllable negative log-probability Viterbi sentence builder with prefix pruning,
/// UserDB frequency+recency boost, and HK bigram transition scoring.
fn build_viterbi_sentence(
    bundle: &CompiledBundle,
    userdb: &UserDb,
    s: &str,
    edges: &[Vec<LatticeEdge<'_>>],
    now_epoch: i64,
) -> Option<SentResult> {
    let n = s.len();
    if edges.len() < n {
        return None;
    }
    let mut dp: Vec<Option<ViterbiState>> = vec![None; n + 1];
    dp[0] = Some(ViterbiState {
        score: 0.0,
        text: String::new(),
        code: String::new(),
        preedit: String::new(),
        fuzzy_ee: false,
        bad_fuzzy: false,
        ng_drop: false,
        last_tok: String::new(),
        has_attested_bigram: false,
        min_tok_weight: u32::MAX,
    });

    let mut code_buf = String::with_capacity(40);
    let mut pre_buf = String::with_capacity(40);
    let mut cjk_cache: HashMap<(String, [u8; 4]), Option<CompactPhrase>> = HashMap::with_capacity(64);

    for i in 0..n {
        let Some(base) = dp[i].clone() else {
            continue;
        };

        let mut seen1 = HashSet::new();
        for e1 in &edges[i] {
            if !seen1.insert((e1.end, e1.canon, e1.tone)) {
                continue;
            }
            try_relax(
                &mut dp,
                bundle,
                userdb,
                &mut cjk_cache,
                &base,
                e1.end,
                e1.canon,
                e1.surface,
                &[e1.tone],
                e1.is_fuzzy_ee,
                e1.is_bad_fuzzy,
                e1.is_ng_drop,
                -3.0,
                now_epoch,
            );

            if e1.end >= n {
                continue;
            }
            let mut seen2 = HashSet::new();
            for e2 in &edges[e1.end] {
                if !seen2.insert((e2.end, e2.canon, e2.tone)) {
                    continue;
                }
                code_buf.clear();
                code_buf.push_str(e1.canon);
                code_buf.push(' ');
                code_buf.push_str(e2.canon);
                let len2 = code_buf.len();

                pre_buf.clear();
                pre_buf.push_str(e1.surface);
                pre_buf.push(' ');
                pre_buf.push_str(e2.surface);
                let plen2 = pre_buf.len();

                let f2 = e1.is_fuzzy_ee || e2.is_fuzzy_ee;
                let bf2 = e1.is_bad_fuzzy || e2.is_bad_fuzzy;
                let ng2 = e1.is_ng_drop || e2.is_ng_drop;
                try_relax(
                    &mut dp,
                    bundle,
                    userdb,
                    &mut cjk_cache,
                    &base,
                    e2.end,
                    &code_buf,
                    &pre_buf,
                    &[e1.tone, e2.tone],
                    f2,
                    bf2,
                    ng2,
                    -4.0,
                    now_epoch,
                );

                if e2.end >= n || !bundle.has_code_prefix(&code_buf) {
                    continue;
                }

                let mut seen3 = HashSet::new();
                for e3 in &edges[e2.end] {
                    if !seen3.insert((e3.end, e3.canon, e3.tone)) {
                        continue;
                    }
                    code_buf.truncate(len2);
                    code_buf.push(' ');
                    code_buf.push_str(e3.canon);
                    let len3 = code_buf.len();

                    pre_buf.truncate(plen2);
                    pre_buf.push(' ');
                    pre_buf.push_str(e3.surface);
                    let plen3 = pre_buf.len();

                    let f3 = f2 || e3.is_fuzzy_ee;
                    let bf3 = bf2 || e3.is_bad_fuzzy;
                    let ng3 = ng2 || e3.is_ng_drop;
                    try_relax(
                        &mut dp,
                        bundle,
                        userdb,
                        &mut cjk_cache,
                        &base,
                        e3.end,
                        &code_buf,
                        &pre_buf,
                        &[e1.tone, e2.tone, e3.tone],
                        f3,
                        bf3,
                        ng3,
                        -5.0,
                        now_epoch,
                    );

                    if e3.end >= n || !bundle.has_code_prefix(&code_buf) {
                        continue;
                    }

                    let mut seen4 = HashSet::new();
                    for e4 in &edges[e3.end] {
                        if !seen4.insert((e4.end, e4.canon, e4.tone)) {
                            continue;
                        }
                        code_buf.truncate(len3);
                        code_buf.push(' ');
                        code_buf.push_str(e4.canon);

                        pre_buf.truncate(plen3);
                        pre_buf.push(' ');
                        pre_buf.push_str(e4.surface);

                        let f4 = f3 || e4.is_fuzzy_ee;
                        let bf4 = bf3 || e4.is_bad_fuzzy;
                        let ng4 = ng3 || e4.is_ng_drop;
                        try_relax(
                            &mut dp,
                            bundle,
                            userdb,
                            &mut cjk_cache,
                            &base,
                            e4.end,
                            &code_buf,
                            &pre_buf,
                            &[e1.tone, e2.tone, e3.tone, e4.tone],
                            f4,
                            bf4,
                            ng4,
                            -6.0,
                            now_epoch,
                        );
                    }
                    code_buf.truncate(len3);
                    pre_buf.truncate(plen3);
                }
                code_buf.truncate(len2);
                pre_buf.truncate(plen2);
            }
        }
    }

    let best = dp[n].take()?;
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
        text: best.text,
        code: best.code,
        preedit: best.preedit,
        score: ((best.score + 200.0).max(0.0) * 100.0) as u64,
        is_fuzzy_ee_multi: best.fuzzy_ee,
        is_bad_fuzzy: best.bad_fuzzy,
        ng_drop: best.ng_drop,
        is_high_confidence,
    })
}
