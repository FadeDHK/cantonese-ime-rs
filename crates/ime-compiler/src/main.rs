//! Offline dictionary compiler: converts Rime Cantonese/English/Emoji/Predict
//! source files into a fast binary `jyutime.dat` bundle.

use ime_core::algebra::{derive_syllable, split_tone};
use ime_core::dict::{
    has_cjk, BundleBuilder, CodeGroup, CompactAbbrev, CompactEnglish, CompactPhrase,
    SyllableTarget, PHRASE_FLAG_PURE_CJK,
};
use ime_core::predict::is_mandarin_pred;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut rime_dir = PathBuf::from("/Users/itsupport/Library/Rime");
    let mut out_path = PathBuf::from("data/jyutime.dat");

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--rime-dir" => {
                if let Some(v) = args.get(i + 1) {
                    rime_dir = PathBuf::from(v);
                    i += 1;
                }
            }
            "--out" => {
                if let Some(v) = args.get(i + 1) {
                    out_path = PathBuf::from(v);
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    println!("Compiling JyutIME dictionary from {} ...", rime_dir.display());
    let bundle = compile(&rime_dir).expect("compilation failed");
    bundle.save_to_file(&out_path).expect("save failed");
    let size = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    println!(
        "Done! Wrote {} ({:.2} MB)\n  canonical toned syllables: {}\n  derived surface keys:      {}\n  phrases:                   {}\n  abbrev_phrases:            {}\n  custom_phrases keys:       {}\n  hk_places keys:            {}\n  english entries:           {}\n  emoji entries:             {}\n  hk_variants:               {}\n  hk_predict heads:          {}\n  bigram_predict heads:      {}\n  symbols keys:              {}",
        out_path.display(),
        size as f64 / (1024.0 * 1024.0),
        bundle.canonical_toned_syllables.len(),
        bundle.syllable_map.len(),
        bundle.phrases.len(),
        bundle.abbrev_phrases.len(),
        bundle.custom_phrases.len(),
        bundle.hk_places.len(),
        bundle.english.len(),
        bundle.emoji_map.len(),
        bundle.hk_variants.len(),
        bundle.hk_predict.len(),
        bundle.bigram_predict.len(),
        bundle.symbols.len(),
    );
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))
}

fn parse_pct_weight(col: &str) -> u32 {
    let s = col.trim();
    if let Some(pct) = s.strip_suffix('%') {
        if let Ok(v) = pct.trim().parse::<f64>() {
            return (v * 100.0).round().max(0.0) as u32;
        }
    }
    s.parse::<u32>().unwrap_or(0)
}

type BigramHead = (String, u32, Vec<(String, u32)>);

fn compile(rime_dir: &Path) -> Result<BundleBuilder, String> {
    let mut bundle = BundleBuilder::default();

    // 1. essay-cantonese.txt -> frequency map + bigram predictor fallback
    let essay_raw = read_text(&rime_dir.join("essay-cantonese.txt"))?;
    let mut essay_freq: HashMap<String, u32> = HashMap::with_capacity(280_000);
    let mut bg_acc: HashMap<String, Vec<(String, u32)>> = HashMap::new();
    for line in essay_raw.lines() {
        let mut parts = line.split('\t');
        let (Some(w), Some(f_str)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Ok(freq) = f_str.trim().parse::<u32>() else {
            continue;
        };
        if freq == 0 {
            continue;
        }
        essay_freq.insert(w.to_string(), freq);

        // Mine clean HK bigram tails (head = 1st char, tail = remaining 1..=2 chars)
        let char_count = w.chars().count();
        if (2..=3).contains(&char_count) && freq >= 500 {
            let mut chs = w.chars();
            let head = chs.next().unwrap().to_string();
            let tail: String = chs.collect();
            if !is_mandarin_pred(&tail) && tail.chars().all(|c| (c as u32) >= 0x3400) {
                bg_acc.entry(head).or_default().push((tail, freq));
            }
        }
    }
    let mut bg_heads: Vec<BigramHead> = bg_acc
        .into_iter()
        .map(|(h, mut v)| {
            v.sort_by_key(|a| std::cmp::Reverse(a.1));
            v.truncate(8);
            let max_f = v.first().map(|x| x.1).unwrap_or(0);
            (h, max_f, v)
        })
        .collect();
    bg_heads.sort_by_key(|a| std::cmp::Reverse(a.1));
    bg_heads.truncate(2500);
    for (h, _, v) in bg_heads {
        bundle
            .bigram_predict
            .insert(h, v.into_iter().map(|(t, _)| t).collect());
    }

    // 2. jyut6ping3.chars.dict.yaml -> canonical syllables + char readings + single-char phrases
    // Also read top 3 readings per char so 2-char phrases like 未聽 cover both `mei teng` and `mei ting`.
    let chars_raw = read_text(&rime_dir.join("jyut6ping3.chars.dict.yaml"))?;
    let mut canonical_toned_set: HashSet<String> = HashSet::new();
    let mut char_readings: HashMap<char, Vec<(String, u8, u32)>> = HashMap::new();
    // Dedup map for phrases: (code, text) -> (tones, weight)
    let mut phrase_map: HashMap<(String, String), (Vec<u8>, u32)> = HashMap::with_capacity(400_000);
    let mut in_body = false;

    for line in chars_raw.lines() {
        let s = line.trim();
        if s == "..." {
            in_body = true;
            continue;
        }
        if !in_body || s.is_empty() || s.starts_with('#') {
            continue;
        }
        let mut cols = line.split('\t');
        let (Some(col0), Some(col1)) = (cols.next(), cols.next()) else {
            continue;
        };
        let col2 = cols.next();
        let ch_str = col0.trim();
        let rd = col1.trim();
        if ch_str.is_empty() || rd.is_empty() {
            continue;
        }
        let (untoned, tone) = split_tone(rd);
        if untoned.is_empty() || !untoned.bytes().all(|b| b.is_ascii_lowercase()) {
            continue;
        }
        canonical_toned_set.insert(rd.to_string());

        let pct = col2.map(parse_pct_weight).unwrap_or(10_000);
        let is_zero_pct = col2.is_some_and(|c| c.trim() == "0%");
        let base_freq = essay_freq.get(ch_str).copied().unwrap_or(10);
        let weight = if is_zero_pct {
            (base_freq / 20).max(1)
        } else {
            ((base_freq as u64) * (pct.max(100) as u64) / 10_000).max(1) as u32
        };

        if ch_str.chars().count() == 1 {
            let ch = ch_str.chars().next().unwrap();
            if !is_zero_pct {
                char_readings
                    .entry(ch)
                    .or_default()
                    .push((untoned.to_string(), tone, pct));
            }
        }
        let entry = phrase_map
            .entry((untoned.to_string(), ch_str.to_string()))
            .or_insert_with(|| (vec![tone], 0));
        if weight > entry.1 {
            entry.0 = vec![tone];
            entry.1 = weight;
        }
    }

    for v in char_readings.values_mut() {
        v.sort_by_key(|a| std::cmp::Reverse(a.2));
        // Deduplicate by untoned syllable keeping highest pct
        let mut seen_u = HashSet::new();
        v.retain(|(u, _, _)| seen_u.insert(u.clone()));
        v.truncate(3);
    }

    // 3. Explicit-code dictionaries: words, extended, lettered
    for (filename, default_wt, boost_exact) in [
        ("jyut6ping3.words.dict.yaml", 120u32, false),
        ("jyut6ping3.lettered.dict.yaml", 60u32, false),
        ("jyut6ping3.extended.dict.yaml", 250_000u32, true),
    ] {
        let p = rime_dir.join(filename);
        if !p.is_file() {
            continue;
        }
        let raw = read_text(&p)?;
        let mut body = false;
        for line in raw.lines() {
            let s = line.trim();
            if s == "..." {
                body = true;
                continue;
            }
            if !body || s.is_empty() || s.starts_with('#') {
                continue;
            }
            let mut cols = line.split('\t');
            let (Some(col0), Some(col1)) = (cols.next(), cols.next()) else {
                continue;
            };
            let col2 = cols.next();
            let word = col0.trim();
            let raw_code = col1.trim();
            if word.is_empty() || raw_code.is_empty() {
                continue;
            }
            // Skip bare single-letter ASCII placeholders from lettered.dict.yaml polluting Cantonese sentences
            if filename == "jyut6ping3.lettered.dict.yaml"
                && word.len() == 1
                && word.is_ascii()
            {
                continue;
            }
            let mut untoned_parts = Vec::new();
            let mut tones = Vec::new();
            let mut ok = true;
            for tok in raw_code.split_whitespace() {
                let (u, t) = split_tone(tok);
                if u.is_empty() || !u.bytes().all(|b| b.is_ascii_lowercase()) {
                    ok = false;
                    break;
                }
                canonical_toned_set.insert(tok.to_string());
                untoned_parts.push(u.to_string());
                tones.push(t);
            }
            if !ok || untoned_parts.is_empty() {
                continue;
            }
            let code = untoned_parts.join(" ");
            let explicit_wt = col2.and_then(|c| c.trim().parse::<u32>().ok());
            let weight = explicit_wt
                .or_else(|| essay_freq.get(word).copied())
                .unwrap_or(default_wt);
            let e = phrase_map
                .entry((code, word.to_string()))
                .or_insert_with(|| (tones.clone(), 0));
            if boost_exact || weight > e.1 {
                e.0 = tones;
                e.1 = e.1.max(weight);
            }
        }
    }

    // 3b. Built-in high-frequency everyday HK spoken Cantonese phrases (`啲咩`, `做咩`, `點算`, ...)
    // Only upgrades weight when higher; never lowers existing explicit dictionary weights.
    const HK_SPOKEN_EXTRAS: &[(&str, &str, u32)] = &[
        ("啲咩", "di1 me1", 460_000),
        ("做咩", "zou6 me1", 460_000),
        ("點算", "dim2 syun3", 420_000),
        ("點知", "dim2 zi1", 420_000),
        ("點會", "dim2 wui5", 420_000),
        ("點樣", "dim2 joeng2", 450_000),
        ("咁樣", "gam2 joeng2", 450_000),
        ("咁多", "gam3 do1", 440_000),
        ("咁少", "gam3 siu2", 380_000),
        ("咁好", "gam3 hou2", 420_000),
        ("咁快", "gam3 faai3", 400_000),
        ("咁慢", "gam3 maan6", 380_000),
        ("咁貴", "gam3 gwai3", 380_000),
        ("咁平", "gam3 peng4", 380_000),
        ("咁大", "gam3 daai6", 400_000),
        ("咁細", "gam3 sai3", 380_000),
        ("咁靚", "gam3 leng3", 400_000),
        ("咁正", "gam3 zeng3", 400_000),
        ("咁勁", "gam3 ging6", 400_000),
        ("呢個", "ni1 go3", 450_000),
        ("呢個", "nei1 go3", 450_000),
        ("嗰個", "go2 go3", 440_000),
        ("呢啲", "ni1 di1", 450_000),
        ("呢啲", "nei1 di1", 450_000),
        ("嗰啲", "go2 di1", 440_000),
        ("呢度", "ni1 dou6", 440_000),
        ("呢度", "nei1 dou6", 440_000),
        ("嗰度", "go2 dou6", 430_000),
        ("邊個", "bin1 go3", 440_000),
        ("邊度", "bin1 dou6", 440_000),
        ("幾多", "gei2 do1", 440_000),
        ("幾時", "gei2 si4", 440_000),
        ("喺度", "hai2 dou6", 440_000),
        ("喺屋企", "hai2 uk1 kei2", 400_000),
        ("喺公司", "hai2 gung1 si1", 400_000),
        ("有啲", "jau5 di1", 440_000),
        ("有嘢", "jau5 je5", 420_000),
        ("有事", "jau5 si6", 400_000),
        ("冇所謂", "mou5 so2 wai6", 420_000),
        ("冇辦法", "mou5 baan6 faat3", 420_000),
        ("冇理由", "mou5 lei5 jau4", 400_000),
        ("冇計", "mou5 gai3", 400_000),
        ("冇錯", "mou5 co3", 420_000),
        ("冇事", "mou5 si6", 420_000),
        ("唔緊要", "m4 gan2 jiu3", 420_000),
        ("唔怪得", "m4 gwaai3 dak1", 400_000),
        ("唔通", "m4 tung1", 400_000),
        ("使唔使", "sai2 m4 sai2", 420_000),
        ("洗唔洗", "sai2 m4 sai2", 410_000),
        ("得唔得", "dak1 m4 dak1", 430_000),
        ("去唔去", "heoi3 m4 heoi3", 420_000),
        ("食唔食", "sik6 m4 sik6", 410_000),
        ("睇唔睇", "tai2 m4 tai2", 400_000),
        ("知唔知", "zi1 m4 zi1", 420_000),
        ("係唔係", "hai6 m4 hai6", 430_000),
        ("等陣", "dang2 zan6", 420_000),
        ("搞掂", "gaau2 dim6", 430_000),
        ("搞錯", "gaau2 co3", 410_000),
        ("睇下", "tai2 haa5", 440_000),
        ("試下", "si3 haa5", 440_000),
        ("幫手", "bong1 sau2", 420_000),
        ("講真", "gong2 zan1", 420_000),
        ("即係", "zik1 hai6", 440_000),
        ("好似", "hou2 ci5", 440_000),
        ("仲有", "zung6 jau5", 440_000),
        ("同埋", "tung4 maai4", 440_000),
        ("跟住", "gan1 zyu6", 430_000),
        ("頭先", "tau4 sin1", 430_000),
        ("陣間", "zan6 gaan1", 430_000),
        ("晏晝", "aan3 zau3", 410_000),
        ("今晚", "gam1 maan5", 430_000),
        ("聽日", "ting1 jat6", 440_000),
        ("尋日", "cam4 jat6", 420_000),
        ("琴日", "kam4 jat6", 430_000),
        ("返工", "faan1 gung1", 440_000),
        ("放工", "fong3 gung1", 430_000),
        ("返屋企", "faan1 uk1 kei2", 430_000),
        ("食飯", "sik6 faan6", 440_000),
        ("飲茶", "jam2 caa4", 420_000),
        ("行街", "haang4 gaai1", 420_000),
        ("出街", "ceot1 gaai1", 420_000),
        ("買嘢", "maai5 je5", 420_000),
        ("搵嘢", "wan2 je5", 410_000),
        ("打機", "daa2 gei1", 420_000),
        ("睇戲", "tai2 hei3", 420_000),
        ("瞓覺", "fan3 gaau3", 430_000),
        ("沖涼", "cung1 loeng4", 420_000),
        ("搭車", "daap3 ce1", 420_000),
        ("搭地鐵", "daap3 dei6 tit3", 420_000),
        ("搭巴士", "daap3 baa1 si2", 410_000),
        ("搭的士", "daap3 dik1 si2", 420_000),
    ];
    for &(word, raw_code, weight) in HK_SPOKEN_EXTRAS {
        let mut untoned_parts = Vec::new();
        let mut tones = Vec::new();
        for tok in raw_code.split_whitespace() {
            let (u, t) = split_tone(tok);
            canonical_toned_set.insert(tok.to_string());
            untoned_parts.push(u);
            tones.push(t);
        }
        let code = untoned_parts.join(" ");
        let e = phrase_map
            .entry((code, word.to_string()))
            .or_insert_with(|| (tones.clone(), 0));
        if weight > e.1 {
            e.0 = tones;
            e.1 = weight;
        }
    }

    // 4. Bare-word dictionaries: phrase, maps (auto-encode using primary char readings)
    for filename in ["jyut6ping3.phrase.dict.yaml", "jyut6ping3.maps.dict.yaml"] {
        let p = rime_dir.join(filename);
        if !p.is_file() {
            continue;
        }
        let raw = read_text(&p)?;
        let mut body = false;
        for line in raw.lines() {
            let s = line.trim();
            if s == "..." {
                body = true;
                continue;
            }
            if !body || s.is_empty() || s.starts_with('#') {
                continue;
            }
            let word = line.split('\t').next().unwrap_or("").trim();
            if word.is_empty() {
                continue;
            }
            let ch_count = word.chars().count();
            let wt = essay_freq.get(word).copied().unwrap_or(0);
            // Keep all phrases <= 6 chars or any phrase with essay frequency >= 100
            if ch_count > 6 && wt < 100 {
                continue;
            }
            if ch_count < 2 {
                continue;
            }
            // Build primary reading combination (and at most 1 secondary reading for short words)
            let mut syl_opts: Vec<&[(String, u8, u32)]> = Vec::with_capacity(ch_count);
            let mut all_found = true;
            for ch in word.chars() {
                if let Some(opts) = char_readings.get(&ch) {
                    syl_opts.push(opts.as_slice());
                } else {
                    all_found = false;
                    break;
                }
            }
            if !all_found {
                continue;
            }
            let final_wt = if wt > 0 { wt } else { 80 };
            if ch_count == 2 {
                for r0 in syl_opts[0].iter().take(2) {
                    for r1 in syl_opts[1].iter().take(3) {
                        let code = format!("{} {}", r0.0, r1.0);
                        let tones = vec![r0.1, r1.1];
                        let e = phrase_map
                            .entry((code, word.to_string()))
                            .or_insert_with(|| (tones.clone(), 0));
                        if final_wt > e.1 {
                            e.0 = tones;
                            e.1 = final_wt;
                        }
                    }
                }
            } else {
                let primary_code: String = syl_opts
                    .iter()
                    .map(|o| o[0].0.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let primary_tones: Vec<u8> = syl_opts.iter().map(|o| o[0].1).collect();
                let e = phrase_map
                    .entry((primary_code, word.to_string()))
                    .or_insert_with(|| (primary_tones.clone(), 0));
                if final_wt > e.1 {
                    e.0 = primary_tones;
                    e.1 = final_wt;
                }
            }
        }
    }

    // 5. Build syllable_map & local abbrev_map from all canonical toned syllables
    let mut canonical_list: Vec<String> = canonical_toned_set.into_iter().collect();
    canonical_list.sort();
    let mut sym_dedup: BTreeMap<String, HashSet<(String, u8)>> = BTreeMap::new();
    let mut abbrev_dedup: BTreeMap<char, HashSet<String>> = BTreeMap::new();

    for toned in &canonical_list {
        let (canon_u, _) = split_tone(toned);
        let (forms, initials) = derive_syllable(toned);
        for init in initials {
            abbrev_dedup
                .entry(init)
                .or_default()
                .insert(canon_u.to_string());
        }
        for df in forms {
            let key_pair = (canon_u.to_string(), df.tone);
            let list = bundle.syllable_map.entry(df.surface.clone()).or_default();
            let seen = sym_dedup.entry(df.surface).or_default();
            if seen.insert(key_pair) {
                list.push(SyllableTarget {
                    canonical: canon_u.to_string(),
                    tone: df.tone,
                    is_fuzzy_ee: df.is_fuzzy_ee,
                });
            } else if !df.is_fuzzy_ee {
                // If a non-fuzzy rule produces the same surface->canonical, clear fuzzy flag
                if let Some(existing) = list
                    .iter_mut()
                    .find(|t| t.canonical == canon_u && t.tone == df.tone)
                {
                    existing.is_fuzzy_ee = false;
                }
            }
        }
    }
    let mut abbrev_map: BTreeMap<char, Vec<String>> = BTreeMap::new();
    for (ch, set) in abbrev_dedup {
        let mut v: Vec<String> = set.into_iter().collect();
        v.sort();
        abbrev_map.insert(ch, v);
    }
    bundle.canonical_toned_syllables = canonical_list;

    // 6. Finalize flat-arena `code_groups` + `phrases` and pre-index top 2–3 char `abbrev_phrases`
    let mut canon_initials: HashMap<String, Vec<char>> = HashMap::new();
    for (&ch, cands) in &abbrev_map {
        for c in cands {
            canon_initials.entry(c.clone()).or_default().push(ch);
        }
    }
    for v in canon_initials.values_mut() {
        v.sort_unstable();
        v.dedup();
    }

    let mut abbrev_buckets: HashMap<String, Vec<(String, u32)>> = HashMap::new();
    let mut raw_phrases: Vec<(String, String, Vec<u8>, u32)> = Vec::with_capacity(phrase_map.len());
    for ((code, text), (tones, weight)) in phrase_map {
        // Index 2–3 syllable high-frequency phrases for fast initial-abbrev search (`hh`, `ss`, `yl`, `mk`, `tst`)
        let parts: Vec<&str> = code.split(' ').collect();
        if (parts.len() == 2 || parts.len() == 3) && weight >= 800 {
            let mut combos = vec![String::new()];
            let mut ok = true;
            for part in &parts {
                let Some(inits) = canon_initials.get(*part) else {
                    ok = false;
                    break;
                };
                let mut next = Vec::with_capacity(combos.len() * inits.len());
                for prefix in &combos {
                    for &ic in inits.iter().take(2) {
                        let mut s = prefix.clone();
                        s.push(ic);
                        next.push(s);
                    }
                }
                if next.len() > 8 {
                    next.truncate(8);
                }
                combos = next;
            }
            if ok {
                for ab in combos {
                    abbrev_buckets.entry(ab).or_default().push((text.clone(), weight));
                }
            }
        }
        raw_phrases.push((code, text, tones, weight));
    }
    raw_phrases.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.3.cmp(&a.3)));

    // Pack phrases into flat UTF-8 arenas grouped by exact `code`
    let mut code_arena = Vec::with_capacity(3 * 1024 * 1024);
    let mut text_arena = Vec::with_capacity(4 * 1024 * 1024);
    let mut code_groups: Vec<CodeGroup> = Vec::with_capacity(raw_phrases.len() / 3);
    let mut phrases: Vec<CompactPhrase> = Vec::with_capacity(raw_phrases.len());
    let mut text_intern: HashMap<String, (u32, u16)> = HashMap::with_capacity(raw_phrases.len());

    let mut idx = 0usize;
    while idx < raw_phrases.len() {
        let code = raw_phrases[idx].0.as_str();
        let code_off = code_arena.len() as u32;
        let code_len = u16::try_from(code.len()).unwrap_or(u16::MAX);
        if code.len() > u16::MAX as usize {
            idx += 1;
            continue;
        }
        code_arena.extend_from_slice(code.as_bytes());
        let group_start = phrases.len() as u32;
        let mut group_count = 0usize;
        while idx < raw_phrases.len() && raw_phrases[idx].0 == code {
            let (_, ref text, ref tones, weight) = raw_phrases[idx];
            if text.len() <= u16::MAX as usize && group_count < u16::MAX as usize {
                let (text_off, text_len) = if let Some(&v) = text_intern.get(text) {
                    v
                } else {
                    let off = text_arena.len() as u32;
                    text_arena.extend_from_slice(text.as_bytes());
                    let v = (off, text.len() as u16);
                    text_intern.insert(text.clone(), v);
                    v
                };
                let flags = if has_cjk(text) && !text.bytes().any(|b| b.is_ascii_alphanumeric()) {
                    PHRASE_FLAG_PURE_CJK
                } else {
                    0
                };
                let (tone_len, tones_packed) = CompactPhrase::pack_tones(tones);
                phrases.push(CompactPhrase {
                    text_off,
                    text_len,
                    flags,
                    tone_len,
                    weight,
                    tones_packed,
                });
                group_count += 1;
            }
            idx += 1;
        }
        if group_count > 0 {
            code_groups.push(CodeGroup {
                code_off,
                code_len,
                count: group_count as u16,
                start: group_start,
            });
        }
    }
    bundle.code_arena = code_arena;
    bundle.text_arena = text_arena;
    bundle.code_groups = code_groups;
    bundle.phrases = phrases;

    // Pack 2–3 char initial abbreviations into flat UTF-8 arena
    let mut raw_abbrevs: Vec<(String, String, u32)> = Vec::new();
    for (ab, mut items) in abbrev_buckets {
        if ab.len() > 3 {
            continue;
        }
        items.sort_by_key(|a| std::cmp::Reverse(a.1));
        let mut seen_t = HashSet::new();
        for (txt, wt) in items {
            if seen_t.insert(txt.clone()) {
                raw_abbrevs.push((ab.clone(), txt, wt));
                if seen_t.len() >= 18 {
                    break;
                }
            }
        }
    }
    raw_abbrevs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.2.cmp(&a.2)));
    let mut abbrev_arena = Vec::with_capacity(128 * 1024);
    let mut abbrev_intern: HashMap<String, (u32, u16)> = HashMap::new();
    let mut abbrev_phrases: Vec<CompactAbbrev> = Vec::with_capacity(raw_abbrevs.len());
    for (ab, txt, weight) in raw_abbrevs {
        if txt.len() > u16::MAX as usize {
            continue;
        }
        let mut ab_bytes = [0u8; 3];
        ab_bytes[..ab.len()].copy_from_slice(ab.as_bytes());
        let (text_off, text_len) = if let Some(&v) = abbrev_intern.get(&txt) {
            v
        } else {
            let off = abbrev_arena.len() as u32;
            abbrev_arena.extend_from_slice(txt.as_bytes());
            let v = (off, txt.len() as u16);
            abbrev_intern.insert(txt, v);
            v
        };
        abbrev_phrases.push(CompactAbbrev {
            abbrev: ab_bytes,
            abbrev_len: ab.len() as u8,
            text_off,
            text_len,
            _pad: 0,
            weight,
        });
    }
    bundle.abbrev_arena = abbrev_arena;
    bundle.abbrev_phrases = abbrev_phrases;

    // 7. custom_phrase.txt & hk_places.txt
    bundle.custom_phrases = load_simple_table(&rime_dir.join("custom_phrase.txt"))?;
    bundle.hk_places = load_simple_table(&rime_dir.join("hk_places.txt"))?;

    // 8. English dictionaries (`en_ext.dict.yaml` + `en.dict.yaml`) packed into flat arena
    let (en_arena, english) = load_english_dicts(rime_dir)?;
    bundle.en_arena = en_arena;
    bundle.english = english;

    // 9. opencc/emoji_cantonese.txt
    bundle.emoji_map = load_emoji(&rime_dir.join("opencc/emoji_cantonese.txt"))?;

    // 10. opencc/HKVariantsFull.txt (+ core t2hk defaults)
    bundle.hk_variants = load_hk_variants(&rime_dir.join("opencc/HKVariantsFull.txt"))?;

    // 11. lua/hk_predict_data.lua
    bundle.hk_predict = load_hk_predict(&rime_dir.join("lua/hk_predict_data.lua"))?;

    // 12. symbols_cantonese.yaml
    bundle.symbols = load_symbols(&rime_dir.join("symbols_cantonese.yaml"))?;

    Ok(bundle)
}

fn load_simple_table(path: &Path) -> Result<HashMap<String, Vec<(String, u32)>>, String> {
    let mut map: HashMap<String, Vec<(String, u32)>> = HashMap::new();
    if !path.is_file() {
        return Ok(map);
    }
    for line in read_text(path)?.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let mut cols = line.split('\t');
        let (Some(col0), Some(col1)) = (cols.next(), cols.next()) else {
            continue;
        };
        let text = col0.trim().to_string();
        let code = col1.trim().to_lowercase();
        let wt = cols.next().and_then(|c| c.trim().parse::<u32>().ok()).unwrap_or(100);
        if !text.is_empty() && !code.is_empty() {
            map.entry(code).or_default().push((text, wt));
        }
    }
    for v in map.values_mut() {
        v.sort_by_key(|a| std::cmp::Reverse(a.1));
    }
    Ok(map)
}

fn load_english_dicts(rime_dir: &Path) -> Result<(Vec<u8>, Vec<CompactEnglish>), String> {
    let mut dedup: HashMap<(String, String), u32> = HashMap::new();
    let mut add_entry = |key_raw: &str, text: &str, wt: u32| {
        let k = key_raw.to_lowercase();
        if k.is_empty() || text.is_empty() {
            return;
        }
        dedup
            .entry((k, text.to_string()))
            .and_modify(|cur| *cur = (*cur).max(wt))
            .or_insert(wt);
        // Also add stripped-punctuation alias (e.g. `DALL-E` -> `dalle`, `C++` -> `cpp`)
        let stripped: String = key_raw
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_lowercase();
        if !stripped.is_empty() && stripped != key_raw.to_lowercase() {
            dedup
                .entry((stripped, text.to_string()))
                .and_modify(|cur| *cur = (*cur).max(wt.saturating_sub(1)))
                .or_insert(wt.saturating_sub(1));
        }
    };

    for (rel, base_wt) in [
        ("en_dicts/en_ext.dict.yaml", 5000u32),
        ("en_dicts/en.dict.yaml", 4000u32),
    ] {
        let p = rime_dir.join(rel);
        if !p.is_file() {
            continue;
        }
        let mut body = false;
        let mut idx = 0u32;
        for line in read_text(&p)?.lines() {
            let s = line.trim();
            if s == "..." {
                body = true;
                continue;
            }
            if !body || s.is_empty() || s.starts_with('#') {
                continue;
            }
            let mut cols = line.split('\t');
            let text = cols.next().unwrap_or("").trim();
            let code = cols.next().map(str::trim).unwrap_or(text);
            let wt = cols
                .next()
                .and_then(|c| c.trim().parse::<u32>().ok())
                .unwrap_or_else(|| base_wt.saturating_sub(idx / 40));
            idx += 1;
            add_entry(code, text, wt);
            // Make sure exact `text` also indexes if different from `code`
            if text != code {
                add_entry(text, text, wt);
            }
        }
    }

    let mut raw: Vec<(String, String, u32)> = dedup
        .into_iter()
        .map(|((key_lower, text), weight)| (key_lower, text, weight))
        .collect();
    raw.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.2.cmp(&a.2)));

    let mut arena = Vec::with_capacity(512 * 1024);
    let mut intern: HashMap<String, (u32, u16)> = HashMap::with_capacity(raw.len());
    let mut out: Vec<CompactEnglish> = Vec::with_capacity(raw.len());
    for (key_lower, text, weight) in raw {
        if key_lower.len() > u16::MAX as usize || text.len() > u16::MAX as usize {
            continue;
        }
        let (key_off, key_len) = if let Some(&v) = intern.get(&key_lower) {
            v
        } else {
            let off = arena.len() as u32;
            arena.extend_from_slice(key_lower.as_bytes());
            let v = (off, key_lower.len() as u16);
            intern.insert(key_lower.clone(), v);
            v
        };
        let (text_off, text_len) = if text == key_lower {
            (key_off, key_len)
        } else if let Some(&v) = intern.get(&text) {
            v
        } else {
            let off = arena.len() as u32;
            arena.extend_from_slice(text.as_bytes());
            let v = (off, text.len() as u16);
            intern.insert(text, v);
            v
        };
        out.push(CompactEnglish {
            key_off,
            key_len,
            text_len,
            text_off,
            weight,
        });
    }
    Ok((arena, out))
}

fn load_emoji(path: &Path) -> Result<HashMap<String, Vec<String>>, String> {
    let mut map = HashMap::new();
    if !path.is_file() {
        return Ok(map);
    }
    for line in read_text(path)?.lines() {
        let Some((k, v)) = line.split_once('\t') else {
            continue;
        };
        let key = k.trim();
        let emojis: Vec<String> = v
            .split_whitespace()
            .filter(|tok| *tok != key)
            .map(|s| s.to_string())
            .collect();
        if !key.is_empty() && !emojis.is_empty() {
            map.insert(key.to_string(), emojis);
        }
    }
    Ok(map)
}

fn load_hk_variants(path: &Path) -> Result<HashMap<char, char>, String> {
    let mut map = HashMap::new();
    // Core Hong Kong Traditional defaults (OpenCC t2hk subset)
    for (src, dst) in [
        ('僞', '偽'),
        ('兌', '兑'),
        ('叄', '叁'),
        ('啓', '啟'),
        ('喫', '吃'),
        ('悅', '悦'),
        ('戶', '户'),
        ('搵', '揾'),
        ('擡', '抬'),
        ('敘', '敍'),
        ('溫', '温'),
        ('溼', '濕'),
        ('爲', '為'),
        ('癡', '痴'),
        ('祕', '秘'),
        ('稅', '税'),
        ('臺', '台'),
        ('脫', '脱'),
        ('衆', '眾'),
        ('衛', '衞'),
        ('說', '説'),
        ('閱', '閲'),
        ('銳', '鋭'),
        ('鉤', '鈎'),
        ('鉢', '缽'),
        ('蘊', '藴'),
        ('蔥', '葱'),
        ('臥', '卧'),
        ('脣', '唇'),
        ('纔', '才'),
    ] {
        map.insert(src, dst);
    }
    if path.is_file() {
        for line in read_text(path)?.lines() {
            let Some((k, v)) = line.split_once('\t') else {
                continue;
            };
            let Some(src) = k.trim().chars().next() else {
                continue;
            };
            if k.trim().chars().count() != 1 {
                continue;
            }
            if let Some(first) = v.split_whitespace().next() {
                if first.chars().count() == 1 {
                    let dst = first.chars().next().unwrap();
                    if dst != src {
                        map.entry(src).or_insert(dst);
                    }
                }
            }
        }
    }
    Ok(map)
}

fn load_hk_predict(path: &Path) -> Result<HashMap<String, Vec<String>>, String> {
    let mut map = HashMap::new();
    if !path.is_file() {
        return Ok(map);
    }
    for line in read_text(path)?.lines() {
        let s = line.trim();
        let Some(rest) = s.strip_prefix("[\"") else {
            continue;
        };
        let Some((key, after_key)) = rest.split_once("\"]") else {
            continue;
        };
        let Some(brace_start) = after_key.find('{') else {
            continue;
        };
        let Some(brace_end) = after_key.rfind('}') else {
            continue;
        };
        let inner = &after_key[brace_start + 1..brace_end];
        let mut vals = Vec::new();
        let mut in_q = false;
        let mut buf = String::new();
        for ch in inner.chars() {
            if ch == '"' {
                if in_q {
                    vals.push(std::mem::take(&mut buf));
                }
                in_q = !in_q;
            } else if in_q {
                buf.push(ch);
            }
        }
        if !key.is_empty() && !vals.is_empty() {
            map.insert(key.to_string(), vals);
        }
    }
    Ok(map)
}

fn load_symbols(path: &Path) -> Result<HashMap<String, Vec<String>>, String> {
    let mut map = HashMap::new();
    if !path.is_file() {
        return Ok(map);
    }
    for line in read_text(path)?.lines() {
        let s = line.trim();
        let Some(rest) = s.strip_prefix("'/") .or_else(|| s.strip_prefix("\"/")) else {
            continue;
        };
        let Some((code_part, val_part)) = rest.split_once(':') else {
            continue;
        };
        let code = code_part.trim_end_matches(&['\'', '"'][..]);
        let key = format!("/{code}");
        let rhs = val_part.trim();
        if !rhs.starts_with('[') || !rhs.ends_with(']') {
            continue;
        }
        // Parse YAML inline JSON-like string array cleanly
        let items: Vec<String> = serde_json::from_str::<Vec<String>>(rhs).unwrap_or_else(|_| {
            rhs[1..rhs.len() - 1]
                .split(',')
                .map(|t| t.trim().trim_matches(&['"', '\''][..]).to_string())
                .filter(|t| !t.is_empty())
                .collect()
        });
        if !items.is_empty() {
            map.insert(key, items);
        }
    }
    Ok(map)
}
