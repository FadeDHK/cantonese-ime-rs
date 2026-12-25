//! Exhaustive E2E test suite matching every verified case from our Rime test suite.

use chrono::Local;
use ime_core::algebra::derive_untoned;
use ime_core::{CompiledBundle, Config, Engine, KeyCode, KeyEvent, UserDb};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn load_engine() -> Engine {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dat = manifest.join("../../data/jyutime.dat");
    let t0 = Instant::now();
    let bundle = CompiledBundle::load_from_file(&dat).expect("failed to load jyutime.dat");
    let elapsed = t0.elapsed();
    assert!(
        elapsed.as_millis() < 2000,
        "load took too long: {elapsed:?}"
    );
    Engine::new(Arc::new(bundle), Config::default(), UserDb::in_memory())
}

fn type_str(eng: &mut Engine, s: &str) -> Vec<String> {
    eng.reset();
    for ch in s.chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    eng.state()
        .page_candidates
        .into_iter()
        .map(|c| c.text)
        .collect()
}

fn type_all_pages(eng: &mut Engine, s: &str, max_pages: usize) -> Vec<String> {
    eng.reset();
    for ch in s.chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    let mut all: Vec<String> = eng
        .state()
        .page_candidates
        .into_iter()
        .map(|c| c.text)
        .collect();
    for _ in 1..max_pages {
        if !eng.state().has_next_page {
            break;
        }
        eng.process_key(KeyEvent::key(KeyCode::PageDown));
        all.extend(eng.state().page_candidates.into_iter().map(|c| c.text));
    }
    all
}

#[test]
fn algebra_full_zero_chain_audit() {
    let eng = load_engine();
    let bundle = CompiledBundle::load_from_file(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/jyutime.dat"),
    )
    .unwrap();
    let _ = eng;
    let mut umap: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for toned in bundle.canonical_toned_syllables_iter() {
        let base = toned.trim_end_matches(|c: char| ('1'..='6').contains(&c));
        let has_tone = base.len() < toned.len();
        for (surf, _fuzzy) in derive_untoned(base, has_tone) {
            umap.entry(surf).or_default().insert(base.to_string());
        }
    }

    // Forbidden chain-reaction keys MUST be empty! (`yen` may only come from lettered `Yen jen1`, never `jyun`)
    for bad in [
        "zoo", "choo", "tsoo", "joo", "yet", "yn", "shy", "chy", "tsy", "chyu", "tsyu", "shyu",
    ] {
        assert!(
            !umap.contains_key(bad),
            "CHAIN POLLUTION! {bad} -> {:?}",
            umap.get(bad)
        );
    }
    if let Some(yen_srcs) = umap.get("yen") {
        assert!(
            !yen_srcs.contains("jyun") && !yen_srcs.contains("yuen"),
            "yen chain pollution from jyun: {yen_srcs:?}"
        );
    }
    for k in umap.keys() {
        assert!(!k.contains("oey"), "*oey pollution found: {k}");
    }

    // Exact source assertions
    let ye: Vec<_> = umap.get("ye").unwrap().iter().map(|s| s.as_str()).collect();
    assert_eq!(ye, vec!["je"]);
    let qo: Vec<_> = umap.get("qo").unwrap().iter().map(|s| s.as_str()).collect();
    assert_eq!(qo, vec!["o"]);
    let kwui: Vec<_> = umap
        .get("kwui")
        .unwrap()
        .iter()
        .map(|s| s.as_str())
        .collect();
    assert_eq!(kwui, vec!["kui"]);

    // Positive HK spellings
    for (k, expected) in [
        ("chut", &["ceot", "zeot"][..]),
        ("shut", &["seot"][..]),
        ("chun", &["ceon", "zeon"][..]),
        ("tsun", &["ceon", "zeon"][..]),
        ("shun", &["seon"][..]),
        ("lun", &["leon"][..]),
        ("lut", &["leot"][..]),
        ("dun", &["deon"][..]),
        ("duen", &["dyun"][..]),
        ("duet", &["dyut"][..]),
        ("huen", &["hyun"][..]),
        ("huet", &["hyut"][..]),
        ("shui", &["seoi"][..]),
        ("sui", &["seoi"][..]),
        ("hui", &["heoi"][..]),
        ("kui", &["keoi", "kui"][..]),
        ("heung", &["hoeng"][..]),
        ("leung", &["loeng", "noeng"][..]),
        ("cheung", &["coeng", "zoeng"][..]),
        ("yeung", &["joeng"][..]),
        ("sze", &["si"][..]),
        ("tsz", &["zi"][..]),
        ("yee", &["ji"][..]),
        ("gok", &["gok", "gwok"][..]),
        ("lei", &["lei", "nei"][..]),
        ("o", &["o", "ngo"][..]),
    ] {
        let got = umap.get(k).unwrap_or_else(|| panic!("missing key {k}"));
        for e in expected {
            assert!(got.contains(*e), "{k} missing {e}: got {got:?}");
        }
    }
}

#[test]
fn colloquial_and_hk_fuzzy_typing() {
    let mut eng = load_engine();
    for (seq, expect) in [
        ("mgoi", "唔該"),
        ("mhouyisi", "唔好意思"),
        ("mhoujisi", "唔好意思"),
        ("moumantai", "冇問題"),
        ("yigaa", "而家"),
        ("yiga", "而家"),
        ("jigaa", "而家"),
        ("yaufaa", "優化"),
        ("yausai", "優勢"),
        ("yauyuet", "優越"),
        ("yaumou", "有冇"),
        ("jaumou", "有冇"),
        ("huidou", "去到"),
        ("heoidou", "去到"),
        ("huimdou", "去唔到"),
        ("heoimdou", "去唔到"),
        ("chutmdou", "出唔到"),
        ("ceotmdou", "出唔到"),
        ("damdou", "打唔到"),
        ("daamdou", "打唔到"),
        ("yinggoi", "應該"),
        ("jinggoi", "應該"),
        ("homhoji", "可唔可以"),
        ("ngaammngaam", "啱唔啱"),
        ("cisin", "痴線"),
        ("houzeng", "好正"),
        ("hougui", "好攰"),
        ("wangan", "揾緊"),
        ("tengmdou", "聽唔到"),
        ("haibin", "喺邊"),
        ("meiting", "未聽"),
        ("shui", "水"),
        ("heung", "香"),
        ("cheung", "張"),
        ("leung", "兩"),
        ("duen", "短"),
        ("huet", "血"),
        ("lun", "論"),
        ("lut", "律"),
        ("sze", "事"),
        ("tsz", "字"),
        ("yee", "二"),
        ("gok", "國"),
        ("lei", "你"),
        ("o", "我"),
        ("chut", "出"),
        ("shun", "信"),
    ] {
        let cands = type_str(&mut eng, seq);
        assert!(
            cands.iter().any(|c| c == expect),
            "{seq} expected {expect}, got {cands:?}"
        );
    }

    // `chun` has 春 on page 1 or 2
    let chun_all = type_all_pages(&mut eng, "chun", 3);
    assert!(chun_all.iter().any(|c| c == "春"), "chun missing 春: {chun_all:?}");

    // Tone-key filtering: `siqq` -> tone 6 (`事`/`是`)
    let si6 = type_str(&mut eng, "siqq");
    assert!(
        si6.iter().any(|c| c == "事" || c == "是"),
        "siqq expected 事/是, got {si6:?}"
    );
}

#[test]
fn zero_chain_pollution_runtime() {
    let mut eng = load_engine();
    let zoo = type_str(&mut eng, "zoo");
    assert_eq!(zoo.first().map(|s| s.as_str()), Some("zoo"), "zoo -> {zoo:?}");
    assert!(!zoo.iter().take(6).any(|c| matches!(c.as_str(), "豬" | "主" | "珠" | "joule")));

    let ye = type_str(&mut eng, "ye");
    assert!(!ye.iter().take(5).any(|c| matches!(c.as_str(), "魚" | "如" | "於" | "雨")));

    let yet = type_str(&mut eng, "yet");
    assert_eq!(yet.first().map(|s| s.as_str()), Some("yet"), "yet -> {yet:?}");
    assert!(!yet.iter().take(5).any(|c| matches!(c.as_str(), "月" | "越" | "熱")));

    let yen = type_str(&mut eng, "yen");
    assert!(!yen.iter().take(5).any(|c| matches!(c.as_str(), "元" | "原" | "完" | "園")));

    let shy = type_str(&mut eng, "shy");
    assert_eq!(shy.first().map(|s| s.as_str()), Some("shy"), "shy -> {shy:?}");
    assert!(!shy.iter().take(5).any(|c| matches!(c.as_str(), "書" | "輸" | "舒")));
}

#[test]
fn english_uppercase_delayed_space_ttl_and_smart_punct() {
    let mut eng = load_engine();
    for word in ["OK", "API", "iPhone", "macOS", "I", "baby", "meeting", "notes"] {
        let cands = type_str(&mut eng, word);
        assert_eq!(
            cands.first().map(|s| s.as_str()),
            Some(word),
            "{word} -> {cands:?}"
        );
        if word == "meeting" {
            assert!(
                cands.iter().all(|c| !c.contains("tea")),
                "meeting Viterbi ASCII pollution: {cands:?}"
            );
        }
    }

    // 1. meeting + Space -> ',' commits half-width ',' (no leading space)
    eng.reset();
    eng.set_clock_for_test(Some(1000));
    for ch in "meeting".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    let c1 = eng.process_key(KeyEvent::key(KeyCode::Space));
    assert_eq!(c1.commit_text.as_deref(), Some("meeting"));
    let comma = eng.process_key(KeyEvent::char(','));
    assert!(comma.handled);
    assert_eq!(comma.commit_text.as_deref(), Some(","));

    // 2. meeting + Space -> notes + Space commits " notes" (delayed auto-space!)
    eng.reset();
    eng.set_clock_for_test(Some(2000));
    for ch in "meeting".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    eng.process_key(KeyEvent::key(KeyCode::Space));
    for ch in "notes".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    let c2 = eng.process_key(KeyEvent::key(KeyCode::Space));
    assert_eq!(c2.commit_text.as_deref(), Some(" notes"));

    // 3. TTL expiry: after 15 seconds (>10s), NO ghost space and NO half-width punct!
    eng.reset();
    eng.set_clock_for_test(Some(3000));
    for ch in "meeting".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    eng.process_key(KeyEvent::key(KeyCode::Space));
    eng.set_clock_for_test(Some(3015));
    let lp = eng.process_key(KeyEvent::char('('));
    assert_eq!(lp.commit_text.as_deref(), Some("（"));

    // 4. Space on English prediction bar -> PassThrough (never hijacks into " room"!)
    eng.reset();
    eng.set_clock_for_test(Some(4000));
    for ch in "meeting".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    eng.process_key(KeyEvent::key(KeyCode::Space));
    assert!(eng.state().is_prediction);
    let sp = eng.process_key(KeyEvent::key(KeyCode::Space));
    assert!(!sp.handled, "Space after English should pass through!");
    assert!(sp.commit_text.is_none());

    // 5. Return resets punct_armed so next '(' is full-width '（'
    eng.reset();
    eng.set_clock_for_test(Some(5000));
    for ch in "meeting".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    eng.process_key(KeyEvent::key(KeyCode::Space));
    let ret = eng.process_key(KeyEvent::key(KeyCode::Return));
    assert!(!ret.handled);
    let lp2 = eng.process_key(KeyEvent::char('('));
    assert_eq!(lp2.commit_text.as_deref(), Some("（"));
}

#[test]
fn date_time_and_calculator() {
    let mut eng = load_engine();
    let today = Local::now().format("%Y年%m月%d日").to_string();

    let date_c = type_str(&mut eng, "date");
    assert_eq!(date_c.first().map(|s| s.as_str()), Some("date"));
    assert!(date_c.iter().any(|c| c == &today), "date -> {date_c:?}");

    let time_c = type_str(&mut eng, "time");
    assert_eq!(time_c.first().map(|s| s.as_str()), Some("time"));

    assert_eq!(type_str(&mut eng, "rq")[0], today);
    assert_eq!(type_str(&mut eng, "ddate")[0], today);
    assert_eq!(type_str(&mut eng, "/date")[0], today);
    assert!(type_str(&mut eng, "sj")[0].contains(':'));
    assert!(type_str(&mut eng, "ttime")[0].contains(':'));
    assert!(type_str(&mut eng, "/time")[0].contains(':'));

    assert_eq!(type_str(&mut eng, "=")[0], "=");
    assert_eq!(type_str(&mut eng, "=125*8")[0], "1000");
    assert_eq!(type_str(&mut eng, "=100*12%")[0], "12");
    assert_eq!(type_str(&mut eng, "=0.1+0.2")[0], "0.3");
    assert_eq!(type_str(&mut eng, "=10/3"), vec!["3.333333333", "3.33"]);
    assert_eq!(type_str(&mut eng, "=2^10")[0], "1024");
}

#[test]
fn single_m_and_hk_places() {
    let mut eng = load_engine();
    let m = type_str(&mut eng, "m");
    assert_eq!(m[0], "唔");
    assert!(m.iter().any(|c| c == "吳"));

    assert_eq!(type_str(&mut eng, "tst")[0], "尖沙咀");
    assert_eq!(type_str(&mut eng, "cwb")[0], "銅鑼灣");
    assert_eq!(type_str(&mut eng, "ssp")[0], "深水埗");

    for (code, place) in [("hh", "紅磡"), ("ss", "上水"), ("mk", "旺角"), ("yl", "元朗")] {
        let cc = type_str(&mut eng, code);
        assert_ne!(cc[0], place, "{code} should NOT hijack #1: {cc:?}");
        assert!(
            cc.iter().take(6).any(|c| c == place),
            "{code} should include {place} on page 1: {cc:?}"
        );
    }
}

#[test]
fn hk_prediction_passthrough_and_variants() {
    let mut eng = load_engine();
    // Commit `唔` -> clean 8-word HK prediction (NO emojis) + BackSpace/Return pass through
    eng.reset();
    eng.process_key(KeyEvent::char('m'));
    let cm = eng.process_key(KeyEvent::key(KeyCode::Space));
    assert_eq!(cm.commit_text.as_deref(), Some("唔"));
    let preds: Vec<String> = cm.state.page_candidates.iter().map(|c| c.text.clone()).collect();
    assert_eq!(preds.len(), 8);
    assert!(preds.iter().any(|c| c == "該"));
    assert!(cm.state.page_candidates.iter().all(|c| !c.is_emoji));

    let bs = eng.process_key(KeyEvent::key(KeyCode::BackSpace));
    assert!(!bs.handled, "BackSpace on prediction must pass through in 1 press!");
    assert!(!bs.state.is_prediction);

    // Return pass-through
    eng.reset();
    eng.process_key(KeyEvent::char('m'));
    eng.process_key(KeyEvent::key(KeyCode::Space));
    let ret = eng.process_key(KeyEvent::key(KeyCode::Return));
    assert!(!ret.handled);

    // `搭` -> `的士` whitelisted!
    let daap = type_str(&mut eng, "daap");
    let idx = daap.iter().position(|c| c == "搭").expect("搭 missing");
    let resp = eng.process_key(KeyEvent::char((b'1' + idx as u8) as char));
    let daap_preds: Vec<_> = resp.state.page_candidates.iter().map(|c| c.text.as_str()).collect();
    assert!(daap_preds.contains(&"的士"), "搭 preds: {daap_preds:?}");

    // `都` -> pure HK Cantonese
    let dou = type_str(&mut eng, "dou");
    let idx = dou.iter().position(|c| c == "都").expect("都 missing");
    let resp = eng.process_key(KeyEvent::char((b'1' + idx as u8) as char));
    let dou_preds: Vec<_> = resp.state.page_candidates.iter().map(|c| c.text.as_str()).collect();
    assert!(dou_preds.contains(&"係") && !dou_preds.contains(&"是"), "都 preds: {dou_preds:?}");

    // `為` -> HK variant normalized
    let wai = type_str(&mut eng, "wai");
    let idx = wai.iter().position(|c| c == "為").expect("為 missing");
    let resp = eng.process_key(KeyEvent::char((b'1' + idx as u8) as char));
    let wai_preds: Vec<_> = resp.state.page_candidates.iter().map(|c| c.text.as_str()).collect();
    assert!(wai_preds.contains(&"咗"), "為 preds: {wai_preds:?}");
}

#[test]
fn emoji_pairing_shift_app_options_and_symbols() {
    let mut eng = load_engine();
    assert_eq!(&type_str(&mut eng, "baby")[..2], &["baby", "👶🏻"]);
    assert_eq!(&type_str(&mut eng, "OK")[..2], &["OK", "🆗"]);
    let hoisam = type_str(&mut eng, "hoisam");
    assert_eq!(hoisam[0], "開心");
    assert!(hoisam.iter().take(3).any(|c| c == "🤩"));

    // Shift tap commits raw code & toggles ASCII mode
    eng.reset();
    eng.process_key(KeyEvent::char('m'));
    let st = eng.handle_shift_tap();
    assert_eq!(st.commit_text.as_deref(), Some("m"));
    assert!(st.state.ascii_mode);
    let passthrough = eng.process_key(KeyEvent::char('a'));
    assert!(!passthrough.handled);
    let back = eng.handle_shift_tap();
    assert!(!back.state.ascii_mode);

    // app_options: Terminal / VSCode / Raycast / WindowsTerminal default to ASCII
    for app in [
        "com.apple.Terminal",
        "com.microsoft.VSCode",
        "com.raycast.macos",
        "windowsterminal.exe",
        "code.exe",
    ] {
        eng.set_client_app(app);
        assert!(eng.state().ascii_mode, "{app} should default to ASCII");
    }

    // Symbol lookup `/arrow`
    eng.set_client_app("com.apple.TextEdit");
    assert!(!eng.state().ascii_mode);
    let arrows = type_str(&mut eng, "/arrow");
    assert!(!arrows.is_empty(), "/arrow should return symbols");
}

#[test]
fn would_consume_key_matches_processor() {
    use ime_core::Modifiers;
    let mut eng = load_engine();

    // Idle Chinese mode: letters & Chinese punct consumed, Ctrl+C passed through
    assert!(eng.would_consume_key(&KeyEvent::char('a')));
    assert!(eng.would_consume_key(&KeyEvent::char(',')));
    assert!(!eng.would_consume_key(&KeyEvent {
        code: KeyCode::Char('c'),
        modifiers: ime_core::Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    }));

    // ASCII mode: everything passes through
    eng.toggle_option("ascii_mode");
    assert!(!eng.would_consume_key(&KeyEvent::char('a')));
    assert!(!eng.would_consume_key(&KeyEvent::char(',')));
    eng.toggle_option("ascii_mode");

    // Prediction after Cantonese (`唔`): BackSpace/Return pass through, Space/'1' consumed
    eng.reset();
    eng.process_key(KeyEvent::char('m'));
    eng.process_key(KeyEvent::key(KeyCode::Space));
    assert!(eng.state().is_prediction);
    assert!(!eng.would_consume_key(&KeyEvent::key(KeyCode::BackSpace)));
    assert!(!eng.would_consume_key(&KeyEvent::key(KeyCode::Return)));
    assert!(eng.would_consume_key(&KeyEvent::key(KeyCode::Space)));
    assert!(eng.would_consume_key(&KeyEvent::char('1')));

    // Prediction after English (`meeting`): Space passes through!
    eng.reset();
    eng.set_clock_for_test(Some(9000));
    for ch in "meeting".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    eng.process_key(KeyEvent::key(KeyCode::Space));
    assert!(eng.state().is_prediction);
    assert!(!eng.would_consume_key(&KeyEvent::key(KeyCode::Space)));
    assert!(!eng.would_consume_key(&KeyEvent::key(KeyCode::BackSpace)));
    assert!(!eng.would_consume_key(&KeyEvent::key(KeyCode::Return)));
}

#[test]
fn complete_prefix_viterbi_long_cursor_commit_raw_and_emoji_quota() {
    // 1. Complete English prefix scan catches high-frequency words past early alphabetical cutoff
    let bundle = CompiledBundle::load_from_file(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/jyutime.dat"),
    )
    .unwrap();
    let comp_words: Vec<&str> = bundle
        .prefix_english("comp", 10)
        .into_iter()
        .map(|e| bundle.en_text(&e))
        .collect();
    assert!(
        comp_words
            .iter()
            .any(|w| matches!(*w, "company" | "computer" | "complete" | "compared")),
        "prefix_english(\"comp\") missed common words: {comp_words:?}"
    );

    // 2. Upgraded 1–4 syl Viterbi + bigram scoring handles longer HK sentences naturally
    let mut eng = load_engine();
    let long1 = type_str(&mut eng, "yigaahougui");
    assert!(
        long1.iter().take(3).any(|c| c == "而家好攰"),
        "yigaahougui -> {long1:?}"
    );
    let long2 = type_str(&mut eng, "mhouyisingo");
    assert!(
        long2.iter().take(3).any(|c| c.contains("唔好意思")),
        "mhouyisingo -> {long2:?}"
    );

    // 3. `cursor_pos` maps raw byte offset into segmented preedit ("mgoi" cursor 2 -> "m goi" cursor 3)
    eng.reset();
    for ch in "mgoi".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    eng.process_key(KeyEvent::key(KeyCode::Left));
    eng.process_key(KeyEvent::key(KeyCode::Left));
    let st = eng.state();
    assert_eq!(st.preedit, "m goi");
    assert_eq!(st.cursor_pos, 3, "expected cursor after 'g' in 'm goi': {st:?}");

    // 4. `commit_raw()` commits uncommitted preedit instead of swallowing it on focus loss
    let cr = eng.commit_raw();
    assert_eq!(cr.commit_text.as_deref(), Some("mgoi"));
    assert!(!eng.is_composing());

    // 5. `is_idle_ascii()` fast path flag
    assert!(!eng.is_idle_ascii());
    eng.toggle_option("ascii_mode");
    assert!(eng.is_idle_ascii());
    eng.toggle_option("ascii_mode");
    assert!(!eng.is_idle_ascii());

    // 6. Emoji quota keeps page 1 clean on `hh` while preserving HK place `紅磡`
    eng.reset();
    for ch in "hh".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    let hh_state = eng.state();
    let hh_emojis = hh_state.page_candidates.iter().filter(|c| c.is_emoji).count();
    let hh_texts: Vec<&str> = hh_state.page_candidates.iter().map(|c| c.text.as_str()).collect();
    assert!(hh_emojis <= 3, "hh page 1 has too many emojis: {hh_texts:?}");
    assert!(hh_texts.contains(&"紅磡"), "hh page 1 missing 紅磡: {hh_texts:?}");

    // 7. Single-letter consonant initials (`k`, `h`, `g`, `s`, `z`, `n`, `d`, `b`) show top chars immediately
    for ch in ['k', 'h', 'g', 's', 'z', 'n', 'd', 'b', 'y'] {
        let cands = type_str(&mut eng, &ch.to_string());
        assert!(!cands.is_empty(), "single initial '{ch}' returned no candidates");
    }
}

#[test]
fn hk_colloquial_chinese_first_preedit_initials_context_and_paging() {
    let mut eng = load_engine();

    // 1. Everyday HK spoken Cantonese phrases rank #1 ahead of obscure English words (`dime` -> `啲咩`)
    for (code, expected) in [
        ("dime", "啲咩"),
        ("zoume", "做咩"),
        ("nidi", "呢啲"),
        ("godi", "嗰啲"),
        ("haidou", "喺度"),
        ("gaaudim", "搞掂"),
    ] {
        let cands = type_str(&mut eng, code);
        assert_eq!(
            cands.first().map(|s| s.as_str()),
            Some(expected),
            "{code} should rank {expected} #1, got {cands:?}"
        );
    }

    // 2. Common English words remain #1 in Chinese mode (`meeting`, `time`, `date`, `zoo`, `yet`, `shy`, `OK`, `come`, `home`, `game`)
    for en in ["meeting", "time", "date", "zoo", "yet", "shy", "OK", "come", "home", "game"] {
        let cands = type_str(&mut eng, en);
        assert_eq!(
            cands.first().map(|s| s.as_str()),
            Some(en),
            "{en} should remain #1, got {cands:?}"
        );
    }

    // 3. Partial preedit NEVER drops trailing unmatched letters (`yig` -> `"yi g"`, `mhouy` ends with `'y'`)
    eng.reset();
    for ch in "yig".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    assert_eq!(eng.state().preedit, "yi g");

    eng.reset();
    for ch in "mhouy".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    assert!(
        eng.state().preedit.ends_with('y'),
        "mhouy dropped trailing 'y': {:?}",
        eng.state().preedit
    );

    // 4. Canonical single-letter initials: `c` & `t` are NOT hijacked by `z`-derived `就`/`咗`
    let c_cands = type_str(&mut eng, "c");
    assert!(
        c_cands.first().is_some_and(|w| w != "就" && w != "咗"),
        "c hijacked by z-derived char: {c_cands:?}"
    );
    let t_cands = type_str(&mut eng, "t");
    assert!(
        t_cands.first().is_some_and(|w| w != "就" && w != "咗"),
        "t hijacked by z-derived char: {t_cands:?}"
    );

    // 5. Context-aware re-ranking & personal bigram learning
    eng.reset();
    eng.set_clock_for_test(Some(10_000));
    eng.process_key(KeyEvent::char('m'));
    eng.process_key(KeyEvent::key(KeyCode::Space)); // commits `唔`
    eng.process_key(KeyEvent::char('h'));
    let after_m = eng.state().page_candidates;
    let first_after_m = after_m.first().map(|c| c.text.as_str());
    assert!(
        matches!(first_after_m, Some("好") | Some("係")),
        "after `唔`, `h` should rank `好` or `係` #1, got {after_m:?}"
    );

    // Learn personal bigram `去` -> `食`
    for _ in 0..3 {
        eng.reset();
        for ch in "heoi".chars() {
            eng.process_key(KeyEvent::char(ch));
        }
        eng.process_key(KeyEvent::key(KeyCode::Space)); // `去`
        eng.process_key(KeyEvent::char('s'));
        let s_cands = eng.state().page_candidates;
        if let Some(pos) = s_cands.iter().position(|c| c.text == "食") {
            eng.process_key(KeyEvent::char((b'1' + pos as u8) as char));
        }
    }
    eng.reset();
    for ch in "heoi".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    eng.process_key(KeyEvent::key(KeyCode::Space));
    eng.process_key(KeyEvent::char('s'));
    assert_eq!(
        eng.state().page_candidates.first().map(|c| c.text.as_str()),
        Some("食"),
        "expected learned bigram 去->食 to rank 食 #1"
    );

    // 6. Standard Rime `=` / `-` paging while composing Cantonese
    eng.reset();
    for ch in "si".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    assert_eq!(eng.state().page_no, 0);
    assert!(eng.state().has_next_page);
    eng.process_key(KeyEvent::char('='));
    assert_eq!(eng.state().page_no, 1);
    eng.process_key(KeyEvent::char('-'));
    assert_eq!(eng.state().page_no, 0);
    // Calculator `=expr` still works!
    assert_eq!(type_str(&mut eng, "=100*12%")[0], "12");
}

#[test]
fn userdb_debounced_flush() {
    let tmp_path = std::env::temp_dir().join(format!(
        "jyutime_userdb_test_{}.json",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&tmp_path);
    let mut db = UserDb::load_or_create(tmp_path.clone());
    // 1st commit writes immediately (last_save_epoch == 0)
    db.record("m goi", "唔該", 1000);
    db.maybe_flush(1000).unwrap();
    assert!(tmp_path.is_file());
    // Subsequent commits within 30s & <20 writes stay buffered
    db.record("ji gaa", "而家", 1005);
    db.maybe_flush(1005).unwrap();
    let mid = std::fs::read_to_string(&tmp_path).unwrap();
    assert!(!mid.contains("而家"), "expected debounced write to defer disk flush");
    // Explicit flush persists immediately
    db.flush().unwrap();
    let after = std::fs::read_to_string(&tmp_path).unwrap();
    assert!(after.contains("而家"));
    let _ = std::fs::remove_file(&tmp_path);
}

#[test]
fn forget_personal_prediction_shift_tab_url_and_prefs_sync() {
    use ime_core::{Config, Modifiers};

    let mut eng = load_engine();
    eng.set_clock_for_test(Some(20_000));

    // 1. `Shift+Tab` moves highlight backwards (wrapping from 0 to last)
    for ch in "mgoi".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    assert_eq!(eng.state().highlighted_index, 0);
    eng.process_key(KeyEvent::key(KeyCode::Tab));
    assert_eq!(eng.state().highlighted_index, 1);
    eng.process_key(KeyEvent {
        code: KeyCode::Tab,
        modifiers: ime_core::Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    });
    assert_eq!(eng.state().highlighted_index, 0);

    // 2. `Ctrl+BackSpace` forgets a wrongly learned word while composing
    eng.userdb.record("m goi", "唔係", 20_000);
    eng.userdb.record("m goi", "唔係", 20_000);
    eng.reset();
    for ch in "mgoi".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    eng.userdb.record("m goi", "唔該", 20_000);
    assert!(eng.userdb.boost("m goi", "唔該", 20_000) > 0);
    let ctrl_bs = KeyEvent {
        code: KeyCode::BackSpace,
        modifiers: ime_core::Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    };
    assert!(eng.would_consume_key(&ctrl_bs));
    let fresp = eng.process_key(ctrl_bs);
    assert!(fresp.handled);
    assert_eq!(eng.userdb.boost("m goi", "唔該", 20_000), 0);

    // 3. Personal bigram appears #1 inside the prediction menu
    eng.reset();
    eng.userdb.record_bigram("測試詞", "專屬接續", 20_000);
    eng.userdb.record_bigram("測試詞", "專屬接續", 20_000);
    let preds = ime_core::predict::predict_next_with_userdb(
        &CompiledBundle::load_from_file(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/jyutime.dat"),
        )
        .unwrap(),
        &eng.userdb,
        "測試詞",
        5,
        20_000,
    );
    assert_eq!(preds.first().map(|s| s.as_str()), Some("專屬接續"));

    // 4. Smart URL / version / filename / email continuity in Chinese mode vs `mgoi.` punctuation
    for raw in ["google.com", "v0.1.0", "app.tsx", "user@gmail.com"] {
        eng.reset();
        for ch in raw.chars() {
            eng.process_key(KeyEvent::char(ch));
        }
        assert_eq!(
            eng.state().page_candidates.first().map(|c| c.text.as_str()),
            Some(raw),
            "expected {raw} intact in Chinese mode, got {:?}",
            eng.state().page_candidates
        );
    }
    // Normal Cantonese `mgoi.` MUST still commit `唔該。`
    eng.reset();
    for ch in "mgoi".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    let dot_resp = eng.process_key(KeyEvent::char('.'));
    assert_eq!(dot_resp.commit_text.as_deref(), Some("唔該。"));

    // 5. `Config` + `SyncedPrefs` sync `candidate_layout` & `font_size` with backwards-compatible JSON
    let legacy_json = r#"{"page_size":6,"emoji_enabled":false,"updated_at":10}"#;
    let parsed: Config = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(parsed.page_size, 6);
    assert_eq!(parsed.candidate_layout, "horizontal");
    assert_eq!(parsed.font_size, 16);

    let mut local = Config {
        updated_at: 10,
        ..Config::default()
    };
    let remote_cfg = Config {
        candidate_layout: "vertical".to_string(),
        font_size: 20,
        updated_at: 50,
        ..Config::default()
    };
    assert!(local.apply_synced_prefs(&remote_cfg.to_synced_prefs()));
    assert_eq!(local.candidate_layout, "vertical");
    assert_eq!(local.font_size, 20);
}

#[test]
fn colloquial_gam_partial_selection_and_segmentation_fixes() {
    let mut eng = load_engine();

    // 1. `gam` -> #1 `咁`, academic `噉` still reachable on a later page
    let gam_p1 = type_str(&mut eng, "gam");
    assert_eq!(gam_p1.first().map(|s| s.as_str()), Some("咁"), "gam -> {gam_p1:?}");
    let gam_all = type_all_pages(&mut eng, "gam", 4);
    assert!(gam_all.iter().any(|c| c == "噉"), "gam missing 噉 on later pages: {gam_all:?}");

    // 2. `gamnei` -> #1 `咁你`, page 1 contains partial `咁`; selecting `咁` leaves `nei`
    let gamnei = type_str(&mut eng, "gamnei");
    assert_eq!(gamnei.first().map(|s| s.as_str()), Some("咁你"), "gamnei -> {gamnei:?}");
    assert!(gamnei.iter().any(|c| c == "咁"), "gamnei missing partial 咁 on page 1: {gamnei:?}");
    let pos = gamnei.iter().position(|c| c == "咁").unwrap();
    let cm = eng.process_key(KeyEvent::char((b'1' + pos as u8) as char));
    assert_eq!(cm.commit_text.as_deref(), Some("咁"));
    assert_eq!(cm.state.preedit, "nei");
    let rem_cands: Vec<&str> = cm.state.page_candidates.iter().map(|c| c.text.as_str()).collect();
    assert!(rem_cands.iter().any(|&c| c == "你" || c == "呢"), "remaining nei cands: {rem_cands:?}");

    // 3. Common `gam*` phrases normalize `噉` -> `咁`
    for (code, expected) in [
        ("gamhai", "咁係"),
        ("gamdim", "咁點"),
        ("gamngo", "咁我"),
        ("gamge", "咁嘅"),
        ("haigam", "係咁"),
        ("mhaigam", "唔係咁"),
    ] {
        let cands = type_str(&mut eng, code);
        assert_eq!(
            cands.first().map(|s| s.as_str()),
            Some(expected),
            "{code} -> {cands:?}"
        );
        assert!(
            cands.iter().all(|c| !c.contains('噉')),
            "{code} still contains 噉: {cands:?}"
        );
    }

    // 4. `gamneidim` -> #1 `咁你點` + both `咁你` and `咁` selectable as partials
    let gamneidim = type_str(&mut eng, "gamneidim");
    assert_eq!(gamneidim.first().map(|s| s.as_str()), Some("咁你點"), "gamneidim -> {gamneidim:?}");
    assert!(gamneidim.iter().any(|c| c == "咁你"), "gamneidim missing partial 咁你: {gamneidim:?}");
    assert!(gamneidim.iter().any(|c| c == "咁"), "gamneidim missing partial 咁: {gamneidim:?}");

    // 5. Explicit `gam'nei` partial selection trims leading apostrophe from remaining `nei`
    let gam_q_nei = type_str(&mut eng, "gam'nei");
    let q_pos = gam_q_nei.iter().position(|c| c == "咁").expect("gam'nei missing partial 咁");
    let q_cm = eng.process_key(KeyEvent::char((b'1' + q_pos as u8) as char));
    assert_eq!(q_cm.commit_text.as_deref(), Some("咁"));
    assert_eq!(q_cm.state.preedit, "nei");

    // 6. Spurious multi-syllable splits over 1-syllable canonical inputs
    let zing = type_str(&mut eng, "zing");
    assert_eq!(zing.first().map(|s| s.as_str()), Some("整"), "zing -> {zing:?}");
    assert_eq!(eng.state().preedit, "zing");

    let meng = type_str(&mut eng, "meng");
    assert_eq!(meng.first().map(|s| s.as_str()), Some("名"), "meng -> {meng:?}");
    assert_eq!(eng.state().preedit, "meng");

    let haan = type_str(&mut eng, "haan");
    assert_ne!(haan.first().map(|s| s.as_str()), Some("蝦仁"), "haan -> {haan:?}");
    assert_eq!(eng.state().preedit, "haan");

    // 7. Hypercorrective `ng-` / `ow` fuzzy derivations penalized
    for (code, expected) in [
        ("ngoyiu", "我要"),
        ("ngodou", "我都"),
        ("ngom", "我唔"),
        ("ngowan", "我揾"),
        ("ngowaa", "我話"),
    ] {
        let cands = type_str(&mut eng, code);
        assert_eq!(
            cands.first().map(|s| s.as_str()),
            Some(expected),
            "{code} -> {cands:?}"
        );
    }

    // 8. Completion noise capped & partials surfaced on page 1
    let ngohai = type_str(&mut eng, "ngohai");
    assert!(ngohai.iter().any(|c| c == "我"), "ngohai missing partial 我: {ngohai:?}");
    assert!(!ngohai.iter().any(|c| c == "我係北京嚟"), "ngohai noisy completion leaked: {ngohai:?}");

    let yugo = type_str(&mut eng, "yugo");
    assert!(!yugo.iter().any(|c| c == "漁哥大酒樓"), "yugo noisy completion leaked: {yugo:?}");

    let mhou = type_str(&mut eng, "mhou");
    assert!(
        mhou.iter().take(3).any(|c| c == "唔好意思"),
        "mhou missing 唔好意思 in top 3: {mhou:?}"
    );

    // 9. Prediction after `咁` does not contain `噉`
    eng.reset();
    for ch in "gam".chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    let after_gam = eng.process_key(KeyEvent::key(KeyCode::Space));
    assert_eq!(after_gam.commit_text.as_deref(), Some("咁"));
    assert!(
        after_gam.state.page_candidates.iter().all(|c| !c.text.contains('噉')),
        "prediction after 咁 contained 噉: {:?}",
        after_gam.state.page_candidates
    );
}

#[test]
fn hk_priority_and_compositional_ranking() {
    let mut eng = load_engine();

    // 1. Screenshot & everyday spoken particle phrases beat obscure low-weight dict entries
    for (code, expected) in [
        ("houa", "好呀"),
        ("houaa", "好呀"),
        ("houga", "好㗎"),
        ("houze", "好啫"),
        ("haize", "係啫"),
        ("dakla", "得啦"),
        ("daka", "得呀"),
        ("heoia", "去呀"),
        ("heoila", "去啦"),
        ("haila", "係啦"),
        ("gamla", "咁啦"),
        ("gama", "咁呀"),
        ("gamwo", "咁喎"),
        ("gamsin", "咁先"),
        ("taila", "睇啦"),
    ] {
        let cands = type_str(&mut eng, code);
        assert_eq!(
            cands.first().map(|s| s.as_str()),
            Some(expected),
            "{code} -> {cands:?}"
        );
    }

    // 2. Pronoun + verb/adj compositions & attested `半夜` beat obscure dict entries
    for (code, expected) in [
        ("ngodou", "我都"),
        ("ngowaa", "我話"),
        ("ngozi", "我知"),
        ("neizi", "你知"),
        ("neiyau", "你有"),
        ("neimou", "你冇"),
        ("neiheoi", "你去"),
        ("neiwan", "你揾"),
        ("neitai", "你睇"),
        ("keoizi", "佢知"),
        ("keoitai", "佢睇"),
        ("keoidou", "佢都"),
        ("jiuzou", "要做"),
        ("bunye", "半夜"),
        ("ngogam", "我咁"),
        ("neigam", "你咁"),
        ("zunggam", "仲咁"),
        ("dimgam", "點咁"),
    ] {
        let cands = type_str(&mut eng, code);
        assert_eq!(
            cands.first().map(|s| s.as_str()),
            Some(expected),
            "{code} -> {cands:?}"
        );
    }

    // 3. Curated single-syllable HK priority fixes (audited against Cifu + HKCanCor + jyutime.dat)
    for (code, expected) in [
        ("gei", "幾"),
        ("dong", "當"),
        ("can", "親"),
        ("jing", "應"),
        ("ying", "應"),
        ("jyu", "如"),
        ("jin", "現"),
        ("deng", "頂"),
        ("saa", "沙"),
        ("ping", "平"),
        ("hang", "行"),
        ("haan", "閒"),
        ("daam", "擔"),
        ("wing", "永"),
        ("ceon", "春"),
        ("zeon", "進"),
        ("faat", "發"),
        ("biu", "表"),
        ("kok", "確"),
        ("zat", "質"),
        ("zyut", "絕"),
    ] {
        let cands = type_str(&mut eng, code);
        assert_eq!(
            cands.first().map(|s| s.as_str()),
            Some(expected),
            "{code} -> {cands:?}"
        );
    }

    // `daam` must NOT normalize `噉` into `咁`
    let daam = type_str(&mut eng, "daam");
    assert!(!daam.iter().any(|c| c == "咁"), "daam wrongly normalized to 咁: {daam:?}");

    // `lo` surfaces both `囉` and `攞` in top 2
    let lo = type_str(&mut eng, "lo");
    assert!(
        lo.iter().take(2).any(|c| c == "囉") && lo.iter().take(2).any(|c| c == "攞"),
        "lo top 2 should contain 囉 and 攞: {lo:?}"
    );
}

#[test]
fn hk_eui_variants_and_long_sentences() {
    let mut eng = load_engine();

    let heui = type_str(&mut eng, "heui");
    assert_eq!(eng.state().preedit, "heui");
    assert_eq!(heui.first().map(|s| s.as_str()), Some("去"), "heui -> {heui:?}");

    let keui = type_str(&mut eng, "keui");
    assert_eq!(keui.first().map(|s| s.as_str()), Some("佢"), "keui -> {keui:?}");

    let seui = type_str(&mut eng, "seui");
    assert!(
        seui.iter().any(|c| c == "水") || seui.iter().any(|c| c == "衰"),
        "seui -> {seui:?}"
    );

    let seungheui = type_str(&mut eng, "seungheui");
    assert!(
        seungheui.iter().any(|c| c == "想去" || c == "上去"),
        "seungheui -> {seungheui:?}"
    );

    let ngoseungheui = type_str(&mut eng, "ngoseungheui");
    assert!(
        ngoseungheui.iter().any(|c| c == "我想去"),
        "ngoseungheui -> {ngoseungheui:?}"
    );

    let long = type_str(&mut eng, "ngoseungheuisikfaan");
    assert!(
        long.iter().any(|c| c == "我想去食飯"),
        "ngoseungheuisikfaan -> {long:?}"
    );
}

#[test]
fn ui_direct_selection_calc_url_and_shift_disabled() {
    let mut eng = load_engine();

    // Direct selection on calculator expression commits computed result instead of appending '1'
    let _ = type_str(&mut eng, "=100+20");
    let r = eng.select_page_candidate(0);
    assert!(r.handled);
    assert_eq!(r.commit_text.as_deref(), Some("120"));

    // Direct selection on URL commits URL instead of appending '1'
    let _ = type_str(&mut eng, "google.com");
    let r = eng.select_page_candidate(0);
    assert!(r.handled);
    assert_eq!(r.commit_text.as_deref(), Some("google.com"));

    // Direct selection on version commits version instead of appending '1'
    let _ = type_str(&mut eng, "v0.4.2");
    let r = eng.select_page_candidate(0);
    assert!(r.handled);
    assert_eq!(r.commit_text.as_deref(), Some("v0.4.2"));

    // Direct selection & page move on normal Cantonese query
    let _ = type_str(&mut eng, "gam");
    assert_eq!(eng.state().page_no, 0);
    let p2 = eng.page_move(true);
    assert_eq!(p2.state.page_no, 1);
    let p1 = eng.page_move(false);
    assert_eq!(p1.state.page_no, 0);
    let r = eng.select_page_candidate(0);
    assert_eq!(r.commit_text.as_deref(), Some("咁"));

    // Shift tap does NOT toggle ascii_mode when shift_switch is disabled
    let dat = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/jyutime.dat");
    let bundle = Arc::new(CompiledBundle::load_from_file(&dat).unwrap());
    let cfg = Config {
        shift_switch: false,
        ..Default::default()
    };
    let mut eng2 = Engine::new(bundle, cfg, UserDb::in_memory());
    assert!(!eng2.shift_switch_enabled());
    let r_shift = eng2.handle_shift_tap();
    assert!(!r_shift.state.ascii_mode);
}

#[test]
fn v050_punct_simplified_jyutping_hint_and_seungheui() {
    let mut eng = load_engine();

    // 1. Book-title marks `《》` and tilde `～`
    assert_eq!(eng.process_key(KeyEvent::char('<')).commit_text.as_deref(), Some("《"));
    assert_eq!(eng.process_key(KeyEvent::char('>')).commit_text.as_deref(), Some("》"));
    assert_eq!(eng.process_key(KeyEvent::char('~')).commit_text.as_deref(), Some("～"));

    // 2. Ctrl+. toggles full-width / half-width Chinese punctuation
    let ctrl_dot = KeyEvent {
        code: KeyCode::Char('.'),
        modifiers: ime_core::Modifiers { ctrl: true, ..Default::default() },
    };
    assert!(eng.would_consume_key(&ctrl_dot));
    let t1 = eng.process_key(ctrl_dot);
    assert!(t1.handled && !t1.state.full_width_punct);
    assert!(!eng.would_consume_key(&KeyEvent::char(',')));
    assert!(!eng.process_key(KeyEvent::char(',')).handled);
    let t2 = eng.process_key(KeyEvent {
        code: KeyCode::Char('.'),
        modifiers: ime_core::Modifiers { ctrl: true, ..Default::default() },
    });
    assert!(t2.state.full_width_punct);
    assert_eq!(eng.process_key(KeyEvent::char(',')).commit_text.as_deref(), Some("，"));

    // 3. Ctrl+Shift+F toggles Simplified Chinese while keeping UserDB keys Traditional
    let ctrl_shift_f = KeyEvent {
        code: KeyCode::Char('f'),
        modifiers: ime_core::Modifiers { ctrl: true, shift: true, ..Default::default() },
    };
    assert!(eng.would_consume_key(&ctrl_shift_f));
    let s1 = eng.process_key(ctrl_shift_f);
    assert!(s1.handled && s1.state.simplified_chinese);
    let cands_s = type_str(&mut eng, "mgoi");
    assert_eq!(cands_s.first().map(|s| s.as_str()), Some("唔该"), "mgoi simplified -> {cands_s:?}");
    let commit_s = eng.select_page_candidate(0);
    assert_eq!(commit_s.commit_text.as_deref(), Some("唔该"));
    assert!(eng.userdb.entries.contains_key("m goi\t唔該"));
    let s2 = eng.process_key(KeyEvent {
        code: KeyCode::Char('f'),
        modifiers: ime_core::Modifiers { ctrl: true, shift: true, ..Default::default() },
    });
    assert!(!s2.state.simplified_chinese);

    // 4. Optional Jyutping reading hint comment
    eng.toggle_option("show_jyutping_hint");
    let _ = type_str(&mut eng, "gam");
    assert_eq!(
        eng.state().page_candidates.first().map(|c| c.comment.as_str()),
        Some("gam")
    );
    eng.toggle_option("show_jyutping_hint");

    // 5. `seungheui`/`seungheoi` surface `想去`, and `seungtai` surfaces `想睇`
    for code in ["seungheui", "seungheoi"] {
        let cands = type_str(&mut eng, code);
        assert!(
            cands.iter().take(3).any(|c| c == "想去"),
            "{code} top 3 should include 想去: {cands:?}"
        );
    }
    let tai = type_str(&mut eng, "seungtai");
    assert!(
        tai.iter().take(3).any(|c| c == "想睇"),
        "seungtai top 3 should include 想睇: {tai:?}"
    );
}
