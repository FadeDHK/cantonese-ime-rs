//! Pure-Rust Hong Kong Cantonese + English next-word predictor.
//!
//! Uses curated `hk_predict` first with HK variant normalization and 2-char/1-char
//! suffix fallback, then supplements with `bigram_predict` mined from `essay-cantonese.txt`,
//! filtering out Mandarin-only tails while whitelisting HK words like `的士`/`的確`/`目的`.

use crate::dict::{is_emoji_or_symbol_only, normalize_colloquial_hk, CompiledBundle};
use crate::userdb::UserDb;
use std::collections::HashSet;

const MANDARIN_CHARS: [char; 14] = [
    '的', '了', '們', '這', '那', '嗎', '吧', '怎', '什', '麼', '兒', '啥', '咱', '著',
];

const HK_DE_WHITELIST: [&str; 5] = ["的士", "的確", "目的", "的骰", "波的"];

pub fn is_mandarin_pred(s: &str) -> bool {
    if s.is_empty() || HK_DE_WHITELIST.contains(&s) {
        return false;
    }
    s.chars().any(|c| MANDARIN_CHARS.contains(&c))
}

fn norm_hk_char(c: char) -> char {
    match c {
        '爲' => '為',
        '温' => '溫',
        '説' => '說',
        '衞' => '衛',
        '啓' => '啟',
        '衆' => '眾',
        '裏' => '裡',
        '祕' => '秘',
        '揾' => '搵',
        '脱' => '脫',
        '癡' => '痴',
        '臺' => '台',
        '纔' => '才',
        '擡' => '抬',
        '喫' => '吃',
        '僞' => '偽',
        '悦' => '悅',
        '户' => '戶',
        '牀' => '床',
        '峯' => '峰',
        _ => c,
    }
}

pub fn normalize_hk_variants(s: &str) -> String {
    if !s.chars().any(|c| norm_hk_char(c) != c) {
        return String::new();
    }
    s.chars().map(norm_hk_char).collect()
}

fn last_n_chars(s: &str, n: usize) -> &str {
    let total = s.chars().count();
    if total <= n {
        return s;
    }
    let idx = s
        .char_indices()
        .nth(total - n)
        .map(|(i, _)| i)
        .unwrap_or(0);
    &s[idx..]
}

fn resolve_key<'a>(bundle: &'a CompiledBundle, trimmed: &'a str, is_hk: bool) -> Option<String> {
    let has = |k: &str| {
        if is_hk {
            bundle.hk_predict_has(k)
        } else {
            bundle.bigram_predict_has(k)
        }
    };
    if has(trimmed) {
        return Some(trimmed.to_string());
    }
    if trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
        let lower = trimmed.to_lowercase();
        if has(&lower) {
            return Some(lower);
        }
    }
    let norm = normalize_hk_variants(trimmed);
    if !norm.is_empty() && has(&norm) {
        return Some(norm);
    }
    let last2 = last_n_chars(trimmed, 2);
    if last2 != trimmed && !last2.is_empty() {
        if has(last2) {
            return Some(last2.to_string());
        }
        let norm2 = normalize_hk_variants(last2);
        if !norm2.is_empty() && has(&norm2) {
            return Some(norm2);
        }
    }
    let last1 = last_n_chars(trimmed, 1);
    if !last1.is_empty() {
        if has(last1) {
            return Some(last1.to_string());
        }
        let norm1 = normalize_hk_variants(last1);
        if !norm1.is_empty() && has(&norm1) {
            return Some(norm1);
        }
    }
    None
}

/// Predict up to `limit` clean text-only next words (ZERO emojis, Mandarin filtered).
pub fn predict_next(bundle: &CompiledBundle, last_text: &str, limit: usize) -> Vec<String> {
    let trimmed = last_text.trim();
    if trimmed.is_empty() {
        return vec![];
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    let push_from_key = |k_input: &str, out: &mut Vec<String>, seen: &mut HashSet<String>| {
        if out.len() < limit {
            if let Some(key) = resolve_key(bundle, k_input, true) {
                for w in bundle.hk_predict_iter(&key) {
                    if out.len() >= limit {
                        break;
                    }
                    if w.is_empty() || is_emoji_or_symbol_only(w) || is_mandarin_pred(w) {
                        continue;
                    }
                    let nw = normalize_colloquial_hk(w).into_owned();
                    if seen.insert(nw.clone()) {
                        out.push(nw);
                    }
                }
            }
        }
        if out.len() < limit {
            if let Some(key) = resolve_key(bundle, k_input, false) {
                for w in bundle.bigram_predict_iter(&key) {
                    if out.len() >= limit {
                        break;
                    }
                    if w.is_empty() || is_emoji_or_symbol_only(w) || is_mandarin_pred(w) {
                        continue;
                    }
                    let nw = normalize_colloquial_hk(w).into_owned();
                    if seen.insert(nw.clone()) {
                        out.push(nw);
                    }
                }
            }
        }
    };

    push_from_key(trimmed, &mut out, &mut seen);
    if out.len() < limit && trimmed.contains('咁') {
        let alt = trimmed.replace('咁', "噉");
        push_from_key(&alt, &mut out, &mut seen);
    }
    out
}

/// Predict up to `limit` clean text-only next words, prioritizing personal `UserDb` bigrams first.
pub fn predict_next_with_userdb(
    bundle: &CompiledBundle,
    userdb: &UserDb,
    last_text: &str,
    limit: usize,
    now_epoch: i64,
) -> Vec<String> {
    let trimmed = last_text.trim();
    if trimmed.is_empty() || limit == 0 {
        return vec![];
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for w in userdb.top_bigrams(trimmed, now_epoch, limit) {
        if out.len() >= limit {
            break;
        }
        if w.is_empty() || is_emoji_or_symbol_only(&w) || is_mandarin_pred(&w) {
            continue;
        }
        let nw = normalize_colloquial_hk(&w).into_owned();
        if seen.insert(nw.clone()) {
            out.push(nw);
        }
    }

    if out.len() < limit {
        for w in predict_next(bundle, trimmed, limit) {
            if out.len() >= limit {
                break;
            }
            if seen.insert(w.clone()) {
                out.push(w);
            }
        }
    }
    out
}

/// Bigram transition bonus for Viterbi long-sentence scoring.
/// Returns `+2.5` for curated HK pairs, `+1.5` for mined essay bigrams, else `0.0`.
#[inline]
pub fn bigram_transition_bonus(bundle: &CompiledBundle, prev_text: &str, next_text: &str) -> f64 {
    if prev_text.is_empty() || next_text.is_empty() {
        return 0.0;
    }
    let first_ch_end = next_text
        .char_indices()
        .nth(1)
        .map(|(i, _)| i)
        .unwrap_or(next_text.len());
    let next_first = &next_text[..first_ch_end];

    if let Some(key) = resolve_key(bundle, prev_text, true) {
        if bundle
            .hk_predict_iter(&key)
            .any(|w| w == next_text || w == next_first)
        {
            return 2.5;
        }
    }
    if let Some(key) = resolve_key(bundle, prev_text, false) {
        if bundle
            .bigram_predict_iter(&key)
            .any(|w| w == next_text || w == next_first)
        {
            return 1.5;
        }
    }
    0.0
}
