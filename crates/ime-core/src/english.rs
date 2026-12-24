//! English mixed typing lookup & completion filtering (`melt_eng` parity).

use crate::dict::CompiledBundle;

#[derive(Debug, Clone)]
pub struct EnglishMatch {
    pub text: String,
    pub is_exact: bool,
    pub weight: u32,
}

/// Lookup exact + prefix-completed English matches matching our verified filter rules:
/// - Hides 1–2 letter lowercase & 3-letter non-exact completions.
/// - Allows >= 4 letters, exact 3-letter words, uppercase/mixed-case input (`OK`, `API`, `iPhone`, `macOS`).
/// - Allows exact single-letter uppercase `"I"` / `"A"`.
pub fn lookup_english(
    bundle: &CompiledBundle,
    raw_input: &str,
    exact_limit: usize,
    completion_limit: usize,
) -> (Vec<EnglishMatch>, Vec<EnglishMatch>) {
    if raw_input.is_empty() {
        return (vec![], vec![]);
    }
    let has_upper = raw_input.bytes().any(|b| b.is_ascii_uppercase());
    let len = raw_input.len();
    let lower = raw_input.to_lowercase();

    let mut exact = Vec::new();
    let mut completions = Vec::new();

    // Exact uppercase single-letter "I" / "A"
    if len == 1 && (raw_input == "I" || raw_input == "A") {
        for ei in bundle.exact_english_range(&lower) {
            let e = bundle.read_english(ei);
            let text = bundle.en_text(&e);
            if text == raw_input {
                exact.push(EnglishMatch {
                    text: text.to_string(),
                    is_exact: true,
                    weight: e.weight + 1000,
                });
            }
        }
        return (exact, completions);
    }

    // Check exact matches
    for ei in bundle.exact_english_range(&lower) {
        if len == 1 {
            continue;
        }
        if len >= 3 || has_upper {
            let e = bundle.read_english(ei);
            let text = bundle.en_text(&e);
            let case_bonus = if text == raw_input { 10_000 } else { 0 };
            exact.push(EnglishMatch {
                text: text.to_string(),
                is_exact: true,
                weight: e.weight + case_bonus,
            });
        }
    }
    exact.sort_by(|a, b| b.weight.cmp(&a.weight));
    // Prefer exact-case match first, then case-insensitive variant (e.g. `OK`, `ok`)
    exact.dedup_by(|a, b| a.text == b.text);
    exact.truncate(exact_limit);

    // Check prefix completions (only for >= 4 letters or uppercase input)
    if len >= 4 || (len >= 2 && has_upper) {
        for e in bundle.prefix_english(&lower, completion_limit) {
            let text = bundle.en_text(&e);
            let key_lower = bundle.en_key(&e);
            // Skip single-letter entries
            if text.len() == 1 && text.bytes().all(|b| b.is_ascii_alphabetic()) {
                continue;
            }
            if has_upper && !text.starts_with(raw_input) && !key_lower.starts_with(&lower) {
                continue;
            }
            completions.push(EnglishMatch {
                text: text.to_string(),
                is_exact: false,
                weight: e.weight,
            });
        }
    }

    (exact, completions)
}
