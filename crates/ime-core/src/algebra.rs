//! Zero-chain Hong Kong Cantonese Jyutping speller algebra in pure Rust.
//!
//! Matches all 55 verified rules from `jyut6ping3.custom.yaml`, implemented
//! directly with deterministic slice/prefix/suffix logic (no PCRE lookaheads,
//! zero regex overhead).

use std::collections::BTreeMap;

/// A single derived surface spelling for a canonical toned Jyutping syllable.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DerivedForm {
    /// Surface key (untoned, e.g. `"shui"`, `"chut"`, `"m"`).
    pub surface: String,
    /// Tone key suffix if toned (`"v"`, `"vv"`, `"x"`, `"xx"`, `"q"`, `"qq"`), empty if untoned.
    pub tone_suffix: &'static str,
    /// Original tone digit (`1..=6`, or `0` when untoned).
    pub tone: u8,
    /// True if derived ONLY through the HK fuzzy `ei -> ee` or `i -> ee` rule.
    pub is_fuzzy_ee: bool,
}

#[inline]
pub fn tone_digit_to_suffix(tone: u8) -> &'static str {
    match tone {
        1 => "v",
        4 => "vv",
        2 => "x",
        5 => "xx",
        3 => "q",
        6 => "qq",
        _ => "",
    }
}

#[inline]
pub fn split_tone(raw: &str) -> (&str, u8) {
    if let Some(last) = raw.as_bytes().last() {
        if (b'1'..=b'6').contains(last) {
            return (&raw[..raw.len() - 1], *last - b'0');
        }
    }
    (raw, 0)
}

#[inline]
fn is_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u')
}

/// Insert `(key, fuzzy_ee)` keeping `fuzzy_ee = false` if a non-fuzzy rule also generates `key`.
#[inline]
fn insert_form(map: &mut BTreeMap<String, bool>, key: String, fuzzy_ee: bool) {
    if key.is_empty() {
        return;
    }
    map.entry(key)
        .and_modify(|existing| *existing &= fuzzy_ee)
        .or_insert(fuzzy_ee);
}

fn apply_derive(forms: &mut BTreeMap<String, bool>, mut f: impl FnMut(&str) -> Vec<(String, bool)>) {
    let snapshot: Vec<(String, bool)> = forms.iter().map(|(k, v)| (k.clone(), *v)).collect();
    for (s, was_fuzzy) in snapshot {
        for (out, rule_fuzzy) in f(&s) {
            if out != s {
                insert_form(forms, out, was_fuzzy || rule_fuzzy);
            }
        }
    }
}

/// Derive all untoned surface forms (`surface -> is_fuzzy_ee`) and their derived initial chars.
///
/// Input `untoned` should already have its tone digit stripped (e.g. `"seoi"`, `"zyu"`, `"ngo"`).
/// `has_tone` reflects whether the source dictionary syllable had a tone digit (`1..=6`),
/// mirroring `(?=\d)` anchors in the Rime algebra.
pub fn derive_untoned(untoned: &str, has_tone: bool) -> BTreeMap<String, bool> {
    let mut forms = BTreeMap::new();
    let s = untoned.trim();
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_lowercase()) {
        return forms;
    }
    insert_form(&mut forms, s.to_string(), false);

    // --- Group A: glottal stop + core HK lazy sounds (q before ng->∅ to prevent ng->qo) ---
    apply_derive(&mut forms, |x| {
        if x.as_bytes().first().copied().is_some_and(is_vowel) {
            vec![(format!("q{x}"), false)]
        } else {
            vec![]
        }
    });
    apply_derive(&mut forms, |x| {
        if let Some(rest) = x.strip_prefix("ng") {
            if rest.as_bytes().first().copied().is_some_and(is_vowel) {
                return vec![(rest.to_string(), false)];
            }
        }
        vec![]
    });
    apply_derive(&mut forms, |x| {
        if x.as_bytes().first().copied().is_some_and(is_vowel) {
            vec![(format!("ng{x}"), false)]
        } else {
            vec![]
        }
    });
    apply_derive(&mut forms, |x| {
        if let Some(rest) = x.strip_prefix('n') {
            if !rest.starts_with('g') {
                return vec![(format!("l{rest}"), false)];
            }
        }
        vec![]
    });
    apply_derive(&mut forms, |x| {
        if let Some(rest) = x.strip_prefix("gwo") {
            vec![(format!("go{rest}"), false)]
        } else if let Some(rest) = x.strip_prefix("kwo") {
            vec![(format!("ko{rest}"), false)]
        } else {
            vec![]
        }
    });

    // --- Group B: labialization & boundary-anchored HK u/i/ei/ou/au/aa ---
    // MUST run before yu->u and eoi->ui to avoid zyu->zoo/choo/tsoo, jyu->joo, keoi->kwui!
    apply_derive(&mut forms, |x| {
        for (p, rep) in [("gu", "gwu"), ("ku", "kwu")] {
            if let Some(rest) = x.strip_prefix(p) {
                if !rest.starts_with("ng") && !rest.starts_with('k') {
                    return vec![(format!("{rep}{rest}"), false)];
                }
            }
        }
        vec![]
    });

    if has_tone {
        // u -> oo: excludes z/c/s/j so lettered.dict.yaml `joule zu1` never collides with `zoo`
        apply_derive(&mut forms, |x| {
            let b = x.as_bytes();
            if b.len() == 1 && b[0] == b'u' {
                return vec![("oo".to_string(), false)];
            }
            if b.len() == 2 && b[1] == b'u' && b"bpmfdtnlgkhw".contains(&b[0]) {
                return vec![(format!("{}oo", b[0] as char), false)];
            }
            vec![]
        });
        // i -> ee (fuzzy_ee = true)
        apply_derive(&mut forms, |x| {
            let b = x.as_bytes();
            if b.len() == 1 && b[0] == b'i' {
                return vec![("ee".to_string(), true)];
            }
            if b.len() == 2 && b[1] == b'i' && b"bpmfdtnlgkhwzcsj".contains(&b[0]) {
                return vec![(format!("{}ee", b[0] as char), true)];
            }
            vec![]
        });
        // ei -> ee (fuzzy_ee = true)
        apply_derive(&mut forms, |x| {
            if let Some(prefix) = x.strip_suffix("ei") {
                return vec![(format!("{prefix}ee"), true)];
            }
            vec![]
        });
        // ou / au -> ow (requires onset so bare ou/au never pollute single `o`)
        apply_derive(&mut forms, |x| {
            if let Some(prefix) = x.strip_suffix("ou") {
                if !prefix.is_empty() && prefix.bytes().all(|c| b"bpmfdtnlgkhwzcsj".contains(&c)) {
                    return vec![(format!("{prefix}ow"), false)];
                }
            }
            vec![]
        });
        apply_derive(&mut forms, |x| {
            if let Some(prefix) = x.strip_suffix("au") {
                if !prefix.is_empty() && prefix.bytes().all(|c| b"bpmfdtnlgkhwzcsj".contains(&c)) {
                    return vec![(format!("{prefix}ow"), false)];
                }
            }
            vec![]
        });
        // open aa -> a
        apply_derive(&mut forms, |x| {
            if let Some(prefix) = x.strip_suffix("aa") {
                return vec![(format!("{prefix}a"), false)];
            }
            vec![]
        });
    }

    // --- Group C: yu / eon / eot / oeng / oek / oe / eoi ---
    if has_tone {
        apply_derive(&mut forms, |x| match x {
            "jyu" => vec![("yue".to_string(), false)],
            "jyun" => vec![("yuen".to_string(), false)],
            "jyut" => vec![("yuet".to_string(), false)],
            _ => vec![],
        });
        apply_derive(&mut forms, |x| {
            let b = x.as_bytes();
            if b.len() == 3 && &b[1..] == b"yu" && b"zcs".contains(&b[0]) {
                let c = b[0] as char;
                return vec![(format!("{c}ue"), false), (format!("{c}u"), false)];
            }
            vec![]
        });
        apply_derive(&mut forms, |x| {
            let b = x.as_bytes();
            if b.len() == 4 && &b[1..3] == b"yu" && b"zcstlnkgdh".contains(&b[0]) {
                let c = b[0] as char;
                if b[3] == b'n' {
                    return vec![(format!("{c}uen"), false)];
                } else if b[3] == b't' {
                    return vec![(format!("{c}uet"), false)];
                }
            }
            vec![]
        });
        apply_derive(&mut forms, |x| match x {
            "ceot" => vec![("chut".to_string(), false)],
            "zeot" => vec![("chut".to_string(), false)],
            "seot" => vec![("shut".to_string(), false)],
            "ceon" => vec![("chun".to_string(), false), ("tsun".to_string(), false)],
            "zeon" => vec![("chun".to_string(), false), ("tsun".to_string(), false)],
            "seon" => vec![("shun".to_string(), false)],
            "leon" => vec![("lun".to_string(), false)],
            "leot" => vec![("lut".to_string(), false)],
            "deon" => vec![("dun".to_string(), false)],
            _ => vec![],
        });
        apply_derive(&mut forms, |x| {
            if let Some(p) = x.strip_suffix("oeng") {
                return vec![(format!("{p}eung"), false)];
            }
            vec![]
        });
        apply_derive(&mut forms, |x| {
            if let Some(p) = x.strip_suffix("oek") {
                return vec![(format!("{p}euk"), false)];
            }
            vec![]
        });
        apply_derive(&mut forms, |x| {
            if let Some(p) = x.strip_suffix("oe") {
                return vec![(format!("{p}eu"), false)];
            }
            vec![]
        });
        apply_derive(&mut forms, |x| {
            if let Some(p) = x.strip_suffix("eoi") {
                return vec![
                    (format!("{p}ui"), false),
                    (format!("{p}eu"), false),
                    (format!("{p}eui"), false),
                ];
            }
            vec![]
        });
    }

    // eo <-> oe swap BEFORE eoi -> eoy so *oey is never generated!
    apply_derive(&mut forms, |x| {
        if x.contains("eo") {
            vec![(x.replace("eo", "oe"), false)]
        } else {
            vec![]
        }
    });
    apply_derive(&mut forms, |x| {
        if x.contains("oe") {
            vec![(x.replace("oe", "eo"), false)]
        } else {
            vec![]
        }
    });
    if has_tone {
        // One-way eoi -> eoy (never goes through eo->oe)
        apply_derive(&mut forms, |x| {
            if let Some(p) = x.strip_suffix("eoi") {
                return vec![(format!("{p}eoy"), false)];
            }
            vec![]
        });
    }

    // --- Group D: j -> y & safe onset-anchored yu -> y (never swallows yue/yuen/yuet/yu) ---
    apply_derive(&mut forms, |x| {
        let b = x.as_bytes();
        if b.len() >= 2 && b[0] == b'j' {
            if b[1] == b'y' && b.len() >= 3 && is_vowel(b[2]) {
                return vec![(format!("y{}", &x[2..]), false)];
            }
            if is_vowel(b[1]) {
                return vec![(format!("y{}", &x[1..]), false)];
            }
        }
        vec![]
    });
    if has_tone {
        apply_derive(&mut forms, |x| match x {
            "jyu" => vec![("ju".to_string(), false)],
            "jyun" => vec![("jun".to_string(), false)],
            "jyut" => vec![("jut".to_string(), false)],
            _ => vec![],
        });
        apply_derive(&mut forms, |x| {
            let b = x.as_bytes();
            if b.len() >= 3 && b"zcstlnkgdj".contains(&b[0]) && &b[1..3] == b"yu" {
                let tail = &x[3..];
                if tail.is_empty() || tail == "n" || tail == "t" {
                    return vec![(format!("{}y{tail}", b[0] as char), false)];
                }
            }
            vec![]
        });
    }

    // --- Group E: zero-chain HK initials (excludes sy/cy/zy to avoid shy/chy/tsy/shyu/chyu/tsyu) ---
    apply_derive(&mut forms, |x| {
        let b = x.as_bytes();
        if b.len() >= 2 && b[0] == b's' && b[1] != b'h' && b[1] != b'y' {
            return vec![(format!("sh{}", &x[1..]), false)];
        }
        vec![]
    });
    apply_derive(&mut forms, |x| {
        let b = x.as_bytes();
        if b.len() >= 2 && b[0] == b'c' && b[1] != b'h' && b[1] != b'y' {
            let rest = &x[1..];
            return vec![(format!("ch{rest}"), false), (format!("ts{rest}"), false)];
        }
        vec![]
    });
    apply_derive(&mut forms, |x| {
        let b = x.as_bytes();
        if b.len() >= 2 && b[0] == b'z' && b[1] != b'y' {
            let rest = &x[1..];
            return vec![(format!("ch{rest}"), false), (format!("ts{rest}"), false)];
        }
        vec![]
    });
    if has_tone {
        apply_derive(&mut forms, |x| match x {
            "si" => vec![("sze".to_string(), false)],
            "zi" => vec![("tsz".to_string(), false)],
            "ji" => vec![("yee".to_string(), true)],
            _ => vec![],
        });
    }

    forms
}

/// Derive all surface forms (both untoned and tone-keyed) plus derived initial letters.
pub fn derive_syllable(toned_syl: &str) -> (Vec<DerivedForm>, Vec<char>) {
    let (untoned, tone) = split_tone(toned_syl.trim());
    let has_tone = tone > 0;
    let map = derive_untoned(untoned, has_tone);
    let tone_suffix = tone_digit_to_suffix(tone);

    let mut out = Vec::with_capacity(map.len() * if has_tone { 2 } else { 1 });
    let mut initials = Vec::new();
    for (surf, fuzzy_ee) in map {
        if let Some(ch) = surf.chars().next() {
            if !initials.contains(&ch) {
                initials.push(ch);
            }
        }
        if has_tone {
            out.push(DerivedForm {
                surface: format!("{surf}{tone_suffix}"),
                tone_suffix,
                tone,
                is_fuzzy_ee: fuzzy_ee,
            });
        }
        out.push(DerivedForm {
            surface: surf,
            tone_suffix: "",
            tone: 0,
            is_fuzzy_ee: fuzzy_ee,
        });
    }
    initials.sort_unstable();
    (out, initials)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_zero_chain_rules() {
        let m = |s| derive_untoned(s, true);
        // zyu / jyu / keoi / seoi clean rules
        assert!(!m("zyu").contains_key("zoo"));
        assert!(!m("zyu").contains_key("choo"));
        assert!(!m("zyu").contains_key("tsoo"));
        assert!(m("zyu").contains_key("chu"));
        assert!(m("zyu").contains_key("chue"));
        assert!(!m("jyu").contains_key("joo"));
        assert!(!m("jyu").contains_key("ye"));
        assert!(m("jyu").contains_key("yue"));
        assert!(!m("jyun").contains_key("yen"));
        assert!(!m("jyut").contains_key("yet"));
        assert!(!m("syu").contains_key("shy"));
        assert!(!m("keoi").contains_key("kwui"));
        assert!(m("keoi").contains_key("kui"));
        assert!(!m("seoi").contains_key("soey"));
        assert!(!m("seoi").contains_key("shoey"));
        assert!(m("seoi").contains_key("shui"));
        assert!(m("seoi").contains_key("sui"));
        // -eon / -eot / -yun / -yut additions
        assert!(m("ceot").contains_key("chut"));
        assert!(m("seot").contains_key("shut"));
        assert!(m("ceon").contains_key("chun"));
        assert!(m("ceon").contains_key("tsun"));
        assert!(m("seon").contains_key("shun"));
        assert!(m("leon").contains_key("lun"));
        assert!(m("leot").contains_key("lut"));
        assert!(m("deon").contains_key("dun"));
        assert!(m("dyun").contains_key("duen"));
        assert!(m("dyut").contains_key("duet"));
        assert!(m("hyun").contains_key("huen"));
        assert!(m("hyut").contains_key("huet"));
        // ng->o does NOT produce qo
        assert!(!m("ngo").contains_key("qo"));
        assert!(m("o").contains_key("qo"));
        // z/c/s/j excluded from u->oo
        assert!(!m("zu").contains_key("zoo"));
        assert!(m("fu").contains_key("foo"));
        // fuzzy_ee tagging
        assert_eq!(m("mei").get("mee"), Some(&true));
        assert_eq!(m("mei").get("mei"), Some(&false));
    }
}
