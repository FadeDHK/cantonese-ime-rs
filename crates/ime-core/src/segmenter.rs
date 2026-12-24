//! Zero-allocation lattice segmenter, beam search, context-aware 1–4 syl bigram Viterbi builder,
//! single-letter initial lookup, and abbrev lookup.

use crate::dict::{has_cjk, CompactPhrase, CompiledBundle};
use crate::predict::bigram_transition_bonus;
use crate::userdb::UserDb;
use std::collections::HashSet;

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
    /// Byte length of raw input consumed.
    pub matched_len: usize,
}

#[derive(Clone)]
struct BeamPath<'a> {
    canon: Vec<&'a str>,
    tones: Vec<u8>,
    surfaces: Vec<&'a str>,
    fuzzy_ee_count: usize,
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
    fn penalty(&self) -> (usize, usize, usize) {
        let used_fuzzy = if self.fuzzy_ee_count > 0 { 1 } else { 0 };
        (used_fuzzy, self.canon.len(), self.fuzzy_ee_count)
    }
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
    let mut code_buf = String::with_capacity(32);

    // 1. Exact full-span phrases & single characters
    for path in &paths.full {
        path.write_code(&mut code_buf);
        let preedit = path.preedit();
        let is_fuzzy_ee_multi = path.canon.len() >= 2 && path.fuzzy_ee_count > 0;
        let is_single_char = path.canon.len() == 1;
        for entry in bundle.exact_phrases(&code_buf) {
            let Some(tbonus) = tone_match_bonus_compact(&path.tones, entry) else {
                continue;
            };
            let text = bundle.phrase_text(entry);
            let uboost = userdb.boost(&code_buf, text, now_epoch);
            let cbonus = context_score_bonus(bundle, userdb, prev_commit, text, now_epoch);
            let mut score = (entry.weight as u64) + uboost + tbonus + cbonus;
            if path.fuzzy_ee_count > 0 && score > 50 {
                score = score.saturating_sub(50);
            }
            if is_single_char && score < 10 {
                score = 10;
            }
            if !seen_exact.contains(text) {
                let text_owned = text.to_string();
                seen_exact.insert(text_owned.clone());
                out.push(CantMatch {
                    text: text_owned,
                    code: code_buf.clone(),
                    preedit: preedit.clone(),
                    kind: CantMatchKind::Phrase,
                    score,
                    is_fuzzy_ee_multi,
                    is_high_confidence_sent: false,
                    matched_len: raw_len,
                });
            }
        }
    }

    // 2. Upgraded 1–4 syllable bigram-weighted Viterbi sentence builder
    if has_full_paths && !trimmed.contains('\'') && input_len >= 2 {
        if let Some(sent) =
            build_viterbi_sentence(bundle, userdb, trimmed, &paths.edges, now_epoch)
        {
            if sent.text.chars().count() >= 2 && !seen_exact.contains(&sent.text) {
                let uboost = userdb.boost(&sent.code, &sent.text, now_epoch);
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
                    score: sent.score + uboost,
                    is_fuzzy_ee_multi: sent.is_fuzzy_ee_multi,
                    is_high_confidence_sent: sent.is_high_confidence,
                    matched_len: raw_len,
                });
            }
        }
    }

    // 3. Phrase prefix completions extending exact full-span canonical sequences
    let mut comp_seen: HashSet<String> = HashSet::new();
    for path in paths.full.iter().take(3) {
        if path.canon.len() >= 2 || input_len >= 4 {
            path.write_code(&mut code_buf);
            let preedit = path.preedit();
            let is_fuzzy_ee_multi = path.fuzzy_ee_count > 0;
            for (entry_code, entry) in bundle.prefix_phrases(&code_buf, 5) {
                let text = bundle.phrase_text(entry);
                if !seen_exact.contains(text) && !comp_seen.contains(text) {
                    let text_owned = text.to_string();
                    comp_seen.insert(text_owned.clone());
                    let uboost = userdb.boost(entry_code, text, now_epoch);
                    out.push(CantMatch {
                        text: text_owned,
                        code: entry_code.to_string(),
                        preedit: preedit.clone(),
                        kind: CantMatchKind::Completion,
                        score: (entry.weight as u64) + uboost,
                        is_fuzzy_ee_multi,
                        is_high_confidence_sent: false,
                        matched_len: raw_len,
                    });
                }
            }
        }
    }

    // 4. 2–3 char initial abbreviations (`hh`, `ss`, `yl`, `mk`, `tst`...)
    if (input_len == 2 || input_len == 3) && trimmed.bytes().all(|b| b.is_ascii_lowercase()) {
        let abbrevs = bundle.abbrev_phrases(trimmed);
        if !abbrevs.is_empty() {
            let preedit = trimmed
                .chars()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            for entry in abbrevs {
                let text = bundle.abbrev_text(entry);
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
                        matched_len: raw_len,
                    });
                }
            }
        }
    }

    // 4b. Single-letter initial fallback (`k`, `g`, `h`, `c`, `t`, `l`, `y`, ...)
    // Uses pre-indexed O(1) buckets when available (built at bundle load time).
    // Prefers canonical initials (so `c`/`t`/`l` are NOT hijacked by `z -> ch`/`ts`);
    // falls back to derived initials (so `y` -> `j*` works seamlessly).
    if input_len == 1 && out.len() < 8 && trimmed.as_bytes()[0].is_ascii_lowercase() {
        let init = trimmed.as_bytes()[0];
        let letter_idx = (init - b'a') as usize;
        let mut fallback_canon: Vec<&str> = Vec::new();
        let mut fallback_derived: Vec<&str> = Vec::new();
        let mut canon_refs: Vec<&str> = Vec::new();
        let mut derived_refs: Vec<&str> = Vec::new();

        if bundle.canonical_inits_by_letter.len() == 26
            && bundle.derived_inits_by_letter.len() == 26
        {
            canon_refs.extend(
                bundle.canonical_inits_by_letter[letter_idx]
                    .iter()
                    .map(|s| s.as_str()),
            );
            derived_refs.extend(
                bundle.derived_inits_by_letter[letter_idx]
                    .iter()
                    .map(|s| s.as_str()),
            );
        } else {
            let mut canon_seen: HashSet<&str> = HashSet::new();
            let mut derived_seen: HashSet<&str> = HashSet::new();
            for (surf, targets) in &bundle.syllable_map {
                if surf.as_bytes().first() != Some(&init) {
                    continue;
                }
                for t in targets {
                    if t.tone != 0 {
                        continue;
                    }
                    let cs = t.canonical.as_str();
                    if cs.as_bytes().first() == Some(&init) {
                        if canon_seen.insert(cs) {
                            fallback_canon.push(cs);
                        }
                    } else if derived_seen.insert(cs) {
                        fallback_derived.push(cs);
                    }
                }
            }
            fallback_derived.retain(|cs| !canon_seen.contains(cs));
            canon_refs = fallback_canon;
            derived_refs = fallback_derived;
        }

        let collect_from = |syls: &[&str], out: &mut Vec<CantMatch>, seen: &mut HashSet<String>| {
            let mut cands: Vec<(&str, &str, u64)> = Vec::new();
            for &canon in syls {
                for entry in bundle.exact_phrases(canon).iter().take(4) {
                    if !entry.is_pure_cjk() {
                        continue;
                    }
                    let text = bundle.phrase_text(entry);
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

    // 5. Partial prefix matches (`0..k`, preserving trailing unmatched letters in `preedit`!)
    if let Some((k, ppaths)) = paths.longest_partial {
        let tail = &trimmed[k..];
        let mut pcount = 0;
        for path in ppaths.iter().take(4) {
            path.write_code(&mut code_buf);
            let preedit = if tail.is_empty() {
                path.preedit()
            } else {
                format!("{} {tail}", path.preedit())
            };
            for entry in bundle.exact_phrases(&code_buf).iter().take(8) {
                if tone_match_bonus_compact(&path.tones, entry).is_none() {
                    continue;
                }
                let text = bundle.phrase_text(entry);
                if !seen_exact.contains(text) {
                    let text_owned = text.to_string();
                    seen_exact.insert(text_owned.clone());
                    let uboost = userdb.boost(&code_buf, text, now_epoch);
                    let cbonus = context_score_bonus(bundle, userdb, prev_commit, text, now_epoch);
                    out.push(CantMatch {
                        text: text_owned,
                        code: code_buf.clone(),
                        preedit: preedit.clone(),
                        kind: CantMatchKind::Partial,
                        score: (entry.weight as u64) + uboost + cbonus,
                        is_fuzzy_ee_multi: false,
                        is_high_confidence_sent: false,
                        matched_len: k,
                    });
                    pcount += 1;
                    if pcount >= 12 {
                        break;
                    }
                }
            }
            if pcount >= 12 {
                break;
            }
        }
    }

    // Sort within each kind bucket stably
    out.sort_by(|a, b| {
        kind_rank(a.kind)
            .cmp(&kind_rank(b.kind))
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
}

struct BeamResult<'a> {
    full: Vec<BeamPath<'a>>,
    longest_partial: Option<(usize, Vec<BeamPath<'a>>)>,
    edges: Vec<Vec<LatticeEdge<'a>>>,
}

const MAX_SYL_LEN: usize = 8;
const BEAM_WIDTH: usize = 28;

fn build_beam_paths<'a>(bundle: &'a CompiledBundle, s: &'a str) -> BeamResult<'a> {
    let n = s.len();
    let mut edges: Vec<Vec<LatticeEdge<'a>>> = vec![Vec::new(); n];
    if !s.is_ascii() {
        return BeamResult {
            full: vec![],
            longest_partial: None,
            edges: vec![],
        };
    }

    for i in 0..n {
        let max_j = (i + MAX_SYL_LEN).min(n);
        for j in (i + 1)..=max_j {
            let slice = &s[i..j];
            if let Some(targets) = bundle.syllable_map.get(slice) {
                for t in targets {
                    edges[i].push(LatticeEdge {
                        end: j,
                        canon: t.canonical.as_str(),
                        tone: t.tone,
                        surface: slice,
                        is_fuzzy_ee: t.is_fuzzy_ee,
                    });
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
                dp[e.end].push(np);
            }
        }
        prune_beam(&mut dp[i + 1]);
    }

    let full = dp[n].clone();
    let mut longest_partial = None;
    let mut code_buf = String::with_capacity(32);
    for k in (1..n).rev() {
        if !dp[k].is_empty() {
            let any_hit = dp[k].iter().take(4).any(|p| {
                p.write_code(&mut code_buf);
                !bundle.exact_phrases(&code_buf).is_empty()
            });
            if any_hit {
                longest_partial = Some((k, dp[k].clone()));
                break;
            }
        }
    }

    BeamResult {
        full,
        longest_partial,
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
    let parts: Vec<&'a str> = s.split('\'').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return BeamResult {
            full: vec![],
            longest_partial: None,
            edges: vec![],
        };
    }
    let mut paths = vec![BeamPath {
        canon: Vec::new(),
        tones: Vec::new(),
        surfaces: Vec::new(),
        fuzzy_ee_count: 0,
    }];
    for part in parts {
        let sub = build_beam_paths(bundle, part);
        if sub.full.is_empty() {
            return BeamResult {
                full: vec![],
                longest_partial: None,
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
                next.push(np);
            }
        }
        prune_beam(&mut next);
        paths = next;
    }
    BeamResult {
        full: paths,
        longest_partial: None,
        edges: vec![],
    }
}

struct SentResult {
    text: String,
    code: String,
    preedit: String,
    score: u64,
    is_fuzzy_ee_multi: bool,
    is_high_confidence: bool,
}

#[derive(Clone)]
struct ViterbiState {
    score: f64,
    text: String,
    code: String,
    preedit: String,
    fuzzy_ee: bool,
    last_tok: String,
    has_attested_bigram: bool,
    min_tok_weight: u32,
}

#[inline]
fn find_best_pure_cjk<'a>(
    bundle: &'a CompiledBundle,
    code: &str,
    req_tones: &[u8],
) -> Option<&'a CompactPhrase> {
    bundle
        .exact_phrases(code)
        .iter()
        .find(|p| p.is_pure_cjk() && tone_match_bonus_compact(req_tones, p).is_some())
}

#[allow(clippy::too_many_arguments)]
fn try_relax(
    dp: &mut [Option<ViterbiState>],
    bundle: &CompiledBundle,
    userdb: &UserDb,
    base: &ViterbiState,
    end_pos: usize,
    code_span: &str,
    pre_span: &str,
    req_tones: &[u8],
    span_fuzzy: bool,
    cohesion: f64,
    now_epoch: i64,
) {
    let Some(best) = find_best_pure_cjk(bundle, code_span, req_tones) else {
        return;
    };
    let tok_text = bundle.phrase_text(best);
    let uboost = userdb.boost(code_span, tok_text, now_epoch);
    let bg_bonus = if !base.last_tok.is_empty() {
        bigram_transition_bonus(bundle, &base.last_tok, tok_text)
    } else {
        0.0
    };
    let log_prob = ((best.weight as u64 + uboost) as f64 + 1.0).ln() - 16.0;
    let tok_score = log_prob + cohesion + bg_bonus + if span_fuzzy { -0.8 } else { 0.0 };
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
            last_tok: tok_text.to_string(),
            has_attested_bigram: base.has_attested_bigram || bg_bonus > 0.0,
            min_tok_weight: base.min_tok_weight.min(best.weight),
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
        last_tok: String::new(),
        has_attested_bigram: false,
        min_tok_weight: u32::MAX,
    });

    let mut code_buf = String::with_capacity(40);
    let mut pre_buf = String::with_capacity(40);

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
                &base,
                e1.end,
                e1.canon,
                e1.surface,
                &[e1.tone],
                e1.is_fuzzy_ee,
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
                try_relax(
                    &mut dp,
                    bundle,
                    userdb,
                    &base,
                    e2.end,
                    &code_buf,
                    &pre_buf,
                    &[e1.tone, e2.tone],
                    f2,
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
                    try_relax(
                        &mut dp,
                        bundle,
                        userdb,
                        &base,
                        e3.end,
                        &code_buf,
                        &pre_buf,
                        &[e1.tone, e2.tone, e3.tone],
                        f3,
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
                        try_relax(
                            &mut dp,
                            bundle,
                            userdb,
                            &base,
                            e4.end,
                            &code_buf,
                            &pre_buf,
                            &[e1.tone, e2.tone, e3.tone, e4.tone],
                            f4,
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
        && min_w >= 50_000
        && best.has_attested_bigram;
    Some(SentResult {
        text: best.text,
        code: best.code,
        preedit: best.preedit,
        score: ((best.score + 200.0).max(0.0) * 100.0) as u64,
        is_fuzzy_ee_multi: best.fuzzy_ee,
        is_high_confidence,
    })
}
